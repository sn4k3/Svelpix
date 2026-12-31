//! ICO optimization, validation, previews and multi-size conversion output.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::ico::{Icon, Picture};
use svelpix_codecs::lossless::{Error, Metadata, MetadataEdit, ico};
use svelpix_codecs::resize::{Samples, fit_within, resize_samples};

use super::{Decoded, Failure, Preview};
use crate::details::Found;
use crate::export::{
    ExportFormat, ExportGeometry, ExportOptions, Exported, conversion::orient, raster,
};
use crate::inspect::{Capability, ImageFormat, Inspection};
use crate::optimize::{
    CheckStatus, CopyOptimization, OptimizeOutcome, ValidationReport, check, lossless, skip,
};
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;
use crate::validate::{Checks, ValidationOutcome};

pub(crate) const SUPPORTS_OPTIMIZATION: bool = true;
pub(crate) const CAN_CREATE: bool = true;

const FORMAT: ImageFormat = ImageFormat::Ico;
const MAX_METADATA: u64 = 256 << 10;

/// Entries are decoded in pairs. Repacking and the compressor also need
/// copies of the input, plus working space proportional to the largest entry.
pub(crate) fn raster_memory(base: u64, pixels: u64, bytes: u64) -> u64 {
    base.saturating_add(pixels.saturating_mul(72))
        .saturating_add(bytes.saturating_mul(4))
}

fn failure(error: Error) -> Failure {
    let reason = match error {
        Error::Unsupported("animated PNG") => ReasonCode::MultipleImagesUnsupported,
        _ => lossless::reason(&error),
    };
    (reason, error.to_string())
}

fn cancelled(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn checked_icon<'a>(data: &'a [u8], limits: &ResourceLimits) -> Result<Icon<'a>, Failure> {
    let limit = || failure(Error::Resource("ICO size or working memory exceeds limits"));
    let bytes = data.len() as u64;
    if bytes > limits.max_file_bytes || bytes > limits.memory_budget_bytes {
        return Err(limit());
    }
    let icon = Icon::parse(data).map_err(failure)?;
    let (width, height) = icon.largest().picture.dimensions();
    if u64::from(width) * u64::from(height) > limits.max_pixels
        || Inspection::raster_memory(FORMAT, width, height, bytes) > limits.memory_budget_bytes
    {
        return Err(limit());
    }
    Ok(icon)
}

pub(crate) fn inspect(data: &[u8], policy: &OptimizationPolicy) -> Inspection {
    match checked_icon(data, &policy.limits) {
        Ok(icon) => Inspection {
            format: FORMAT,
            file_bytes: data.len() as u64,
            jpeg: None,
            dimensions: Some(icon.largest().picture.dimensions()),
            hdr_detected: false,
            motion_detected: false,
            capability: Capability {
                inspect: true,
                optimize_same_format: true,
                reason: None,
                detail: None,
            },
        },
        Err((reason, detail)) => {
            let mut inspection = Inspection::unsupported(FORMAT, data.len(), reason, detail);
            inspection.hdr_detected = reason == ReasonCode::UnsupportedHdrVariant;
            inspection
        }
    }
}

pub(crate) fn dimensions(data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    let (width, height) = Icon::parse(data)
        .map_err(failure)?
        .largest()
        .picture
        .dimensions();
    Ok((width, height, None))
}

pub(crate) fn decode_source(
    _data: &[u8],
    _strip: bool,
    _budget: u64,
    _cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    Err((
        ReasonCode::MultipleImagesUnsupported,
        "an icon's entries cannot be converted as one picture".into(),
    ))
}

/// Source after the generic conversion checks, before crop, resize and orientation.
pub(crate) struct Input {
    pub source_format: ImageFormat,
    pub original_bytes: u64,
    pub samples: Samples,
    pub depth: u32,
    pub metadata: Metadata,
    pub orientation: Option<u16>,
    pub geometry: ExportGeometry,
}

