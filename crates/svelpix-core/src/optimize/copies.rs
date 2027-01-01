//! Decide once from the original bytes, before preparation removes the evidence.

use super::{
    jpeg_comments, last_own_stamp, lossless, optimization_comment, profile_text, strength,
};
use crate::inspect::{ImageFormat, Inspection, inspect_with_stamp_check, sniff_format};
use crate::{OptimizationPolicy, Profile, ReasonCode, location, prepare};
use svelpix_codecs::lossless::png::Png;
use svelpix_container::jpeg::JpegInventory;

const HISTORY_DETAIL: &str = "identical to an output recorded in local history";

#[derive(Debug, Default)]
pub(super) enum Decision {
    #[default]
    Normal,
    Skip(String),
    Again {
        /// The recorded profile to keep, when compression stays as it is.
        recorded_profile: Option<String>,
        drop_stamp: bool,
    },
}

/// A same-format optimization and its eligibility decision for these bytes.
#[derive(Debug)]
pub struct CopyOptimization<'a> {
    pub(super) data: &'a [u8],
    pub(super) policy: &'a OptimizationPolicy,
    pub(super) decision: Decision,
    pub(super) history_profile: Option<String>,
}

impl<'a> CopyOptimization<'a> {
    /// The history profile is the [`recorded_profile`] of this exact output.
    pub fn new(
        data: &'a [u8],
        policy: &'a OptimizationPolicy,
        history_profile: Option<&str>,
    ) -> Self {
        Self {
            data,
            policy,
            decision: decide(data, policy, history_profile),
            history_profile: history_profile.map(str::to_owned),
        }
    }

    /// Length before location metadata is removed from the working copy.
    pub(crate) fn original_bytes(&self) -> u64 {
        self.data.len() as u64
    }

    /// Whether this file is an earlier copy with no eligible improvement.
    pub fn is_duplicate(&self) -> bool {
        matches!(self.decision, Decision::Skip(_))
    }

    /// The profile to keep recording when only metadata or HDR is removed.
    pub fn recorded_profile(&self) -> Option<&str> {
        match &self.decision {
            Decision::Again {
                recorded_profile, ..
            } => recorded_profile.as_deref(),
            _ => None,
        }
    }

    pub(super) fn drop_stamp(&self) -> bool {
        matches!(
            self.decision,
            Decision::Again {
                drop_stamp: true,
                ..
            }
        )
    }

    /// Inspect before memory reservation, with the same stamp decision as the optimizer.
    pub fn inspect(&self) -> Inspection {
        self.inspect_source(self.data, self.policy)
    }

    pub(super) fn inspect_source(&self, data: &[u8], policy: &OptimizationPolicy) -> Inspection {
        let mut inspection =
            inspect_with_stamp_check(data, policy, matches!(self.decision, Decision::Normal));
        if inspection.capability.optimize_same_format
            && let Decision::Skip(detail) = &self.decision
        {
            inspection.capability.optimize_same_format = false;
            inspection.capability.reason = Some(ReasonCode::AlreadyOptimized);
            inspection.capability.detail = Some(detail.clone());
        }
        inspection
    }
}

/// Whether `data` is a PNG whose Apple `iDOT` chunk no longer fits its image
/// data, as an earlier version left it. Such a copy is optimized again to take
/// the chunk out. Chunks are read, nothing is decoded.
pub fn has_outdated_idot(data: &[u8]) -> bool {
    Png::parse(data).is_ok_and(|png| png.has_outdated_idot())
}

/// How a copy records the profile that made it, in its comment and in the
/// local history: the ID, and for a custom profile the settings `format` used.
pub fn recorded_profile(profile: Profile, format: ImageFormat) -> String {
    let comment = optimization_comment(profile.for_format(format));
    profile_text(&comment).unwrap_or_default().to_owned()
}

/// What a recorded profile says about how hard it compresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Recorded {
    BuiltIn(Profile),
    Custom { min_score: u8, quality: u8 },
}

impl Recorded {
    /// `None` when the settings are unknown: custom profiles recorded before
    /// the history stored them, or text this version cannot read.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let id = words.next()?;
        if let Some(profile) = Profile::from_id(id) {
            return Some(Self::BuiltIn(profile));
        }
        if id != "custom" {
            return None;
        }
        let (mut quality, mut min_score, mut min_quality) = (None, None, None);
        for (key, value) in words.filter_map(|word| word.split_once('=')) {
            match key {
                "quality" => quality = value.parse::<u8>().ok(),
                "min_score" => min_score = value.parse::<u8>().ok(),
                // Recorded for adaptive profiles only.
                "min_quality" => min_quality = value.parse::<u8>().ok(),
                _ => {}
            }
        }
        let quality = quality?;
        Some(Self::Custom {
            min_score: min_score?,
            quality: min_quality.map_or(quality, |floor| floor.min(quality)),
        })
    }

    /// Orders records of the same bytes; unknown settings (`None`) come first.
    fn rank(self) -> (f64, u8) {
        match self {
            Self::BuiltIn(p) => (-p.min_ssimulacra2().unwrap_or(f64::MAX), 0),
            Self::Custom { min_score, quality } => {
                (-f64::from(min_score), u8::MAX.saturating_sub(quality))
            }
        }
    }
}

