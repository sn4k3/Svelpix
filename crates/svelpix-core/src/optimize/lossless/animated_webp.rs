//! Search one quality for the VP8 frames, checking the displayed canvases.

use super::{
    Candidate, CandidateSummary, CheckStatus, Checks, Error, Failure, Measurement,
    OptimizationPolicy, OptimizeOutcome, Profile, QualitySearch, ReasonCode, Reference,
    ValidationOutcome, alpha_equal, check, color_profile, exif_rewrite, failure, finish, margin,
    search_range, skip, threshold,
};
use std::sync::atomic::{AtomicBool, Ordering};
use svelpix_codecs::lossless::{
    animation::{SEARCH_PIXEL_LIMIT, WebpFrames},
    webp::AnimatedWebp,
};
use svelpix_codecs::{ColorProfile, DecodedImage, PixelLayout};

fn cancelled(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(failure(Error::Cancelled));
    }
    Ok(())
}

fn score_threshold(source: &AnimatedWebp<'_>, profile: Profile) -> Result<Option<f64>, Failure> {
    if profile == Profile::Lossless || source.frames.iter().all(|frame| frame.lossless) {
        return Ok(None);
    }
    let (width, height) = source.dimensions;
    let work = (source.frames.len() as u64).saturating_mul(u64::from(width) * u64::from(height));
    if work > SEARCH_PIXEL_LIMIT || u16::try_from(width).is_err() || u16::try_from(height).is_err()
    {
        return Err(failure(Error::Resource("lossy WebP animation search")));
    }
    threshold(profile).map(Some)
}

fn shown_rgb(dimensions: (u16, u16), rgba: &[u8]) -> DecodedImage {
    DecodedImage {
        width: dimensions.0,
        height: dimensions.1,
        layout: PixelLayout::Rgb,
        pixels: rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| if a == 0 { [0; 3] } else { [r, g, b] })
            .collect(),
    }
}

struct Comparison {
    measurement: Measurement,
    lossless_exact: bool,
}

struct Pair<'a, 'b> {
    source: &'a AnimatedWebp<'b>,
    candidate: &'a AnimatedWebp<'b>,
    original: &'b [u8],
    output: &'b [u8],
}

impl Pair<'_, '_> {
    fn structure_equal(&self, policy: &OptimizationPolicy) -> bool {
        self.source
            .retained_chunks_equal(self.candidate, exif_rewrite(policy.strip_metadata))
            && self
                .source
                .frames
                .iter()
                .zip(&self.candidate.frames)
                .all(|(a, b)| a.coding_equal(b))
    }

    fn compare(
        &self,
        budget: u64,
        gate: Option<f64>,
        color: Option<&ColorProfile>,
        cancel: &AtomicBool,
    ) -> Result<Comparison, Failure> {
        let mut result = Comparison {
            lossless_exact: true,
            measurement: Measurement {
                score: 100.,
                worst: None,
                alpha: true,
                exact: true,
                colours_kept: true,
            },
        };
        for (a, b) in self.source.frames.iter().zip(&self.candidate.frames) {
            cancelled(cancel)?;
            let first = a.decode().map_err(failure)?;
            if a.image_equal(b) {
                continue;
            }
            let second = b.decode().map_err(failure)?;
            let exact = first == second;
            result.measurement.exact &= exact;
            result.measurement.alpha &= alpha_equal(&first, &second);
            result.lossless_exact &= if a.lossless { exact } else { gate.is_some() };
            if !result.lossless_exact || !result.measurement.alpha {
                return Ok(result);
            }
        }
        let mut first = WebpFrames::new(self.original, budget).map_err(failure)?;
        let mut second = WebpFrames::new(self.output, budget).map_err(failure)?;
        let dimensions = (first.width as u16, first.height as u16);
        for _ in &self.source.frames {
            cancelled(cancel)?;
            let canvas = |frame: Option<Result<_, Error>>| {
                frame
                    .ok_or_else(|| failure(Error::Invalid("WebP frame count")))?
                    .map_err(failure)
            };
            let a = canvas(first.next())?;
            let b = canvas(second.next())?;
            if a.rgba == b.rgba {
                continue;
            }
            result.measurement.exact = false;
            if !alpha_equal(&a.rgba, &b.rgba) {
                result.measurement.alpha = false;
                break;
            }
            let Some(gate) = gate else {
                result.lossless_exact = false;
                break;
            };
            let reference = Reference::new(&shown_rgb(dimensions, &a.rgba), color, gate)?;
            let measured = reference.measure(&shown_rgb(dimensions, &b.rgba), true, false)?;
            result.measurement.score = result.measurement.score.min(measured.score);
            result.measurement.colours_kept &= measured.colours_kept;
            if let Some(worst) = measured.worst {
                result.measurement.worst =
                    Some(result.measurement.worst.map_or(worst, |min| min.min(worst)));
            }
            if !measured.meets(gate) {
                break;
            }
        }
        Ok(result)
    }
}