pub(crate) fn encode(
    input: Input,
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let Input {
        source_format,
        original_bytes,
        mut samples,
        depth,
        metadata,
        orientation,
        geometry,
    } = input;
    let source_width = samples.width as u16;
    let source_height = samples.height as u16;
    if !policy.strip_metadata && (metadata.exif.is_some() || metadata.xmp.is_some()) {
        return Err(failure(Error::Layout(
            "ICO cannot carry EXIF or XMP; remove metadata to convert",
        )));
    }
    let long_side = geometry.width.max(geometry.height);
    let sizes: Vec<u16> = [256, 128, 64, 48, 32, 24, 16]
        .into_iter()
        .filter(|&size| size <= long_side)
        .collect();
    let Some(&size) = sizes.first() else {
        return Err(failure(Error::Unsupported(
            "ICO requires a long side of at least 16 pixels",
        )));
    };
    let budget = policy.limits.memory_budget_bytes;
    // Resampling uses source-sized working buffers, even for the smallest icon.
    let working =
        Inspection::raster_memory(source_format, samples.width, samples.height, original_bytes)
            .saturating_add(u64::from(samples.width) * u64::from(samples.height) * 32)
            .saturating_add(16 << 20);
    if working > budget || u64::from(size).pow(2) > policy.limits.max_pixels {
        return Err(failure(Error::Resource(
            "ICO creation exceeds resource limits",
        )));
    }
    cancelled(cancel).map_err(failure)?;
    let profile = raster::profile(metadata.icc.as_deref())?;
    if let Some(profile) = &profile {
        ico::render_srgb(&mut samples, profile).map_err(failure)?;
    }

    let mut entries = Vec::with_capacity(sizes.len());
    let mut reference = Vec::with_capacity(sizes.len());
    for edge in sizes {
        cancelled(cancel).map_err(failure)?;
        let (width, height) = fit_within(
            geometry.width,
            geometry.height,
            u32::from(edge),
            u32::from(edge),
        );
        let mut resized =
            resize_samples(&samples, geometry.crop, u32::from(width), u32::from(height))
                .map_err(raster::codec)?;
        if let Some(orientation @ 2..=8) = orientation {
            resized = orient(resized, orientation);
        }
        if let Some(background) = options.background.filter(|_| resized.alpha) {
            resized = svelpix_codecs::color::composite_srgb(resized, background, None)
                .map_err(raster::codec)?;
        }
        let square = padded(resized, u32::from(edge));
        let bytes = if edge == 256 {
            ico::encode_png(&square, policy.codecs.png_level, [0; 9])
        } else {
            ico::encode_dib(&square)
        }
        .map_err(failure)?;
        let dim = edge as u8; // Zero represents 256 in the directory.
        entries.push(([dim, dim, 0, 0, 1, 0, 32, 0], Cow::Owned(bytes)));
        reference.push(square);
    }
    let bytes = ico::pack(&entries).map_err(failure)?;
    let output = Icon::parse(&bytes).map_err(failure)?;
    if output.entries().len() != reference.len() {
        return Err(failure(Error::Encode(
            "ICO output entry count changed".into(),
        )));
    }
    for (entry, expected) in output.entries().iter().zip(reference) {
        cancelled(cancel).map_err(failure)?;
        let back = entry.picture.samples(budget).map_err(failure)?;
        if back != expected {
            return Err((
                ReasonCode::QualityThresholdNotMet,
                "ICO entry differs from its resized pixels".into(),
            ));
        }
    }
    let mut checks = vec![
        check("container_reparse", CheckStatus::Passed, Some("ico".into())),
        check(
            "resize",
            CheckStatus::Passed,
            Some(format!(
                "{source_width}x{source_height} -> {size}x{size}; never upscaled"
            )),
        ),
        check("full_resolution_decode", CheckStatus::Passed, None),
        check(
            "decoded_pixels_exact",
            CheckStatus::Passed,
            (depth > 8).then(|| "ICO stores 8-bit channels".into()),
        ),
    ];
    if profile.is_some() {
        checks.push(check(
            "color_profile_converted",
            CheckStatus::Passed,
            Some("source profile rendered to sRGB".into()),
        ));
    }
    Ok(Exported {
        output_bytes: bytes.len() as u64,
        bytes,
        original_bytes,
        source_width,
        source_height,
        width: size,
        height: size,
        quality: 100,
        score: 100.0,
        candidates_evaluated: 1,
        validation: ValidationReport { checks },
        format: Some(ExportFormat::Ico),
    })
}

