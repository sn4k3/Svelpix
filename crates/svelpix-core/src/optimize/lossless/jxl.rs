//! JPEG XL same-format optimization and independent fidelity checks.
use super::{
    Candidate, CandidateSummary, CheckStatus, Checks, Error, OptimizationPolicy, OptimizeOutcome,
    Optimized, Profile, ReasonCode, ValidationOutcome, check, exif_rewrite, reason, skip,
};
use crate::{
    regions::{REGION_MARGIN, select_regions},
    search::{QualitySearch, Start, margin},
    validate::validate_with_cancel,
};
use std::sync::atomic::{AtomicBool, Ordering};
use svelpix_codecs::{
    ColorProfile, MetricReference, Rect,
    lossless::jxl::{Jxl, Raster},
};

type Failure = (ReasonCode, String);

fn failure(e: Error) -> Failure {
    (reason(&e), e.to_string())
}

struct Reference {
    global: MetricReference,
    regions: Vec<(Rect, MetricReference)>,
    threshold: f64,
}

impl Reference {
    fn new(raster: &Raster, profile: Profile) -> Result<Self, Failure> {
        let threshold = profile.min_ssimulacra2().ok_or((
            ReasonCode::UnsupportedOperation,
            "JPEG XL requires a scored profile".into(),
        ))?;
        let color = Some(
            ColorProfile::from_icc(&raster.rendered_icc)
                .map_err(|e| (ReasonCode::UnsupportedColorProfile, e.to_string()))?,
        );
        let image = raster.metric_image().map_err(failure)?;
        if color.as_ref().is_some_and(|profile| {
            profile.is_gray() != (image.layout == svelpix_codecs::PixelLayout::Gray)
        }) {
            return Err((
                ReasonCode::UnsupportedColorProfile,
                "AVIF ICC channel mismatch".into(),
            ));
        }
        let metric = |image| {
            MetricReference::with_profile(image, color.as_ref())
                .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))
        };
        let global = metric(&image)?;
        let mut regions = Vec::new();
        for rect in select_regions(&image) {
            let tile = image
                .crop(rect)
                .ok_or((ReasonCode::DecodeFailed, "AVIF metric region".into()))?;
            regions.push((
                rect,
                MetricReference::with_profile(&tile, color.as_ref())
                    .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))?,
            ));
        }
        Ok(Self {
            global,
            regions,
            threshold,
        })
    }

    fn measure(&self, candidate: &Raster) -> Result<(f64, Option<f64>, bool), Failure> {
        let image = candidate.metric_image().map_err(failure)?;
        let metric = |reference: &MetricReference, image| {
            reference
                .ssimulacra2(image)
                .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))
        };
        let score = metric(&self.global, &image)?;
        let mut worst: Option<f64> = None;
        if score >= self.threshold {
            for (rect, reference) in &self.regions {
                let tile = image
                    .crop(*rect)
                    .ok_or((ReasonCode::DecodeFailed, "AVIF metric region".into()))?;
                let local = reference
                    .ssimulacra2(&tile)
                    .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))?;
                worst = Some(worst.map_or(local, |old| old.min(local)));
            }
        }
        Ok((
            score,
            worst,
            score >= self.threshold
                && worst.is_none_or(|value| value >= self.threshold - REGION_MARGIN),
        ))
    }
}

fn same_layout(original: &Raster, output: &Raster) -> bool {
    original.dimensions == output.dimensions
        && original.depth == output.depth
        && original.channels == output.channels
}

fn same_colour(original: &Raster, output: &Raster) -> bool {
    original.rendered_icc == output.rendered_icc
        && original
            .original_icc
            .as_ref()
            .is_none_or(|profile| output.original_icc.as_ref() == Some(profile))
}

