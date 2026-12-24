//! Animated GIF to animated WebP and back. Every displayed canvas is
//! checked: pixel for pixel when exact, by its lowest SSIMULACRA2 score
//! otherwise, and the copy must show each canvas for as long as the source
//! and play as often.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::Samples;
use svelpix_codecs::lossless::animation::{self, Canvas, Plays, WebpFrames};
use svelpix_codecs::lossless::gif::Gif;
use svelpix_codecs::resize::{from8, to8};

use super::super::raster::{
    Encoded, Failure, codec, failure, lossless, metric, profile, reference, search_range, single,
    visible,
};
use super::super::{ExportFormat, ExportOptions, Exported, check, plan_geometry};
use super::custom_range;
use crate::inspect::ImageFormat;
use crate::optimize::{CheckStatus, ValidationReport};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode as R;
use crate::search::QualitySearch;

/// Frames × pixels above which an animation is not converted at all.
const PIXEL_LIMIT: u64 = 1_000_000_000;
/// Frames × pixels above which only a lossless copy is tried: each lossy
/// search step re-encodes and scores every frame.
const SEARCH_PIXEL_LIMIT: u64 = 150_000_000;

/// Whether `data` is a GIF with more than one image or an animated WebP.
pub(super) fn is_animated(format: ImageFormat, data: &[u8]) -> Result<bool, Failure> {
    Ok(match format {
        ImageFormat::Gif => {
            Gif::parse(data)
                .and_then(Gif::frame_count)
                .map_err(failure)?
                > 1
        }
        ImageFormat::Webp => animation::is_animated_webp(data),
        _ => false,
    })
}

/// An animated GIF converts to WebP, an animated WebP to GIF.
pub(super) fn convert(
    format: ImageFormat,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    match (format, options.format) {
        (ImageFormat::Gif, ExportFormat::Webp) => gif_to_webp(data, options, policy, cancel),
        (ImageFormat::Webp, ExportFormat::Gif) => webp_to_gif(data, options, policy, cancel),
        (ImageFormat::Gif, _) => Err((
            R::UnsupportedOperation,
            "an animated GIF converts only to WebP".into(),
        )),
        _ => Err((
            R::UnsupportedOperation,
            "an animated WebP converts only to GIF".into(),
        )),
    }
}

fn same_size(width: u16, height: u16, options: &ExportOptions) -> Result<(), Failure> {
    if plan_geometry(width, height, None, options).is_unchanged(width, height) {
        Ok(())
    } else {
        Err((
            R::UnsupportedOperation,
            "animations are converted at their own size".into(),
        ))
    }
}

fn check_work(frames: usize, w: u32, h: u32) -> Result<u64, Failure> {
    let work = frames as u64 * u64::from(w) * u64::from(h);
    if work > PIXEL_LIMIT {
        return Err((
            R::ResourceLimit,
            format!("{frames} frames of {w}x{h} exceed the animation limit"),
        ));
    }
    Ok(work)
}

/// The GIF delay for a WebP duration: the nearest 10 ms, kept above 10 ms
/// when the source is, since browsers show 10 ms or less as 100 ms.
fn gif_duration(duration: u32) -> u32 {
    let rounded = (duration + 5) / 10 * 10;
    if duration > 10 && rounded <= 10 {
        20
    } else {
        rounded
    }
}

fn samples(canvas: &Canvas, width: u32, height: u32) -> Samples {
    Samples {
        width,
        height,
        channels: 4,
        alpha: true,
        data: canvas.rgba.iter().map(|&v| from8(v)).collect(),
    }
}

