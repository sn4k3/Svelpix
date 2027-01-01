//! VP8 uses the JPEG profile's quality gates. VP8L is always pixel exact.
#[path = "animated_webp.rs"]
mod animated;
pub(super) use animated::optimize as optimize_animation;

use super::{
    Candidate, CandidateSummary, CheckStatus, Checks, Error, OptimizationPolicy, OptimizeOutcome,
    Optimized, Profile, ReasonCode, ValidationOutcome, Webp, check, exif_rewrite, reason, skip,
};
use crate::regions::{REGION_MARGIN, select_regions};
use crate::search::{QualitySearch, margin};
use std::sync::atomic::{AtomicBool, Ordering};
use svelpix_codecs::lossless::webp::has_animation_flag;
use svelpix_codecs::{ColorProfile, DecodedImage, MetricReference, Rect};

type Failure = (ReasonCode, String);

fn failure(error: Error) -> Failure {
    (reason(&error), error.to_string())
}
fn metric_error(error: impl ToString) -> Failure {
    (ReasonCode::DecodeFailed, error.to_string())
}

struct Reference {
    global: MetricReference,
    regions: Vec<(Rect, MetricReference)>,
    threshold: f64,
}

fn color_profile(icc: Option<&[u8]>) -> Result<Option<ColorProfile>, Failure> {
    let color = icc
        .map(ColorProfile::from_icc)
        .transpose()
        .map_err(|e| (ReasonCode::UnsupportedColorProfile, e.to_string()))?;
    if color.as_ref().is_some_and(ColorProfile::is_gray) {
        return Err((
            ReasonCode::UnsupportedColorProfile,
            "WebP requires an RGB profile".into(),
        ));
    }
    Ok(color)
}

fn threshold(profile: Profile) -> Result<f64, Failure> {
    profile
        .min_ssimulacra2()
        .ok_or((ReasonCode::UnsupportedOperation, "lossy WebP".into()))
}

fn search_range(profile: Profile) -> Result<(u8, u8), Failure> {
    match profile {
        Profile::Custom(p) if !p.is_valid() => Err((
            ReasonCode::UnsupportedOperation,
            "invalid custom profile".into(),
        )),
        Profile::Custom(p) => Ok((
            if p.adaptive {
                p.min_quality.min(p.quality)
            } else {
                p.quality
            },
            p.quality,
        )),
        _ => Ok((1, 100)),
    }
}

fn alpha_equal(first: &[u8], second: &[u8]) -> bool {
    first
        .iter()
        .skip(3)
        .step_by(4)
        .eq(second.iter().skip(3).step_by(4))
}

impl Reference {
    fn new(
        image: &DecodedImage,
        color: Option<&ColorProfile>,
        threshold: f64,
    ) -> Result<Self, Failure> {
        let global = MetricReference::with_profile(image, color).map_err(metric_error)?;
        let mut regions = Vec::new();
        for rect in select_regions(image) {
            let tile = image
                .crop(rect)
                .ok_or_else(|| metric_error("region out of bounds"))?;
            regions.push((
                rect,
                MetricReference::with_profile(&tile, color).map_err(metric_error)?,
            ));
        }
        Ok(Self {
            global,
            regions,
            threshold,
        })
    }

    /// How far a measurement is above (or below) the gates.
    fn margin(&self, result: &Measurement) -> f64 {
        margin(result.score, result.worst, self.threshold)
    }

    fn measure(
        &self,
        image: &DecodedImage,
        alpha: bool,
        exact: bool,
    ) -> Result<Measurement, Failure> {
        let measured = self.global.score(image).map_err(metric_error)?;
        let score = measured.ssimulacra2;
        let mut worst: Option<f64> = None;
        if score >= self.threshold {
            for (rect, reference) in &self.regions {
                let tile = image
                    .crop(*rect)
                    .ok_or_else(|| metric_error("region out of bounds"))?;
                let region = reference.ssimulacra2(&tile).map_err(metric_error)?;
                worst = Some(worst.map_or(region, |w| w.min(region)));
            }
        }
        Ok(Measurement {
            score,
            worst,
            alpha,
            exact,
            colours_kept: measured.wrong_colour.is_none(),
        })
    }
}

struct Measurement {
    score: f64,
    worst: Option<f64>,
    alpha: bool,
    exact: bool,
    colours_kept: bool,
}
impl Measurement {
    fn meets(&self, threshold: f64) -> bool {
        self.score >= threshold
            && self.colours_kept
            && self
                .worst
                .is_none_or(|score| score >= threshold - REGION_MARGIN)
    }
}

