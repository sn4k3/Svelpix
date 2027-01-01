//! SVG and SVGZ: optimize, and convert to a raster at a chosen size.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::Samples;
use svelpix_codecs::lossless::svg::{Error, Svg, View, layer_allowance};
use svelpix_codecs::lossless::{Block, Metadata, MetadataEdit};

use super::{Decoded, Failure, Preview, SVG_NUMBERS_ROUNDED};
use crate::details::{Found, Text};
use crate::export::{ExportFormat, ExportGeometry, ExportOptions, ResizeRules, plan_geometry};
use crate::inspect::{Capability, ImageFormat, Inspection, sniff_format};
use crate::optimize::{CheckStatus, CopyOptimization, OptimizeOutcome, check, lossless, skip};
use crate::policy::{OptimizationPolicy, Profile, ResourceLimits};
use crate::reason::ReasonCode;
use crate::validate::{Checks, ValidationOutcome};

/// Whether optimizing and validating SVG is implemented.
pub(crate) const SUPPORTS_OPTIMIZATION: bool = true;

/// Longest side of a preview.
const PREVIEW_SIDE: u32 = 4096;

/// The largest picture an optimized copy is compared at, beside its own size.
const COMPARED_PIXELS: u64 = 2048 * 2048;

/// Working memory of one file; `base` is the estimate of a lossless job. The
/// layers, masks and patterns the renderer may hold are part of it.
pub(crate) fn raster_memory(base: u64, pixels: u64, bytes: u64) -> u64 {
    base.saturating_add(96 << 20)
        .saturating_add(pixels.saturating_mul(24))
        .saturating_add(layer_allowance(pixels.max(COMPARED_PIXELS)))
        .saturating_add(bytes.saturating_mul(64))
}

fn failure(error: Error) -> Failure {
    let reason = match error {
        Error::Invalid(_) => ReasonCode::InvalidContainer,
        Error::Auxiliary(_) => ReasonCode::UnknownAuxiliaryData,
        Error::Resource(_) => ReasonCode::ResourceLimit,
        Error::Unsupported(_) => ReasonCode::UnsupportedOperation,
        Error::External(_) => ReasonCode::ExternalReference,
        Error::Active(_) => ReasonCode::ActiveContent,
        Error::Font(_) => ReasonCode::FontUnavailable,
        Error::Decode(_) => ReasonCode::DecodeFailed,
        Error::Cancelled => ReasonCode::Cancelled,
    };
    (reason, error.to_string())
}

/// The intrinsic size in whole pixels.
fn intrinsic(svg: &Svg) -> Result<(u32, u32), Failure> {
    let (width, height) = svg.facts().size.ok_or((
        ReasonCode::UnsupportedOperation,
        "the SVG has no width and height or viewBox".to_string(),
    ))?;
    let side = |value: f64| (value.round() as u32).max(1);
    let size = (side(width), side(height));
    if size.0 > u32::from(u16::MAX) || size.1 > u32::from(u16::MAX) {
        return Err((
            ReasonCode::ResourceLimit,
            "the SVG is over 65535 pixels on a side".into(),
        ));
    }
    Ok(size)
}

/// The capability decision. `dimensions` is the intrinsic size, when the
/// document has one.
pub(crate) fn inspect(data: &[u8], policy: &OptimizationPolicy) -> Inspection {
    let format = ImageFormat::Svg;
    let reject =
        |reason, detail: String| Inspection::unsupported(format, data.len(), reason, detail);
    if data.len() as u64 > policy.limits.max_file_bytes {
        return reject(ReasonCode::ResourceLimit, "file too large".into());
    }
    let svg = match Svg::parse(data) {
        Ok(svg) => svg,
        Err(error) => {
            let (reason, detail) = failure(error);
            return reject(reason, detail);
        }
    };
    let blocked = if svg.facts().scripted {
        Some((
            ReasonCode::ActiveContent,
            "scripts may depend on anything in the document".to_string(),
        ))
    } else {
        (svg.facts().credentials && !policy.unsigned_copies).then(|| {
            (
                ReasonCode::ContentCredentials,
                "recompression invalidates the SVG credential".to_string(),
            )
        })
    };
    Inspection {
        format,
        file_bytes: data.len() as u64,
        jpeg: None,
        dimensions: intrinsic(&svg)
            .ok()
            .filter(|&(w, h)| u64::from(w) * u64::from(h) <= policy.limits.max_pixels),
        hdr_detected: false,
        motion_detected: false,
        capability: Capability {
            inspect: true,
            optimize_same_format: blocked.is_none(),
            reason: blocked.as_ref().map(|(reason, _)| *reason),
            detail: blocked.map(|(_, detail)| detail),
        },
    }
}