fn gif_to_webp(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let gif = Gif::parse(data).map_err(failure)?;
    let (width, height) = (gif.width, gif.height);
    same_size(width, height, options)?;
    let frames = gif.frame_count().map_err(failure)?;
    let plays = gif.plays().map_err(failure)?;
    let xmp = if policy.strip_metadata {
        None
    } else {
        gif.xmp().map_err(failure)?
    };
    let (w, h) = (u32::from(width), u32::from(height));
    let work = check_work(frames, w, h)?;
    let budget = policy.limits.memory_budget_bytes;
    let background = options.background;
    let source = || -> Result<_, Failure> {
        Ok(gif.canvases(budget).map_err(failure)?.map(move |frame| {
            frame.map(|mut canvas| {
                if let Some([r, g, b]) = background {
                    for pixel in canvas.rgba.as_chunks_mut::<4>().0 {
                        if pixel[3] == 0 {
                            *pixel = [r, g, b, 255];
                        }
                    }
                }
                canvas
            })
        }))
    };
    let encode = |exact: bool, quality: u8| -> Result<Vec<u8>, Failure> {
        let bytes = animation::encode_webp(w, h, plays, exact, quality, source()?, cancelled)
            .map_err(failure)?;
        match xmp {
            Some(xmp) => animation::with_xmp(bytes, xmp).map_err(failure),
            None => Ok(bytes),
        }
    };
    // Decode the copy independently and walk both along their shown time.
    let check_copy = |bytes: &[u8],
                      visit: &mut dyn FnMut(&Canvas, &Canvas) -> Result<(), Failure>|
     -> Result<(), Failure> {
        let output = WebpFrames::new(bytes, budget).map_err(failure)?;
        if (output.width, output.height) != (w, h) || output.plays != plays {
            return Err((
                R::QualityThresholdNotMet,
                "the WebP copy changed the animation's size or play count".into(),
            ));
        }
        if output.metadata.xmp.as_deref() != xmp {
            return Err((
                R::MetadataIntegrityFailed,
                "the WebP copy did not keep the GIF's XMP".into(),
            ));
        }
        let same_time = animation::walk(
            source()?.map(|frame| frame.map_err(failure)),
            output.map(|frame| frame.map_err(failure)),
            |a, b| {
                if cancelled() {
                    return Err((R::Cancelled, "cancelled".into()));
                }
                visit(a, b)
            },
        )?;
        if !same_time {
            return Err((
                R::QualityThresholdNotMet,
                "the WebP copy changed the animation's timing".into(),
            ));
        }
        Ok(())
    };

    let range = custom_range(
        options.custom.map(|p| p.for_format(ImageFormat::Webp)),
        ExportFormat::Webp.quality_range(),
    );
    let exact_copy = || -> Result<Encoded, Failure> {
        let bytes = encode(true, 100)?;
        let mut exact = true;
        check_copy(&bytes, &mut |a, b| {
            exact &= animation::same_shown(&a.rgba, &b.rgba);
            Ok(())
        })?;
        lossless(bytes, exact)
    };
    // One lossy copy and its lowest canvas score. Once a canvas falls below
    // the target the copy has failed, so the rest are not scored.
    let scored = |quality: u8| -> Result<(Vec<u8>, f64), Failure> {
        const BELOW: &str = "below the target";
        let bytes = encode(false, quality)?;
        let mut score = f64::INFINITY;
        let checked = check_copy(&bytes, &mut |a, b| {
            let alpha = |c: &Canvas| {
                c.rgba
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .copied()
                    .collect::<Vec<_>>()
            };
            if alpha(a) != alpha(b) {
                return Err((
                    R::QualityThresholdNotMet,
                    "conversion changed transparency".into(),
                ));
            }
            let (a, b) = (samples(a, w, h), samples(b, w, h));
            let shown = reference(&visible(&a)?, None)?
                .ssimulacra2(&visible(&b)?)
                .map_err(metric)?;
            score = score.min(shown);
            if score < options.min_score && !options.always_convert {
                return Err((R::QualityThresholdNotMet, BELOW.into()));
            }
            Ok(())
        });
        match checked {
            Err((R::QualityThresholdNotMet, detail)) if detail == BELOW => Ok((bytes, score)),
            other => other.map(|()| (bytes, score)),
        }
    };

    let mut candidates = 1;
    let exact = exact_copy()?;
    // Palette animations often compress better losslessly. When even the
    // lowest allowed quality is no smaller, no lossy copy can win, so skip
    // the search (each step encodes, decodes and scores every frame; it
    // stops at once when the highest quality misses the target).
    let search_lossy = !options.lossless && work <= SEARCH_PIXEL_LIMIT && {
        candidates += 1;
        encode(false, range.0)?.len() < exact.bytes.len()
    };
    let encoded = if !search_lossy {
        exact
    } else {
        match search_range(
            options.min_score,
            options.always_convert,
            cancel,
            QualitySearch::new(range.0, range.1),
            scored,
        ) {
            Ok(lossy) => {
                candidates += lossy.candidates;
                if lossy.bytes.len() < exact.bytes.len() {
                    lossy
                } else {
                    exact
                }
            }
            Err((R::QualityThresholdNotMet, _)) => exact,
            Err(other) => return Err(other),
        }
    };
    if cancelled() {
        return Err((R::Cancelled, "cancelled".into()));
    }
    let mut exported = finish(
        data,
        (width, height),
        ExportFormat::Webp,
        encoded,
        candidates,
        options.min_score,
        format!(
            "{frames} frames shown for the same time; {}",
            describe(plays)
        ),
    );
    if xmp.is_some() {
        exported.validation.checks.push(check(
            "metadata_carried",
            CheckStatus::Passed,
            Some("XMP".into()),
        ));
    }
    Ok(exported)
}

