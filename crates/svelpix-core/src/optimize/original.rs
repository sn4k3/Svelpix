//! Whether a file is the original of a copy, and how to compress it again
//! without restoring anything the copy no longer has.

use std::sync::atomic::AtomicBool;

use super::copies::{CopyOptimization, Decision, Recorded};
use super::{CheckStatus, ValidationReport, jpeg_comments, last_own_stamp, profile_text};
use crate::inspect::{ImageFormat, Inspection, inspect_for_optimization, sniff_format};
use crate::policy::{CustomProfile, MinSavings};
use crate::{OptimizationPolicy, Profile, ReasonCode, location, prepare, validate};
use svelpix_container::jpeg::{JpegInventory, SegmentKind};

/// Formats whose optimized copies can have lost quality. PNG, GIF, TIFF, ICO
/// and ICNS copies hold exactly the pixels of their original; SVG copies may
/// have rounded numbers.
fn can_lose_quality(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Jpeg
            | ImageFormat::Webp
            | ImageFormat::Avif
            | ImageFormat::Heif
            | ImageFormat::Jxl
            | ImageFormat::Svg
    )
}

impl CopyOptimization<'_> {
    /// Whether [`Self::optimize`] may encode the picture with loss, so that
    /// starting from its original gives a better result.
    pub fn may_lose_quality(&self) -> bool {
        self.policy.profile != Profile::Lossless
            && matches!(
                self.decision,
                Decision::Normal
                    | Decision::Again {
                        recorded_profile: None,
                        ..
                    }
            )
    }

    /// The policy to optimize `original` with in place of this copy, or
    /// `None` when it is not the original of this copy.
    ///
    /// The copy has to pass the validation of a copy of `original`: the same
    /// format, size and metadata, and a score its recorded profile allows.
    /// `recorded` tells that the local history names these exact bytes as the
    /// source, which stands in for the score. What the copy had removed, such
    /// as its location, metadata or HDR gain map, is removed by the returned
    /// policy too.
    pub fn original_policy(
        &self,
        original: &[u8],
        recorded: bool,
        cancel: &AtomicBool,
    ) -> Option<OptimizationPolicy> {
        let format = sniff_format(self.data);
        if !can_lose_quality(format) || sniff_format(original) != format {
            return None;
        }
        let made_with = self.made_with(format);
        if made_with == Some(Profile::Lossless) {
            return None;
        }
        let copy = self.inspect();
        let refused = |i: &Inspection| {
            i.capability
                .reason
                .is_some_and(|reason| reason != ReasonCode::AlreadyOptimized)
        };
        if refused(&copy) {
            return None;
        }

        let without_location = location::remove(original).ok()?;
        let strip_location =
            without_location.is_some() && location::remove(self.data).ok()?.is_none();
        let source = without_location
            .as_deref()
            .filter(|_| strip_location)
            .unwrap_or(original);
        let copy_jpeg = (format == ImageFormat::Jpeg)
            .then(|| JpegInventory::parse(self.data).ok())
            .flatten();
        let removed = OptimizationPolicy {
            keep_debug_data: copy_jpeg.is_some_and(|inv| {
                inv.segments
                    .iter()
                    .any(|s| s.kind == SegmentKind::VendorDebug)
            }),
            // The limit of what the copy may differ by, not a new encode.
            profile: made_with.unwrap_or(Profile::MaximumCompression),
            min_savings: MinSavings {
                percent: 0.0,
                bytes: 0,
            },
            unsigned_copies: false,
            strip_metadata: false,
            strip_location: false,
            discard_hdr: false,
            reoptimize_copies: false,
            ..*self.policy
        };
        let signed = inspect_for_optimization(source, &removed).capability.reason
            == Some(ReasonCode::ContentCredentials);
        let removed = OptimizationPolicy {
            unsigned_copies: signed,
            ..removed
        };
        let inspection = inspect_for_optimization(source, &removed);
        if (inspection.dimensions, size(&inspection)) != (copy.dimensions, size(&copy)) {
            return None;
        }
        let removed = OptimizationPolicy {
            discard_hdr: inspection.hdr_detected && !copy.hdr_detected,
            ..removed
        };
        let removed = [false, true].into_iter().find_map(|strip_metadata| {
            let removed = OptimizationPolicy {
                strip_metadata,
                ..removed
            };
            self.is_copy_of(source, &removed, recorded, cancel)
                .then_some(removed)
        })?;
        Some(OptimizationPolicy {
            keep_debug_data: self.policy.keep_debug_data && removed.keep_debug_data,
            unsigned_copies: self.policy.unsigned_copies || signed,
            strip_metadata: self.policy.strip_metadata || removed.strip_metadata,
            strip_location: self.policy.strip_location || strip_location,
            discard_hdr: self.policy.discard_hdr || removed.discard_hdr,
            ..*self.policy
        })
    }

    /// The recorded profile that made this copy, when its settings are known.
    fn made_with(&self, format: ImageFormat) -> Option<Profile> {
        // Of the formats that can lose quality only JPEG carries a comment.
        let inv = (format == ImageFormat::Jpeg)
            .then(|| JpegInventory::parse(self.data).ok())
            .flatten();
        let stamp = inv
            .as_ref()
            .and_then(|inv| last_own_stamp(jpeg_comments(self.data, inv)))
            .and_then(profile_text);
        match Recorded::parse(stamp.or(self.history_profile.as_deref())?)? {
            Recorded::BuiltIn(profile) => Some(profile),
            Recorded::Custom { min_score, .. } => Some(Profile::Custom(CustomProfile {
                min_score,
                ..Default::default()
            })),
        }
    }

    /// Whether this copy passes as a copy of `source` made with `removed`.
    fn is_copy_of(
        &self,
        source: &[u8],
        removed: &OptimizationPolicy,
        recorded: bool,
        cancel: &AtomicBool,
    ) -> bool {
        let prepared = if sniff_format(source) == ImageFormat::Jpeg {
            let inspection = inspect_for_optimization(source, removed);
            let Ok(prepared) = prepare::prepare(source, &inspection, removed) else {
                return false;
            };
            // Validation leaves comments out.
            if !has_comments_of(self.data, &prepared.data) {
                return false;
            }
            prepared.data
        } else {
            source.into()
        };
        let outcome = validate::validate_with_cancel(&prepared, self.data, removed, cancel);
        only_accepted_failures(&outcome.report, outcome.reason, recorded)
    }
}

