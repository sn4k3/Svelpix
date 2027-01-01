use std::{
    sync::{
        Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use jxl_codec::{Channels, Color, ColorEncoding, EncodeOptions, Image, Quality, Samples};
use jxl_oxide::{
    AllocTracker, EnumColourEncoding, JxlImage,
    color::{ColourEncoding, ColourSpace, Primaries, TransferFunction, WhitePoint},
    frame::{Encoding, FrameType},
};

use super::{Error, INVALID, Jxl};
use crate::{DecodedImage, PixelLayout, Rect, resize_interleaved};

// libjxl's safe wrapper uses a machine-sized pool. Serialize JPEG XL codec
// calls across batch, validation and preview. No guard is held between calls,
// so a worker can never wait on itself. Polling lets queued jobs cancel even
// while another thread is inside the native encoder.
static JPEG_XL: Mutex<()> = Mutex::new(());

fn enter(cancelled: &AtomicBool) -> Result<MutexGuard<'static, ()>, Error> {
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        match JPEG_XL.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[derive(Debug)]
pub struct Raster {
    pub dimensions: (u32, u32),
    pub depth: u32,
    pub channels: Channels,
    pub samples: Vec<u16>,
    pub lossless: bool,
    pub original_icc: Option<Vec<u8>>,
    pub rendered_icc: Vec<u8>,
    encoding: Option<ColorEncoding>,
}

/// Rendering for a lossy (XYB) image whose colour space is wider than sRGB or
/// has another white point. jxl-oxide renders XYB through linear sRGB and
/// clips or gamut-maps it to sRGB before converting, which loses every colour
/// outside sRGB. Such images are rendered as unclamped linear sRGB instead and
/// converted here with the colour space's matrix and transfer function.
struct WideXyb {
    from_srgb: [[f64; 3]; 3],
    tf: TransferFunction,
}

impl WideXyb {
    /// `rendered_icc` describes `encoding` (jxl-oxide synthesises it).
    fn new(encoding: &EnumColourEncoding, rendered_icc: &[u8]) -> Result<Option<Self>, Error> {
        if encoding.colour_space != ColourSpace::Rgb
            || (encoding.primaries == Primaries::Srgb && encoding.white_point == WhitePoint::D65)
        {
            return Ok(None);
        }
        const UNSUPPORTED: Error = Error::Color("unsupported JPEG XL wide-gamut colour encoding");
        if !matches!(
            encoding.tf,
            TransferFunction::Linear
                | TransferFunction::Srgb
                | TransferFunction::Bt709
                | TransferFunction::Dci
                | TransferFunction::Gamma { g: 1.., .. }
        ) {
            return Err(UNSUPPORTED);
        }
        let from_srgb = crate::color::ColorProfile::from_icc(rendered_icc)
            .ok()
            .and_then(|profile| profile.linear_srgb_to_profile())
            .ok_or(UNSUPPORTED)?;
        Ok(Some(Self {
            from_srgb,
            tf: encoding.tf,
        }))
    }

    /// Linear sRGB (any range) → encoded values in the image's colour space.
    fn convert(&self, rgb: [f32; 3]) -> [f64; 3] {
        let rgb = rgb.map(f64::from);
        self.from_srgb
            .map(|row| self.encode(row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2]))
    }

    fn encode(&self, linear: f64) -> f64 {
        let x = linear.max(0.0);
        match self.tf {
            TransferFunction::Srgb if x <= 0.003_130_8 => 12.92 * x,
            TransferFunction::Srgb => 1.055 * x.powf(1.0 / 2.4) - 0.055,
            TransferFunction::Bt709 if x < 0.018 => 4.5 * x,
            TransferFunction::Bt709 => 1.099 * x.powf(0.45) - 0.099,
            TransferFunction::Dci => x.powf(1.0 / 2.6),
            // `g` is the decoding exponent scaled by 1e7 (inverted: its
            // reciprocal), as jxl-oxide reads it.
            TransferFunction::Gamma { g, inverted: false } => x.powf(1e7 / f64::from(g)),
            TransferFunction::Gamma { g, inverted: true } => x.powf(f64::from(g) / 1e7),
            _ => x,
        }
    }
}

/// A sample in [0, 1] at 16 bits.
fn to_u16(value: f64) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round() as u16
}