fn describe(plays: Plays) -> String {
    match plays {
        Plays::Forever => "loops forever".to_string(),
        Plays::Times(n) => format!("plays {n} time(s)"),
    }
}

fn finish(
    data: &[u8],
    (width, height): (u16, u16),
    target: ExportFormat,
    encoded: Encoded,
    candidates: usize,
    min_score: f64,
    timing: String,
) -> Exported {
    let fidelity = if encoded.exact.is_some() {
        check("decoded_pixels_exact", CheckStatus::Passed, None)
    } else if encoded.score < min_score {
        check(
            "perceptual_fidelity",
            CheckStatus::NotApplicable,
            Some(format!(
                "always convert: lowest frame ssimulacra2 {:.2} at the highest quality {} is below the target {:.1}",
                encoded.score, encoded.quality, min_score
            )),
        )
    } else {
        check(
            "perceptual_fidelity",
            CheckStatus::Passed,
            Some(format!(
                "lowest frame ssimulacra2 {:.2} >= {:.1}",
                encoded.score, min_score
            )),
        )
    };
    let validation = ValidationReport {
        checks: vec![
            check(
                "container_reparse",
                CheckStatus::Passed,
                Some(target.id().into()),
            ),
            check("animation_timing", CheckStatus::Passed, Some(timing)),
            check("full_resolution_decode", CheckStatus::Passed, None),
            fidelity,
        ],
    };
    Exported {
        original_bytes: data.len() as u64,
        output_bytes: encoded.bytes.len() as u64,
        bytes: encoded.bytes,
        source_width: width,
        source_height: height,
        width,
        height,
        quality: encoded.quality,
        score: encoded.score,
        candidates_evaluated: candidates,
        validation,
        format: Some(target),
    }
}