fn size(inspection: &Inspection) -> Option<(u16, u16)> {
    inspection.jpeg.as_ref().map(|j| (j.width, j.height))
}

/// Whether every comment of `source`, except ours, is in `copy` too.
fn has_comments_of(copy: &[u8], source: &[u8]) -> bool {
    let comments = |data: &[u8]| -> Option<Vec<Vec<u8>>> {
        let inv = JpegInventory::parse(data).ok()?;
        let prefix = super::optimization_comment_prefix();
        Some(
            inv.segments
                .iter()
                .filter(|s| s.kind == SegmentKind::Comment)
                .filter_map(|s| data.get(s.payload.clone()))
                .filter(|text| !text.starts_with(prefix.as_bytes()))
                .map(<[u8]>::to_vec)
                .collect(),
        )
    };
    matches!((comments(copy), comments(source)), (Some(a), Some(b)) if a == b)
}

/// Savings do not matter here, and the history replaces the score.
fn only_accepted_failures(
    report: &ValidationReport,
    first_failure: Option<ReasonCode>,
    recorded: bool,
) -> bool {
    let accepted = |id: &str| {
        id == "minimum_savings" || (recorded && matches!(id, "perceptual_fidelity" | "ssimulacra2"))
    };
    !report.checks.is_empty()
        && (first_failure.is_none()
            || report.checks.iter().all(|check| {
                accepted(check.id)
                    || matches!(
                        check.status,
                        CheckStatus::Passed | CheckStatus::NotApplicable
                    )
            }))
}