impl Jxl<'_> {
    pub fn decode(
        &self,
        budget: u64,
        cancelled: &AtomicBool,
        require_lossless: bool,
        source: bool,
    ) -> Result<Raster, Error> {
        let _guard = enter(cancelled)?;
        let (w, h) = self.dimensions;
        let pixels = u64::from(w) * u64::from(h);
        if pixels.saturating_mul(64) > budget {
            return Err(Error::Unsupported("JPEG XL working memory exceeds limit"));
        }
        let depth = self.header.metadata.bit_depth.bits_per_sample();
        let mut image = JxlImage::builder()
            .alloc_tracker(AllocTracker::with_limit(
                usize::try_from(budget / 2).unwrap_or(usize::MAX),
            ))
            .force_wide_buffers(depth == 16)
            .read(self.codestream.as_ref())
            .map_err(|e| Error::Decode(e.to_string()))?;
        if image.hdr_type().is_some() {
            return Err(Error::Hdr("HDR JPEG XL ICC profile"));
        }
        if !image.is_loading_done() {
            return Err(Error::Decode("incomplete JPEG XL stream".into()));
        }
        // One displayed frame, last. libjxl may precede it with frames that
        // only that frame uses: LF frames (its 8x downsampled DC) and, in
        // encodes we made, a reference-only frame holding its patches.
        let frames = image.num_loaded_frames();
        let last = frames.checked_sub(1).ok_or(INVALID)?;
        let only_parts_before = (0..last).all(|index| {
            image
                .frame(index)
                .is_some_and(|f| match f.header().frame_type {
                    FrameType::LfFrame => true,
                    FrameType::ReferenceOnly => !source,
                    _ => false,
                })
        });
        if image.num_loaded_keyframes() != 1 || !only_parts_before {
            return Err(Error::Unsupported("layered JPEG XL"));
        }
        let frame = image.frame(last).ok_or(INVALID)?;
        if !frame.header().is_keyframe() {
            return Err(Error::Unsupported("layered JPEG XL"));
        }
        let toc = frame.toc();
        let end = image
            .frame_offset(last)
            .and_then(|offset| offset.checked_add(toc.bookmark()))
            .and_then(|offset| offset.checked_add(toc.total_byte_size()))
            .ok_or(INVALID)?;
        if end != self.codestream.len() {
            return Err(Error::Auxiliary("trailing bytes in JPEG XL codestream"));
        }
        let frame_info = frame.header();
        if source && frame_info.flags.patches() {
            return Err(Error::Unsupported("JPEG XL patches"));
        }
        let lossless =
            frame_info.encoding == Encoding::Modular && !self.header.metadata.xyb_encoded;
        if require_lossless && !lossless {
            return Err(Error::Unsupported(
                "lossy JPEG XL requires a scored profile",
            ));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let channels = match (
            self.header.metadata.grayscale(),
            self.header.metadata.ec_info.is_empty(),
        ) {
            (true, true) => Channels::Gray,
            (true, false) => Channels::GrayAlpha,
            (false, true) => Channels::Rgb,
            (false, false) => Channels::Rgba,
        };
        let original_icc = image.original_icc().map(<[u8]>::to_vec);
        let rendered_icc = image.rendered_icc();
        if original_icc
            .as_ref()
            .is_some_and(|icc| *icc != rendered_icc)
        {
            return Err(Error::Color(
                "JPEG XL decoder could not render in the embedded colour profile",
            ));
        }
        let encoding = match &self.header.metadata.colour_encoding {
            ColourEncoding::Enum(color) if color.is_srgb() => {
                let mut encoding = ColorEncoding::srgb(channels.is_gray());
                encoding.rendering_intent = match color.rendering_intent {
                    jxl_oxide::RenderingIntent::Perceptual => {
                        jxl_codec::RenderingIntent::Perceptual
                    }
                    jxl_oxide::RenderingIntent::Relative => jxl_codec::RenderingIntent::Relative,
                    jxl_oxide::RenderingIntent::Saturation => {
                        jxl_codec::RenderingIntent::Saturation
                    }
                    jxl_oxide::RenderingIntent::Absolute => jxl_codec::RenderingIntent::Absolute,
                };
                Some(encoding)
            }
            _ => None,
        };
        let wide = match &self.header.metadata.colour_encoding {
            ColourEncoding::Enum(color) if self.header.metadata.xyb_encoded => {
                let wide = WideXyb::new(color, &rendered_icc)?;
                if wide.is_some() {
                    image.request_color_encoding(EnumColourEncoding::srgb_linear(
                        color.rendering_intent,
                    ));
                }
                wide
            }
            _ => None,
        };
        let render = image
            .render_frame(0)
            .map_err(|e| Error::Decode(e.to_string()))?;
        let mut stream = render.stream();
        if (stream.width(), stream.height(), stream.channels()) != (w, h, channels.count()) {
            return Err(INVALID);
        }
        let len = pixels
            .checked_mul(u64::from(channels.count()))
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(INVALID)?;
        let mut samples = vec![0u16; len];
        if lossless {
            // Recover full-depth integer values, rejecting out-of-range or
            // noninteger samples instead of clipping them into a false match.
            let mut floats = vec![0.0f32; len];
            if stream.write_to_buffer(&mut floats) != len {
                return Err(INVALID);
            }
            let max = ((1u32 << depth) - 1) as f32;
            for (dst, sample) in samples.iter_mut().zip(floats) {
                let scaled = sample * max;
                if !(0.0..=1.0).contains(&sample) || (scaled - scaled.round()).abs() > 0.008 {
                    return Err(Error::Unsupported(
                        "JPEG XL sample is outside the integer depth",
                    ));
                }
                *dst = (scaled.round() * (65535.0 / max)).round() as u16;
            }
        } else if let Some(wide) = &wide {
            let mut floats = vec![0.0f32; len];
            if stream.write_to_buffer(&mut floats) != len {
                return Err(INVALID);
            }
            let count = channels.count() as usize;
            for (dst, src) in samples
                .chunks_exact_mut(count)
                .zip(floats.chunks_exact(count))
            {
                let rgb = wide.convert([src[0], src[1], src[2]]);
                for (out, value) in dst.iter_mut().zip(rgb) {
                    *out = to_u16(value);
                }
                if let (Some(out), Some(&alpha)) = (dst.get_mut(3), src.get(3)) {
                    *out = to_u16(f64::from(alpha));
                }
            }
        } else if stream.write_to_buffer(&mut samples) != len {
            return Err(INVALID);
        }
        Ok(Raster {
            dimensions: (w, h),
            depth,
            channels,
            samples,
            lossless,
            original_icc,
            rendered_icc,
            encoding,
        })
    }
}

