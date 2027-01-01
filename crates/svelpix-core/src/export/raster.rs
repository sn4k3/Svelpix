//! Resized copies of the non-JPEG formats, written in the source format.
//!
//! Each file is decoded, cropped and resampled (Lanczos-3, linear light,
//! alpha-weighted; AVIF planes in their coded values), then re-encoded with
//! the source's coding and carried colour profile, orientation and metadata.
//! Lossless sources (PNG, TIFF, lossless WebP and JPEG XL) must decode to
//! exactly the resized pixels. Lossy ones (WebP, AVIF, JPEG XL, HEIC) and
//! GIF, which needs a new palette, must reach the export's SSIMULACRA2 target
//! against the resized image.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{
    Error, avif::Avif, bmp::Bmp, gif::Gif, heif::Heif, jxl::Jxl, png::Png, tiff::Tiff, webp::Webp,
};
use svelpix_codecs::{
    ColorProfile, DecodedImage, MetricReference, PixelLayout, Samples, Score, resize_samples,
};
use svelpix_container::exif;

use super::{
    ExportGeometry, ExportOptions, ExportOutcome, Exported, MIN_FITTED_SCORE, QUALITY_RANGE, check,
    fidelity, plan_geometry, skip,
};
use crate::formats;
use crate::inspect::ImageFormat;
use crate::optimize::lossless::{exif_rewrite, reason};
use crate::optimize::{CheckStatus, ValidationReport};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;
use crate::search::QualitySearch;

pub(crate) type Failure = (ReasonCode, String);

pub(crate) fn failure(error: Error) -> Failure {
    (reason(&error), error.to_string())
}

pub(crate) fn codec(error: svelpix_codecs::CodecError) -> Failure {
    (ReasonCode::EncodeFailed, error.to_string())
}

pub(crate) fn metric(error: svelpix_codecs::CodecError) -> Failure {
    (ReasonCode::DecodeFailed, error.to_string())
}

/// The system HEIC codec has a smallest side, refused here with its own code.
pub(crate) fn heic_size(width: u32, height: u32) -> Result<(), Failure> {
    let least = svelpix_codecs::lossless::heif::HEIC_MIN_SIDE;
    if width.min(height) < least {
        return Err((
            ReasonCode::ImageTooSmall,
            format!("HEIC needs at least {least} pixels a side; this picture is {width}x{height}"),
        ));
    }
    Ok(())
}

fn exif_orientation(tiff: &[u8]) -> Option<u16> {
    exif::orientation(tiff.strip_prefix(b"Exif\0\0").unwrap_or(tiff))
}

/// Stored size and EXIF-style orientation of a raster file, from its
/// container only.
pub(super) fn source_geometry(
    format: ImageFormat,
    data: &[u8],
    policy: &OptimizationPolicy,
) -> Result<(u32, u32, Option<u16>), Failure> {
    Ok(match format {
        ImageFormat::Png => {
            let png = Png::parse(data).map_err(failure)?;
            (png.width, png.height, png.exif().and_then(exif_orientation))
        }
        ImageFormat::Gif => {
            let gif = Gif::parse(data).map_err(failure)?;
            (u32::from(gif.width), u32::from(gif.height), None)
        }
        ImageFormat::Webp => {
            let webp = Webp::parse(data).map_err(failure)?;
            let (w, h) = webp.dimensions;
            (w, h, webp.exif().and_then(exif_orientation))
        }
        ImageFormat::Tiff => {
            let tiff = Tiff::parse(data).map_err(failure)?;
            let (w, h) = tiff.dimensions;
            (w, h, tiff.orientation())
        }
        ImageFormat::Bmp => {
            let (w, h) = Bmp::parse(data).map_err(failure)?.dimensions;
            (w, h, None)
        }
        ImageFormat::Avif => {
            let avif = Avif::parse(data).map_err(failure)?;
            let (w, h) = avif.dimensions;
            (w, h, avif.exif_tiff().and_then(exif_orientation))
        }
        ImageFormat::Jxl => {
            let jxl = Jxl::parse(data).map_err(failure)?;
            let (w, h) = jxl.dimensions;
            let orientation = jxl.tiff_orientation(exif_orientation).map_err(failure)?;
            (w, h, orientation)
        }
        ImageFormat::Heif => {
            let heif = Heif::parse(data, policy.discard_hdr).map_err(failure)?;
            let (w, h) = heif.dimensions;
            // HEIF displays through `irot`; only a quarter turn swaps the axes.
            (w, h, (heif.quarter_turns() % 2 == 1).then_some(6))
        }
        ImageFormat::Svg => formats::svg::dimensions(data)?,
        ImageFormat::Ico => formats::ico::dimensions(data)?,
        ImageFormat::Icns => formats::icns::dimensions(data)?,
        ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
            formats::simple::dimensions(format, data)?
        }
        _ => {
            return Err((ReasonCode::UnsupportedFormat, format.name().to_string()));
        }
    })
}