/// Intrinsic size in pixels. A document without one cannot be converted.
pub(crate) fn dimensions(data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    let svg = Svg::parse(data).map_err(failure)?;
    let (width, height) = intrinsic(&svg)?;
    Ok((width, height, None))
}

/// The size to render a `width`×`height` document at, and the part of it to
/// show. A vector may be enlarged by the size rules, unlike a raster.
pub(crate) fn plan(width: u16, height: u16, options: &ExportOptions) -> ExportGeometry {
    let rules = options.rules;
    // The box of the options and of the rules combine; the smaller wins.
    let both = |a: u32, b: u32| match (a, b) {
        (0, x) | (x, 0) => x,
        (a, b) => a.min(b),
    };
    let (max_width, max_height) = (
        both(options.max_width, rules.max_width),
        both(options.max_height, rules.max_height),
    );
    // The crop to the aspect ratio is the same as for a raster.
    let crop_only = ExportOptions {
        max_width: 0,
        max_height: 0,
        rules: ResizeRules {
            aspect: rules.aspect,
            fixed_orientation: rules.fixed_orientation,
            ..Default::default()
        },
        ..*options
    };
    let crop = plan_geometry(width, height, None, &crop_only).crop;
    let (cw, ch) = (f64::from(crop.width), f64::from(crop.height));
    let (mut bw, mut bh) = (max_width, max_height);
    if !rules.fixed_orientation && bw > 0 && bh > 0 && bw != bh && (cw >= ch) != (bw >= bh) {
        std::mem::swap(&mut bw, &mut bh);
    }
    // An icon from a drawing with no size asked for is drawn large enough for
    // every entry, not at the document's own size.
    let largest_entry = match options.format {
        ExportFormat::Ico => Some(super::ico::SIDES[0]),
        ExportFormat::Icns => Some(svelpix_codecs::lossless::icns::SIDES[0]),
        _ => None,
    };
    let long_edge = match largest_entry {
        Some(side) if (max_width, max_height, rules.long_edge) == (0, 0, 0) => u32::from(side),
        _ => rules.long_edge,
    };
    let scale = [(bw, cw), (bh, ch), (long_edge, cw.max(ch))]
        .into_iter()
        .filter(|&(limit, _)| limit > 0)
        .map(|(limit, side)| f64::from(limit) / side)
        .reduce(f64::min)
        .unwrap_or(1.)
        .min(f64::from(u16::MAX) / cw.max(ch));
    let (mut w, mut h) = (cw * scale, ch * scale);
    let cap = rules.max_megapixels * 1_000_000.;
    let mut floor = false;
    if cap >= 1. && w * h > cap {
        let shrink = (cap / (w * h)).sqrt();
        (w, h) = (w * shrink, h * shrink);
        floor = true;
    }
    let side = |value: f64| {
        let value = if floor { value.floor() } else { value.round() };
        (value as u16).max(1)
    };
    ExportGeometry {
        crop,
        width: side(w),
        height: side(h),
    }
}

fn samples(width: u32, height: u32, premultiplied: &[u8]) -> Samples {
    let (pixels, _) = premultiplied.as_chunks::<4>();
    let alpha = pixels.iter().any(|pixel| pixel[3] != 255);
    let channels = if alpha { 4 } else { 3 };
    let mut data = Vec::with_capacity(pixels.len() * channels);
    for &[r, g, b, a] in pixels {
        let straight = |value: u8| {
            let value = match a {
                0 => 0,
                255 => u32::from(value),
                _ => ((u32::from(value) * 255 + u32::from(a) / 2) / u32::from(a)).min(255),
            };
            value as u16 * 257
        };
        data.extend([straight(r), straight(g), straight(b)]);
        if alpha {
            data.push(u16::from(a) * 257);
        }
    }
    Samples {
        width,
        height,
        channels,
        alpha,
        data,
    }
}

