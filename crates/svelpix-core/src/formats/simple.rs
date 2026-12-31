//! TGA, QOI and Netpbm: conversion sources only. They carry no metadata, so
//! they have no location to remove. `format` is always one of the three.

use std::sync::atomic::AtomicBool;

use super::{Decoded, Failure, Preview, not_enabled};
use crate::details::Found;
use crate::inspect::{ImageFormat, Inspection};
use crate::policy::{OptimizationPolicy, ResourceLimits};

/// Whether reading these formats is implemented.
pub(crate) const SUPPORTS_INSPECTION: bool = false;

/// Working memory of one file; `base` is the estimate of a lossless job.
pub(crate) fn raster_memory(_format: ImageFormat, base: u64, _pixels: u64, _bytes: u64) -> u64 {
    base
}

/// The capability decision. A source that can be converted keeps the reason
/// `UNSUPPORTED_FORMAT` (it cannot be optimized) and has `dimensions`.
pub(crate) fn inspect(
    format: ImageFormat,
    data: &[u8],
    _policy: &OptimizationPolicy,
) -> Inspection {
    let (reason, detail) = not_enabled(format);
    Inspection::unsupported(format, data.len(), reason, detail)
}

/// Stored size and EXIF-style orientation.
pub(crate) fn dimensions(
    format: ImageFormat,
    _data: &[u8],
) -> Result<(u32, u32, Option<u16>), Failure> {
    Err(not_enabled(format))
}

pub(crate) fn decode_source(
    format: ImageFormat,
    _data: &[u8],
    _strip: bool,
    _budget: u64,
    _cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    Err(not_enabled(format))
}

pub(crate) fn preview(
    format: ImageFormat,
    _data: &[u8],
    _limits: &ResourceLimits,
    _cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    Err(not_enabled(format))
}

/// What the Inspect report says about the file.
pub(crate) fn details(_format: ImageFormat, _data: &[u8], _found: &mut Found) -> Option<()> {
    None
}