/// An animated WebP as an animated GIF: a palette of up to 256 colours per
/// frame (exact when the frame has no more), transparency fully on or off,
/// and durations rounded to GIF's 10 ms steps.
fn webp_to_gif(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let budget = policy.limits.memory_budget_bytes;
    let probe = WebpFrames::new(data, budget).map_err(failure)?;
    let (w, h, plays, frames) = (probe.width, probe.height, probe.plays, probe.frames);
    let (Ok(width), Ok(height)) = (u16::try_from(w), u16::try_from(h)) else {
        return Err((R::ResourceLimit, "canvas too large for GIF".into()));
    };
    same_size(width, height, options)?;
    check_work(frames as usize, w, h)?;
    let metadata = &probe.metadata;
    if !policy.strip_metadata && metadata.exif.is_some() {
        return Err((
            R::UnsupportedMetadataLayout,
            "GIF cannot carry EXIF; remove metadata to convert".into(),
        ));
    }
    let xmp = metadata.xmp.clone().filter(|_| !policy.strip_metadata);
    // GIF colours are read as sRGB.
    if profile(metadata.icc.as_deref())?.is_some_and(|p| p.is_gray() || !p.is_srgb_equivalent()) {
        return Err((
            R::UnsupportedColorProfile,
            "GIF has no colour profile to keep this animation's colours".into(),
        ));
    }
    drop(probe);
    let background = options.background;
    // The canvases to write, with their GIF durations.
    let source = || -> Result<_, Failure> {
        let frames = WebpFrames::new(data, budget).map_err(failure)?;
        Ok(frames.map(move |frame| -> Result<Canvas, Failure> {
            let mut canvas = frame.map_err(failure)?;
            let partial = canvas
                .rgba
                .iter()
                .skip(3)
                .step_by(4)
                .any(|&a| a != 0 && a != 255);
            match background {
                Some(background) if canvas.rgba.iter().skip(3).step_by(4).any(|&a| a != 255) => {
                    let blended = svelpix_codecs::color::composite_srgb(
                        samples(&canvas, w, h),
                        background,
                        None,
                    )
                    .map_err(codec)?;
                    canvas.rgba = blended
                        .data
                        .chunks_exact(blended.channels)
                        .flat_map(|p| [to8(p[0]), to8(p[1]), to8(p[2]), 255])
                        .collect();
                }
                None if partial => {
                    return Err((
                        R::ConversionAlphaUnsupported,
                        "GIF keeps only fully transparent or fully opaque pixels".into(),
                    ));
                }
                _ => {}
            }
            Ok(canvas)
        }))
    };
    let rounded_source = || -> Result<_, Failure> {
        Ok(source()?.map(|frame| {
            frame.map(|mut canvas| {
                canvas.duration = gif_duration(canvas.duration);
                canvas
            })
        }))
    };
    // One pass first: transparency, timing, and whether pixels ever turn
    // transparent (then every GIF frame must replace the whole canvas).
    let mut clears = false;
    let mut rounded = false;
    let mut previous: Option<Vec<u8>> = None;
    for canvas in source()? {
        if cancelled() {
            return Err((R::Cancelled, "cancelled".into()));
        }
        let canvas = canvas?;
        rounded |= gif_duration(canvas.duration) != canvas.duration;
        if let Some(before) = &previous {
            clears |= before
                .iter()
                .skip(3)
                .step_by(4)
                .zip(canvas.rgba.iter().skip(3).step_by(4))
                .any(|(&a, &b)| a != 0 && b == 0);
        }
        previous = Some(canvas.rgba);
    }
    drop(previous);
    // The first pass already raised any skip reason for these frames.
    let mut bytes = Gif::encode_animation(
        width,
        height,
        plays,
        clears,
        rounded_source()?.map(|frame| {
            frame.map_err(|(_, detail)| svelpix_codecs::lossless::Error::Decode(detail))
        }),
        cancelled,
    )
    .map_err(failure)?;
    if !policy.omit_comment {
        let text = format!(
            "Exported by {} {} | format=webp-gif size={w}x{h}",
            crate::identity().display_name,
            crate::identity::ENGINE_VERSION,
        );
        bytes = Gif::parse(&bytes)
            .and_then(|gif| gif.optimize(budget, false, Some(&text), cancelled))
            .map_err(failure)?;
    }
    if let Some(xmp) = &xmp {
        bytes = Gif::parse(&bytes)
            .and_then(|gif| gif.with_xmp(xmp))
            .map_err(|error| (R::UnsupportedMetadataLayout, error.to_string()))?;
    }
    let copy = Gif::parse(&bytes).map_err(failure)?;
    if copy.xmp().map_err(failure)? != xmp.as_deref() {
        return Err((
            R::MetadataIntegrityFailed,
            "the GIF copy did not keep the WebP's XMP".into(),
        ));
    }
    if copy.plays().map_err(failure)? != plays {
        return Err((
            R::QualityThresholdNotMet,
            "the GIF copy changed the animation's play count".into(),
        ));
    }
    let mut exact = true;
    let mut score = f64::INFINITY;
    let same_time = animation::walk(
        rounded_source()?,
        copy.canvases(budget)
            .map_err(failure)?
            .map(|frame| frame.map_err(failure)),
        |a, b| {
            if cancelled() {
                return Err((R::Cancelled, "cancelled".into()));
            }
            let alpha = |c: &Canvas| {
                c.rgba
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .map(|&a| a != 0)
                    .collect::<Vec<_>>()
            };
            if alpha(a) != alpha(b) {
                return Err((
                    R::QualityThresholdNotMet,
                    "conversion changed transparency".into(),
                ));
            }
            if !animation::same_shown(&a.rgba, &b.rgba) {
                exact = false;
                let (a, b) = (samples(a, w, h), samples(b, w, h));
                score = score.min(
                    reference(&visible(&a)?, None)?
                        .ssimulacra2(&visible(&b)?)
                        .map_err(metric)?,
                );
            }
            Ok(())
        },
    )?;
    if !same_time {
        return Err((
            R::QualityThresholdNotMet,
            "the GIF copy changed the animation's timing".into(),
        ));
    }
    let encoded = if exact {
        lossless(bytes, true)?
    } else if options.lossless {
        return Err((
            R::QualityThresholdNotMet,
            "a frame has more than 256 colours, so the GIF copy is not exact".into(),
        ));
    } else {
        single(bytes, score, options.min_score, options.always_convert)?
    };
    let timing = if rounded {
        format!(
            "{frames} frames shown for the same time, durations rounded to 10 ms; {}",
            describe(plays)
        )
    } else {
        format!(
            "{frames} frames shown for the same time; {}",
            describe(plays)
        )
    };
    let mut exported = finish(
        data,
        (width, height),
        ExportFormat::Gif,
        encoded,
        1,
        options.min_score,
        timing,
    );
    if xmp.is_some() {
        exported.validation.checks.push(check(
            "metadata_carried",
            CheckStatus::Passed,
            Some("XMP".into()),
        ));
    }
    Ok(exported)
}