/// Whether `recorded` is a better record than `previous` of how hard the same
/// bytes were compressed. Known settings always replace unknown ones.
pub fn is_stronger_record(recorded: &str, previous: &str) -> bool {
    let rank = |text| Recorded::parse(text).map(Recorded::rank);
    rank(recorded) > rank(previous)
}

/// Whether `wanted` clearly compresses harder than the recorded profile.
/// Unknown recorded settings cannot be compared and never count.
fn compresses_harder(recorded: &str, wanted: Profile) -> bool {
    let Some(recorded) = Recorded::parse(recorded) else {
        return false;
    };
    let Some(wanted_score) = wanted.min_ssimulacra2() else {
        return false;
    };
    match (recorded, wanted) {
        (Recorded::Custom { min_score, quality }, Profile::Custom(p)) => {
            let floor = if p.adaptive {
                p.min_quality.min(p.quality)
            } else {
                p.quality
            };
            // Gentler in neither, stricter in one. A fixed quality is used
            // as given, so only a lower one can compress harder.
            p.min_score <= min_score
                && floor <= quality
                && (floor < quality || (p.adaptive && p.min_score < min_score))
        }
        (Recorded::Custom { min_score, .. }, _) => wanted_score < f64::from(min_score),
        (Recorded::BuiltIn(p), Profile::Custom(_)) => {
            p.min_ssimulacra2().is_none_or(|score| wanted_score < score)
        }
        (Recorded::BuiltIn(p), _) => strength(wanted.id()) > strength(p.id()),
    }
}

fn decide(data: &[u8], policy: &OptimizationPolicy, history: Option<&str>) -> Decision {
    if !policy.reoptimize_copies || data.len() as u64 > policy.limits.max_file_bytes {
        return Decision::Normal;
    }
    let format = sniff_format(data);
    let policy = &policy.for_format(format);
    let jpeg = (format == ImageFormat::Jpeg)
        .then(|| JpegInventory::parse(data).ok())
        .flatten();
    let raster = match format {
        ImageFormat::Png | ImageFormat::Gif => lossless::Raster::parse(format, data, false).ok(),
        ImageFormat::Tiff if history.is_some() && policy.strip_metadata => {
            lossless::Raster::parse(format, data, false).ok()
        }
        _ => None,
    };
    let comments = raster
        .as_ref()
        .map_or_else(Vec::new, lossless::Raster::comments);
    let stamp = if let Some(inv) = &jpeg {
        last_own_stamp(jpeg_comments(data, inv))
    } else {
        last_own_stamp(comments.iter().map(String::as_str))
    };
    let stamped_profile = stamp.and_then(profile_text);
    let Some(recorded) = stamped_profile.or(history) else {
        return Decision::Normal;
    };
    let duplicate = || {
        Decision::Skip(stamp.map_or_else(
            || HISTORY_DETAIL.into(),
            |stamp| format!("marked \"{stamp}\""),
        ))
    };

    let jpeg_inspection = jpeg
        .as_ref()
        .map(|_| inspect_with_stamp_check(data, policy, false));
    if policy.discard_hdr
        && jpeg_inspection
            .as_ref()
            .is_some_and(|i| i.hdr_detected && i.motion_detected)
    {
        return duplicate();
    }
    if compresses_harder(recorded, policy.profile) {
        return Decision::Again {
            recorded_profile: None,
            drop_stamp: policy.omit_comment && stamped_profile.is_some(),
        };
    }

    let removable = match format {
        ImageFormat::Jpeg => jpeg_inspection.as_ref().is_some_and(|inspection| {
            prepare::prepare_jpeg(data, inspection, policy, false, true)
                .is_ok_and(|p| p.hdr_discarded || p.removed_metadata)
        }),
        ImageFormat::Heif if policy.discard_hdr => matches!(
            lossless::Raster::parse(format, data, true),
            Ok(lossless::Raster::Heif(heif)) if heif.hdr_discarded
        ),
        _ if policy.strip_metadata => raster.as_ref().is_some_and(raster_metadata_removable),
        _ => false,
    };
    let location_removable = policy.strip_location
        && matches!(
            format,
            ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::Tiff
        )
        && location::remove(data).is_ok_and(|cleaned| cleaned.is_some());
    if removable || location_removable || has_outdated_idot(data) {
        Decision::Again {
            recorded_profile: (format != ImageFormat::Heif).then(|| recorded.to_owned()),
            drop_stamp: false,
        }
    } else {
        duplicate()
    }
}

