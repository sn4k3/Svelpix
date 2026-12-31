//! Before/after SDR preview.
//!
//! Both the original and the written output are read back from disk, decoded
//! with the same decoder the engine uses, oriented and split into BGRA
//! tiles. Only the visible tiles need to enter the GPU atlas at 1:1.
//! A matrix/TRC ICC profile (docs/adr/0011) is honored. Each tile is
//! converted to sRGB the way the metric interprets it, with colours outside
//! sRGB clipped. Untagged files, sRGB profiles and profiles the engine cannot
//! use are shown as sRGB. The preview never changes with the app theme.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::RenderImage;
use image::{Frame, ImageBuffer, ImageDecoder as _, Rgba};
use svelpix_codecs::{ColorProfile, DecodedImage, PixelLayout, Samples, decode_jpeg};
use svelpix_container::jpeg::JpegInventory;
use svelpix_core::{ImageFormat, ReasonCode, ResourceLimits, inspect};

/// Bounds the GPU texture and temporary ICC conversion buffers, not image size.
const TILE: u32 = 1024;

/// One upright tile in opaque BGRA byte order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub full: Arc<RenderImage>,
    pub small: Option<Arc<RenderImage>>,
}

#[derive(Debug)]
pub struct PreviewImage {
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<Tile>,
}

impl PreviewImage {
    pub fn release(&self, window: &mut gpui_kit::Window) {
        for tile in &self.tiles {
            for texture in std::iter::once(&tile.full).chain(&tile.small) {
                let _ = window.drop_image(texture.clone());
            }
        }
    }
}

fn load_one(
    path: &Path,
    heif_layout: &str,
    codec_unavailable: &str,
) -> Result<Arc<PreviewImage>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    load_bytes(
        &data,
        heif_layout,
        codec_unavailable,
        &AtomicBool::new(false),
    )
}