pub(in super::super) fn optimize(
    original: &[u8],
    source: &AnimatedWebp<'_>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let mut evaluated = Vec::new();
    let mut run = || -> Result<Vec<u8>, Failure> {
        cancelled(cancel)?;
        let gate = score_threshold(source, policy.profile)?
            .ok_or_else(|| failure(Error::Unsupported("lossy WebP")))?;
        let (low, high) = search_range(policy.profile)?;
        let color = color_profile(source.icc)?;
        let is_cancelled = || cancel.load(Ordering::Relaxed);
        source.check_images(is_cancelled).map_err(failure)?;
        let lossless = source
            .optimize(None, exif_rewrite(policy.strip_metadata), is_cancelled)
            .map_err(failure)?;
        let baseline = AnimatedWebp::parse(&lossless).map_err(failure)?;
        let mut search = QualitySearch::new(low, high);
        let mut best: Option<Vec<u8>> = None;
        for _ in 0..policy.profile.candidate_budget() {
            cancelled(cancel)?;
            let Some(quality) = search.next() else { break };
            let output = baseline
                .optimize(Some(quality), None, is_cancelled)
                .map_err(failure)?;
            let candidate = AnimatedWebp::parse(&output).map_err(failure)?;
            let pair = Pair {
                source,
                candidate: &candidate,
                original,
                output: &output,
            };
            if !pair.structure_equal(policy) {
                return Err((
                    ReasonCode::MetadataIntegrityFailed,
                    "WebP animation chunks".into(),
                ));
            }
            let result = pair.compare(
                policy.limits.memory_budget_bytes,
                Some(gate),
                color.as_ref(),
                cancel,
            )?;
            let measurement = result.measurement;
            let exact = result.lossless_exact && measurement.alpha;
            let passed = exact && measurement.meets(gate);
            evaluated.push(CandidateSummary {
                candidate: Candidate::WebpReencode { quality },
                bytes: output.len() as u64,
                score: exact.then_some(measurement.score),
                worst_region_score: measurement.worst,
                hdr_score: None,
                pixel_exact: measurement.exact,
                passed,
            });
            let distance = if exact {
                margin(measurement.score, measurement.worst, gate)
            } else {
                -100.
            };
            search.record(quality, distance, passed);
            if passed && best.as_ref().is_none_or(|bytes| output.len() < bytes.len()) {
                best = Some(output);
            }
        }
        best.ok_or_else(|| {
            (
                ReasonCode::QualityThresholdNotMet,
                "WebP animation SSIMULACRA2".into(),
            )
        })
    };
    match run() {
        Ok(bytes) => finish(original, bytes, policy, cancel, evaluated),
        Err((reason, detail)) => skip(reason, detail, evaluated),
    }
}

pub(super) fn validate(
    original: &[u8],
    output: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    checks: &mut Checks,
    cancel: &AtomicBool,
) {
    let mut compare = || -> Result<(), Failure> {
        let source = AnimatedWebp::parse(original).map_err(failure)?;
        let candidate = AnimatedWebp::parse(output).map_err(failure)?;
        let pair = Pair {
            source: &source,
            candidate: &candidate,
            original,
            output,
        };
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
        let retained = pair.structure_equal(policy);
        record(
            "retained_chunks_byte_exact",
            retained,
            ReasonCode::MetadataIntegrityFailed,
        );
        if !retained {
            return Ok(());
        }
        let gate = score_threshold(&source, policy.profile)?;
        let color = if gate.is_some() {
            color_profile(source.icc)?
        } else {
            None
        };
        let result = pair.compare(
            policy.limits.memory_budget_bytes,
            gate,
            color.as_ref(),
            cancel,
        )?;
        let measurement = result.measurement;
        out.pixel_exact = Some(measurement.exact && result.lossless_exact);
        record(
            "alpha_exact",
            measurement.alpha,
            ReasonCode::QualityThresholdNotMet,
        );
        if let Some(gate) = gate {
            record(
                "decoded_lossless_frames_exact",
                result.lossless_exact,
                ReasonCode::QualityThresholdNotMet,
            );
            if result.lossless_exact && measurement.alpha {
                out.score = Some(measurement.score);
                out.worst_region_score = measurement.worst;
                out.threshold = Some(gate);
                record(
                    "ssimulacra2",
                    measurement.meets(gate),
                    ReasonCode::QualityThresholdNotMet,
                );
            }
        } else {
            record(
                "composited_frames_and_timing_exact",
                result.lossless_exact,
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
