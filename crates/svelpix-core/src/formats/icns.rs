//! macOS icons: lossless optimization, validation and previews of `.icns`
//! files, and writing a new one from one picture (ADR 0023 and 0025).
//!
//! Only PNG entries are ever rewritten. Every other entry is copied byte for
//! byte, and JPEG 2000 and old-format pictures are never decoded.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::icns::{self, Icon};
use svelpix_codecs::lossless::{Error, MetadataEdit};
use svelpix_codecs::resize::Samples;

use super::{Decoded, Failure, Preview};
use crate::details::Found;
use crate::inspect::{Capability, ImageFormat, Inspection};
use crate::optimize::{CheckStatus, CopyOptimization, OptimizeOutcome, check, lossless, skip};
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;
use crate::validate::{Checks, ValidationOutcome};

pub(crate) const SUPPORTS_OPTIMIZATION: bool = true;

const FORMAT: ImageFormat = ImageFormat::Icns;
const MAX_METADATA: u64 = 256 << 10;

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

/// The size of the largest PNG picture. An icon without one is still copied
/// and checked, but has no size to report.
fn largest_size(icon: &Icon<'_>) -> Option<(u32, u32)> {
    icon.largest().map(|png| (png.width, png.height))
}

fn checked_icon<'a>(data: &'a [u8], limits: &ResourceLimits) -> Result<Icon<'a>, Failure> {
    let limit = || {
        failure(Error::Resource(
            "ICNS size or working memory exceeds limits",
        ))
    };
    let bytes = data.len() as u64;
    if bytes > limits.max_file_bytes || bytes > limits.memory_budget_bytes {
        return Err(limit());
    }
    let icon = Icon::parse(data).map_err(failure)?;
    if let Some((width, height)) = largest_size(&icon)
        && (u64::from(width) * u64::from(height) > limits.max_pixels
            || Inspection::raster_memory(FORMAT, width, height, bytes) > limits.memory_budget_bytes)
    {
        return Err(limit());
    }
    Ok(icon)
}

pub(crate) fn inspect(data: &[u8], policy: &OptimizationPolicy) -> Inspection {
    match checked_icon(data, &policy.limits) {
        Ok(icon) => {
            let reason = (!policy.unsigned_copies && icon.has_credentials())
                .then_some(ReasonCode::ContentCredentials);
            Inspection {
                format: FORMAT,
                file_bytes: data.len() as u64,
                jpeg: None,
                dimensions: largest_size(&icon),
                hdr_detected: false,
                motion_detected: false,
                capability: Capability {
                    inspect: true,
                    optimize_same_format: reason.is_none(),
                    reason,
                    detail: reason.map(|_| {
                        "recompression invalidates the credential of an icon picture".into()
                    }),
                },
            }
        }
        Err((reason, detail)) => {
            let mut inspection = Inspection::unsupported(FORMAT, data.len(), reason, detail);
            inspection.hdr_detected = reason == ReasonCode::UnsupportedHdrVariant;
            inspection
        }
    }
}

pub(crate) fn dimensions(data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    let icon = Icon::parse(data).map_err(failure)?;
    let (width, height) = largest_size(&icon).ok_or_else(no_picture)?;
    Ok((width, height, None))
}