/// Planned crop and size, with the stored size.
pub(super) fn planned(
    format: ImageFormat,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
) -> Result<(ExportGeometry, u16, u16), Failure> {
    let (w, h, orientation) = source_geometry(format, data, policy)?;
    let (Ok(w), Ok(h)) = (u16::try_from(w), u16::try_from(h)) else {
        return Err((
            ReasonCode::ResourceLimit,
            "image sides above 65535 pixels cannot be resized".into(),
        ));
    };
    let geometry = if format == ImageFormat::Svg {
        formats::svg::plan(w, h, options)
    } else {
        plan_geometry(w, h, orientation, options)
    };
    Ok((geometry, w, h))
}

pub(super) struct Encoded {
    pub(super) bytes: Vec<u8>,
    pub(super) quality: u8,
    pub(super) score: Score,
    pub(super) candidates: usize,
    /// `Some(true)` when the output decodes to exactly the resized pixels.
    pub(super) exact: Option<bool>,
    note: &'static str,
}

/// Search for the lowest quality in `QUALITY_RANGE` that reaches the target,
/// then fit the size limit.
pub(super) fn search(
    options: &ExportOptions,
    cancel: &AtomicBool,
    mut encode: impl FnMut(u8) -> Result<(Vec<u8>, Score), Failure>,
) -> Result<Encoded, Failure> {
    let search = QualitySearch::new(QUALITY_RANGE.0, QUALITY_RANGE.1);
    let best_effort = options.max_bytes.is_some();
    let encoded = search_range(options.min_score, best_effort, cancel, search, &mut encode)?;
    fit(options.max_bytes, 1, cancel, encoded, encode)
}

/// When `encoded` is over `limit` bytes, the copy with the highest quality
/// from `lowest` up that fits. Files grow with quality, so a bisection finds
/// it; a quality is only used after its own file was seen to fit.
pub(super) fn fit(
    limit: Option<u64>,
    lowest: u8,
    cancel: &AtomicBool,
    encoded: Encoded,
    mut encode: impl FnMut(u8) -> Result<(Vec<u8>, Score), Failure>,
) -> Result<Encoded, Failure> {
    let Some(limit) = limit.filter(|&limit| encoded.bytes.len() as u64 > limit) else {
        return Ok(encoded);
    };
    let (mut low, mut high) = (i32::from(lowest), i32::from(encoded.quality) - 1);
    let mut candidates = encoded.candidates;
    let mut smallest = (encoded.quality, encoded.bytes.len(), encoded.score);
    let mut best = None;
    while low <= high {
        if cancel.load(Ordering::Relaxed) {
            return Err((ReasonCode::Cancelled, "cancelled".to_string()));
        }
        let quality = u8::try_from((low + high + 1) / 2).unwrap_or(lowest);
        candidates += 1;
        let (bytes, score) = encode(quality)?;
        if bytes.len() as u64 <= limit {
            low = i32::from(quality) + 1;
            best = Some((quality, bytes, score));
        } else {
            high = i32::from(quality) - 1;
            smallest = (quality, bytes.len(), score);
            // Everything that could still fit looks worse than this.
            if score.ssimulacra2 < MIN_FITTED_SCORE {
                break;
            }
        }
    }
    let failed = |detail| Err((ReasonCode::SizeLimitNotMet, detail));
    match best {
        Some((quality, bytes, score)) if score.ssimulacra2 >= MIN_FITTED_SCORE => Ok(Encoded {
            bytes,
            quality,
            score,
            candidates,
            ..encoded
        }),
        Some((quality, _, score)) => failed(format!(
            "at quality {quality} the copy fits {limit} bytes but scores {:.2}, below {MIN_FITTED_SCORE:.0}; a smaller image size would fit better",
            score.ssimulacra2
        )),
        None => failed(format!(
            "quality {} still gives {} bytes with a score of {:.2}, over the limit of {limit} bytes; a smaller image size would fit better",
            smallest.0, smallest.1, smallest.2.ssimulacra2
        )),
    }
}

