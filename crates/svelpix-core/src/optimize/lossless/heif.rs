//! Score a composed image and its salient regions after every WIC encode.
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::{
    ColorProfile, DecodedImage, PixelLayout,
    lossless::heif::{Decoded, Heif},
};

use super::{
    Candidate, CandidateSummary, CheckStatus, Checks, Error, OptimizationPolicy, OptimizeOutcome,
    Optimized, Profile, ReasonCode, ValidationOutcome, avif::Reference, check, exif_rewrite,
    reason, skip,
};
use crate::validate::validate_with_cancel;

type Failure = (ReasonCode, String);

fn failure(e: Error) -> Failure {
    (reason(&e), e.to_string())
}

fn rgb(decoded: &Decoded) -> Result<DecodedImage, Error> {
    let image = &decoded.image;
    let (Ok(width), Ok(height)) = (u16::try_from(image.width), u16::try_from(image.height)) else {
        return Err(Error::Unsupported(
            "HEIF dimensions exceed the scoring limits",
        ));
    };
    Ok(DecodedImage {
        width,
        height,
        layout: PixelLayout::Rgb,
        pixels: image.pixels.clone(),
    })
}

fn reference(source: &Heif<'_>, raster: &Decoded, profile: Profile) -> Result<Reference, Failure> {
    let threshold = profile.min_ssimulacra2().ok_or((
        ReasonCode::UnsupportedOperation,
        "HEVC re-encoding requires a scored profile".into(),
    ))?;
    let color = source
        .icc
        .map(ColorProfile::from_icc)
        .transpose()
        .map_err(|e| (ReasonCode::UnsupportedColorProfile, e.to_string()))?;
    if color.as_ref().is_some_and(ColorProfile::is_gray) {
        return Err((
            ReasonCode::UnsupportedColorProfile,
            "HEIF ICC channel mismatch".into(),
        ));
    }
    Reference::for_image(
        &rgb(raster).map_err(failure)?,
        color.as_ref(),
        threshold,
        "HEIF",
    )
}

pub(super) fn optimize(
    original: &[u8],
    source: &Heif<'_>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let rewrite = exif_rewrite(policy.strip_metadata);
    let mut evaluated = Vec::new();
    let mut search = || {
        let (mut low, mut high) = match policy.profile {
            Profile::Custom(p) if !p.is_valid() => {
                return Err((
                    ReasonCode::UnsupportedOperation,
                    "invalid custom profile".into(),
                ));
            }
            Profile::Custom(p) if p.adaptive => (p.min_quality.min(p.quality), p.quality),
            Profile::Custom(p) => (p.quality, p.quality),
            // At quality 100, ImageIO can emit 4:2:2, which cannot replace
            // the 4:2:0 source samples. Start the built-in search below it.
            _ => (1, if cfg!(target_os = "macos") { 95 } else { 100 }),
        };
        let raster = source.decode(cancelled).map_err(failure)?;
        let reference = reference(source, &raster, policy.profile)?;
        let mut best: Option<(Vec<u8>, CandidateSummary)> = None;
        for trial in 0..policy.profile.candidate_budget() {
            if low > high {
                break;
            }
            let quality = if trial == 0 {
                high
            } else {
                low + (high - low) / 2
            };
            let bytes = source
                .encode(&raster, quality, rewrite, cancelled)
                .map_err(failure)?;
            let output = Heif::parse(&bytes, false).map_err(failure)?;
            let candidate = output.decode(cancelled).map_err(failure)?;
            let (score, worst, passed) =
                reference.measure(&rgb(&candidate).map_err(failure)?, "HEIF")?;
            let summary = CandidateSummary {
                candidate: Candidate::HeifReencode { quality },
                bytes: bytes.len() as u64,
                score: Some(score),
                worst_region_score: worst,
                hdr_score: None,
                pixel_exact: false,
                passed,
            };
            evaluated.push(summary.clone());
            if passed {
                if best
                    .as_ref()
                    .is_none_or(|(current, _)| bytes.len() < current.len())
                {
                    best = Some((bytes, summary));
                }
                high = quality - 1;
            } else if trial == 0 {
                break;
            } else {
                low = quality + 1;
            }
        }
        best.ok_or_else(|| {
            (
                ReasonCode::QualityThresholdNotMet,
                "HEIF SSIMULACRA2".into(),
            )
        })
    };
    let (bytes, selected) = match search() {
        Ok(result) => result,
        Err((reason, detail)) => return skip(reason, detail, evaluated),
    };
    let validation = validate_with_cancel(original, &bytes, policy, cancel);
    if cancelled() {
        return skip(ReasonCode::Cancelled, "cancelled", evaluated);
    }
    if let Some(reason) = validation.reason {
        let detail = validation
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
        threshold: validation.threshold,
        validation: validation.report,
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
        let source = Heif::parse(original, policy.discard_hdr).map_err(failure)?;
        let output = Heif::parse(candidate, false).map_err(failure)?;
        let mut record = |id, passed, reason| {
            let status = if passed {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            };
            checks.push((check(id, status, None), reason));
        };
        let metadata = source.metadata_equal(&output, exif_rewrite(policy.strip_metadata));
        record(
            "retained_items_properties_and_colour",
            metadata,
            ReasonCode::MetadataIntegrityFailed,
        );
        if !metadata {
            return Ok(());
        }
        if source.hdr_discarded {
            record("hdr_discarded", true, ReasonCode::UnsupportedHdrVariant);
        }
        let cancelled = || cancel.load(Ordering::Relaxed);
        let raster = source.decode(cancelled).map_err(failure)?;
        let other = output.decode(cancelled).map_err(failure)?;
        let reference = reference(&source, &raster, policy.profile)?;
        let (score, worst, passed) = reference.measure(&rgb(&other).map_err(failure)?, "HEIF")?;
        out.threshold = Some(reference.threshold);
        out.score = Some(score);
        out.worst_region_score = worst;
        record("ssimulacra2", passed, ReasonCode::QualityThresholdNotMet);
        Ok(())
    };
    if let Err((reason, detail)) = compare() {
        checks.push((
            check("heif_fidelity", CheckStatus::Failed, Some(detail)),
            reason,
        ));
    }
}