pub fn load_bytes(
    data: &[u8],
    heif_layout: &str,
    codec_unavailable: &str,
    cancel: &AtomicBool,
) -> Result<Arc<PreviewImage>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    let limits = ResourceLimits::default();
    let mut info = inspect(data, &limits);
    // Only a reason not to compress our own PNG and GIF copies again.
    if info.capability.reason == Some(ReasonCode::AlreadyOptimized) {
        info.capability.detail = None;
    }
    if matches!(
        info.format,
        ImageFormat::Png | ImageFormat::Gif | ImageFormat::Webp | ImageFormat::Tiff
    ) {
        info.dimensions
            .ok_or_else(|| info.capability.detail.clone().unwrap_or_default())?;
        if info.format == ImageFormat::Webp
            && svelpix_codecs::lossless::webp::has_animation_flag(data)
        {
            if let Some(detail) = info.capability.detail {
                return Err(detail);
            }
            let mut frames = svelpix_codecs::lossless::animation::WebpFrames::new(
                data,
                limits.memory_budget_bytes,
            )
            .map_err(|error| error.to_string())?;
            let (width, height) = (frames.width, frames.height);
            let first = frames
                .next()
                .ok_or_else(|| "animated WebP without frames".to_owned())?
                .map_err(|e| e.to_string())?;
            let image = ImageBuffer::from_raw(width, height, first.rgba)
                .ok_or_else(|| "invalid WebP preview".to_owned())?;
            return Ok(Arc::new(prepare_rgba(image)));
        }
        if let Some(detail) = info.capability.detail {
            return Err(detail);
        }
        use svelpix_codecs::lossless::tiff::TiffDocument;
        let tiff_document = info.format == ImageFormat::Tiff && TiffDocument::has_pages(data);
        if tiff_document {
            TiffDocument::parse(data)
                .and_then(|document| document.check_preview())
                .map_err(|error| error.to_string())?;
        }
        let default_image = if info.format == ImageFormat::Png {
            use svelpix_codecs::lossless::png::{Apng, Png};
            if matches!(
                Png::parse(data),
                Err(svelpix_codecs::lossless::Error::Unsupported("animated PNG"))
            ) {
                Some(
                    Apng::parse(data)
                        .and_then(|png| png.default_png())
                        .map_err(|error| error.to_string())?,
                )
            } else {
                None
            }
        } else {
            None
        };
        let data = default_image.as_deref().unwrap_or(data);
        let format = if tiff_document {
            image::ImageFormat::Tiff
        } else {
            image::guess_format(data).map_err(|error| error.to_string())?
        };
        let rgba = image::load_from_memory_with_format(data, format)
            .map_err(|error| error.to_string())?
            .into_rgba8();
        return Ok(Arc::new(prepare_rgba(rgba)));
    }
    if matches!(
        info.format,
        ImageFormat::Svg
            | ImageFormat::Ico
            | ImageFormat::Tga
            | ImageFormat::Qoi
            | ImageFormat::Pnm
    ) {
        // Always rendered by the engine: GPUI never gets the file itself.
        let source = svelpix_core::formats::preview(info.format, data, &limits, cancel)
            .map_err(|(_, detail)| detail)?;
        let image = sdr_rgba(&source.samples, source.icc.as_deref())?;
        let mut image = image::DynamicImage::ImageRgba8(image);
        if let Some(orientation) = source
            .orientation
            .and_then(|value| image::metadata::Orientation::from_exif(value as u8))
        {
            image.apply_orientation(orientation);
        }
        return Ok(Arc::new(prepare_rgba(image.into_rgba8())));
    }
    if info.format == ImageFormat::Bmp {
        info.dimensions
            .ok_or_else(|| info.capability.detail.unwrap_or_default())?;
        let source = svelpix_codecs::lossless::bmp::Bmp::parse(data).map_err(|e| e.to_string())?;
        let samples = source
            .samples(limits.memory_budget_bytes)
            .map_err(|e| e.to_string())?;
        let image = sdr_rgba(&samples, source.icc)?;
        return Ok(Arc::new(prepare_rgba(image)));
    }
    if info.format == ImageFormat::Jxl {
        if let Some(detail) = info.capability.detail {
            return Err(detail);
        }
        let source = svelpix_codecs::lossless::jxl::Jxl::parse(data).map_err(|e| e.to_string())?;
        let decoded = source
            .decode(
                limits.memory_budget_bytes,
                cancel,
                false,
                // Our own copies may hold patches, which sources may not.
                false,
            )
            .map_err(|e| e.to_string())?;
        let profile = ColorProfile::from_icc(&decoded.rendered_icc).map_err(|e| e.to_string())?;
        let img = decoded.metric_image().map_err(|e| e.to_string())?;
        let img = profile.to_srgb8(&img).map_err(|e| e.to_string())?;
        let channels = decoded.channels.count() as usize;
        let colours = if decoded.channels.is_gray() { 1 } else { 3 };
        let rgba = img
            .pixels
            .chunks_exact(colours)
            .zip(decoded.samples.chunks_exact(channels))
            .flat_map(|(pixel, samples)| {
                let alpha = if decoded.channels.has_alpha() {
                    ((u32::from(samples[channels - 1]) + 128) / 257) as u8
                } else {
                    255
                };
                if colours == 1 {
                    [pixel[0], pixel[0], pixel[0], alpha]
                } else {
                    [pixel[0], pixel[1], pixel[2], alpha]
                }
            })
            .collect();
        let image = ImageBuffer::from_raw(decoded.dimensions.0, decoded.dimensions.1, rgba)
            .ok_or_else(|| "invalid JPEG XL preview".to_owned())?;
        let mut image = image::DynamicImage::ImageRgba8(image);
        if let Some(orientation) = source
            .tiff_orientation(svelpix_container::exif::orientation)
            .map_err(|e| e.to_string())?
            .and_then(|value| image::metadata::Orientation::from_exif(value as u8))
        {
            image.apply_orientation(orientation);
        }
        return Ok(Arc::new(prepare_rgba(image.into_rgba8())));
    }
    if info.format == ImageFormat::Heif {
        if info.capability.reason == Some(ReasonCode::CodecUnavailable) {
            return Err(codec_unavailable.into());
        }
        if let Some(detail) = info.capability.detail {
            return Err(detail);
        }
        let source = svelpix_codecs::lossless::heif::Heif::parse(data, false)
            .map_err(|error| error.to_string())?;
        if source.transformed {
            return Err(heif_layout.into());
        }
        let decoded = source
            .decode(|| cancel.load(Ordering::Relaxed))
            .map_err(|error| error.to_string())?;
        let (Ok(width), Ok(height)) = (
            u16::try_from(decoded.image.width),
            u16::try_from(decoded.image.height),
        ) else {
            return Err(heif_layout.into());
        };
        let image = DecodedImage {
            width,
            height,
            layout: PixelLayout::Rgb,
            pixels: decoded.image.pixels,
        };
        let color = source
            .icc
            .map(ColorProfile::from_icc)
            .transpose()
            .map_err(|error| error.to_string())?;
        let orientation = source
            .exif_tiff()
            .and_then(svelpix_container::exif::orientation)
            .unwrap_or(1);
        return prepare(&image, orientation, color.as_ref()).map(Arc::new);
    }
    if info.format == ImageFormat::Avif {
        if let Some(detail) = info.capability.detail {
            return Err(detail);
        }
        let source =
            svelpix_codecs::lossless::avif::Avif::parse(data).map_err(|e| e.to_string())?;
        if source.transformed {
            return Err("AVIF preview cannot apply image transforms".to_owned());
        }
        let raster = source.decode().map_err(|e| e.to_string())?;
        let color = source
            .icc
            .map(ColorProfile::from_icc)
            .transpose()
            .map_err(|e| e.to_string())?;
        let orientation = source
            .exif_tiff()
            .and_then(svelpix_container::exif::orientation)
            .unwrap_or(1);
        if raster.alpha().is_some() {
            let (samples, _) = raster.conversion_samples();
            let mut image = image::DynamicImage::ImageRgba8(sdr_rgba(&samples, source.icc)?);
            if let Some(orientation) = image::metadata::Orientation::from_exif(orientation as u8) {
                image.apply_orientation(orientation);
            }
            return Ok(Arc::new(prepare_rgba(image.into_rgba8())));
        }
        let image = raster.rgb();
        return prepare(&image, orientation, color.as_ref()).map(Arc::new);
    }
    let jpeg = info
        .jpeg
        .as_ref()
        .ok_or_else(|| info.format.name().to_owned())?;
    // Refuse what the engine itself would refuse before decoding.
    if u64::from(jpeg.width) * u64::from(jpeg.height) > ResourceLimits::default().max_pixels {
        return Err("image too large to preview".into());
    }
    let orientation = jpeg.signals.orientation.unwrap_or(1);
    let image = decode_jpeg(data).map_err(|e| e.to_string())?;
    let profile = JpegInventory::parse(data)
        .ok()
        .and_then(|inv| inv.icc_profile(data))
        .and_then(|icc| ColorProfile::from_icc(&icc).ok());
    prepare(&image, orientation, profile.as_ref()).map(Arc::new)
}