impl Jxl<'_> {
    /// The profile the decoder renders in when the codestream names its
    /// colour space instead of embedding an ICC profile; `None` when it embeds
    /// one. libjxl names a matrix/curve profile it recognises, so a converted
    /// file can describe the source's colours without the source's bytes.
    pub fn named_colour_icc(&self) -> Result<Option<Vec<u8>>, Error> {
        if self.header.metadata.colour_encoding.want_icc() {
            return Ok(None);
        }
        let image = JxlImage::builder()
            .read(self.codestream.as_ref())
            .map_err(|e| Error::Decode(e.to_string()))?;
        Ok(Some(image.rendered_icc()))
    }
}

pub(super) fn encode(
    raster: &Raster,
    distance: Option<f32>,
    cancelled: &AtomicBool,
    effort: Option<u8>,
) -> Result<Vec<u8>, Error> {
    let _guard = enter(cancelled)?;
    let color = match raster.encoding {
        Some(encoding) => Color::Encoding(encoding),
        None => Color::Icc(&raster.rendered_icc),
    };
    let (width, height) = raster.dimensions;
    let image = Image {
        width,
        height,
        channels: raster.channels,
        samples: Samples::U16(&raster.samples),
        bit_depth: jxl_codec::BitDepth::integer(raster.depth),
        color,
    };
    let options = EncodeOptions {
        effort: effort.map_or(if distance.is_none() { 9 } else { 7 }, |value| {
            u32::from(value.clamp(1, 10))
        }),
        quality: distance.map_or(Quality::Lossless, Quality::Distance),
        // libjxl can add patches to a picture this small, and the decoder that
        // checks the copy allows one per 16 pixels ("too many patches").
        // Progressive coding is how the wrapper turns patches off.
        progressive: width.min(height) < 8,
        ..Default::default()
    };
    jxl_codec::encode(&image, &options).map_err(|e| Error::Encode(e.to_string()))
}

impl Raster {
    pub(super) fn from_samples(
        image: &crate::Samples,
        depth: u32,
        icc: Option<&[u8]>,
    ) -> Result<Self, Error> {
        let channels = match (image.channels, image.alpha) {
            (1, false) => Channels::Gray,
            (2, true) => Channels::GrayAlpha,
            (3, false) => Channels::Rgb,
            (4, true) => Channels::Rgba,
            _ => return Err(INVALID),
        };
        Ok(Self {
            dimensions: (image.width, image.height),
            depth,
            channels,
            samples: image.data.clone(),
            lossless: true,
            original_icc: None,
            rendered_icc: icc.unwrap_or_default().to_vec(),
            encoding: icc
                .is_none()
                .then(|| ColorEncoding::srgb(channels.is_gray())),
        })
    }