fn padded(source: Samples, edge: u32) -> Samples {
    let mut square = Samples {
        width: edge,
        height: edge,
        channels: 4,
        alpha: true,
        data: vec![0; (edge * edge * 4) as usize],
    };
    let left = (edge - source.width) / 2;
    let top = (edge - source.height) / 2;
    for (y, row) in source
        .data
        .chunks_exact((source.width as usize) * source.channels)
        .enumerate()
    {
        let start = ((top as usize + y) * edge as usize + left as usize) * 4;
        let end = start + source.width as usize * 4;
        for (out, pixel) in square.data[start..end]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.chunks_exact(source.channels))
        {
            let rgb = if source.channels <= 2 {
                [pixel[0]; 3]
            } else {
                [pixel[0], pixel[1], pixel[2]]
            };
            let alpha = if source.alpha {
                pixel[source.channels - 1]
            } else {
                u16::MAX
            };
            *out = [rgb[0], rgb[1], rgb[2], alpha];
        }
    }
    square.quantize(8);
    square
}

pub(crate) fn preview(
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    cancelled(cancel).map_err(failure)?;
    let picture = checked_icon(data, limits)?.largest().picture;
    let budget = limits.memory_budget_bytes;
    let samples = picture.samples(budget).map_err(failure)?;
    let (icc, orientation) = match picture {
        Picture::Png(png) => (
            png.conversion_metadata(true, MAX_METADATA)
                .map_err(failure)?
                .icc,
            png.exif().and_then(svelpix_container::exif::orientation),
        ),
        Picture::Dib(_) => (None, None),
    };
    Ok(Preview {
        samples,
        icc,
        orientation,
    })
}

pub(crate) fn details(data: &[u8], found: &mut Found) -> Option<()> {
    let icon = Icon::parse(data).ok()?;
    found.size = Some(icon.largest().picture.dimensions());
    found.frames = Some(icon.entries().len() as u32);
    let area = |(width, height): (u32, u32)| u64::from(width) * u64::from(height);
    let pixels = icon
        .entries()
        .iter()
        .map(|entry| area(entry.picture.dimensions()))
        .sum();
    found.totals = Some((pixels, None));
    found.lossless = Some(true);
    Some(())
}