fn draw(
    svg: &Svg,
    view: View,
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Samples, Failure> {
    let pictures = svg
        .render(
            &[view],
            limits.memory_budget_bytes,
            limits.max_pixels,
            cancel,
        )
        .map_err(failure)?;
    let picture = pictures
        .first()
        .ok_or((ReasonCode::DecodeFailed, "nothing was drawn".to_string()))?;
    Ok(samples(picture.width, picture.height, &picture.pixels))
}

/// Render the document: `geometry` shows its crop at its size; `None` renders
/// the whole document at its intrinsic size. The orientation is always
/// `None`.
pub(crate) fn decode_source(
    data: &[u8],
    geometry: Option<&ExportGeometry>,
    strip: bool,
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    let svg = Svg::parse(data).map_err(failure)?;
    let view = match geometry {
        Some(geometry) => View {
            width: geometry.width.into(),
            height: geometry.height.into(),
            crop: Some(
                [
                    geometry.crop.x,
                    geometry.crop.y,
                    geometry.crop.width,
                    geometry.crop.height,
                ]
                .map(u32::from),
            ),
        },
        None => {
            let (width, height) = intrinsic(&svg)?;
            View {
                width,
                height,
                crop: None,
            }
        }
    };
    let samples = draw(&svg, view, limits, cancel)?;
    let xmp = if strip {
        None
    } else {
        svg.xmp().map_err(failure)?
    };
    let metadata = Metadata {
        icc: None,
        exif: None,
        xmp,
    };
    Ok((samples, 8, metadata, None))
}

pub(crate) fn preview(
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    let svg = Svg::parse(data).map_err(failure)?;
    let (width, height) = intrinsic(&svg)?;
    // Within the preview size and the pixel limit.
    let area = f64::from(width) * f64::from(height);
    let fitting = (limits.max_pixels as f64 / area).sqrt();
    let scale = (f64::from(PREVIEW_SIDE) / f64::from(width.max(height)))
        .min(fitting)
        .min(1.);
    let side = |value: u32| ((f64::from(value) * scale).floor() as u32).max(1);
    let view = View {
        width: side(width),
        height: side(height),
        crop: None,
    };
    Ok(Preview {
        samples: draw(&svg, view, limits, cancel)?,
        icc: None,
        orientation: None,
    })
}

/// What the Inspect report says about the file.
pub(crate) fn details(data: &[u8], found: &mut Found) -> Option<()> {
    let svg = Svg::parse(data).ok()?;
    found.size = intrinsic(&svg).ok();
    found.method = svg.gzipped().then(|| Text::Raw("Deflate".into()));
    found.lossless = Some(true);
    for (name, value) in svg.titles().ok()? {
        found.text(name, value.as_bytes());
    }
    found.xmp.extend(svg.xmp().ok()?);
    for range in svg.metadata_ranges().ok()? {
        if !svg.gzipped() {
            found.part("Metadata", range.start, range.len());
        }
    }
    Some(())
}

/// Embedded pictures stay as they are, so one that may name a location refuses
/// a request to remove it.
fn refuse_located_pictures(svg: &Svg) -> Result<(), Failure> {
    for embedded in svg.embedded_pictures().map_err(failure)? {
        let clear = embedded.bytes.as_ref().is_some_and(|bytes| {
            match sniff_format(bytes) {
                ImageFormat::Svg => false,
                // Only a font is known to hold no location without being read.
                ImageFormat::Unknown => ["font/", "application/font", "application/x-font"]
                    .iter()
                    .any(|kind| embedded.media_type.starts_with(kind)),
                _ => matches!(crate::location::remove(bytes), Ok(None)),
            }
        });
        if !clear {
            return Err((
                ReasonCode::UnsupportedMetadataLayout,
                "an embedded picture may name a location, and it cannot be edited".into(),
            ));
        }
    }
    Ok(())
}

/// `data` without its location, or `None` when it names none.
pub(crate) fn remove_location(
    data: &[u8],
    edit: MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Failure> {
    let unsafe_layout = |detail: &str| {
        (
            ReasonCode::UnsupportedMetadataLayout,
            format!("location cannot be removed: {detail}"),
        )
    };
    let svg = Svg::parse(data).map_err(failure)?;
    refuse_located_pictures(&svg)?;
    let mut text = svg.text().as_bytes().to_vec();
    let mut changed = false;
    for range in svg.metadata_ranges().map_err(failure)? {
        let block = text
            .get_mut(range)
            .ok_or_else(|| unsafe_layout("metadata out of range"))?;
        changed |= edit(Block::Xmp, block).map_err(unsafe_layout)?;
    }
    if !changed {
        return Ok(None);
    }
    let text = String::from_utf8(text).map_err(|_| unsafe_layout("metadata encoding"))?;
    svg.store(&text).map(Some).map_err(failure)
}

/// Optimize a file that `inspection` describes.
pub(crate) fn optimize(
    data: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    inspection: &Inspection,
    _copy: &CopyOptimization<'_>,
) -> OptimizeOutcome {
    if let Some(reason) = inspection.capability.reason {
        return skip(
            reason,
            inspection.capability.detail.clone().unwrap_or_default(),
            Vec::new(),
        );
    }
    let failed = |error| {
        let (reason, detail) = failure(error);
        skip(reason, detail, Vec::new())
    };
    let svg = match Svg::parse(data) {
        Ok(svg) => svg,
        Err(error) => return failed(error),
    };
    // A browser applies style sheets that are never loaded here, so nothing
    // tells which spelling or element they rely on.
    if svg.facts().external_style {
        return skip(
            ReasonCode::ExternalReference,
            "an outside style sheet may depend on any detail of the document",
            Vec::new(),
        );
    }
    if svg.facts().positional_style {
        return skip(
            ReasonCode::UnsupportedOperation,
            "the style sheet depends on where elements sit",
            Vec::new(),
        );
    }
    // Removing metadata must not leave a location behind in a picture.
    if policy.strip_metadata
        && let Err((reason, detail)) = refuse_located_pictures(&svg)
    {
        return skip(reason, detail, Vec::new());
    }
    // Rounded first where that is safe; the exact result is the fallback.
    let round = policy.profile != Profile::Lossless && svg.rounding_allowed();
    let mut levels = if round {
        vec![true, false]
    } else {
        vec![false]
    };
    loop {
        if cancel.load(Ordering::Relaxed) {
            return skip(ReasonCode::Cancelled, "cancelled", Vec::new());
        }
        let level = levels.remove(0);
        let bytes = match svg
            .optimize(level, policy.strip_metadata)
            .and_then(|text| svg.store(&text))
        {
            Ok(bytes) => bytes,
            Err(error) => return failed(error),
        };
        let outcome = lossless::accept(data, bytes, data.len() as u64, None, policy, cancel);
        let not_the_same = matches!(
            &outcome,
            OptimizeOutcome::Skipped(skipped) if matches!(
                skipped.reason,
                ReasonCode::QualityThresholdNotMet | ReasonCode::DecodeFailed
            )
        );
        if levels.is_empty() || !not_the_same {
            return outcome;
        }
    }
}

/// Validate `candidate` against `original`, both already accepted by
/// inspection. The caller adds the minimum-savings check.
pub(crate) fn checks(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    checks: &mut Checks,
    cancel: &AtomicBool,
) {
    let mut fail = |id, (reason, detail): Failure| {
        checks.push((check(id, CheckStatus::Failed, Some(detail)), reason));
    };
    // The candidate is compared with what was meant to be kept.
    let original = if policy.strip_location {
        match crate::location::remove(original) {
            Ok(Some(cleaned)) => Cow::Owned(cleaned),
            Ok(None) => Cow::Borrowed(original),
            Err(error) => return fail("location_removed", error),
        }
    } else {
        Cow::Borrowed(original)
    };
    let (source, copy) = match (Svg::parse(&original), Svg::parse(candidate)) {
        (Ok(source), Ok(copy)) => (source, copy),
        (Err(error), _) | (_, Err(error)) => return fail("decode", failure(error)),
    };
    let verdict = source.verify(
        &copy,
        policy.profile != Profile::Lossless,
        policy.strip_metadata,
        policy.limits.memory_budget_bytes,
        policy.limits.max_pixels,
        cancel,
    );
    let verdict = match verdict {
        Ok(verdict) => verdict,
        // A difference, as opposed to a file that cannot be read.
        Err(Error::Decode(detail)) => {
            return fail(
                "svg_structure",
                (ReasonCode::QualityThresholdNotMet, detail),
            );
        }
        Err(error) => return fail("svg_structure", failure(error)),
    };
    let numbers = if verdict.numbers_rounded {
        "numbers rounded to within 1/20 pixel of a 4096 pixel rendering"
    } else {
        "every value unchanged"
    };
    checks.push((
        check("svg_structure", CheckStatus::Passed, Some(numbers.into())),
        ReasonCode::QualityThresholdNotMet,
    ));
    // Interfaces must not call such a copy lossless.
    if verdict.numbers_rounded {
        checks.push((
            check(SVG_NUMBERS_ROUNDED, CheckStatus::Passed, None),
            ReasonCode::QualityThresholdNotMet,
        ));
    }
    let (status, detail) = match verdict.drawn {
        Ok(identical) => {
            out.pixel_exact = Some(identical);
            let detail = if identical {
                "identical pixels at both sizes".to_string()
            } else {
                "only edge pixels differ, within the renderer's own noise".to_string()
            };
            (CheckStatus::Passed, detail)
        }
        // Rounded numbers are only accepted when they were seen.
        Err(why) if verdict.numbers_rounded => (CheckStatus::Failed, why),
        Err(why) => (CheckStatus::NotApplicable, format!("not drawn: {why}")),
    };
    checks.push((
        check("svg_render", status, Some(detail)),
        ReasonCode::QualityThresholdNotMet,
    ));
}