    pub fn into_samples(self) -> crate::Samples {
        crate::Samples {
            width: self.dimensions.0,
            height: self.dimensions.1,
            channels: self.channels.count() as usize,
            alpha: self.channels.has_alpha(),
            data: self.samples,
        }
    }

    /// Crop and resample (linear light, alpha-weighted), then round to the
    /// stored depth so a lossless encode keeps every sample.
    pub fn resized(&self, crop: Rect, width: u32, height: u32) -> Result<Raster, Error> {
        let channels = self.channels.count() as usize;
        let data = resize_interleaved(
            &self.samples,
            self.dimensions,
            channels,
            self.channels.has_alpha(),
            crop,
            (width, height),
        )
        .map_err(|e| Error::Encode(e.to_string()))?;
        let mut samples = crate::Samples {
            width,
            height,
            channels,
            alpha: self.channels.has_alpha(),
            data,
        };
        samples.quantize(self.depth);
        Ok(Raster {
            dimensions: (width, height),
            depth: self.depth,
            channels: self.channels,
            samples: samples.data,
            lossless: self.lossless,
            original_icc: self.original_icc.clone(),
            rendered_icc: self.rendered_icc.clone(),
            encoding: self.encoding,
        })
    }

    pub fn metric_image(&self) -> Result<DecodedImage, Error> {
        let width = u16::try_from(self.dimensions.0).map_err(|_| INVALID)?;
        let height = u16::try_from(self.dimensions.1).map_err(|_| INVALID)?;
        let channels = self.channels.count() as usize;
        let color = channels - usize::from(self.channels.has_alpha());
        Ok(DecodedImage {
            width,
            height,
            layout: if color == 1 {
                PixelLayout::Gray
            } else {
                PixelLayout::Rgb
            },
            pixels: self
                .samples
                .chunks_exact(channels)
                .flat_map(|pixel| {
                    pixel[..color]
                        .iter()
                        .map(|&x| ((u32::from(x) + 128) / 257) as u8)
                })
                .collect(),
        })
    }