pub(crate) fn remove_location(
    data: &[u8],
    edit: MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Failure> {
    let icon = Icon::parse(data).map_err(failure)?;
    let mut changed = false;
    let mut total_bytes = 6 + 16 * icon.entries().len();
    let mut entries = Vec::with_capacity(icon.entries().len());
    for entry in icon.entries() {
        let mut payload = Cow::Borrowed(entry.data);
        if let Picture::Png(png) = entry.picture
            && let Some(bytes) = png.edit_icon_location(edit).map_err(failure)?
        {
            changed = true;
            payload = Cow::Owned(bytes);
        }
        total_bytes += payload.len();
        if total_bytes > (32 << 20) {
            return Err(failure(Error::Resource("edited ICO file exceeds 32 MiB")));
        }
        entries.push((entry.fields, payload));
    }
    changed
        .then(|| ico::pack(&entries))
        .transpose()
        .map_err(failure)
}

pub(crate) fn optimize(
    data: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    inspection: &Inspection,
    copy: &CopyOptimization<'_>,
) -> OptimizeOutcome {
    if let Some(reason) = inspection.capability.reason {
        return skip(
            reason,
            inspection.capability.detail.clone().unwrap_or_default(),
            Vec::new(),
        );
    }
    let budget = policy.limits.memory_budget_bytes;
    let rewrite = lossless::exif_rewrite(policy.strip_metadata);
    let level = policy.codecs.png_level.min(3);
    let reencode = || {
        let icon = Icon::parse(data)?;
        let mut entries = Vec::with_capacity(icon.entries().len());
        for entry in icon.entries() {
            cancelled(cancel)?;
            // Check the complete pixel stream before handing PNG to oxipng.
            let samples = entry.picture.samples(budget)?;
            let rebuilt = match entry.picture {
                Picture::Png(png) => Some(png.optimize_with_level(rewrite, level, None)?),
                Picture::Dib(dib) => dib
                    .png_density()
                    .map(|density| ico::encode_png(&samples, level, density))
                    .transpose()?,
            };
            // A DIB promotion is optional when it would grow the entry.
            let rebuilt = rebuilt.filter(|bytes| {
                !matches!(entry.picture, Picture::Dib(_)) || bytes.len() < entry.data.len()
            });
            entries.push((
                entry.fields,
                rebuilt.map_or(Cow::Borrowed(entry.data), Cow::Owned),
            ));
        }
        ico::pack(&entries)
    };
    match reencode() {
        Ok(bytes) => lossless::accept(data, bytes, copy.original_bytes(), None, policy, cancel),
        Err(error) => {
            let (reason, detail) = failure(error);
            skip(reason, detail, Vec::new())
        }
    }
}

pub(crate) fn checks(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    checks: &mut Checks,
    cancel: &AtomicBool,
) {
    match compare(original, candidate, policy, cancel) {
        Ok(()) => {
            out.pixel_exact = Some(true);
            let status = CheckStatus::Passed;
            checks.push((
                check("decoded_pixels_exact", status, None),
                ReasonCode::QualityThresholdNotMet,
            ));
            checks.push((
                check("metadata_carried", status, None),
                ReasonCode::MetadataIntegrityFailed,
            ));
        }
        Err((reason, detail)) => {
            if reason == ReasonCode::QualityThresholdNotMet {
                out.pixel_exact = Some(false);
            }
            let id = match reason {
                ReasonCode::QualityThresholdNotMet => "decoded_pixels_exact",
                ReasonCode::MetadataIntegrityFailed => "metadata_carried",
                _ => "decode",
            };
            checks.push((check(id, CheckStatus::Failed, Some(detail)), reason));
        }
    }
}

fn compare(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let cleaned = if policy.strip_location {
        if crate::location::remove(candidate)?.is_some() {
            return Err((
                ReasonCode::MetadataIntegrityFailed,
                "ICO candidate still names a location".into(),
            ));
        }
        crate::location::remove(original)?
    } else {
        None
    };
    let original = checked_icon(cleaned.as_deref().unwrap_or(original), &policy.limits)?;
    let candidate = checked_icon(candidate, &policy.limits)?;
    let layout = || {
        (
            ReasonCode::MetadataIntegrityFailed,
            "ICO directory or entry layout changed".into(),
        )
    };
    if original.entries().len() != candidate.entries().len() {
        return Err(layout());
    }
    let budget = policy.limits.memory_budget_bytes;
    let rewrite = lossless::exif_rewrite(policy.strip_metadata);
    for (a, b) in original.entries().iter().zip(candidate.entries()) {
        cancelled(cancel).map_err(failure)?;
        if a.fields != b.fields {
            return Err(layout());
        }
        let same_layout = match (a.picture, b.picture) {
            (Picture::Png(a), Picture::Png(b)) => a.retained_chunks_equal(b, rewrite, None),
            (Picture::Dib(_), Picture::Dib(_)) => a.data == b.data,
            (Picture::Dib(a), Picture::Png(b)) => a.permits_png(b),
            _ => false,
        };
        if !same_layout {
            return Err(layout());
        }
        let a = a.picture.samples(budget).map_err(failure)?;
        let b = b.picture.samples(budget).map_err(failure)?;
        if a != b {
            return Err((
                ReasonCode::QualityThresholdNotMet,
                "ICO entry pixels changed".into(),
            ));
        }
    }
    Ok(())
}
