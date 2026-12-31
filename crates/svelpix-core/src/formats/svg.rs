//! SVG and SVGZ: optimize, and convert to a raster at a chosen size.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::MetadataEdit;

use super::{Decoded, Failure, Preview, not_enabled};
use crate::details::Found;
use crate::export::{ExportGeometry, ExportOptions, plan_geometry};
use crate::inspect::{ImageFormat, Inspection};
use crate::optimize::{CheckStatus, CopyOptimization, OptimizeOutcome, check, skip};
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::validate::{Checks, ValidationOutcome};

/// Whether optimizing and validating SVG is implemented.
pub(crate) const SUPPORTS_OPTIMIZATION: bool = false;

/// Working memory of one file; `base` is the estimate of a lossless job.
pub(crate) fn raster_memory(base: u64, _pixels: u64, _bytes: u64) -> u64 {
    base
}

/// The capability decision. `dimensions` is the intrinsic size, when the
/// document has one.
pub(crate) fn inspect(data: &[u8], _policy: &OptimizationPolicy) -> Inspection {
    let (reason, detail) = not_enabled(ImageFormat::Svg);
    Inspection::unsupported(ImageFormat::Svg, data.len(), reason, detail)
}

/// Intrinsic size in pixels. A document without one cannot be converted.
pub(crate) fn dimensions(_data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    Err(not_enabled(ImageFormat::Svg))
}

/// The size to render a `width`×`height` document at, and the part of it to
/// show. A vector may be enlarged by the size rules, unlike a raster.
pub(crate) fn plan(width: u16, height: u16, options: &ExportOptions) -> ExportGeometry {
    plan_geometry(width, height, None, options)
}

/// Render the document: `geometry` shows its crop at its size; `None` renders
/// the whole document at its intrinsic size. The orientation is always
/// `None`.
pub(crate) fn decode_source(
    _data: &[u8],
    _geometry: Option<&ExportGeometry>,
    _strip: bool,
    _budget: u64,
    _cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    Err(not_enabled(ImageFormat::Svg))
}

pub(crate) fn preview(
    _data: &[u8],
    _limits: &ResourceLimits,
    _cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    Err(not_enabled(ImageFormat::Svg))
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
    Err(not_enabled(ImageFormat::Svg))
}

/// Optimize a file that `inspection` describes.
pub(crate) fn optimize(
    _data: &[u8],
    _policy: &OptimizationPolicy,
    _cancel: &AtomicBool,
    inspection: &Inspection,
    _copy: &CopyOptimization<'_>,
) -> OptimizeOutcome {
    let (reason, detail) = not_enabled(ImageFormat::Svg);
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
    let (reason, detail) = not_enabled(ImageFormat::Svg);
    checks.push((check("decode", CheckStatus::Failed, Some(detail)), reason));
}