fn raster_metadata_removable(raster: &lossless::Raster<'_>) -> bool {
    use lossless::Raster;
    let prefix = super::optimization_comment_prefix();
    match raster {
        Raster::Png(png) => lossless::exif_rewrite(true)
            .is_some_and(|rewrite| png.has_removable_metadata(rewrite, &prefix)),
        Raster::Apng(png) => lossless::exif_rewrite(true)
            .is_some_and(|rewrite| png.has_removable_metadata(rewrite, &prefix)),
        Raster::Gif(gif) => {
            gif.xmp().is_ok_and(|xmp| xmp.is_some())
                || gif.comments().is_ok_and(|comments| {
                    comments
                        .iter()
                        .any(|text| !text.starts_with(prefix.as_bytes()))
                })
        }
        Raster::Tiff(tiff) => tiff.has_removable_metadata(),
        Raster::TiffPages(tiff) => tiff.has_removable_metadata(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{CustomProfile, FormatQualities, FormatQuality};

    fn custom(quality: u8, min_score: u8, floor: Option<u8>) -> Profile {
        Profile::Custom(CustomProfile {
            quality,
            min_score,
            adaptive: floor.is_some(),
            min_quality: floor.unwrap_or(1),
            ..Default::default()
        })
    }

    fn record(profile: Profile) -> String {
        recorded_profile(profile, ImageFormat::Webp)
    }

    #[test]
    fn custom_profiles_run_again_only_when_clearly_stronger() {
        for (made_with, wanted, again) in [
            // Fixed quality: only a lower one, never with a stricter score.
            (custom(80, 80, None), custom(80, 80, None), false),
            (custom(80, 80, None), custom(70, 80, None), true),
            (custom(80, 80, None), custom(90, 60, None), false),
            (custom(80, 80, None), custom(80, 60, None), false),
            (custom(80, 80, None), custom(70, 90, None), false),
            // Adaptive: the score and the floor.
            (custom(95, 80, Some(50)), custom(95, 70, Some(50)), true),
            (custom(95, 80, Some(50)), custom(95, 80, Some(40)), true),
            (custom(95, 80, Some(50)), custom(95, 80, Some(50)), false),
            (custom(95, 80, Some(50)), custom(95, 70, Some(60)), false),
            // Against the built-in profiles.
            (custom(80, 90, None), Profile::MaximumCompression, true),
            (custom(80, 80, None), Profile::MaximumCompression, false),
            (custom(80, 80, None), Profile::WebSharing, true),
            (custom(80, 70, None), Profile::WebSharing, false),
            (custom(80, 80, None), Profile::Lossless, false),
            (Profile::Balanced, custom(80, 80, None), true),
            (Profile::Balanced, custom(80, 95, None), false),
            (Profile::Lossless, custom(80, 95, None), true),
        ] {
            let recorded = record(made_with);
            assert_eq!(
                compresses_harder(&recorded, wanted),
                again,
                "{recorded} -> {wanted:?}"
            );
            assert!(!compresses_harder(&record(wanted), wanted), "{wanted:?}");
        }
        for unknown in ["custom", "custom quality=x min_score=80", "future", ""] {
            assert!(!compresses_harder(unknown, Profile::MaximumCompression));
            assert!(is_stronger_record("lossless", unknown));
            assert!(!is_stronger_record(unknown, "lossless"));
        }
        assert!(is_stronger_record("balanced", "lossless"));
        assert!(is_stronger_record(
            &record(custom(70, 80, None)),
            "maximum_compression"
        ));
    }

    #[test]
    fn a_custom_record_uses_the_quality_of_its_format() {
        let Profile::Custom(profile) = custom(90, 80, None) else {
            panic!("custom profile");
        };
        let profile = Profile::Custom(CustomProfile {
            format_qualities: FormatQualities {
                webp: Some(FormatQuality {
                    quality: 60,
                    min_quality: 1,
                }),
                ..Default::default()
            },
            ..profile
        });
        assert!(record(profile).starts_with("custom quality=60 "));
        assert!(recorded_profile(profile, ImageFormat::Avif).starts_with("custom quality=90 "));
    }
}
