//! Independent validation of an existing candidate against its original.
//!
//! Used by `svelpix validate` and the `validate_image` MCP tool. Nothing here
//! trusts how the candidate was produced: both files are parsed, inspected
//! and decoded from scratch, and the same policy gates as the optimizer are
//! applied (metadata, gain map, Motion Photo video, fidelity, savings). It
//! never writes anything.

use std::sync::atomic::AtomicBool;

use serde::Serialize;
use svelpix_codecs::{
    ColorProfile, DecodedImage, MetricReference, SECONDARY_METRIC_ID, Score, butteraugli_distance,
    decode_jpeg,
};
use svelpix_container::gainmap;
use svelpix_container::jpeg::{JpegInventory, SegmentKind};
use svelpix_container::motion;
use svelpix_container::vivo;

use crate::inspect::{Inspection, inspect_for_optimization};
use crate::optimize::{CheckStatus, ValidationCheck, ValidationReport, hdr_reference};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;
use crate::regions::{REGION_MARGIN, select_regions};

/// APP11 carries JUMBF/C2PA manifests.
const APP11: u8 = 0xEB;

/// Result of [`validate`]. Field names are a machine contract.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValidationOutcome {
    /// Every required check passed (`NotEvaluated` never counts as a pass).
    pub passed: bool,
    /// Stable reason of the first failed check, when `passed` is false.
    pub reason: Option<ReasonCode>,
    pub profile: &'static str,
    pub original_bytes: u64,
    pub candidate_bytes: u64,
    /// `original_bytes - candidate_bytes`, or 0 if the candidate is larger.
    pub saved_bytes: u64,
    /// SSIMULACRA2 of the candidate against the original (lossy profiles).
    pub score: Option<f64>,
    pub threshold: Option<f64>,
    pub worst_region_score: Option<f64>,
    /// SSIMULACRA2 of the reconstructed HDR rendition (gain-map files).
    pub hdr_score: Option<f64>,
    pub pixel_exact: Option<bool>,
    /// Informational Butteraugli distance (not a gate; uncalibrated).
    pub secondary_metric: Option<SecondaryMetric>,
    pub original: Inspection,
    pub candidate: Inspection,
    pub report: ValidationReport,
}

/// An informational, non-gating metric value.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SecondaryMetric {
    pub id: &'static str,
    pub version: &'static str,
    pub value: f64,
}

fn check(
    id: &'static str,
    status: CheckStatus,
    detail: impl Into<Option<String>>,
) -> ValidationCheck {
    ValidationCheck {
        id,
        status,
        detail: detail.into(),
    }
}

/// Metadata segments that must survive byte for byte. Comments may change
/// (the optimizer adds one); the MPF index is rewritten for moved gain maps
/// and is checked through the gain-map comparison instead.
fn preserved_segments<'a>(
    data: &'a [u8],
    inv: &JpegInventory,
    unsigned: bool,
    debug: bool,
) -> Vec<(u8, &'a [u8])> {
    inv.segments
        .iter()
        .filter(|s| s.kind.is_metadata())
        .filter(|s| !matches!(s.kind, SegmentKind::Comment | SegmentKind::Mpf))
        .filter(|s| !(unsigned && s.marker == APP11))
        .filter(|s| debug || s.kind != SegmentKind::VendorDebug)
        .map(|s| (s.marker, data.get(s.payload.clone()).unwrap_or_default()))
        .collect()
}

/// Compare `candidate` with `original` under `policy` (profile threshold,
/// minimum savings, unsigned-copy rule and resource limits).
pub fn validate(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
) -> ValidationOutcome {
    validate_with_cancel(original, candidate, policy, &AtomicBool::new(false))
}

/// `ALREADY_OPTIMIZED` is decided after every other rule, so clearing it
/// leaves the inspection as if the file carried no optimization comment.
fn without_own_stamp(mut inspection: Inspection) -> Inspection {
    if inspection.capability.reason == Some(ReasonCode::AlreadyOptimized) {
        inspection.capability.reason = None;
        inspection.capability.detail = None;
        inspection.capability.optimize_same_format = true;
    }
    inspection
}