/// Convert a prepared frame from `profile` to sRGB in place. Nothing changes
/// for sRGB-equivalent profiles or a gray/colour mismatch (shown as sRGB,
/// like the engine, which skips scored profiles for such files).
fn color_manage(frame: &mut PreviewFrame, profile: &ColorProfile, gray: bool) {
    if profile.is_srgb_equivalent() || profile.is_gray() != gray {
        return;
    }
    let (Ok(width), Ok(height)) = (u16::try_from(frame.width), u16::try_from(frame.height)) else {
        return;
    };
    let px = frame.bgra.as_chunks::<4>().0.iter();
    let img = DecodedImage {
        width,
        height,
        layout: if gray {
            PixelLayout::Gray
        } else {
            PixelLayout::Rgb
        },
        pixels: if gray {
            px.map(|p| p[0]).collect()
        } else {
            px.flat_map(|p| [p[2], p[1], p[0]]).collect()
        },
    };
    let Ok(out) = profile.to_srgb8(&img) else {
        return;
    };
    for (i, d) in frame.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let [r, g, b] = if gray {
            [out.pixels[i]; 3]
        } else {
            [
                out.pixels[3 * i],
                out.pixels[3 * i + 1],
                out.pixels[3 * i + 2],
            ]
        };
        d[0] = b;
        d[1] = g;
        d[2] = r;
    }
}

/// Longest side of a [`thumbnail`], which always fits one tile.
const THUMBNAIL: u32 = TILE;

