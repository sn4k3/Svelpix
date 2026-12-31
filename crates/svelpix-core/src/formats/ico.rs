//! ICO: optimize the pictures inside, and make an icon from an image.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::Samples;
use svelpix_codecs::lossless::{Metadata, MetadataEdit};

use super::{Decoded, Failure, Preview, not_enabled};
use crate::details::Found;
use crate::export::{ExportGeometry, ExportOptions, Exported};
use crate::inspect::{ImageFormat, Inspection};
use crate::optimize::{CheckStatus, CopyOptimization, OptimizeOutcome, check, skip};
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;
use crate::validate::{Checks, ValidationOutcome};

/// Whether optimizing and validating ICO is implemented.
pub(crate) const SUPPORTS_OPTIMIZATION: bool = false;

/// Whether conversion to ICO is implemented.
pub(crate) const CAN_CREATE: bool = false;

/// Working memory of one file; `base` is the estimate of a lossless job.
pub(crate) fn raster_memory(base: u64, _pixels: u64, _bytes: u64) -> u64 {
    base
}

/// The capability decision. `dimensions` is the size of the largest entry.
pub(crate) fn inspect(data: &[u8], _policy: &OptimizationPolicy) -> Inspection {
    let (reason, detail) = not_enabled(ImageFormat::Ico);
    Inspection::unsupported(ImageFormat::Ico, data.len(), reason, detail)
}

/// Size of the largest entry.
pub(crate) fn dimensions(_data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    Err(not_enabled(ImageFormat::Ico))
}

/// An icon as a conversion source.
pub(crate) fn decode_source(
    _data: &[u8],
    _strip: bool,
    _budget: u64,
    _cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    Err(not_enabled(ImageFormat::Ico))
}

/// What a conversion hands to the icon writer, after its source checks
/// (transparency, HDR, motion, animation) passed.
#[allow(dead_code, reason = "read by the icon writer")]
pub(crate) struct Input {
    pub source_format: ImageFormat,
    pub original_bytes: u64,
    /// The decoded source as stored: not cropped, resampled or turned yet.
    pub samples: Samples,
    pub depth: u32,
    /// As decoded: EXIF without its prefix, its orientation tag unchanged.
    pub metadata: Metadata,
    pub orientation: Option<u16>,
    /// Crop and size the export rules give, in stored pixels. Never larger
    /// than the source.
    pub geometry: ExportGeometry,
}

/// Write an icon copy of `input`.
pub(crate) fn encode(
    _input: Input,
    _options: &ExportOptions,
    _policy: &OptimizationPolicy,
    _cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    Err((
        ReasonCode::UnsupportedOperation,
        "conversion to ICO is not available in this release".into(),
    ))
}

pub(crate) fn preview(
    _data: &[u8],
    _limits: &ResourceLimits,
    _cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    Err(not_enabled(ImageFormat::Ico))
}

/// What the Inspect report says about the file.
pub(crate) fn details(_data: &[u8], _found: &mut Found) -> Option<()> {
    None
}

/// `data` without its location, or `None` when it names none.
pub(crate) fn remove_location(
    _data: &[u8],
    _edit: MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Failure> {
    Err(not_enabled(ImageFormat::Ico))
}

/// Optimize a file that `inspection` describes.
pub(crate) fn optimize(
    _data: &[u8],
    _policy: &OptimizationPolicy,
    _cancel: &AtomicBool,
    inspection: &Inspection,
    _copy: &CopyOptimization<'_>,
) -> OptimizeOutcome {
    let (reason, detail) = not_enabled(ImageFormat::Ico);
    skip(
        inspection.capability.reason.unwrap_or(reason),
        detail,
        Vec::new(),
    )
}

/// Validate `candidate` against `original`, both already accepted by
/// inspection. The caller adds the minimum-savings check.
pub(crate) fn checks(
    _original: &[u8],
    _candidate: &[u8],
    _policy: &OptimizationPolicy,
    _out: &mut ValidationOutcome,
    checks: &mut Checks,
    _cancel: &AtomicBool,
) {
    let (reason, detail) = not_enabled(ImageFormat::Ico);
    checks.push((check("decode", CheckStatus::Failed, Some(detail)), reason));
}