pub(super) fn optimize(
    original: &[u8],
    source: &Jxl<'_>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let budget = policy.limits.memory_budget_bytes;
    let mut evaluated = Vec::new();
    let mut search = || {
        let raster = source
            .decode(budget, cancel, policy.profile == Profile::Lossless, true)
            .map_err(failure)?;
        let rewrite = exif_rewrite(policy.strip_metadata);
        if raster.lossless {
            let bytes = source
                .encode_with_effort(
                    &raster,
                    None,
                    rewrite,
                    policy.unsigned_copies,
                    cancel,
                    policy.codecs.jxl_effort,
                )
                .map_err(failure)?;
            let summary = CandidateSummary {
                bytes: bytes.len() as u64,
                candidate: Candidate::LosslessReencode,
                score: None,
                worst_region_score: None,
                hdr_score: None,
                pixel_exact: false,
                passed: false,
            };
            evaluated.push(summary.clone());
            return Ok((bytes, summary));
        }
        let reference = Reference::new(&raster, policy.profile)?;
        let (low, high) = match policy.profile {
            Profile::Custom(p) if !p.is_valid() => {
                return Err((
                    ReasonCode::UnsupportedOperation,
                    "invalid custom profile".into(),
                ));
            }
            Profile::Custom(p) if p.adaptive => (p.min_quality.min(p.quality), p.quality),
            Profile::Custom(p) => (p.quality, p.quality),
            _ => (1, 100),
        };
        let mut best: Option<(Vec<u8>, CandidateSummary)> = None;
        let mut search = QualitySearch::starting_at(low, high, Start::jxl(reference.threshold));
        for _ in 0..policy.profile.candidate_budget() {
            if cancel.load(Ordering::Relaxed) {
                return Err((ReasonCode::Cancelled, "cancelled".into()));
            }
            let Some(quality) = search.next() else {
                break;
            };
            // Search the quality range at positive distances. The highest
            // quality remains VarDCT; distance zero would request lossless.
            let distance = 0.01 + f32::from(100 - quality) * 0.08;
            let bytes = source
                .encode_with_effort(
                    &raster,
                    Some(distance),
                    rewrite,
                    policy.unsigned_copies,
                    cancel,
                    policy.codecs.jxl_effort,
                )
                .map_err(failure)?;
            let output = Jxl::parse(&bytes)
                .map_err(failure)?
                .decode(budget, cancel, false, false)
                .map_err(failure)?;
            if !same_layout(&raster, &output) {
                return Err((
                    ReasonCode::InvalidContainer,
                    "JPEG XL encoder changed the sample format".into(),
                ));
            }
            if !same_colour(&raster, &output) {
                return Err((
                    ReasonCode::UnsupportedColorProfile,
                    "JPEG XL encoder changed the colour profile".into(),
                ));
            }
            let (score, worst, passes_score) = reference.measure(&output)?;
            let passed = passes_score && raster.alpha_equal(&output);
            let size = bytes.len() as u64;
            let summary = CandidateSummary {
                candidate: Candidate::JxlReencode { quality },
                bytes: size,
                score: Some(score),
                worst_region_score: worst,
                hdr_score: None,
                pixel_exact: raster.samples == output.samples,
                passed,
            };
            evaluated.push(summary.clone());
            if passed
                && best
                    .as_ref()
                    .is_none_or(|(current, _)| bytes.len() < current.len())
            {
                best = Some((bytes, summary));
            }
            search.record(quality, margin(score, worst, reference.threshold), passed);
            // Only higher qualities can pass now, and they are larger still.
            if !passed
                && search.next().is_some()
                && !policy.min_savings.is_met(original.len() as u64, size)
            {
                if best.is_some() {
                    break;
                }
                return Err((
                    ReasonCode::InsufficientSavings,
                    format!(
                        "quality {quality} misses the target and already takes {size} of {} bytes",
                        original.len()
                    ),
                ));
            }
        }
        best.ok_or_else(|| {
            (
                ReasonCode::QualityThresholdNotMet,
                "JPEG XL SSIMULACRA2 or alpha".into(),
            )
        })
    };
    let (bytes, mut selected) = match search() {
        Ok(result) => result,
        Err((code, detail)) => return skip(code, detail, evaluated),
    };
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    let report = validate_with_cancel(original, &bytes, policy, cancel);
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    if selected.candidate.is_lossless() {
        selected.pixel_exact = report.pixel_exact.unwrap_or(false);
        selected.passed = report.passed;
        evaluated[0] = selected.clone();
    }
    if let Some(reason) = report.reason {
        let detail = report
            .report
            .checks
            .iter()
            .find(|c| c.status == CheckStatus::Failed)
            .and_then(|c| c.detail.clone())
            .unwrap_or_default();
        return skip(reason, detail, evaluated);
    }
    OptimizeOutcome::Optimized(Optimized {
        original_bytes: original.len() as u64,
        output_bytes: bytes.len() as u64,
        threshold: report.threshold,
        validation: report.report,
        bytes,
        selected,
        evaluated,
    })
}

pub(super) fn checks(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    checks: &mut Checks,
    cancel: &AtomicBool,
) {
    let mut compare = || -> Result<(), Failure> {
        let a = Jxl::parse(original).map_err(failure)?;
        let b = Jxl::parse(candidate).map_err(failure)?;
        let mut record = |id, passed, reason| {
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
            ))
        };
        let metadata = a
            .metadata_equal(
                &b,
                exif_rewrite(policy.strip_metadata),
                policy.unsigned_copies,
            )
            .map_err(failure)?;
        record(
            "retained_boxes_byte_exact",
            metadata,
            ReasonCode::MetadataIntegrityFailed,
        );
        if !metadata {
            return Ok(());
        }
        if a.credentials {
            record(
                "content_credentials_omitted",
                !b.credentials && policy.unsigned_copies,
                ReasonCode::ContentCredentials,
            );
        }
        let budget = policy.limits.memory_budget_bytes;
        let original = a
            .decode(budget, cancel, policy.profile == Profile::Lossless, true)
            .map_err(failure)?;
        let output = b
            .decode(budget, cancel, original.lossless, false)
            .map_err(failure)?;
        let layout = same_layout(&original, &output);
        record("jxl_sample_format", layout, ReasonCode::InvalidContainer);
        let colour = same_colour(&original, &output);
        record(
            "jxl_colour_profile",
            colour,
            ReasonCode::MetadataIntegrityFailed,
        );
        if !layout || !colour {
            return Ok(());
        }
        let exact = original.samples == output.samples;
        out.pixel_exact = Some(exact);
        if original.lossless {
            record(
                "decoded_pixels_exact",
                exact,
                ReasonCode::QualityThresholdNotMet,
            );
        } else {
            record(
                "alpha_exact",
                original.alpha_equal(&output),
                ReasonCode::QualityThresholdNotMet,
            );
            let reference = Reference::new(&original, policy.profile)?;
            let (score, worst, passed) = reference.measure(&output)?;
            out.threshold = Some(reference.threshold);
            out.score = Some(score);
            out.worst_region_score = worst;
            record("ssimulacra2", passed, ReasonCode::QualityThresholdNotMet);
        }
        Ok(())
    };
    if let Err((reason, detail)) = compare() {
        checks.push((
            check("jxl_fidelity", CheckStatus::Failed, Some(detail)),
            reason,
        ));
    }
}