/// One small picture of the file, never enlarged. Files the engine does not
/// optimize are still shown when they can be decoded.
pub fn thumbnail(
    path: &Path,
    heif_layout: &str,
    codec_unavailable: &str,
) -> Result<Arc<RenderImage>, String> {
    let image = load_one(path, heif_layout, codec_unavailable)
        .or_else(|error| any_picture(path).map(Arc::new).ok_or(error))?;
    let longest = image.width.max(image.height);
    if longest <= THUMBNAIL {
        let tile = image.tiles.first().ok_or("empty image")?;
        return Ok(tile.full.clone());
    }
    let scale = f64::from(THUMBNAIL) / f64::from(longest);
    let edge = |n: u32| (f64::from(n) * scale).round() as u32;
    let mut out = image::RgbaImage::new(edge(image.width).max(1), edge(image.height).max(1));
    for tile in &image.tiles {
        // Neighbours share rounded edges, so no gaps appear between them.
        let (left, top) = (edge(tile.x), edge(tile.y));
        let width = edge(tile.x + tile.width).saturating_sub(left).max(1);
        let height = edge(tile.y + tile.height).saturating_sub(top).max(1);
        let texture = match &tile.small {
            Some(small) if scale <= 0.25 => small,
            _ => &tile.full,
        };
        let size = texture.size(0);
        let part = ImageBuffer::<Rgba<u8>, _>::from_raw(
            u32::from(size.width),
            u32::from(size.height),
            texture.as_bytes(0).unwrap_or_default(),
        )
        .ok_or("invalid preview buffer")?;
        let part = image::imageops::thumbnail(&part, width, height);
        image::imageops::replace(&mut out, &part, left.into(), top.into());
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(out)])))
}

/// The first picture the plain decoders find, without colour management.
fn any_picture(path: &Path) -> Option<PreviewImage> {
    let limits = ResourceLimits::default();
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    // These are only shown through the engine's own checks. For TIFF those
    // cover the page chain and its size before anything is decoded.
    if matches!(
        reader.format(),
        Some(
            image::ImageFormat::Ico
                | image::ImageFormat::Tiff
                | image::ImageFormat::Tga
                | image::ImageFormat::Pnm
                | image::ImageFormat::Qoi
        )
    ) {
        return None;
    }
    let mut bounds = image::Limits::default();
    bounds.max_alloc = Some(limits.memory_budget_bytes);
    reader.limits(bounds);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > limits.max_pixels {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    Some(prepare_rgba(picture.into_rgba8()))
}

/// Decode sequentially to bound peak memory.
pub fn load_pair(
    source: &Path,
    output: &Path,
    heif_layout: &str,
    codec_unavailable: &str,
) -> Result<(Arc<PreviewImage>, Arc<PreviewImage>), String> {
    let before = load_one(source, heif_layout, codec_unavailable)?;
    let after = match new_icns(output)? {
        Some(icon) => icon,
        None => load_one(output, heif_layout, codec_unavailable)?,
    };
    Ok((before, after))
}

/// The largest picture of a new macOS icon. Only a copy is read this way: an
/// `.icns` source is not a supported file.
fn new_icns(output: &Path) -> Result<Option<Arc<PreviewImage>>, String> {
    if !output
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("icns"))
    {
        return Ok(None);
    }
    let data = std::fs::read(output).map_err(|e| e.to_string())?;
    let source = svelpix_core::formats::preview(
        ImageFormat::Icns,
        &data,
        &ResourceLimits::default(),
        &AtomicBool::new(false),
    )
    .map_err(|(_, detail)| detail)?;
    let image = sdr_rgba(&source.samples, None)?;
    Ok(Some(Arc::new(prepare_rgba(image))))
}

/// 8-bit sRGB pixels of `samples`, read with `icc` when the engine can use it.
fn sdr_rgba(samples: &Samples, icc: Option<&[u8]>) -> Result<image::RgbaImage, String> {
    let decoded = samples.metric_image().map_err(|e| e.to_string())?;
    let shown = match icc.and_then(|icc| ColorProfile::from_icc(icc).ok()) {
        Some(profile) => profile.to_srgb8(&decoded).map_err(|e| e.to_string())?,
        None => decoded,
    };
    let colours = if shown.layout == PixelLayout::Gray {
        1
    } else {
        3
    };
    let rgba = shown
        .pixels
        .chunks_exact(colours)
        .zip(samples.data.chunks_exact(samples.channels))
        .flat_map(|(pixel, sample)| {
            let alpha = if samples.alpha {
                svelpix_codecs::resize::to8(sample[samples.channels - 1])
            } else {
                255
            };
            if colours == 1 {
                [pixel[0], pixel[0], pixel[0], alpha]
            } else {
                [pixel[0], pixel[1], pixel[2], alpha]
            }
        })
        .collect();
    ImageBuffer::from_raw(samples.width, samples.height, rgba)
        .ok_or_else(|| "invalid preview".to_owned())
}