/// With `best_effort`, a highest quality that misses `target` is kept
/// instead of failing; errors from `encode` still fail.
pub(super) fn search_range(
    target: f64,
    best_effort: bool,
    cancel: &AtomicBool,
    mut search: QualitySearch,
    mut encode: impl FnMut(u8) -> Result<(Vec<u8>, Score), Failure>,
) -> Result<Encoded, Failure> {
    let mut candidates = 0;
    let mut best = None;
    let mut missed = None;
    while let Some(quality) = search.next() {
        if cancel.load(Ordering::Relaxed) {
            return Err((ReasonCode::Cancelled, "cancelled".to_string()));
        }
        candidates += 1;
        let (bytes, score) = encode(quality)?;
        let passed = score.passes(target);
        search.record(quality, score.ssimulacra2 - target, passed);
        if passed {
            best = Some((quality, bytes, score));
        } else {
            missed = Some((quality, bytes, score));
        }
    }
    // When nothing passed, the last quality tried is the highest: the closest
    // this format comes to the target.
    let (quality, bytes, score) = match (best, missed) {
        (Some(best), _) => best,
        (None, Some(highest)) if best_effort => highest,
        (None, Some((quality, _, score))) => {
            return Err((
                ReasonCode::QualityThresholdNotMet,
                format!("quality {quality} {}", score.miss(target)),
            ));
        }
        (None, None) => {
            return Err((
                ReasonCode::QualityThresholdNotMet,
                "no quality to try".into(),
            ));
        }
    };
    Ok(Encoded {
        bytes,
        quality,
        score,
        candidates,
        exact: None,
        note: "",
    })
}

/// A format without a quality setting: one encode, kept when it scores at
/// least `target` (or always with `best_effort`).
pub(super) fn single(
    bytes: Vec<u8>,
    score: Score,
    target: f64,
    best_effort: bool,
) -> Result<Encoded, Failure> {
    if !score.passes(target) && !best_effort {
        return Err((
            ReasonCode::QualityThresholdNotMet,
            format!("the only encoding {}", score.miss(target)),
        ));
    }
    Ok(Encoded {
        bytes,
        quality: 100,
        score,
        candidates: 1,
        exact: None,
        note: "",
    })
}

pub(super) fn lossless(bytes: Vec<u8>, exact: bool) -> Result<Encoded, Failure> {
    if !exact {
        return Err((
            ReasonCode::QualityThresholdNotMet,
            "the resized copy does not decode to the resized pixels".into(),
        ));
    }
    Ok(Encoded {
        bytes,
        quality: 100,
        score: Score {
            ssimulacra2: 100.0,
            wrong_colour: None,
        },
        candidates: 1,
        exact: Some(true),
        note: "",
    })
}

pub(crate) fn profile(icc: Option<&[u8]>) -> Result<Option<ColorProfile>, Failure> {
    icc.map(ColorProfile::from_icc)
        .transpose()
        .map_err(|e| (ReasonCode::UnsupportedColorProfile, e.to_string()))
}

