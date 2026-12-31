//! Location-only metadata removal (`OptimizationPolicy::strip_location`).
//!
//! The source is cleaned in memory before the normal pipeline, so every other
//! rule and check applies to the cleaned file. The finished output is then
//! read again on its own: one that still names a location is refused.

use svelpix_codecs::lossless::{
    Block, Error, avif::Avif, gif, heif::Heif, jxl, png, tiff::TiffDocument, webp,
};
use svelpix_container::location;

use crate::formats;
use crate::inspect::{ImageFormat, Inspection, sniff_format};
use crate::optimize::{CheckStatus, ValidationCheck, ValidationReport, lossless::reason};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;

type Failure = (ReasonCode, String);

/// Largest PNG metadata block read for its location.
const TEXT_LIMIT: u64 = 16 << 20;

fn edit(block: Block, bytes: &mut [u8]) -> Result<bool, &'static str> {
    match block {
        Block::Exif => location::exif(bytes),
        Block::Xmp => location::xmp(bytes),
        Block::Photoshop => location::photoshop(bytes),
    }
    .map_err(|e| e.0)
}

/// The cleaned source, or `None` when there is nothing to remove. A file the
/// engine refuses anyway keeps its usual reason.
pub(crate) fn clean(
    data: &[u8],
    policy: &OptimizationPolicy,
    inspect: impl FnOnce() -> Inspection,
) -> Result<Option<Vec<u8>>, Box<(Inspection, Failure)>> {
    if !policy.strip_location {
        return Ok(None);
    }
    remove_with_policy(data, Some(policy)).map_err(|failure| {
        let inspection = inspect();
        let capability = &inspection.capability;
        let failure = match capability.reason {
            Some(reason) => (reason, capability.detail.clone().unwrap_or_default()),
            None => failure,
        };
        Box::new((inspection, failure))
    })
}

/// `data` without its location, or `None` when it has none.
pub(crate) fn remove(data: &[u8]) -> Result<Option<Vec<u8>>, Failure> {
    remove_with_policy(data, None)
}

fn remove_with_policy(
    data: &[u8],
    policy: Option<&OptimizationPolicy>,
) -> Result<Option<Vec<u8>>, Failure> {
    let layout =
        |e: location::LocationError| (ReasonCode::UnsupportedMetadataLayout, e.to_string());
    let coded = |r: Result<Option<Vec<u8>>, Error>| {
        r.map_err(|e| (reason(&e), format!("location cannot be removed: {e}")))
    };
    match sniff_format(data) {
        ImageFormat::Jpeg => location::jpeg(data).map_err(layout),
        ImageFormat::Tiff if TiffDocument::has_pages(data) => coded((|| {
            if policy.is_some_and(|p| data.len() as u64 > p.limits.max_file_bytes) {
                return Err(Error::Resource("file too large"));
            }
            let tiff = TiffDocument::parse(data)?;
            if let Some(policy) = policy {
                tiff.check_limits(policy.limits.max_pixels, policy.limits.memory_budget_bytes)?;
            }
            tiff.remove_location(|tag, bytes| {
                if bytes.len() as u64 > TEXT_LIMIT {
                    return Err(Error::Resource("TIFF location metadata block too large"));
                }
                match tag {
                    700 => location::xmp(bytes),
                    33723 => location::iptc(bytes),
                    34377 => location::photoshop(bytes),
                    _ => return Err(Error::Layout("unknown TIFF metadata block")),
                }
                .map_err(|e| Error::Layout(e.0))
            })
        })()),
        ImageFormat::Tiff => {
            let mut out = data.to_vec();
            Ok(location::exif(&mut out).map_err(layout)?.then_some(out))
        }
        ImageFormat::Png => coded(png::edit_metadata(
            data,
            TEXT_LIMIT,
            |keyword| keyword.to_ascii_lowercase().windows(3).any(|w| w == b"gps"),
            &mut edit,
        )),
        ImageFormat::Webp => coded(webp::edit_metadata(data, &mut edit)),
        ImageFormat::Gif => coded(gif::edit_metadata(data, &mut edit)),
        ImageFormat::Jxl => coded(jxl::edit_metadata(data, &mut edit)),
        ImageFormat::Avif => coded(Avif::parse(data).and_then(|a| a.edit_metadata(&mut edit))),
        ImageFormat::Heif => coded(
            Heif::parse(data, false)
                .or_else(|_| Heif::parse(data, true))
                .and_then(|h| h.edit_metadata(data, &mut edit)),
        ),
        ImageFormat::Svg => formats::svg::remove_location(data, &mut edit),
        ImageFormat::Ico => formats::ico::remove_location(data, &mut edit),
        ImageFormat::Icns => formats::icns::remove_location(data, &mut edit),
        // These have no metadata; an unknown format is refused by inspection.
        ImageFormat::Bmp
        | ImageFormat::Tga
        | ImageFormat::Qoi
        | ImageFormat::Pnm
        | ImageFormat::Unknown => Ok(None),
    }
}

/// Check the finished `output` and record the result.
pub(crate) fn verify(
    output: &[u8],
    removed: bool,
    validation: &mut ValidationReport,
) -> Result<(), Failure> {
    let left = match remove(output) {
        Ok(None) => None,
        Ok(Some(_)) => Some("the output still names a location".to_string()),
        Err((_, detail)) => Some(detail),
    };
    if let Some(detail) = left {
        return Err((ReasonCode::MetadataIntegrityFailed, detail));
    }
    if removed {
        for c in &mut validation.checks {
            if c.id == "metadata_prefix_byte_exact" {
                c.id = "retained_metadata_byte_exact";
            }
        }
    }
    validation.checks.push(ValidationCheck {
        id: "location_removed",
        status: CheckStatus::Passed,
        detail: Some(
            if removed {
                "GPS and place fields removed, other metadata kept"
            } else {
                "the source names no location"
            }
            .into(),
        ),
    });
    Ok(())
}