fn prepare(
    img: &DecodedImage,
    orientation: u16,
    profile: Option<&ColorProfile>,
) -> Result<PreviewImage, String> {
    let (w, h) = (u32::from(img.width), u32::from(img.height));
    let (width, height) = if (5..=8).contains(&orientation) {
        (h, w)
    } else {
        (w, h)
    };
    let mut tiles = Vec::new();
    for y in (0..height).step_by(TILE as usize) {
        for x in (0..width).step_by(TILE as usize) {
            let tw = (width - x).min(TILE);
            let th = (height - y).min(TILE);
            let mut frame = upright_tile(img, orientation, x, y, tw, th);
            if let Some(profile) = profile {
                color_manage(&mut frame, profile, img.layout == PixelLayout::Gray);
            }
            let buffer: ImageBuffer<Rgba<u8>, Vec<u8>> =
                ImageBuffer::from_raw(tw, th, frame.bgra).ok_or("invalid preview buffer")?;
            tiles.push(render_tile(x, y, buffer, width.max(height) > TILE));
        }
    }
    Ok(PreviewImage {
        width,
        height,
        tiles,
    })
}

fn prepare_rgba(rgba: image::RgbaImage) -> PreviewImage {
    let (width, height) = rgba.dimensions();
    let mut tiles = Vec::new();
    for y in (0..height).step_by(TILE as usize) {
        for x in (0..width).step_by(TILE as usize) {
            let tw = (width - x).min(TILE);
            let th = (height - y).min(TILE);
            let mut bgra = image::imageops::crop_imm(&rgba, x, y, tw, th).to_image();
            for pixel in bgra.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            tiles.push(render_tile(x, y, bgra, width.max(height) > TILE));
        }
    }
    PreviewImage {
        width,
        height,
        tiles,
    }
}

fn render_tile(x: u32, y: u32, buffer: image::RgbaImage, overview: bool) -> Tile {
    let (width, height) = buffer.dimensions();
    // At overview scales avoid uploading both entire originals.
    let small = overview.then(|| {
        let reduced = image::imageops::thumbnail(&buffer, width.div_ceil(4), height.div_ceil(4));
        Arc::new(RenderImage::new(vec![Frame::new(reduced)]))
    });
    let full = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
    Tile {
        x,
        y,
        width,
        height,
        full,
        small,
    }
}

