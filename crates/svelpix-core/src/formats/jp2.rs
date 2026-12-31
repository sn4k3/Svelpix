//! JPEG 2000 (JP2 and raw codestreams): a conversion source only.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::MetadataEdit;

use super::{Decoded, Failure, Preview, not_enabled};
use crate::details::Found;
use crate::inspect::{ImageFormat, Inspection};
use crate::policy::{OptimizationPolicy, ResourceLimits};

/// Whether reading JPEG 2000 is implemented.
pub(crate) const SUPPORTS_INSPECTION: bool = false;

/// Working memory of one file; `base` is the estimate of a lossless job.
pub(crate) fn raster_memory(base: u64, _pixels: u64, _bytes: u64) -> u64 {
    base
}

/// The capability decision. A source that can be converted keeps the reason
/// `UNSUPPORTED_FORMAT` (it cannot be optimized) and has `dimensions`.
pub(crate) fn inspect(data: &[u8], _policy: &OptimizationPolicy) -> Inspection {
    let (reason, detail) = not_enabled(ImageFormat::Jp2);
    Inspection::unsupported(ImageFormat::Jp2, data.len(), reason, detail)
}

/// Stored size and EXIF-style orientation.
pub(crate) fn dimensions(_data: &[u8]) -> Result<(u32, u32, Option<u16>), Failure> {
    Err(not_enabled(ImageFormat::Jp2))
}

pub(crate) fn decode_source(
    _data: &[u8],
    _strip: bool,
    _budget: u64,
    _cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    Err(not_enabled(ImageFormat::Jp2))
}

/// Whether the source was coded with loss, so that a lossless or palette copy
/// of it is sure to be larger.
pub(crate) fn is_lossy(_data: &[u8]) -> bool {
    false
}

pub(crate) fn preview(
    _data: &[u8],
    _limits: &ResourceLimits,
    _cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    Err(not_enabled(ImageFormat::Jp2))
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
    Err(not_enabled(ImageFormat::Jp2))
}
