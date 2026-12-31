//! Scored AVIF candidates with the same regional gate as JPEG.
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::{
    ColorProfile, MetricReference, Rect,
    lossless::avif::{Avif, Raster},
};

use super::{
    Candidate, CandidateSummary, CheckStatus, Checks, Error, OptimizationPolicy, OptimizeOutcome,
    Optimized, Profile, ReasonCode, ValidationOutcome, check, exif_rewrite, reason, skip, validate,
};
use crate::regions::{REGION_MARGIN, select_regions};
use crate::search::{QualitySearch, Start, margin};

type Failure = (ReasonCode, String);

fn failure(e: Error) -> Failure {
    (reason(&e), e.to_string())
}

pub(super) struct Reference {
    global: MetricReference,
    regions: Vec<(Rect, MetricReference)>,
    pub(super) threshold: f64,
}

impl Reference {
    fn new(source: &Avif<'_>, raster: &Raster, profile: Profile) -> Result<Self, Failure> {
        let threshold = profile.min_ssimulacra2().ok_or((
            ReasonCode::UnsupportedOperation,
            "AVIF requires a scored profile".into(),
        ))?;
        let color = source
            .icc
            .map(ColorProfile::from_icc)
            .transpose()
            .map_err(|e| (ReasonCode::UnsupportedColorProfile, e.to_string()))?;
        // Colour hidden under a transparent pixel never counts.
        let image = raster.visible_rgb();
        if color.as_ref().is_some_and(|profile| {
            profile.is_gray() != (image.layout == svelpix_codecs::PixelLayout::Gray)
        }) {
            return Err((
                ReasonCode::UnsupportedColorProfile,
                "AVIF ICC channel mismatch".into(),
            ));
        }
        Self::for_image(&image, color.as_ref(), threshold, "AVIF")
    }

    pub(super) fn for_image(
        image: &svelpix_codecs::DecodedImage,
        color: Option<&ColorProfile>,
        threshold: f64,
        format: &str,
    ) -> Result<Self, Failure> {
        let metric = |image| {
            MetricReference::with_profile(image, color)
                .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))
        };
        let global = metric(image)?;
        let mut regions = Vec::new();
        for rect in select_regions(image) {
            let tile = image
                .crop(rect)
                .ok_or((ReasonCode::DecodeFailed, format!("{format} metric region")))?;
            regions.push((
                rect,
                MetricReference::with_profile(&tile, color)
                    .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))?,
            ));
        }
        Ok(Self {
            global,
            regions,
            threshold,
        })
    }

    pub(super) fn measure(
        &self,
        image: &svelpix_codecs::DecodedImage,
        format: &str,
    ) -> Result<(f64, Option<f64>, bool), Failure> {
        let metric = |reference: &MetricReference, image| {
            reference
                .ssimulacra2(image)
                .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))
        };
        let score = metric(&self.global, image)?;
        let mut worst: Option<f64> = None;
        if score >= self.threshold {
            for (rect, reference) in &self.regions {
                let tile = image
                    .crop(*rect)
                    .ok_or((ReasonCode::DecodeFailed, format!("{format} metric region")))?;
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

pub(super) fn optimize(
    original: &[u8],
    source: &Avif<'_>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let mut evaluated = Vec::new();
    let mut search = || {
        let raster = source.decode().map_err(failure)?;
        let reference = Reference::new(source, &raster, policy.profile)?;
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
        let mut search = QualitySearch::starting_at(low, high, Start::avif(reference.threshold));
        for _ in 0..policy.profile.candidate_budget() {
            if cancel.load(Ordering::Relaxed) {
                return Err((ReasonCode::Cancelled, "cancelled".into()));
            }
            let Some(quality) = search.next() else {
                break;
            };
            let quantizer = 1 + (u16::from(100 - quality) * 254 / 99) as u8;
            let bytes = source
                .encode_with_speed(
                    &raster,
                    quantizer,
                    exif_rewrite(policy.strip_metadata),
                    policy.codecs.avif_speed,
                )
                .map_err(failure)?;
            let output = Avif::parse(&bytes).map_err(failure)?;
            let candidate = output.decode().map_err(failure)?;
            if raster.signal != candidate.signal || raster.alpha() != candidate.alpha() {
                return Err((
                    ReasonCode::UnsupportedOperation,
                    "AVIF encoder changed the sample format, colour signalling or transparency"
                        .into(),
                ));
            }
            let (score, worst, passed) = reference.measure(&candidate.visible_rgb(), "AVIF")?;
            let size = bytes.len() as u64;
            let summary = CandidateSummary {
                candidate: Candidate::AvifReencode { quality },
                bytes: size,
                score: Some(score),
                worst_region_score: worst,
                hdr_score: None,
                pixel_exact: false,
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
                "AVIF SSIMULACRA2".into(),
            )
        })
    };
    let (bytes, selected) = match search() {
        Ok(result) => result,
        Err((reason, detail)) => return skip(reason, detail, evaluated),
    };
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    let report = validate(original, &bytes, policy);
    if cancel.load(Ordering::Relaxed) {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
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
) {
    let mut compare = || -> Result<(), Failure> {
        let a = Avif::parse(original).map_err(failure)?;
        let b = Avif::parse(candidate).map_err(failure)?;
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
        let metadata = a.metadata_equal(&b, exif_rewrite(policy.strip_metadata));
        record(
            "retained_items_and_properties",
            metadata,
            ReasonCode::MetadataIntegrityFailed,
        );
        record(
            "avif_dimensions",
            a.dimensions == b.dimensions,
            ReasonCode::InvalidContainer,
        );
        if a.dimensions != b.dimensions || !metadata {
            return Ok(());
        }
        let raster = a.decode().map_err(failure)?;
        let other = b.decode().map_err(failure)?;
        let identical_signal = raster.signal == other.signal;
        record(
            "avif_sample_format_and_colour",
            identical_signal,
            ReasonCode::UnsupportedOperation,
        );
        if !identical_signal {
            return Ok(());
        }
        if raster.alpha().is_some() || other.alpha().is_some() {
            let exact = raster.alpha() == other.alpha();
            record(
                "transparency_exact",
                exact,
                ReasonCode::QualityThresholdNotMet,
            );
            if !exact {
                return Ok(());
            }
        }
        let reference = Reference::new(&a, &raster, policy.profile)?;
        let (score, worst, passed) = reference.measure(&other.visible_rgb(), "AVIF")?;
        out.threshold = Some(reference.threshold);
        out.score = Some(score);
        out.worst_region_score = worst;
        record("ssimulacra2", passed, ReasonCode::QualityThresholdNotMet);
        Ok(())
    };
    if let Err((reason, detail)) = compare() {
        checks.push((
            check("avif_fidelity", CheckStatus::Failed, Some(detail)),
            reason,
        ));
    }
}

/// Working memory of one file; `base` is the estimate of a lossless job.
pub(crate) fn raster_memory(base: u64, pixels: u64, bytes: u64) -> u64 {
    base.saturating_add(32 << 20)
        .saturating_add(pixels.saturating_mul(160))
        .saturating_add(bytes.saturating_mul(4))
}
