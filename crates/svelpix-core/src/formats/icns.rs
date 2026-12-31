//! macOS icons: writing them from one picture and showing the finished file.
//! An `.icns` file is never read as a source.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{Error, icns};
use svelpix_codecs::resize::Samples;

use super::{Failure, Preview};
use crate::optimize::lossless;
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;

fn failure(error: Error) -> Failure {
    (lossless::reason(&error), error.to_string())
}

/// Write the entries of each square and verify that they decode to its pixels.
pub(crate) fn write(
    squares: &[Samples],
    policy: &OptimizationPolicy,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, Failure> {
    let cancelled = || {
        if cancel.load(Ordering::Relaxed) {
            Err(failure(Error::Cancelled))
        } else {
            Ok(())
        }
    };
    cancelled()?;
    let bytes = icns::encode(squares, policy.codecs.png_level).map_err(failure)?;
    cancelled()?;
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

/// The largest picture of an icon Svelpix wrote.
pub(crate) fn preview(
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(failure(Error::Cancelled));
    }
    let too_large = || failure(Error::Resource("ICNS size exceeds limits"));
    if data.len() as u64 > limits.max_file_bytes.min(32 << 20) {
        return Err(too_large());
    }
    let samples = icns::decode(data, limits.memory_budget_bytes)
        .map_err(failure)?
        .into_iter()
        .map(|(_, picture)| picture)
        .max_by_key(|picture| picture.width)
        .ok_or_else(too_large)?;
    Ok(Preview {
        samples,
        icc: None,
        orientation: None,
    })
}
