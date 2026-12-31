//! The formats added after the first release, one module each behind the same
//! small interface. Shared code (inspection, conversion, validation, location
//! removal, previews and reports) only calls what these modules declare, so a
//! format is built without editing the others.
//!
//! Until a module is implemented, its files are recognized and skipped with
//! `UNSUPPORTED_FORMAT`.

pub(crate) mod icns;
pub(crate) mod ico;
pub(crate) mod icon;
pub(crate) mod simple;
pub(crate) mod svg;

use std::sync::atomic::AtomicBool;

use svelpix_codecs::Samples;
use svelpix_codecs::lossless::Metadata;

use crate::inspect::ImageFormat;
use crate::policy::ResourceLimits;
use crate::reason::ReasonCode;

pub(crate) type Failure = (ReasonCode, String);

/// The validation check an SVG copy carries when its numbers no longer have
/// their exact values, so that no interface calls it lossless.
pub const SVG_NUMBERS_ROUNDED: &str = "svg_numbers_rounded";

/// A decoded conversion source: its samples as stored, their bit depth, the
/// metadata to carry and a container orientation that overrides the EXIF one.
pub(crate) type Decoded = (Samples, u32, Metadata, Option<u16>);

/// A source raster to show.
#[derive(Debug)]
pub struct Preview {
    /// Samples as stored.
    pub samples: Samples,
    /// The profile that describes the samples; `None` for sRGB.
    pub icc: Option<Vec<u8>>,
    /// EXIF orientation still to apply.
    pub orientation: Option<u16>,
}

/// Decode an SVG, ICO, TGA, QOI or PNM source, or a new ICNS icon, for display.
/// The error text is
/// shown in place of the picture.
pub fn preview(
    format: ImageFormat,
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, (ReasonCode, String)> {
    match format {
        ImageFormat::Svg => svg::preview(data, limits, cancel),
        ImageFormat::Ico => ico::preview(data, limits, cancel),
        ImageFormat::Icns => icns::preview(data, limits, cancel),
        ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
            simple::preview(format, data, limits, cancel)
        }
        _ => Err(not_enabled(format)),
    }
}

/// Why a recognized format is not processed yet.
pub(crate) fn not_enabled(format: ImageFormat) -> Failure {
    (
        ReasonCode::UnsupportedFormat,
        format!("{} is not supported in this release", format.name()),
    )
}