fn no_picture() -> Failure {
    (
        ReasonCode::UnsupportedOperation,
        "this icon has only JPEG 2000 or old-format pictures, which cannot be shown".into(),
    )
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

/// Write the entries of each square and verify that they decode to its pixels.
pub(crate) fn write(
    squares: &[Samples],
    policy: &OptimizationPolicy,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, Failure> {
    cancelled(cancel).map_err(failure)?;
    let bytes = icns::encode(squares, policy.codecs.png_level).map_err(failure)?;
    cancelled(cancel).map_err(failure)?;
    let written = icns::decode(&bytes, budget).map_err(failure)?;
    let exact = written.iter().all(|(_, picture)| squares.contains(picture));
    let complete = squares
        .iter()
        .all(|square| written.iter().any(|(_, picture)| picture == square));
    if !exact || !complete {
        return Err((
            ReasonCode::QualityThresholdNotMet,
            "ICNS entry differs from its resized pixels".into(),
        ));
    }
    Ok(bytes)
}

/// The largest PNG picture of an icon.
pub(crate) fn preview(
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    cancelled(cancel).map_err(failure)?;
    let png = checked_icon(data, limits)?
        .largest()
        .ok_or_else(no_picture)?;
    let (samples, _) = png.samples(limits.memory_budget_bytes).map_err(failure)?;
    Ok(Preview {
        samples,
        icc: png
            .conversion_metadata(true, MAX_METADATA)
            .map_err(failure)?
            .icc,
        orientation: png.exif().and_then(svelpix_container::exif::orientation),
    })
}

pub(crate) fn details(data: &[u8], found: &mut Found) -> Option<()> {
    let icon = Icon::parse(data).ok()?;
    found.size = largest_size(&icon);
    // Masks, names and the table of contents are not pictures of their own.
    let pictures = icon.entries().iter().filter(|entry| {
        !matches!(
            &entry.kind,
            b"TOC " | b"info" | b"name" | b"icnV" | b"s8mk" | b"l8mk" | b"h8mk" | b"t8mk"
        )
    });
    found.frames = Some(pictures.count() as u32);
    // PNG and the old codings are lossless; a JPEG 2000 picture may not be, and
    // it is not decoded to find out.
    let jpeg_2000 = icon.entries().iter().any(|entry| {
        entry.data.starts_with(b"\0\0\0\x0cjP  ") || entry.data.starts_with(b"\xff\x4f\xff\x51")
    });
    found.lossless = (!jpeg_2000).then_some(true);
    Some(())
}

/// `entries` with `changed` PNG data in place of theirs.
fn repack<'a>(
    icon: &Icon<'a>,
    mut changed: impl FnMut(&svelpix_codecs::lossless::icns::Entry<'a>) -> Result<Cow<'a, [u8]>, Error>,
) -> Result<Vec<u8>, Error> {
    let mut entries = Vec::with_capacity(icon.entries().len());
    for entry in icon.entries() {
        entries.push((entry.kind, changed(entry)?));
    }
    icns::pack(&entries)
}

pub(crate) fn remove_location(
    data: &[u8],
    edit: MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Failure> {
    let icon = Icon::parse(data).map_err(failure)?;
    icon.check_copied_location(edit).map_err(failure)?;
    let mut changed = false;
    let bytes = repack(&icon, |entry| {
        if let Some(png) = entry.picture
            && let Some(bytes) = png.edit_icon_location(edit)?
        {
            changed = true;
            return Ok(Cow::Owned(bytes));
        }
        Ok(Cow::Borrowed(entry.data))
    })
    .map_err(failure)?;
    Ok(changed.then_some(bytes))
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
        // Icons often hold one PNG under two types; compress it once.
        let mut done: Vec<(&[u8], Cow<'_, [u8]>)> = Vec::new();
        repack(&icon, |entry| {
            cancelled(cancel)?;
            let Some(png) = entry.picture else {
                return Ok(Cow::Borrowed(entry.data));
            };
            if let Some((_, bytes)) = done.iter().find(|(source, _)| *source == entry.data) {
                return Ok(bytes.clone());
            }
            // Check the complete pixel stream before handing PNG to oxipng.
            png.samples(budget)?;
            let rebuilt = png.optimize_with_level(rewrite, level, None)?;
            // Removing metadata or a credential has to happen even when it
            // saves nothing.
            let bytes =
                if rewrite.is_some() || png.has_credentials() || rebuilt.len() < entry.data.len() {
                    Cow::Owned(rebuilt)
                } else {
                    Cow::Borrowed(entry.data)
                };
            done.push((entry.data, bytes.clone()));
            Ok(bytes)
        })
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
                "ICNS candidate still names a location".into(),
            ));
        }
        crate::location::remove(original)?
    } else {
        None
    };
    let original = checked_icon(cleaned.as_deref().unwrap_or(original), &policy.limits)?;
    let output = checked_icon(candidate, &policy.limits)?;
    let layout = || {
        (
            ReasonCode::MetadataIntegrityFailed,
            "ICNS entry layout changed".into(),
        )
    };
    // The header and table of contents must be exactly what the entries give.
    let repacked = repack(&output, |entry| Ok(Cow::Borrowed(entry.data))).map_err(failure)?;
    if repacked != candidate || original.entries().len() != output.entries().len() {
        return Err(layout());
    }
    let budget = policy.limits.memory_budget_bytes;
    let rewrite = lossless::exif_rewrite(policy.strip_metadata);
    for (a, b) in original.entries().iter().zip(output.entries()) {
        cancelled(cancel).map_err(failure)?;
        if a.kind != b.kind {
            return Err(layout());
        }
        match (a.picture, b.picture) {
            (Some(a), Some(b)) => {
                if !a.retained_chunks_equal(b, rewrite, None) {
                    return Err(layout());
                }
                if a.samples(budget).map_err(failure)? != b.samples(budget).map_err(failure)? {
                    return Err((
                        ReasonCode::QualityThresholdNotMet,
                        "ICNS entry pixels changed".into(),
                    ));
                }
            }
            (None, None) if a.kind == icns::TOC || a.data == b.data => {}
            _ => return Err(layout()),
        }
    }
    Ok(())
}