pub(super) fn optimize(
    original: &[u8],
    source: &Webp<'_>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let mut evaluated = Vec::new();
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    let mut search = || -> Result<Vec<u8>, Failure> {
        let (low, high) = search_range(policy.profile)?;
        let color = color_profile(source.icc)?;
        let rgba = source.decode().map_err(failure)?;
        let reference = Reference::new(
            &source.rgb(&rgba),
            color.as_ref(),
            threshold(policy.profile)?,
        )?;
        let mut best: Option<Vec<u8>> = None;
        // Search for the lowest passing quality, keeping the smallest complete RIFF across all successful trials.
        let mut search = QualitySearch::new(low, high);
        for _ in 0..policy.profile.candidate_budget() {
            if cancel.load(Ordering::Relaxed) {
                return Err((ReasonCode::Cancelled, "cancelled".into()));
            }
            let Some(quality) = search.next() else {
                break;
            };
            let bytes = source
                .encode(&rgba, quality, exif_rewrite(policy.strip_metadata))
                .map_err(failure)?;
            let encoded = Webp::parse(&bytes).map_err(failure)?;
            let back = encoded.decode().map_err(failure)?;
            let result =
                reference.measure(&encoded.rgb(&back), alpha_equal(&rgba, &back), rgba == back)?;
            let passed = result.alpha && result.meets(reference.threshold);
            evaluated.push(CandidateSummary {
                candidate: Candidate::WebpReencode { quality },
                bytes: bytes.len() as u64,
                score: Some(result.score),
                worst_region_score: result.worst,
                hdr_score: None,
                pixel_exact: result.exact,
                passed,
            });
            if passed && best.as_ref().is_none_or(|b| bytes.len() < b.len()) {
                best = Some(bytes)
            }
            search.record(quality, reference.margin(&result), passed);
        }
        best.ok_or_else(|| {
            (
                ReasonCode::QualityThresholdNotMet,
                "WebP SSIMULACRA2".into(),
            )
        })
    };
    let bytes = match search() {
        Ok(b) => b,
        Err((code, detail)) => return skip(code, detail, evaluated),
    };
    finish(original, bytes, policy, cancel, evaluated)
}

fn finish(
    original: &[u8],
    bytes: Vec<u8>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    evaluated: Vec<CandidateSummary>,
) -> OptimizeOutcome {
    let validation = crate::validate::validate_with_cancel(original, &bytes, policy, cancel);
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    if let Some(reason) = validation.reason {
        return skip(
            reason,
            validation
                .report
                .checks
                .iter()
                .find(|c| c.status == CheckStatus::Failed)
                .and_then(|c| c.detail.clone())
                .unwrap_or_default(),
            evaluated,
        );
    }
    let Some(selected) = evaluated
        .iter()
        .filter(|c| c.passed)
        .min_by_key(|c| c.bytes)
        .cloned()
    else {
        return skip(ReasonCode::QualityThresholdNotMet, "WebP", evaluated);
    };
    OptimizeOutcome::Optimized(Optimized {
        original_bytes: original.len() as u64,
        output_bytes: bytes.len() as u64,
        threshold: validation.threshold,
        validation: validation.report,
        selected,
        evaluated,
        bytes,
    })
}

pub(super) fn validate(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    checks: &mut Checks,
    cancel: &AtomicBool,
) {
    if has_animation_flag(original) || has_animation_flag(candidate) {
        animated::validate(original, candidate, policy, out, checks, cancel);
        return;
    }
    let mut compare = || -> Result<(), Failure> {
        let a = Webp::parse(original).map_err(failure)?;
        let b = Webp::parse(candidate).map_err(failure)?;
        let mut record = |id, passed: bool, reason| {
            checks.push((
                check(
                    id,
                    if passed {
                        CheckStatus::Passed
                    } else {
                        CheckStatus::Failed
                    },
                    None,
                ),
                reason,
            ));
        };
        let compatible = a.dimensions == b.dimensions && a.lossless == b.lossless;
        record(
            "webp_coding_and_dimensions",
            compatible,
            ReasonCode::InvalidContainer,
        );
        if !compatible {
            return Ok(());
        }
        record(
            "retained_chunks_byte_exact",
            a.metadata_equal(&b, exif_rewrite(policy.strip_metadata)),
            ReasonCode::MetadataIntegrityFailed,
        );
        if a.lossless {
            let exact = a.decode().map_err(failure)? == b.decode().map_err(failure)?;
            out.pixel_exact = Some(exact);
            record(
                "decoded_pixels_exact",
                exact,
                ReasonCode::QualityThresholdNotMet,
            );
        } else {
            let color = color_profile(a.icc)?;
            let rgba = a.decode().map_err(failure)?;
            let back = b.decode().map_err(failure)?;
            let reference =
                Reference::new(&a.rgb(&rgba), color.as_ref(), threshold(policy.profile)?)?;
            let result =
                reference.measure(&b.rgb(&back), alpha_equal(&rgba, &back), rgba == back)?;
            out.score = Some(result.score);
            out.threshold = Some(reference.threshold);
            out.worst_region_score = result.worst;
            out.pixel_exact = Some(result.exact);
            record(
                "alpha_exact",
                result.alpha,
                ReasonCode::QualityThresholdNotMet,
            );
            record(
                "ssimulacra2",
                result.meets(reference.threshold),
                ReasonCode::QualityThresholdNotMet,
            );
        }
        Ok(())
    };
    if let Err((reason, detail)) = compare() {
        checks.push((
            check("webp_decode_and_score", CheckStatus::Failed, Some(detail)),
            reason,
        ));
    }
}