fn upright_tile(
    img: &DecodedImage,
    orientation: u16,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
) -> PreviewFrame {
    let (sw, sh) = (u32::from(img.width), u32::from(img.height));
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for y in top..top + height {
        for x in left..left + width {
            let (sx, sy) = match orientation {
                2 => (sw - 1 - x, y),
                3 => (sw - 1 - x, sh - 1 - y),
                4 => (x, sh - 1 - y),
                5 => (y, x),
                6 => (y, sh - 1 - x),
                7 => (sw - 1 - y, sh - 1 - x),
                8 => (sw - 1 - y, x),
                _ => (x, y),
            };
            let i = sy as usize * sw as usize + sx as usize;
            let [b, g, r] = match img.layout {
                PixelLayout::Gray => [img.pixels[i]; 3],
                PixelLayout::Rgb => [
                    img.pixels[3 * i + 2],
                    img.pixels[3 * i + 1],
                    img.pixels[3 * i],
                ],
            };
            bgra.extend_from_slice(&[b, g, r, 255]);
        }
    }
    PreviewFrame {
        width,
        height,
        bgra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(width: u16, height: u16, pixels: Vec<u8>) -> DecodedImage {
        DecodedImage {
            width,
            height,
            layout: PixelLayout::Rgb,
            pixels,
        }
    }

    /// Review 4: a TIFF the engine refuses is not handed to another decoder.
    #[test]
    fn a_refused_tiff_has_no_thumbnail() {
        // 2×2 gray, with an unknown LONG tag that could be an offset.
        let mut tiff = b"II*\0\x0c\0\0\0\x10\x20\x30\x40".to_vec();
        let entries: [(u16, u16, u32); 9] = [
            (256, 4, 2),
            (257, 4, 2),
            (258, 3, 8),
            (259, 3, 1),
            (262, 3, 1),
            (273, 4, 8),
            (278, 4, 2),
            (279, 4, 4),
            (65000, 4, 0),
        ];
        tiff.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, value) in entries {
            tiff.extend(tag.to_le_bytes());
            tiff.extend(kind.to_le_bytes());
            tiff.extend(1u32.to_le_bytes());
            tiff.extend(value.to_le_bytes());
        }
        tiff.extend([0; 4]);
        image::load_from_memory(&tiff).expect("the plain decoder reads it");
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("refused.tif");
        std::fs::write(&path, &tiff).expect("write");
        assert!(thumbnail(&path, "layout", "codec").is_err());
    }

    #[test]
    fn full_resolution_preserves_fine_detail_across_tile_boundaries() {
        let pixels = (0..2051)
            .flat_map(|x| [if x % 2 == 0 { 255 } else { 0 }, 0, 0])
            .collect();
        let img = rgb(2051, 1, pixels);
        let frame = prepare(&img, 1, None).expect("preview");
        assert_eq!((frame.width, frame.height), (2051, 1));
        assert_eq!(frame.tiles.len(), 3);
        assert_eq!((frame.tiles[2].x, frame.tiles[2].width), (2048, 3));
        assert_eq!(
            upright_tile(&img, 1, 1023, 0, 2, 1).bgra,
            [0, 0, 0, 255, 0, 0, 255, 255]
        );
        let rotated = prepare(&img, 6, None).expect("rotated");
        assert_eq!((rotated.width, rotated.height), (1, 2051));
        assert_eq!(rotated.tiles[2].y, 2048);
    }

    fn whole(img: &DecodedImage, orientation: u16) -> PreviewFrame {
        let (w, h) = (u32::from(img.width), u32::from(img.height));
        let (w, h) = if (5..=8).contains(&orientation) {
            (h, w)
        } else {
            (w, h)
        };
        upright_tile(img, orientation, 0, 0, w, h)
    }

    #[test]
    fn orientation_six_rotates_clockwise() {
        // 2×1: left pixel A (10,10,10), right pixel B (20,20,20).
        let img = rgb(2, 1, vec![10, 10, 10, 20, 20, 20]);
        let f = whole(&img, 6);
        // Rotated 90° clockwise the image is 1×2 with A on top.
        assert_eq!((f.width, f.height), (1, 2));
        assert_eq!(f.bgra[0], 10);
        assert_eq!(f.bgra[4], 20);
        let f = whole(&img, 8);
        assert_eq!((f.width, f.height), (1, 2));
        assert_eq!((f.bgra[0], f.bgra[4]), (20, 10));
        let f = whole(&img, 3);
        assert_eq!((f.width, f.height), (2, 1));
        assert_eq!((f.bgra[0], f.bgra[4]), (20, 10));
    }

    #[test]
    fn icc_profile_converts_the_preview_to_srgb() {
        use svelpix_codecs::color::test_profiles;
        let img = rgb(2, 1, vec![255, 0, 0, 128, 128, 128]);
        let p3 = ColorProfile::from_icc(&test_profiles::display_p3()).expect("p3");
        let mut f = whole(&img, 1);
        color_manage(&mut f, &p3, false);
        // P3 red clips to sRGB red; the neutral stays neutral.
        assert_eq!(&f.bgra[..4], &[0, 0, 255, 255]);
        assert!(f.bgra[4..7].iter().all(|&v| v.abs_diff(128) <= 1));
        // A wide-gamut mid colour is converted (not shown as raw sRGB).
        let mut f = whole(&rgb(1, 1, vec![200, 100, 50]), 1);
        color_manage(&mut f, &p3, false);
        assert_ne!(&f.bgra[..3], &[50, 100, 200]);
        // sRGB profiles and a gray profile on a colour image change nothing.
        let before = whole(&rgb(1, 1, vec![200, 100, 50]), 1);
        let srgb = ColorProfile::from_icc(&test_profiles::srgb()).expect("srgb");
        let gray = ColorProfile::from_icc(&test_profiles::gray_profile(
            &test_profiles::gamma_curve(1.8),
        ))
        .expect("gray");
        for p in [&srgb, &gray] {
            let mut f = before.clone();
            color_manage(&mut f, p, false);
            assert_eq!(f, before);
        }
    }

    #[test]
    fn gray_input_and_render_image() {
        let img = DecodedImage {
            width: 3,
            height: 3,
            layout: PixelLayout::Gray,
            pixels: vec![90; 9],
        };
        let f = whole(&img, 1);
        assert_eq!((f.width, f.height), (3, 3));
        assert!(f.bgra.chunks(4).all(|p| p == [90, 90, 90, 255]));
        assert!(prepare(&img, 1, None).is_ok());
    }

    /// libjxl stores repeated shapes, such as text in a screenshot, once in a
    /// frame of their own.
    #[test]
    fn converted_jpeg_xl_with_repeated_shapes_can_be_shown() {
        use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome, OptimizationPolicy};
        let picture = image::RgbImage::from_fn(640, 480, |x, y| {
            let (column, row) = (x % 16, y % 24);
            let ink = match (x / 16 + y / 24) % 3 {
                0 => column == 4 || (row == 12 && column < 9),
                1 => row == 6 || column == row / 2,
                _ => (column == 3 || column == 9) != (row == 9),
            };
            image::Rgb(if ink && column < 11 && (4..18).contains(&row) {
                [20, 20, 30]
            } else {
                [245, 245, 245]
            })
        });
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("text.png");
        picture.save(&path).expect("save");
        let source = std::fs::read(&path).expect("read");
        let result = svelpix_core::export(
            &source,
            &ExportOptions::conversion(ExportFormat::Jxl),
            &OptimizationPolicy::default(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        let ExportOutcome::Exported(copy) = result.outcome else {
            panic!("not converted: {:?}", result.outcome);
        };
        let jxl = svelpix_codecs::lossless::jxl::Jxl::parse(&copy.bytes).expect("JPEG XL");
        let never = std::sync::atomic::AtomicBool::new(false);
        assert!(
            jxl.decode(1 << 30, &never, false, true).is_err(),
            "the copy has no patches, so this tests nothing"
        );
        let output = dir.path().join("text.jxl");
        std::fs::write(&output, &copy.bytes).expect("write");
        let (before, after) = load_pair(&path, &output, "", "").expect("preview");
        assert_eq!((before.width, before.height), (after.width, after.height));
        let pixels =
            |image: &PreviewImage| image.tiles[0].full.as_bytes(0).expect("pixels").to_vec();
        for (a, b) in pixels(&before).iter().zip(pixels(&after)) {
            assert!(a.abs_diff(b) < 60, "{a} {b}");
        }
    }

    #[test]
    fn a_png_optimized_before_can_be_shown() {
        use svelpix_core::{OptimizationPolicy, OptimizeOutcome};
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("before.png");
        image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([x as u8, y as u8, 90]))
            .save(&path)
            .expect("save");
        let source = std::fs::read(&path).expect("read");
        let never = std::sync::atomic::AtomicBool::new(false);
        let result = svelpix_core::optimize(&source, &OptimizationPolicy::default(), &never);
        let OptimizeOutcome::Optimized(copy) = result.outcome else {
            panic!("not optimized: {:?}", result.outcome);
        };
        let marked = inspect(&copy.bytes, &ResourceLimits::default());
        assert_eq!(marked.capability.reason, Some(ReasonCode::AlreadyOptimized));
        std::fs::write(&path, &copy.bytes).expect("write");
        let shown = load_one(&path, "", "").expect("preview");
        assert_eq!((shown.width, shown.height), (300, 200));
    }

    #[test]
    fn animated_webp_source_and_optimized_copy_show_the_first_frame() {
        use svelpix_codecs::lossless::animation::{Canvas, Plays, encode_webp, with_xmp};
        use svelpix_core::{OptimizationPolicy, OptimizeOutcome};
        let frames = [[170, 20, 10, 255], [10, 20, 170, 255]].map(|pixel| {
            Ok(Canvas {
                rgba: pixel.repeat(40 * 40),
                duration: 40,
            })
        });
        let bytes =
            encode_webp(40, 40, Plays::Times(2), true, 100, frames, || false).expect("animation");
        let source = with_xmp(bytes, b"<x:xmpmeta>preview fixture</x:xmpmeta>").expect("XMP");
        let policy = OptimizationPolicy {
            strip_metadata: true,
            ..Default::default()
        };
        let result =
            svelpix_core::optimize(&source, &policy, &std::sync::atomic::AtomicBool::new(false));
        let OptimizeOutcome::Optimized(copy) = result.outcome else {
            panic!("animation optimization: {:?}", result.outcome);
        };
        let dir = tempfile::tempdir().expect("temp dir");
        let before = dir.path().join("before.webp");
        let after = dir.path().join("after.webp");
        std::fs::write(&before, source).expect("write fixture");
        std::fs::write(&after, copy.bytes).expect("write copy");
        let apng = svelpix_core::export(
            &std::fs::read(&before).expect("WebP fixture"),
            &svelpix_core::ExportOptions::conversion(svelpix_core::ExportFormat::Png),
            &policy,
            &std::sync::atomic::AtomicBool::new(false),
        );
        let svelpix_core::ExportOutcome::Exported(apng) = apng.outcome else {
            panic!("APNG conversion: {:?}", apng.outcome);
        };
        let png_path = dir.path().join("converted.png");
        std::fs::write(&png_path, apng.bytes).expect("write APNG copy");
        let png = load_one(&png_path, "", "").expect("APNG preview");
        let (before, after) = load_pair(&before, &after, "", "").expect("preview");
        for preview in [before, after, png] {
            assert_eq!((preview.width, preview.height), (40, 40));
            let pixels = preview.tiles[0].full.as_bytes(0).expect("pixels");
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| *pixel == [10, 20, 170, 255])
            );
        }
    }

    #[test]
    fn an_icon_the_engine_refuses_is_not_shown_by_the_plain_decoder() {
        let dir = tempfile::tempdir().expect("temp dir");
        let picture = image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 0, 0, 255]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("PNG");
        let entry = bytes.into_inner();
        let mut icon = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        icon.extend((entry.len() as u32).to_le_bytes());
        icon.extend(22_u32.to_le_bytes());
        icon.extend(&entry);
        let path = dir.path().join("icon.ico");
        std::fs::write(&path, &icon).expect("write");
        assert!(thumbnail(&path, "", "").is_ok());
        // Data after the last entry: the engine refuses the file.
        icon.extend(b"hidden");
        std::fs::write(&path, &icon).expect("write");
        assert!(thumbnail(&path, "", "").is_err());
    }

    #[test]
    fn thumbnail_joins_the_tiles_of_a_large_picture() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("wide.png");
        // Red on the left, blue on the right, across three tiles.
        let picture = image::RgbImage::from_fn(2600, 1300, |x, _| {
            image::Rgb(if x < 1300 { [255, 0, 0] } else { [0, 0, 255] })
        });
        picture.save(&path).expect("save");
        let small = thumbnail(&path, "", "").expect("thumbnail");
        let size = small.size(0);
        assert_eq!((u32::from(size.width), u32::from(size.height)), (1024, 512));
        let bgra = small.as_bytes(0).expect("pixels").as_chunks::<4>().0;
        for (i, pixel) in bgra.iter().enumerate() {
            match i % 1024 {
                0..=510 => assert_eq!(*pixel, [0, 0, 255, 255], "{i}"),
                514.. => assert_eq!(*pixel, [255, 0, 0, 255], "{i}"),
                _ => assert_eq!(pixel[3], 255, "{i}"),
            }
        }

        // Smaller pictures keep their size.
        image::RgbImage::new(30, 20).save(&path).expect("save");
        let size = thumbnail(&path, "", "").expect("thumbnail").size(0);
        assert_eq!((u32::from(size.width), u32::from(size.height)), (30, 20));
        std::fs::write(&path, b"not an image").expect("write");
        assert!(thumbnail(&path, "", "").is_err());
    }
}