pub(crate) fn validate_with_cancel(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> ValidationOutcome {
    validate_with_source_size(original, candidate, policy, cancel, original.len() as u64)
}

pub(crate) fn validate_with_source_size(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    source_bytes: u64,
) -> ValidationOutcome {
    // Validation asks whether the files are sound, not whether they need
    // optimizing: an optimization comment is expected on the candidate.
    let orig_insp = without_own_stamp(inspect_for_optimization(original, policy));
    let cand_insp = without_own_stamp(inspect_for_optimization(
        candidate,
        &OptimizationPolicy {
            unsigned_copies: true,
            ..*policy
        },
    ));
    let lossless_format = matches!(
        orig_insp.format,
        crate::ImageFormat::Png
            | crate::ImageFormat::Gif
            | crate::ImageFormat::Webp
            | crate::ImageFormat::Tiff
            | crate::ImageFormat::Avif
            | crate::ImageFormat::Heif
            | crate::ImageFormat::Jxl
            | crate::ImageFormat::Svg
            | crate::ImageFormat::Ico
            | crate::ImageFormat::Icns
    );
    let threshold = if lossless_format {
        None
    } else {
        policy.profile.min_ssimulacra2()
    };
    let mut out = ValidationOutcome {
        passed: false,
        reason: None,
        profile: policy.profile.id(),
        original_bytes: source_bytes,
        candidate_bytes: candidate.len() as u64,
        saved_bytes: source_bytes.saturating_sub(candidate.len() as u64),
        score: None,
        threshold,
        worst_region_score: None,
        hdr_score: None,
        pixel_exact: None,
        secondary_metric: None,
        original: orig_insp,
        candidate: cand_insp,
        report: ValidationReport { checks: Vec::new() },
    };
    let checks = if lossless_format {
        crate::optimize::lossless::checks(original, candidate, policy, &mut out, cancel)
    } else {
        run_checks(original, candidate, policy, &mut out)
    };
    out.reason = checks
        .iter()
        .find(|(c, _)| matches!(c.status, CheckStatus::Failed | CheckStatus::NotEvaluated))
        .map(|(_, r)| *r);
    out.report.checks = checks.into_iter().map(|(c, _)| c).collect();
    out.passed = out.reason.is_none() && out.report.all_required_passed();
    out
}

pub(crate) type Checks = Vec<(ValidationCheck, ReasonCode)>;

fn not_evaluated(checks: &mut Checks, ids: &[(&'static str, ReasonCode)], why: &str) {
    for (id, reason) in ids {
        checks.push((
            check(id, CheckStatus::NotEvaluated, Some(why.to_owned())),
            *reason,
        ));
    }
}

const LATER: [(&str, ReasonCode); 7] = [
    ("metadata_preserved", ReasonCode::MetadataIntegrityFailed),
    ("full_resolution_decode", ReasonCode::DecodeFailed),
    ("pixel_exact", ReasonCode::QualityThresholdNotMet),
    ("perceptual_fidelity", ReasonCode::QualityThresholdNotMet),
    ("hdr_gain_map", ReasonCode::MetadataIntegrityFailed),
    ("motion_payload", ReasonCode::MetadataIntegrityFailed),
    ("minimum_savings", ReasonCode::InsufficientSavings),
];

fn run_checks(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
) -> Checks {
    let mut checks: Checks = Vec::new();
    // 1. The original must be something this engine supports at all.
    if !out.original.capability.optimize_same_format {
        let reason = out
            .original
            .capability
            .reason
            .unwrap_or(ReasonCode::UnsupportedFormat);
        checks.push((
            check(
                "original_supported",
                CheckStatus::Failed,
                out.original.capability.detail.clone(),
            ),
            reason,
        ));
        not_evaluated(&mut checks, &LATER, "original not supported");
        return checks;
    }
    checks.push((
        check("original_supported", CheckStatus::Passed, None),
        ReasonCode::UnsupportedFormat,
    ));
    // 2. The candidate must parse as a JPEG this engine can decode.
    let (Ok(orig_inv), Ok(cand_inv)) = (
        JpegInventory::parse(original),
        JpegInventory::parse(candidate),
    ) else {
        checks.push((
            check(
                "container_reparse",
                CheckStatus::Failed,
                Some("candidate is not a valid JPEG".into()),
            ),
            ReasonCode::InvalidContainer,
        ));
        not_evaluated(&mut checks, &LATER, "candidate container invalid");
        return checks;
    };
    let cand_ok = out.candidate.jpeg.as_ref().is_some_and(|j| {
        j.coding.is_huffman_dct() && j.precision == 8 && matches!(j.components, 1 | 3)
    });
    checks.push((
        check(
            "container_reparse",
            if cand_ok {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            },
            (!cand_ok).then(|| "candidate uses an unsupported JPEG variant".to_owned()),
        ),
        ReasonCode::UnsupportedJpegVariant,
    ));
    if !cand_ok {
        not_evaluated(&mut checks, &LATER, "candidate variant unsupported");
        return checks;
    }

    // 3. Metadata: every preserved segment, in order, byte for byte.
    let unsigned = policy.unsigned_copies;
    let mut have = preserved_segments(candidate, &cand_inv, unsigned, true);
    // The optimizer removes camera debug data by default, all of it or none,
    // except where a verified gain-map layout depends on it.
    let has_debug = |inv: &JpegInventory| {
        inv.segments
            .iter()
            .any(|s| s.kind == SegmentKind::VendorDebug)
    };
    let debug_removed = !policy.keep_debug_data
        && has_debug(&orig_inv)
        && !has_debug(&cand_inv)
        && !gainmap::parse(original, &orig_inv).is_ok_and(|u| u.camera_segments > 0);
    let want = preserved_segments(original, &orig_inv, unsigned, !debug_removed);
    // An encoder-added JFIF header is harmless when the source had none.
    if !want.iter().any(|(m, _)| *m == 0xE0) {
        have.retain(|(m, p)| !(*m == 0xE0 && p.starts_with(b"JFIF\0")));
    }
    // A verified camera album after an SDR photo is metadata too.
    let album_ok = out.original.hdr_detected
        || vivo::standalone(original, &orig_inv).is_none()
        || original.get(orig_inv.trailing.clone()) == candidate.get(cand_inv.trailing.clone());
    let meta_ok = want == have && album_ok;
    checks.push((
        check(
            "metadata_preserved",
            if meta_ok {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            },
            Some(format!(
                "{} of {} preserved segments identical{}{}{}",
                want.iter().zip(&have).filter(|(a, b)| a == b).count(),
                want.len(),
                if unsigned {
                    "; APP11 credentials ignored (unsigned copy)"
                } else {
                    ""
                },
                if debug_removed {
                    "; camera debug data removed"
                } else {
                    ""
                },
                if album_ok {
                    ""
                } else {
                    "; camera album after the image missing or changed"
                }
            )),
        ),
        ReasonCode::MetadataIntegrityFailed,
    ));

    // 4. Decode both at full resolution.
    let decoded = decode_jpeg(original).and_then(|a| decode_jpeg(candidate).map(|b| (a, b)));
    let (orig_img, cand_img) = match decoded {
        Ok((a, b)) if (a.width, a.height, a.layout) == (b.width, b.height, b.layout) => {
            checks.push((
                check(
                    "full_resolution_decode",
                    CheckStatus::Passed,
                    Some(format!("{}x{}", a.width, a.height)),
                ),
                ReasonCode::DecodeFailed,
            ));
            (a, b)
        }
        Ok((a, b)) => {
            checks.push((
                check(
                    "full_resolution_decode",
                    CheckStatus::Failed,
                    Some(format!(
                        "geometry differs: {}x{} vs {}x{}",
                        a.width, a.height, b.width, b.height
                    )),
                ),
                ReasonCode::MetadataIntegrityFailed,
            ));
            not_evaluated(&mut checks, &LATER[2..], "geometry differs");
            return checks;
        }
        Err(e) => {
            checks.push((
                check(
                    "full_resolution_decode",
                    CheckStatus::Failed,
                    Some(e.to_string()),
                ),
                ReasonCode::DecodeFailed,
            ));
            not_evaluated(&mut checks, &LATER[2..], "decode failed");
            return checks;
        }
    };
    let exact = orig_img.pixels == cand_img.pixels;
    out.pixel_exact = Some(exact);
    out.secondary_metric = butteraugli_distance(&orig_img, &cand_img)
        .ok()
        .map(|value| SecondaryMetric {
            id: SECONDARY_METRIC_ID,
            version: svelpix_codecs::SECONDARY_METRIC_VERSION,
            value,
        });

    // 5. Fidelity under the profile.
    let color = match threshold_color(original, &orig_inv, out.threshold.is_some()) {
        Ok(c) => c,
        Err(e) => {
            checks.push((
                check("perceptual_fidelity", CheckStatus::Failed, Some(e)),
                ReasonCode::UnsupportedColorProfile,
            ));
            not_evaluated(&mut checks, &LATER[4..], "colour profile unsupported");
            return checks;
        }
    };
    match out.threshold {
        None => {
            checks.push((
                check(
                    "pixel_exact",
                    if exact {
                        CheckStatus::Passed
                    } else {
                        CheckStatus::Failed
                    },
                    Some("Lossless profile requires bit-identical pixels".into()),
                ),
                ReasonCode::QualityThresholdNotMet,
            ));
            checks.push((
                check(
                    "perceptual_fidelity",
                    CheckStatus::NotApplicable,
                    Some("lossless profile".into()),
                ),
                ReasonCode::QualityThresholdNotMet,
            ));
        }
        Some(t) => {
            checks.push((
                check(
                    "pixel_exact",
                    CheckStatus::NotApplicable,
                    Some(format!("bit-identical: {exact}")),
                ),
                ReasonCode::QualityThresholdNotMet,
            ));
            let fidelity = fidelity(&orig_img, &cand_img, color.as_ref());
            match fidelity {
                Ok((score, worst)) => {
                    out.score = Some(score.ssimulacra2);
                    out.worst_region_score = worst;
                    let ok = score.passes(t) && worst.is_none_or(|w| w >= t - REGION_MARGIN);
                    let colour = score
                        .colour_note()
                        .map(|note| format!("; {note}"))
                        .unwrap_or_default();
                    let score = score.ssimulacra2;
                    checks.push((
                        check(
                            "perceptual_fidelity",
                            if ok {
                                CheckStatus::Passed
                            } else {
                                CheckStatus::Failed
                            },
                            Some(match worst {
                                Some(w) => format!(
                                    "ssimulacra2 {score:.2} (needs {t:.1}); worst region {w:.2} (needs {:.1}){colour}",
                                    t - REGION_MARGIN
                                ),
                                None => format!("ssimulacra2 {score:.2} (needs {t:.1}){colour}"),
                            }),
                        ),
                        ReasonCode::QualityThresholdNotMet,
                    ));
                }
                Err(e) => checks.push((
                    check("perceptual_fidelity", CheckStatus::NotEvaluated, Some(e)),
                    ReasonCode::DecodeFailed,
                )),
            }
        }
    }

    // 6. Gain map: identical bytes and parameters, HDR rendition scored.
    if out.original.hdr_detected {
        let hdr = gainmap::parse(original, &orig_inv)
            .and_then(|a| gainmap::parse(candidate, &cand_inv).map(|b| (a, b)));
        match hdr {
            Ok((a, b)) => {
                let same = original.get(a.gain_map.clone()) == candidate.get(b.gain_map.clone())
                    && a.params == b.params
                    && a.rgb_params == b.rgb_params;
                let mut detail = format!(
                    "gain map {}x{} {}",
                    a.map_width,
                    a.map_height,
                    if same {
                        "byte-identical, parameters unchanged"
                    } else {
                        "differs from the original"
                    }
                );
                let mut ok = same;
                if same
                    && !exact
                    && let Some(t) = out.threshold
                {
                    match hdr_reference(original, &a, &orig_img, color.as_ref())
                        .and_then(|r| r.ssimulacra2(&cand_img).map_err(|e| e.to_string()))
                    {
                        Ok(h) => {
                            out.hdr_score = Some(h);
                            ok &= h >= t;
                            detail.push_str(&format!(
                                "; HDR rendition ssimulacra2 {h:.2} (needs {t:.1}, PQ proxy, full boost)"
                            ));
                        }
                        Err(e) => {
                            checks.push((
                                check("hdr_gain_map", CheckStatus::NotEvaluated, Some(e)),
                                ReasonCode::HdrValidationUnavailable,
                            ));
                            push_motion(original, candidate, &orig_inv, &cand_inv, &mut checks);
                            push_savings(policy, out, &mut checks);
                            return checks;
                        }
                    }
                }
                checks.push((
                    check(
                        "hdr_gain_map",
                        if ok {
                            CheckStatus::Passed
                        } else {
                            CheckStatus::Failed
                        },
                        Some(detail),
                    ),
                    ReasonCode::MetadataIntegrityFailed,
                ));
            }
            Err(e) => checks.push((
                check(
                    "hdr_gain_map",
                    CheckStatus::Failed,
                    Some(format!("gain map: {e}")),
                ),
                ReasonCode::MetadataIntegrityFailed,
            )),
        }
    } else {
        checks.push((
            check("hdr_gain_map", CheckStatus::NotApplicable, None),
            ReasonCode::MetadataIntegrityFailed,
        ));
    }
    push_motion(original, candidate, &orig_inv, &cand_inv, &mut checks);
    push_savings(policy, out, &mut checks);
    checks
}

fn push_motion(
    original: &[u8],
    candidate: &[u8],
    orig_inv: &JpegInventory,
    cand_inv: &JpegInventory,
    checks: &mut Checks,
) {
    let Ok(m) = motion::parse(original, orig_inv) else {
        checks.push((
            check("motion_payload", CheckStatus::NotApplicable, None),
            ReasonCode::MetadataIntegrityFailed,
        ));
        return;
    };
    let ok = motion::parse(candidate, cand_inv)
        .is_ok_and(|c| candidate.get(c.video) == original.get(m.video.clone()));
    checks.push((
        check(
            "motion_payload",
            if ok {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            },
            Some(format!(
                "{} {} bytes {}",
                m.video_mime,
                m.video.len(),
                if ok {
                    "byte-identical"
                } else {
                    "missing or changed"
                }
            )),
        ),
        ReasonCode::MetadataIntegrityFailed,
    ));
}

pub(crate) fn push_savings(
    policy: &OptimizationPolicy,
    out: &ValidationOutcome,
    checks: &mut Checks,
) {
    let ok = policy
        .min_savings
        .is_met(out.original_bytes, out.candidate_bytes);
    checks.push((
        check(
            "minimum_savings",
            if ok {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            },
            Some(format!(
                "{} -> {} bytes (needs {:.1}% and {} bytes)",
                out.original_bytes,
                out.candidate_bytes,
                policy.min_savings.percent,
                policy.min_savings.bytes
            )),
        ),
        ReasonCode::InsufficientSavings,
    ));
}

/// Colour interpretation used for scoring (same rule as the optimizer).
fn threshold_color(
    data: &[u8],
    inv: &JpegInventory,
    scored: bool,
) -> Result<Option<ColorProfile>, String> {
    if !scored {
        return Ok(None);
    }
    match inv.icc_profile(data) {
        None => Ok(None),
        Some(icc) => ColorProfile::from_icc(&icc)
            .map(Some)
            .map_err(|e| e.to_string()),
    }
}

/// Global and worst regional SSIMULACRA2 score.
fn fidelity(
    original: &DecodedImage,
    candidate: &DecodedImage,
    color: Option<&ColorProfile>,
) -> Result<(Score, Option<f64>), String> {
    let reference = MetricReference::with_profile(original, color).map_err(|e| e.to_string())?;
    let score = reference.score(candidate).map_err(|e| e.to_string())?;
    let mut worst: Option<f64> = None;
    for rect in select_regions(original) {
        let (Some(a), Some(b)) = (original.crop(rect), candidate.crop(rect)) else {
            return Err("region out of bounds".into());
        };
        let s = MetricReference::with_profile(&a, color)
            .and_then(|r| r.ssimulacra2(&b))
            .map_err(|e| e.to_string())?;
        worst = Some(worst.map_or(s, |w| w.min(s)));
    }
    Ok((score, worst))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::optimize::{OptimizeOutcome, optimize};
    use crate::policy::Profile;
    use svelpix_codecs::{
        ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg, synthetic::photo_like,
    };

    fn source() -> Vec<u8> {
        encode_jpeg(
            &photo_like(256, 192),
            &JpegEncodeParams {
                quality: 100,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode")
    }

    #[test]
    fn accepts_the_optimizers_own_output() {
        let src = source();
        let policy = OptimizationPolicy::default();
        let res = optimize(&src, &policy, &AtomicBool::new(false));
        let OptimizeOutcome::Optimized(o) = res.outcome else {
            panic!("expected an optimized output");
        };
        let v = validate(&src, &o.bytes, &policy);
        assert!(v.passed, "{:#?}", v.report);
        assert!(v.score.is_some_and(|s| s >= 90.0));
        assert!(v.secondary_metric.is_some());
    }

    #[test]
    fn rejects_identical_file_for_savings_and_degraded_file_for_fidelity() {
        let src = source();
        let policy = OptimizationPolicy::default();
        let same = validate(&src, &src, &policy);
        assert!(!same.passed);
        assert_eq!(same.reason, Some(ReasonCode::InsufficientSavings));

        let bad = encode_jpeg(
            &photo_like(256, 192),
            &JpegEncodeParams {
                quality: 5,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode");
        let v = validate(&src, &bad, &policy);
        assert!(!v.passed);
        assert_eq!(v.reason, Some(ReasonCode::QualityThresholdNotMet));
    }

    #[test]
    fn lossless_profile_requires_identical_pixels_and_garbage_is_rejected() {
        let src = source();
        let policy = OptimizationPolicy {
            profile: Profile::Lossless,
            ..Default::default()
        };
        let res = optimize(&src, &policy, &AtomicBool::new(false));
        if let OptimizeOutcome::Optimized(o) = res.outcome {
            let v = validate(&src, &o.bytes, &policy);
            assert!(v.passed, "{:#?}", v.report);
            assert_eq!(v.pixel_exact, Some(true));
        }
        let v = validate(&src, b"not a jpeg", &policy);
        assert!(!v.passed);
        assert_eq!(v.reason, Some(ReasonCode::InvalidContainer));
    }

    #[test]
    fn dropped_metadata_fails() {
        // Source with EXIF; candidate re-encoded without it.
        let mut src = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let exif = b"Exif\0\0II*\0\x08\0\0\0\0\0";
        src.extend_from_slice(&u16::try_from(exif.len() + 2).expect("len").to_be_bytes());
        src.extend_from_slice(exif);
        src.extend_from_slice(&source()[2..]);
        let cand = encode_jpeg(
            &photo_like(256, 192),
            &JpegEncodeParams {
                quality: 90,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::Robidoux,
                progressive: false,
            },
        )
        .expect("encode");
        let v = validate(&src, &cand, &OptimizationPolicy::default());
        assert!(!v.passed);
        assert_eq!(v.reason, Some(ReasonCode::MetadataIntegrityFailed));
    }
}