    pub fn alpha_equal(&self, other: &Self) -> bool {
        self.channels == other.channels
            && (!self.channels.has_alpha() || {
                let channels = self.channels.count() as usize;
                self.samples
                    .iter()
                    .skip(channels - 1)
                    .step_by(channels)
                    .eq(other.samples.iter().skip(channels - 1).step_by(channels))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sparse bright dots on a smooth gradient, which libjxl's dot detection
    /// moves into a reference-only patch frame at moderate distances.
    fn dotted(width: u32, height: u32) -> Vec<u16> {
        let mut samples = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let (cx, cy) = (x % 37, y % 41);
                let r2 = (cx as i32 - 18).pow(2) + (cy as i32 - 20).pow(2);
                let base = 8_000 + (x * 9 + y * 7) as u16;
                let v = if r2 <= 4 {
                    base.saturating_add(40_000 / (1 + r2 as u16))
                } else {
                    base
                };
                samples.extend([v, v, v.saturating_sub(800)]);
            }
        }
        samples
    }

    fn encode_lossy(width: u32, height: u32, samples: &[u16], color: Color<'_>) -> Vec<u8> {
        encode_lossy_with(width, height, samples, color, false)
    }

    fn encode_lossy_with(
        width: u32,
        height: u32,
        samples: &[u16],
        color: Color<'_>,
        progressive: bool,
    ) -> Vec<u8> {
        let image = Image {
            width,
            height,
            channels: Channels::Rgb,
            samples: Samples::U16(samples),
            bit_depth: jxl_codec::BitDepth::integer(16),
            color,
        };
        jxl_codec::encode(
            &image,
            &EncodeOptions {
                quality: Quality::Distance(4.0),
                progressive,
                ..Default::default()
            },
        )
        .expect("lossy JPEG XL")
    }

    /// 8-bit samples as libjxl renders them, the reference for jxl-oxide.
    fn libjxl_u8(bytes: &[u8]) -> Vec<u8> {
        let decoded = jxl_codec::decode(
            bytes,
            &jxl_codec::DecodeOptions {
                sample_type: Some(jxl_codec::SampleType::U8),
                ..Default::default()
            },
        )
        .expect("libjxl decode");
        match decoded.frames.into_iter().next().map(|f| f.pixels) {
            Some(jxl_codec::Pixels::U8(pixels)) => pixels,
            other => panic!("8-bit samples, got {other:?}"),
        }
    }

    fn decode_u8(bytes: &[u8], source: bool) -> Result<Vec<u8>, Error> {
        let raster = Jxl::parse(bytes)?.decode(1 << 30, &AtomicBool::new(false), false, source)?;
        Ok(raster.metric_image()?.pixels)
    }

    #[test]
    fn our_encodes_may_carry_a_patch_frame_but_sources_may_not() {
        let (w, h) = (2048, 2048);
        let bytes = encode_lossy(
            w,
            h,
            &dotted(w, h),
            Color::Encoding(ColorEncoding::srgb(false)),
        );
        assert_eq!(
            frame_types(&bytes),
            [FrameType::ReferenceOnly, FrameType::RegularFrame],
            "fixture no longer produces a patch frame"
        );
        let ours = decode_u8(&bytes, false).expect("our encode decodes");
        let reference = libjxl_u8(&bytes);
        assert!(
            ours.iter()
                .zip(&reference)
                .all(|(a, b)| a.abs_diff(*b) <= 1)
        );
        assert!(matches!(
            decode_u8(&bytes, true),
            Err(Error::Unsupported(_))
        ));
    }

    fn frame_types(bytes: &[u8]) -> Vec<FrameType> {
        let oxide = JxlImage::builder().read(bytes).expect("read");
        (0..oxide.num_loaded_frames())
            .filter_map(|i| oxide.frame(i).map(|f| f.header().frame_type))
            .collect()
    }

    #[test]
    fn low_resolution_lf_frames_are_accepted_in_sources_and_our_encodes() {
        // `cjxl -p` (progressive DC) stores the 8x downsampled image in its
        // own LF frame ahead of the displayed one.
        let (w, h) = (512, 512);
        let samples = dotted(w, h);
        let bytes = encode_lossy_with(
            w,
            h,
            &samples,
            Color::Encoding(ColorEncoding::srgb(false)),
            true,
        );
        let types = frame_types(&bytes);
        assert!(
            types.contains(&FrameType::LfFrame) && types.last() == Some(&FrameType::RegularFrame),
            "fixture no longer produces an LF frame: {types:?}"
        );
        let reference = libjxl_u8(&bytes);
        for source in [true, false] {
            let ours = decode_u8(&bytes, source).expect("decodes");
            let worst = ours
                .iter()
                .zip(&reference)
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(
                worst <= Some(1),
                "source {source}: worst difference {worst:?}"
            );
        }
    }

    #[test]
    fn wide_gamut_lossy_decode_matches_libjxl() {
        // Saturated ramps, many of them outside sRGB once read as Display P3.
        let (w, h) = (256, 128);
        let samples: Vec<u16> = (0..h)
            .flat_map(|y| {
                (0..w).flat_map(move |x| {
                    let r = (x * 65_535 / (w - 1)) as u16;
                    let g = (y * 65_535 / (h - 1)) as u16;
                    [r, g, 65_535 - r / 2]
                })
            })
            .collect();
        for color in [ColorEncoding::display_p3(), ColorEncoding::srgb(false)] {
            let bytes = encode_lossy(w, h, &samples, Color::Encoding(color));
            let ours = decode_u8(&bytes, true).expect("decode");
            let reference = libjxl_u8(&bytes);
            let worst = ours
                .iter()
                .zip(&reference)
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(worst <= Some(1), "{color:?}: worst difference {worst:?}");
        }
    }
    #[test]
    fn waiting_for_jpeg_xl_can_be_cancelled() {
        let cancelled = AtomicBool::new(false);
        let held = enter(&cancelled).expect("guard");
        thread::scope(|scope| {
            let (send, receive) = std::sync::mpsc::channel();
            let flag = &cancelled;
            let waiter = scope.spawn(move || {
                send.send(matches!(enter(flag), Err(Error::Cancelled)))
                    .expect("result");
            });
            let while_busy = receive.recv_timeout(Duration::from_millis(30));
            cancelled.store(true, Ordering::Relaxed);
            let result = receive.recv_timeout(Duration::from_secs(2));
            drop(held);
            assert!(matches!(
                while_busy,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ));
            assert_eq!(result, Ok(true));
            waiter.join().expect("cancelled waiter");
        });
        assert!(enter(&AtomicBool::new(false)).is_ok());
    }
}