/// Gray or RGB image for the metric with transparent pixels shown black, so
/// colour hidden under alpha never counts.
pub(super) fn visible(samples: &Samples) -> Result<DecodedImage, Failure> {
    if !samples.alpha {
        return samples.metric_image().map_err(metric);
    }
    let mut shown = samples.clone();
    let ch = shown.channels;
    for pixel in shown.data.chunks_exact_mut(ch) {
        if pixel[ch - 1] == 0 {
            pixel[..ch - 1].fill(0);
        }
    }
    shown.metric_image().map_err(metric)
}

pub(super) fn reference(
    image: &DecodedImage,
    color: Option<&ColorProfile>,
) -> Result<MetricReference, Failure> {
    if color.is_some_and(|c| c.is_gray() != (image.layout == PixelLayout::Gray)) {
        return Err((
            ReasonCode::UnsupportedColorProfile,
            "colour profile does not match the image channels".into(),
        ));
    }
    MetricReference::with_profile(image, color).map_err(metric)
}

/// Export one raster file. `inspection` has already accepted it.
pub(super) fn run(
    format: ImageFormat,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> ExportOutcome {
    match export(format, data, options, policy, cancel) {
        Ok(exported) => ExportOutcome::Exported(exported),
        Err((reason, detail)) => skip(reason, detail),
    }
}

fn export(
    format: ImageFormat,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let (geometry, source_width, source_height) = planned(format, data, options, policy)?;
    let (width, height) = (u32::from(geometry.width), u32::from(geometry.height));
    let crop = geometry.crop;
    let rewrite = exif_rewrite(policy.strip_metadata);
    let budget = policy.limits.memory_budget_bytes;
    let target = options.min_score;
    let cancelled = || cancel.load(Ordering::Relaxed);
    let resize = |source: &Samples| resize_samples(source, crop, width, height).map_err(codec);
    let encoded = match format {
        ImageFormat::Png => {
            let png = Png::parse(data).map_err(failure)?;
            let (source, depth) = png.samples(budget).map_err(failure)?;
            let mut resized = resize(&source)?;
            drop(source);
            resized.quantize(depth);
            let bytes = png
                .resized(&resized, depth, policy.codecs.png_level, rewrite)
                .map_err(failure)?;
            let (back, _) = Png::parse(&bytes)
                .and_then(|p| p.samples(budget))
                .map_err(failure)?;
            lossless(bytes, back.same_pixels(&resized))?
        }
        ImageFormat::Tiff => {
            let tiff = Tiff::parse(data).map_err(failure)?;
            let (source, depth) = tiff.samples(budget).map_err(failure)?;
            let mut resized = resize(&source)?;
            drop(source);
            resized.quantize(depth);
            let bytes = tiff
                .resized(&resized, policy.strip_metadata, cancelled)
                .map_err(failure)?;
            let (back, _) = Tiff::parse(&bytes)
                .and_then(|t| t.samples(budget))
                .map_err(failure)?;
            lossless(bytes, back.same_pixels(&resized))?
        }
        ImageFormat::Webp => {
            let webp = Webp::parse(data).map_err(failure)?;
            let mut resized = resize(&webp.samples().map_err(failure)?)?;
            resized.quantize(8);
            let decode = |bytes: &[u8]| Webp::parse(bytes).and_then(|w| w.samples());
            if webp.lossless {
                let bytes = webp.resized(&resized, 100, rewrite).map_err(failure)?;
                let back = decode(&bytes).map_err(failure)?;
                lossless(bytes, back.same_pixels(&resized))?
            } else {
                let color = profile(webp.icc)?;
                let reference = reference(&visible(&resized)?, color.as_ref())?;
                search(options, cancel, |quality| {
                    let bytes = webp.resized(&resized, quality, rewrite).map_err(failure)?;
                    let back = decode(&bytes).map_err(failure)?;
                    if !back.alpha().eq(resized.alpha()) {
                        return Err((
                            ReasonCode::QualityThresholdNotMet,
                            "WebP changed the transparency".into(),
                        ));
                    }
                    let score = reference.score(&visible(&back)?).map_err(metric)?;
                    Ok((bytes, score))
                })?
            }
        }
        ImageFormat::Gif => {
            let gif = Gif::parse(data).map_err(failure)?;
            let resized = resize(&gif.single_frame(budget).map_err(failure)?)?;
            // GIF transparency is on or off.
            let mut shown = resized.clone();
            for pixel in shown.data.as_chunks_mut::<4>().0 {
                pixel[3] = if pixel[3] >= 32768 { 65535 } else { 0 };
            }
            let bytes = Gif::encode_rgba(&shown).map_err(failure)?;
            let back = Gif::parse(&bytes)
                .and_then(|g| g.single_frame(budget))
                .map_err(failure)?;
            if !back.alpha().eq(shown.alpha()) {
                return Err((
                    ReasonCode::QualityThresholdNotMet,
                    "GIF changed the transparency".into(),
                ));
            }
            shown.quantize(8);
            let score = reference(&visible(&shown)?, None)?
                .score(&visible(&back)?)
                .map_err(metric)?;
            if !score.passes(target) {
                return Err((
                    ReasonCode::QualityThresholdNotMet,
                    format!("256-colour palette {}", score.miss(target)),
                ));
            }
            Encoded {
                bytes,
                quality: 100,
                score,
                candidates: 1,
                exact: None,
                note: "; new 256-colour palette",
            }
        }
        ImageFormat::Avif => {
            let avif = Avif::parse(data).map_err(failure)?;
            if avif.transformed {
                return Err((
                    ReasonCode::UnsupportedOperation,
                    "AVIF with rotation, mirroring, crop or aspect properties cannot be resized"
                        .into(),
                ));
            }
            let raster = avif.decode().map_err(failure)?;
            let resized = raster
                .resampled(crop, geometry.width, geometry.height)
                .map_err(failure)?;
            drop(raster);
            let color = profile(avif.icc)?;
            let reference = reference(&resized.rgb(), color.as_ref())?;
            let mut result = search(options, cancel, |quality| {
                let quantizer = 1 + (u16::from(100 - quality) * 254 / 99) as u8;
                let bytes = avif
                    .encode_resized(&resized, quantizer, rewrite, policy.codecs.avif_speed)
                    .map_err(failure)?;
                let back = Avif::parse(&bytes)
                    .and_then(|a| a.decode())
                    .map_err(failure)?;
                let score = reference.score(&back.rgb()).map_err(metric)?;
                Ok((bytes, score))
            })?;
            result.note = "; YCbCr planes resampled in their coded values";
            result
        }
        ImageFormat::Jxl => {
            let jxl = Jxl::parse(data).map_err(failure)?;
            let raster = jxl.decode(budget, cancel, false, true).map_err(failure)?;
            let resized = raster.resized(crop, width, height).map_err(failure)?;
            drop(raster);
            let effort = policy.codecs.jxl_effort;
            let decode = |bytes: &[u8], exact: bool| {
                Jxl::parse(bytes).and_then(|j| j.decode(budget, cancel, exact, false))
            };
            if resized.lossless {
                let bytes = jxl
                    .encode_with_effort(&resized, None, rewrite, true, cancel, effort)
                    .map_err(failure)?;
                let back = decode(&bytes, true).map_err(failure)?;
                let exact = back.samples == resized.samples && back.channels == resized.channels;
                lossless(bytes, exact)?
            } else {
                let color = profile(Some(&resized.rendered_icc))?;
                let image = resized.metric_image().map_err(failure)?;
                let reference = reference(&image, color.as_ref())?;
                search(options, cancel, |quality| {
                    let distance = 0.01 + f32::from(100 - quality) * 0.08;
                    let bytes = jxl
                        .encode_with_effort(&resized, Some(distance), rewrite, true, cancel, effort)
                        .map_err(failure)?;
                    let back = decode(&bytes, false).map_err(failure)?;
                    if !back.alpha_equal(&resized) {
                        return Err((
                            ReasonCode::QualityThresholdNotMet,
                            "JPEG XL changed the transparency".into(),
                        ));
                    }
                    let score = reference
                        .score(&back.metric_image().map_err(failure)?)
                        .map_err(metric)?;
                    Ok((bytes, score))
                })?
            }
        }
        ImageFormat::Heif => {
            let heif = Heif::parse(data, policy.discard_hdr).map_err(failure)?;
            let decoded = heif.decode(cancelled).map_err(failure)?;
            let source = Samples {
                width: decoded.image.width,
                height: decoded.image.height,
                channels: 3,
                alpha: false,
                data: decoded
                    .image
                    .pixels
                    .iter()
                    .map(|&v| svelpix_codecs::resize::from8(v))
                    .collect(),
            };
            drop(decoded);
            heic_size(width, height)?;
            let resized = resize(&source)?;
            drop(source);
            let image = svelpix_codecs::lossless::heif::RgbImage {
                width,
                height,
                pixels: resized
                    .data
                    .iter()
                    .map(|&v| svelpix_codecs::resize::to8(v))
                    .collect(),
            };
            let color = profile(heif.icc)?;
            let reference = reference(&resized.metric_image().map_err(metric)?, color.as_ref())?;
            search(options, cancel, |quality| {
                let bytes = heif
                    .resized(&image, quality, rewrite, cancelled)
                    .map_err(failure)?;
                let back = Heif::parse(&bytes, false)
                    .and_then(|h| h.decode(cancelled))
                    .map_err(failure)?;
                let shown = DecodedImage {
                    width: u16::try_from(back.image.width).map_err(|_| metric(metric_size()))?,
                    height: u16::try_from(back.image.height).map_err(|_| metric(metric_size()))?,
                    layout: PixelLayout::Rgb,
                    pixels: back.image.pixels,
                };
                let score = reference.score(&shown).map_err(metric)?;
                Ok((bytes, score))
            })?
        }
        ImageFormat::Svg | ImageFormat::Ico | ImageFormat::Icns => {
            return Err((
                ReasonCode::UnsupportedOperation,
                format!("{} cannot be resized in its own format", format.name()),
            ));
        }
        _ => {
            return Err((ReasonCode::UnsupportedFormat, format.name().to_string()));
        }
    };
    if cancelled() {
        return Err((ReasonCode::Cancelled, "cancelled".into()));
    }
    let fidelity = match encoded.exact {
        Some(_) => check(
            "decoded_pixels_exact",
            CheckStatus::Passed,
            Some("the copy decodes to exactly the resized pixels".into()),
        ),
        None => fidelity(
            options,
            encoded.quality,
            encoded.score,
            &format!("the resized image{}", encoded.note),
        ),
    };
    let metadata = if policy.strip_metadata {
        "removal requested: kept the colour profile and orientation"
    } else {
        "colour profile and metadata carried; EXIF dimension tags still describe the source"
    };
    let validation = ValidationReport {
        checks: vec![
            check("container_reparse", CheckStatus::Passed, None),
            check(
                "metadata_carried",
                CheckStatus::Passed,
                Some(metadata.into()),
            ),
            check(
                "resize",
                CheckStatus::Passed,
                Some(format!(
                    "{source_width}x{source_height} -> crop {}x{} at {},{} -> {width}x{height}, Lanczos-3, never upscaled",
                    crop.width, crop.height, crop.x, crop.y
                )),
            ),
            check("full_resolution_decode", CheckStatus::Passed, None),
            fidelity,
        ],
    };
    Ok(Exported {
        original_bytes: data.len() as u64,
        output_bytes: encoded.bytes.len() as u64,
        bytes: encoded.bytes,
        source_width,
        source_height,
        width: geometry.width,
        height: geometry.height,
        quality: encoded.quality,
        score: encoded.score.ssimulacra2,
        candidates_evaluated: encoded.candidates,
        validation,
        format: None,
    })
}

fn metric_size() -> svelpix_codecs::CodecError {
    svelpix_codecs::CodecError::Metric("image too large for the metric".into())
}
