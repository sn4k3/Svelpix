//! Adaptive same-format JPEG optimization.
//!
//! Every candidate is serialized into a *complete* file (original metadata
//! prefix + new codestream), re-parsed and decoded at full resolution.
//! Acceptance is based on that final serialized output only. No candidate is
//! derived from a previous candidate.
//!
//! Two candidate kinds exist:
//! * lossless transcodes (entropy coding rebuilt, DCT coefficients untouched),
//!   accepted only if the decoded pixels are bit-identical to the original's;
//! * re-encodes at a searched quality, accepted only if their SSIMULACRA2
//!   score against the decoded original meets the profile threshold.
//!
//! Lossless uses only the first kind. Adaptive profiles try both. Custom
//! profiles evaluate exactly the requested encoding, or (adaptive custom)
//! search its quality with the requested sampling, tables and coding; the
//! checks are the same.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use svelpix_codecs::{
    ChromaSampling, ColorProfile, DecodedImage, GainCurve, GainMapApply, JpegEncodeParams,
    MetricReference, QuantTables, Rect, decode_jpeg, encode_jpeg, transcode_lossless,
};
use svelpix_container::gainmap::{self, UltraHdr};
use svelpix_container::jpeg::JpegInventory;
use svelpix_container::motion::{self, MotionPhoto};
use svelpix_container::vivo;
use svelpix_container::{splice_with_comment, verify_with_comment};

use crate::inspect::Inspection;
#[cfg(test)]
use crate::inspect::inspect;
#[cfg(test)]
use crate::inspect::inspect_for_optimization;
use crate::location;
use crate::policy::{OptimizationPolicy, Profile, Sampling};
use crate::prepare;
use crate::reason::ReasonCode;
use crate::regions::{REGION_MARGIN, select_regions};
use crate::search::{QualitySearch, Start, margin};

/// Bounds of the adaptive search.
pub const ADAPTIVE_QUALITY_RANGE: (u8, u8) = (40, 98);

/// The search starts at most this far above the estimated source quality and
/// goes higher only if that fails.
const SOURCE_QUALITY_HEADROOM: u8 = 5;

/// Status of one validation check. `NotEvaluated` is never a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Passed,
    Failed,
    NotApplicable,
    NotEvaluated,
}

/// One named validation check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValidationCheck {
    pub id: &'static str,
    pub status: CheckStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Evidence attached to an accepted output.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValidationReport {
    pub checks: Vec<ValidationCheck>,
}

impl ValidationReport {
    pub fn all_required_passed(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c.status, CheckStatus::Passed | CheckStatus::NotApplicable))
    }
}

/// How a candidate was produced. Serialized as a stable `method` tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Candidate {
    /// Entropy-coding rebuild; coefficients and quantization unchanged.
    LosslessTranscode {
        progressive: bool,
    },
    /// Decode and re-encode with new quantization.
    Reencode(JpegEncodeParams),
    LosslessReencode,
    WebpReencode {
        quality: u8,
    },
    AvifReencode {
        quality: u8,
    },
    HeifReencode {
        quality: u8,
    },
    JxlReencode {
        quality: u8,
    },
}

impl Candidate {
    pub fn quality(&self) -> Option<u8> {
        match self {
            Self::LosslessTranscode { .. } => None,
            Self::Reencode(p) => Some(p.quality),
            Self::WebpReencode { quality }
            | Self::AvifReencode { quality }
            | Self::HeifReencode { quality }
            | Self::JxlReencode { quality } => Some(*quality),
            Self::LosslessReencode => None,
        }
    }

    pub fn progressive(&self) -> bool {
        match self {
            Self::LosslessTranscode { progressive } => *progressive,
            Self::Reencode(p) => p.progressive,
            Self::LosslessReencode
            | Self::WebpReencode { .. }
            | Self::AvifReencode { .. }
            | Self::HeifReencode { .. }
            | Self::JxlReencode { .. } => false,
        }
    }

    /// Stable identifier, identical to the serialized `method` tag.
    pub fn method_id(&self) -> &'static str {
        match self {
            Self::LosslessTranscode { .. } => "lossless_transcode",
            Self::Reencode(_) => "reencode",
            Self::LosslessReencode => "lossless_reencode",
            Self::WebpReencode { .. } => "webp_reencode",
            Self::AvifReencode { .. } => "avif_reencode",
            Self::HeifReencode { .. } => "heif_reencode",
            Self::JxlReencode { .. } => "jxl_reencode",
        }
    }

    pub fn is_lossless(&self) -> bool {
        matches!(
            self,
            Self::LosslessTranscode { .. } | Self::LosslessReencode
        )
    }
}

/// An evaluated candidate.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CandidateSummary {
    pub candidate: Candidate,
    pub bytes: u64,
    /// SSIMULACRA2 score; `None` for lossless candidates, which are checked
    /// for exact pixel equality instead.
    pub score: Option<f64>,
    /// Lowest SSIMULACRA2 score over the checked regions (lossy candidates
    /// that passed the global threshold on images with regions).
    pub worst_region_score: Option<f64>,
    /// Decoded pixels are bit-identical to the decoded original.
    pub pixel_exact: bool,
    /// SSIMULACRA2 of the reconstructed HDR rendition (gain-map files, lossy
    /// candidates that passed the SDR checks). Omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hdr_score: Option<f64>,
    pub passed: bool,
}

/// Engine and metric versions recorded with every result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineInfo {
    pub engine_version: &'static str,
    pub encoder: &'static str,
    pub lossless_transcoder: &'static str,
    pub decoder: &'static str,
    pub metric: &'static str,
    pub metric_version: &'static str,
}

impl EngineInfo {
    pub fn current() -> Self {
        Self {
            engine_version: crate::identity::ENGINE_VERSION,
            encoder: svelpix_codecs::ENCODER_ID,
            lossless_transcoder: svelpix_codecs::TRANSCODER_ID,
            decoder: svelpix_codecs::DECODER_ID,
            metric: svelpix_codecs::METRIC_ID,
            metric_version: svelpix_codecs::METRIC_VERSION,
        }
    }
}

/// Accepted optimization.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Optimized {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub original_bytes: u64,
    pub output_bytes: u64,
    /// SSIMULACRA2 threshold of the profile; `None` for the Lossless profile.
    pub threshold: Option<f64>,
    pub selected: CandidateSummary,
    pub evaluated: Vec<CandidateSummary>,
    pub validation: ValidationReport,
}

/// Explicit skip with a stable reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skipped {
    pub reason: ReasonCode,
    pub detail: String,
    pub evaluated: Vec<CandidateSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum OptimizeOutcome {
    Optimized(Optimized),
    Skipped(Skipped),
}

/// Result of [`optimize`] together with the source inspection.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OptimizeResult {
    pub inspection: Inspection,
    pub outcome: OptimizeOutcome,
}

pub(crate) fn skip(
    reason: ReasonCode,
    detail: impl Into<String>,
    evaluated: Vec<CandidateSummary>,
) -> OptimizeOutcome {
    OptimizeOutcome::Skipped(Skipped {
        reason,
        detail: detail.into(),
        evaluated,
    })
}

/// How every optimization comment starts, whatever the version and profile.
pub(crate) fn optimization_comment_prefix() -> String {
    format!("Optimized by {} ", crate::identity().display_name)
}

/// How hard a built-in profile compresses, from lossless upwards.
fn strength(id: &str) -> Option<u8> {
    match Profile::from_id(id)? {
        Profile::Lossless => Some(0),
        Profile::MaximumQuality => Some(1),
        Profile::Balanced => Some(2),
        Profile::HighCompression => Some(3),
        Profile::MaximumCompression => Some(4),
        Profile::WebSharing => Some(5),
        Profile::Custom(_) => None,
    }
}

pub(crate) fn jpeg_comments<'a>(
    data: &'a [u8],
    inv: &'a JpegInventory,
) -> impl Iterator<Item = &'a str> {
    inv.segments
        .iter()
        .filter(|s| s.kind == svelpix_container::jpeg::SegmentKind::Comment)
        .filter_map(|s| std::str::from_utf8(data.get(s.payload.clone())?).ok())
}

fn last_own_stamp<'a>(comments: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let prefix = optimization_comment_prefix();
    comments
        .into_iter()
        .filter(|text| text.starts_with(&prefix))
        .last()
}

fn profile_text(stamp: &str) -> Option<&str> {
    Some(stamp.split_once(" | profile=")?.1)
}

/// The detail for `ALREADY_OPTIMIZED` when the last of `comments` written by
/// this application records a profile that compresses at least as hard as
/// `profile`. A custom profile matches only the same parameters. A stronger
/// profile than the recorded one processes the file again.
pub(crate) fn already_optimized<'a>(
    comments: impl IntoIterator<Item = &'a str>,
    profile: Profile,
) -> Option<String> {
    let stamp = last_own_stamp(comments)?;
    stamp_covers(profile_text(stamp)?, profile).then(|| format!("marked \"{stamp}\""))
}

fn stamp_covers(recorded: &str, profile: Profile) -> bool {
    let current = optimization_comment(profile);
    let wanted = profile_text(&current).unwrap_or_default();
    fn id(settings: &str) -> &str {
        settings.split(' ').next().unwrap_or_default()
    }
    match (strength(id(recorded)), strength(id(wanted))) {
        (Some(recorded), Some(wanted)) => recorded >= wanted,
        _ => recorded == wanted,
    }
}

fn output_comment(profile: Profile, recorded: Option<&str>) -> String {
    recorded.map_or_else(|| optimization_comment(profile), comment_with_profile)
}

fn comment_with_profile(profile: &str) -> String {
    format!(
        "{}{} | profile={}",
        optimization_comment_prefix(),
        crate::identity::ENGINE_VERSION,
        profile
    )
}

fn optimization_comment(profile: Profile) -> String {
    let mut text = comment_with_profile(profile.id());
    if let Profile::Custom(p) = profile {
        text.push_str(&format!(
            " quality={} min_score={} sampling={:?} tables={:?} progressive={} adaptive={}",
            p.quality, p.min_score, p.sampling, p.tables, p.progressive, p.adaptive
        ));
        if p.adaptive {
            text.push_str(&format!(" min_quality={}", p.min_quality));
        }
    }
    text
}

struct Search<'a> {
    comment: String,
    original: &'a [u8],
    original_inv: JpegInventory,
    moved: Vec<std::ops::Range<usize>>,
    /// Verified Motion Photo layout of the source, if any.
    motion: Option<MotionPhoto>,
    /// Verified Ultra HDR layout of the source, if any.
    ultra_hdr: Option<UltraHdr>,
    /// Reference for the reconstructed HDR rendition (scored profiles).
    hdr_reference: Option<MetricReference>,
    original_image: &'a DecodedImage,
    reference: Option<MetricReference>,
    regions: Vec<(Rect, MetricReference)>,
    threshold: Option<f64>,
    budget: usize,
    cancel: &'a AtomicBool,
    evaluated: Vec<CandidateSummary>,
    best: Option<(CandidateSummary, Vec<u8>)>,
    /// Only the last passing sequential image can be retried as progressive.
    last_pass: Option<(CandidateSummary, Vec<u8>)>,
}

enum EvalError {
    Cancelled,
    Budget,
    Fatal(ReasonCode, String),
}

impl Search<'_> {
    fn check_cancel(&self) -> Result<(), EvalError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(EvalError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Splice, verify and decode a candidate codestream as a complete file.
    fn serialize(&self, codestream: &[u8]) -> Result<(Vec<u8>, DecodedImage), EvalError> {
        let moved = &self.moved;
        let full = splice_with_comment(
            self.original,
            &self.original_inv,
            codestream,
            moved,
            &self.comment,
        )
        .map_err(|e| EvalError::Fatal(ReasonCode::MetadataIntegrityFailed, e.to_string()))?;
        let mut out_inv = verify_with_comment(
            self.original,
            &self.original_inv,
            &full,
            moved,
            &self.comment,
        )
        .map_err(|e| EvalError::Fatal(ReasonCode::MetadataIntegrityFailed, e.to_string()))?;
        // Ultra HDR: point the MPF index at the moved gain map, then check
        // the result independently: same gain-map bytes and parameters.
        let mut full = full;
        if let Some(u) = &self.ultra_hdr {
            let integrity = |e: String| EvalError::Fatal(ReasonCode::MetadataIntegrityFailed, e);
            // The entire splice was checked byte-for-byte above. Only now
            // drop the single validated APP11 following the MPF, on the copy.
            if let Some(range) = &u.credential {
                if range.end > full.len()
                    || full.get(range.clone()) != self.original.get(range.clone())
                {
                    return Err(integrity("credential moved".into()));
                }
                full.drain(range.clone());
                out_inv = JpegInventory::parse(&full).map_err(|e| integrity(e.to_string()))?;
            }
            gainmap::retarget(&mut full, &out_inv, u)
                .map_err(|e| integrity(format!("gain map: {e}")))?;
            let out =
                gainmap::parse(&full, &out_inv).map_err(|e| integrity(format!("gain map: {e}")))?;
            if out.stale_primary_size
                || out.credential.is_some()
                || full.get(out.trailing.clone()) != self.original.get(u.trailing.clone())
                || out.gain_map.len() != u.gain_map.len()
                || out.params != u.params
                || out.rgb_params != u.rgb_params
            {
                return Err(integrity("gain map differs from the source".into()));
            }
        }
        // Independent reconstruction: the output must still be a valid
        // Motion Photo whose directory locates the identical video.
        if let Some(m) = &self.motion {
            let out = motion::parse(&full, &out_inv).map_err(|e| {
                EvalError::Fatal(
                    ReasonCode::MetadataIntegrityFailed,
                    format!("motion photo: {e}"),
                )
            })?;
            if full.get(out.video) != self.original.get(m.video.clone()) {
                return Err(EvalError::Fatal(
                    ReasonCode::MetadataIntegrityFailed,
                    "motion video differs from the source".into(),
                ));
            }
        }
        // Decode the complete serialized file, not just the codec output.
        let decoded = decode_jpeg(&full)
            .map_err(|e| EvalError::Fatal(ReasonCode::DecodeFailed, e.to_string()))?;
        let img = self.original_image;
        if (decoded.width, decoded.height, decoded.layout) != (img.width, img.height, img.layout) {
            return Err(EvalError::Fatal(
                ReasonCode::MetadataIntegrityFailed,
                "candidate geometry differs from source".into(),
            ));
        }
        Ok((full, decoded))
    }

    fn record(&mut self, summary: CandidateSummary, full: Vec<u8>) -> bool {
        let passed = summary.passed;
        self.evaluated.push(summary.clone());
        if passed {
            let better = match &self.best {
                None => true,
                // Smallest wins; ties prefer lossless, then the higher score.
                Some((b, _)) => {
                    let key = |c: &CandidateSummary| {
                        (c.bytes, !c.pixel_exact, -c.score.unwrap_or(f64::INFINITY))
                    };
                    key(&summary) < key(b)
                }
            };
            if better {
                self.best = Some((summary, full));
            }
        }
        passed
    }

    /// Lossless transcode; accepted only on bit-identical decoded pixels.
    /// Does not count against the re-encode budget.
    fn evaluate_lossless(&mut self, progressive: bool) -> Result<bool, EvalError> {
        self.check_cancel()?;
        let candidate = Candidate::LosslessTranscode { progressive };
        let codestream = transcode_lossless(self.original, progressive)
            .map_err(|e| EvalError::Fatal(ReasonCode::EncodeFailed, e.to_string()))?;
        let (full, decoded) = self.serialize(&codestream)?;
        let pixel_exact = decoded.pixels == self.original_image.pixels;
        let summary = CandidateSummary {
            candidate,
            bytes: full.len() as u64,
            score: None,
            worst_region_score: None,
            pixel_exact,
            hdr_score: None,
            passed: pixel_exact,
        };
        Ok(self.record(summary, full))
    }

    /// Re-encode at `params`; accepted when the score meets the threshold.
    fn evaluate(&mut self, params: JpegEncodeParams) -> Result<bool, EvalError> {
        self.check_cancel()?;
        let (Some(threshold), Some(reference)) = (self.threshold, self.reference.as_ref()) else {
            return Ok(false);
        };
        let candidate = Candidate::Reencode(params);
        if let Some(prev) = self.evaluated.iter().find(|c| c.candidate == candidate) {
            return Ok(prev.passed);
        }
        let reencodes = self
            .evaluated
            .iter()
            .filter(|c| !c.candidate.is_lossless())
            .count();
        if reencodes >= self.budget {
            return Err(EvalError::Budget);
        }
        let encoded = encode_jpeg(self.original_image, &params)
            .map_err(|e| EvalError::Fatal(ReasonCode::EncodeFailed, e.to_string()))?;
        let (full, decoded) = self.serialize(&encoded)?;
        self.check_cancel()?;
        // Entropy coding often changes only the byte representation. Compare
        // the complete decoded pixels before reusing SDR, region and HDR scores.
        if params.progressive
            && let Some((prev, pixels)) = self.last_pass.take()
            && prev.candidate.quality() == Some(params.quality)
            && pixels == decoded.pixels
        {
            return Ok(self.record(
                CandidateSummary {
                    candidate,
                    bytes: full.len() as u64,
                    ..prev
                },
                full,
            ));
        }
        let measured = reference
            .score(&decoded)
            .map_err(|e| EvalError::Fatal(ReasonCode::DecodeFailed, e.to_string()))?;
        let score = measured.ssimulacra2;
        // Regions are scored only when the global score passes (early reject).
        let mut worst_region_score = None;
        if score >= threshold {
            for (rect, region_ref) in &self.regions {
                self.check_cancel()?;
                let tile = decoded.crop(*rect).ok_or_else(|| {
                    EvalError::Fatal(ReasonCode::DecodeFailed, "region out of bounds".into())
                })?;
                let s = region_ref
                    .ssimulacra2(&tile)
                    .map_err(|e| EvalError::Fatal(ReasonCode::DecodeFailed, e.to_string()))?;
                worst_region_score = Some(worst_region_score.map_or(s, |w: f64| w.min(s)));
            }
        }
        let regions_ok = worst_region_score.is_none_or(|w| w >= threshold - REGION_MARGIN);
        let sdr_ok = measured.passes(threshold) && regions_ok;
        self.check_cancel()?;
        // The HDR rendition must meet the same threshold (gain-map files).
        let hdr_score = match (&self.hdr_reference, sdr_ok) {
            (Some(hdr), true) => Some(
                hdr.ssimulacra2(&decoded)
                    .map_err(|e| EvalError::Fatal(ReasonCode::DecodeFailed, e.to_string()))?,
            ),
            _ => None,
        };
        let summary = CandidateSummary {
            candidate,
            bytes: full.len() as u64,
            score: Some(score),
            worst_region_score,
            pixel_exact: decoded.pixels == self.original_image.pixels,
            hdr_score,
            passed: sdr_ok && hdr_score.is_none_or(|h| h >= threshold),
        };
        if summary.passed && !params.progressive && self.budget > 1 {
            self.last_pass = Some((summary.clone(), decoded.pixels));
        }
        Ok(self.record(summary, full))
    }
}

/// Lowest passing quality in `range`, starting at `start` and then guided by
/// the scores. `None` when nothing passed or no re-encode can win.
fn guided_search(
    search: &mut Search<'_>,
    range: (u8, u8),
    start: u8,
    params: impl Fn(u8) -> JpegEncodeParams,
) -> Result<Option<u8>, EvalError> {
    let Some(threshold) = search.threshold else {
        return Ok(None);
    };
    let mut qualities = QualitySearch::starting_at(range.0, range.1, Start::jpeg(start));
    let mut lowest = None;
    while let Some(quality) = qualities.next() {
        let passed = match search.evaluate(params(quality)) {
            Ok(passed) => passed,
            Err(EvalError::Budget) => break,
            Err(e) => return Err(e),
        };
        let Some(trial) = search.evaluated.last() else {
            break;
        };
        if passed {
            lowest = Some(quality);
        } else if search
            .best
            .as_ref()
            .is_some_and(|(best, _)| best.candidate.is_lossless() && trial.bytes >= best.bytes)
        {
            // Only higher qualities can pass, and they are larger still.
            return Ok(None);
        }
        let sdr = margin(
            trial.score.unwrap_or(f64::NAN),
            trial.worst_region_score,
            threshold,
        );
        let margin = trial.hdr_score.map_or(sdr, |hdr| sdr.min(hdr - threshold));
        qualities.record(quality, margin, passed);
    }
    Ok(lowest)
}

/// Optimize one in-memory image under `policy`.
///
/// `cancel` is checked between candidate evaluations; a cancelled search
/// never returns an output.
pub fn optimize(data: &[u8], policy: &OptimizationPolicy, cancel: &AtomicBool) -> OptimizeResult {
    CopyOptimization::new(data, policy, None).optimize(cancel)
}

mod copies;
mod original;
pub use copies::{CopyOptimization, has_outdated_idot, is_stronger_record, recorded_profile};

impl CopyOptimization<'_> {
    /// Optimize with the decision made from the original file and its history.
    pub fn optimize(&self, cancel: &AtomicBool) -> OptimizeResult {
        optimize_copy(self, cancel)
    }
}

fn optimize_copy(copy: &CopyOptimization<'_>, cancel: &AtomicBool) -> OptimizeResult {
    let (data, policy) = (copy.data, copy.policy);
    let cleaned = match location::clean(data, policy, || copy.inspect()) {
        Ok(cleaned) => cleaned,
        Err(refused) => {
            let (inspection, (reason, detail)) = *refused;
            return OptimizeResult {
                inspection,
                outcome: skip(reason, detail, Vec::new()),
            };
        }
    };
    let source = cleaned.as_deref().unwrap_or(data);
    let mut result = optimize_source(source, copy, cancel);
    if policy.strip_location
        && let OptimizeOutcome::Optimized(o) = &mut result.outcome
    {
        o.original_bytes = data.len() as u64;
        if let Err((reason, detail)) =
            location::verify(&o.bytes, cleaned.is_some(), &mut o.validation)
        {
            result.outcome = skip(reason, detail, Vec::new());
        } else if o.output_bytes >= o.original_bytes {
            // Only possible when cleaning had to unpack compressed metadata.
            result.outcome = skip(
                ReasonCode::InsufficientSavings,
                "no smaller than the original",
                Vec::new(),
            );
        }
    }
    result
}

fn optimize_source(
    data: &[u8],
    copy: &CopyOptimization<'_>,
    cancel: &AtomicBool,
) -> OptimizeResult {
    let inspection = copy.inspect_source(data, copy.policy);
    let policy = &copy.policy.for_format(inspection.format);
    let outcome = match inspection.format {
        crate::ImageFormat::Jpeg => optimize_jpeg(data, policy, cancel, &inspection, copy),
        crate::ImageFormat::Png
        | crate::ImageFormat::Gif
        | crate::ImageFormat::Webp
        | crate::ImageFormat::Tiff
        | crate::ImageFormat::Avif
        | crate::ImageFormat::Heif
        | crate::ImageFormat::Jxl => lossless::optimize(data, policy, cancel, &inspection, copy),
        crate::ImageFormat::Svg => {
            crate::formats::svg::optimize(data, policy, cancel, &inspection, copy)
        }
        crate::ImageFormat::Ico => {
            crate::formats::ico::optimize(data, policy, cancel, &inspection, copy)
        }
        crate::ImageFormat::Icns => {
            crate::formats::icns::optimize(data, policy, cancel, &inspection, copy)
        }
        _ => skip(
            inspection
                .capability
                .reason
                .unwrap_or(ReasonCode::UnsupportedFormat),
            inspection.capability.detail.clone().unwrap_or_default(),
            Vec::new(),
        ),
    };
    OptimizeResult {
        inspection,
        outcome,
    }
}

pub(crate) mod lossless;

fn optimize_jpeg(
    data: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    inspection: &Inspection,
    copy: &CopyOptimization<'_>,
) -> OptimizeOutcome {
    let recorded = copy.recorded_profile();
    let mut effective = *policy;
    if recorded.is_some() {
        effective.profile = Profile::Lossless;
    }
    let policy = &effective;
    match prepare::prepare_jpeg(data, inspection, policy, copy.drop_stamp(), false) {
        Err((reason, detail)) => skip(reason, detail, Vec::new()),
        Ok(p) if !p.changed() => run(data, policy, cancel, inspection, data.len(), recorded),
        Ok(p) => {
            // The prepared source passes the same gates as any other file.
            let inner = copy.inspect_source(&p.data, policy);
            let mut outcome = run(&p.data, policy, cancel, &inner, data.len(), recorded);
            if let OptimizeOutcome::Optimized(o) = &mut outcome {
                note_preparation(&mut o.validation, &p);
            }
            outcome
        }
    }
}

/// Record what [`prepare::prepare`] removed in a validation report.
pub(crate) fn note_preparation(validation: &mut ValidationReport, p: &prepare::Prepared<'_>) {
    for c in &mut validation.checks {
        if c.id == "metadata_prefix_byte_exact" {
            c.id = "retained_metadata_byte_exact";
        }
    }
    if p.stripped {
        validation.checks.push(check(
            "metadata_removed",
            CheckStatus::Passed,
            Some("removal requested; kept ICC profile, orientation and gain-map or Motion Photo structure".into()),
        ));
    }
    if p.debug_removed && !p.stripped {
        validation.checks.push(check(
            "debug_data_removed",
            CheckStatus::Passed,
            Some("camera debug data dropped, other metadata kept byte for byte".into()),
        ));
    }
    if p.hdr_discarded {
        validation.checks.push(check(
            "hdr_discarded",
            CheckStatus::Passed,
            Some("SDR output requested; gain map, MPF index and HDR XMP dropped".into()),
        ));
    }
    if p.credential_omitted
        && !validation
            .checks
            .iter()
            .any(|c| c.id == "content_credentials_omitted")
    {
        validation.checks.push(check(
            "content_credentials_omitted",
            CheckStatus::Passed,
            Some("C2PA Content Credential removed with the metadata".into()),
        ));
    }
}

fn run(
    data: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    inspection: &Inspection,
    source_len: usize,
    recorded_profile: Option<&str>,
) -> OptimizeOutcome {
    if !inspection.capability.optimize_same_format {
        return skip(
            inspection
                .capability
                .reason
                .unwrap_or(ReasonCode::UnsupportedFormat),
            inspection.capability.detail.clone().unwrap_or_default(),
            Vec::new(),
        );
    }
    if let Profile::Custom(p) = policy.profile
        && !p.is_valid()
    {
        return skip(
            ReasonCode::UnsupportedOperation,
            "invalid custom JPEG parameters",
            Vec::new(),
        );
    }
    let threshold = policy.profile.min_ssimulacra2();
    let Some(desc) = inspection.jpeg.as_ref() else {
        return skip(
            ReasonCode::InvalidContainer,
            "missing JPEG descriptor",
            Vec::new(),
        );
    };
    let original_inv = match JpegInventory::parse(data) {
        Ok(inv) => inv,
        Err(e) => return skip(ReasonCode::InvalidContainer, e.to_string(), Vec::new()),
    };
    // Inspection admitted gain-map signals only for a verified Ultra HDR
    // layout (docs/adr/0016).
    let ultra_hdr = if inspection.hdr_detected {
        match gainmap::parse(data, &original_inv) {
            Ok(u) => Some(u),
            Err(e) => {
                return skip(
                    ReasonCode::UnsupportedHdrVariant,
                    format!("gain map: {e}"),
                    Vec::new(),
                );
            }
        }
    } else {
        None
    };
    // Inspection admitted other trailing bytes only for a verified Motion
    // Photo, which may follow a gain map (Ultra HDR motion photo), or a
    // verified camera album, which the splice keeps byte for byte.
    let motion = if original_inv.trailing.is_empty()
        || (!inspection.motion_detected
            && (ultra_hdr.is_some() || vivo::standalone(data, &original_inv).is_some()))
    {
        None
    } else {
        match motion::parse(data, &original_inv) {
            Ok(m) => Some(m),
            Err(e) => {
                return skip(
                    ReasonCode::UnsupportedMotionPhoto,
                    format!("motion photo: {e}"),
                    Vec::new(),
                );
            }
        }
    };
    // Scored profiles need to know what the samples mean (docs/adr/0011).
    // Untagged files are sRGB; lossless never reinterprets pixels.
    let color = match threshold.and_then(|_| original_inv.icc_profile(data)) {
        None => None,
        Some(icc) => match ColorProfile::from_icc(&icc) {
            Ok(p) if p.is_gray() != (desc.components == 1) => {
                return skip(
                    ReasonCode::UnsupportedColorProfile,
                    "ICC colour space does not match the image components",
                    Vec::new(),
                );
            }
            Ok(p) => Some(p),
            Err(e) => {
                return skip(
                    ReasonCode::UnsupportedColorProfile,
                    e.to_string(),
                    Vec::new(),
                );
            }
        },
    };
    let image = match decode_jpeg(data) {
        Ok(img) => img,
        Err(e) => return skip(ReasonCode::DecodeFailed, e.to_string(), Vec::new()),
    };
    if (image.width, image.height) != (desc.width, desc.height) {
        return skip(
            ReasonCode::InvalidContainer,
            "decoded size differs from frame header",
            Vec::new(),
        );
    }
    let reference = match threshold
        .map(|_| MetricReference::with_profile(&image, color.as_ref()))
        .transpose()
    {
        Ok(r) => r,
        Err(e) => return skip(ReasonCode::DecodeFailed, e.to_string(), Vec::new()),
    };
    let mut regions = Vec::new();
    if threshold.is_some() {
        for rect in select_regions(&image) {
            let built = image
                .crop(rect)
                .ok_or_else(|| "region out of bounds".to_owned())
                .and_then(|tile| {
                    MetricReference::with_profile(&tile, color.as_ref()).map_err(|e| e.to_string())
                });
            match built {
                Ok(r) => regions.push((rect, r)),
                Err(e) => return skip(ReasonCode::DecodeFailed, e, Vec::new()),
            }
        }
    }
    let region_count = regions.len();
    let hdr_reference = match (&ultra_hdr, threshold) {
        (Some(u), Some(_)) => match hdr_reference(data, u, &image, color.as_ref()) {
            Ok(r) => Some(r),
            Err(e) => return skip(ReasonCode::HdrValidationUnavailable, e, Vec::new()),
        },
        _ => None,
    };
    let color_note = match &color {
        None => "colour: sRGB (no ICC profile)",
        Some(p) if p.is_srgb_equivalent() => "colour: sRGB (ICC profile)",
        Some(_) => "colour: ICC matrix/TRC to linear sRGB",
    };
    // Preserve the source chroma subsampling; never degrade chroma by default.
    let sampling = if desc.components == 3 {
        ChromaSampling {
            h: desc.luma_sampling.0,
            v: desc.luma_sampling.1,
        }
    } else {
        ChromaSampling::FULL
    };
    let params = |quality: u8, progressive: bool| JpegEncodeParams {
        quality,
        sampling,
        tables: QuantTables::Robidoux,
        progressive,
    };

    let mut search = Search {
        // An empty comment adds no COM marker.
        comment: if policy.omit_comment {
            String::new()
        } else {
            output_comment(policy.profile, recorded_profile)
        },
        original: data,
        moved: match &ultra_hdr {
            Some(u) => u.relocate.clone(),
            None => original_inv.relocatable_metadata(None).unwrap_or_default(),
        },
        original_inv,
        motion: motion.clone(),
        ultra_hdr: ultra_hdr.clone(),
        hdr_reference,
        original_image: &image,
        reference,
        regions,
        threshold,
        budget: policy.profile.candidate_budget(),
        cancel,
        evaluated: Vec::new(),
        best: None,
        last_pass: None,
    };

    // Start no finer than the source quantization: re-encoding far above
    // the source quality rarely saves bytes and spends the budget.
    let source_cap = desc.estimated_quality.map_or(u8::MAX, |e| {
        e.quality.saturating_add(SOURCE_QUALITY_HEADROOM)
    });
    let result = (|| -> Result<(), EvalError> {
        if let Profile::Custom(p) = policy.profile {
            let sampling = match (desc.components, p.sampling) {
                (1, _) | (_, Sampling::Full) => ChromaSampling::FULL,
                (_, Sampling::Source) => sampling,
                (_, Sampling::HalfHorizontal) => ChromaSampling { h: 2, v: 1 },
                (_, Sampling::HalfBoth) => ChromaSampling { h: 2, v: 2 },
            };
            let custom = |quality| JpegEncodeParams {
                quality,
                progressive: p.progressive,
                tables: p.tables,
                sampling,
            };
            if p.adaptive {
                let range = (p.min_quality.min(p.quality), p.quality);
                guided_search(&mut search, range, source_cap, custom)?;
            } else {
                search.evaluate(custom(p.quality))?;
            }
            return search.check_cancel();
        }
        // Lossless transcodes first: they are cheap and never lose quality.
        for progressive in [false, true] {
            match search.evaluate_lossless(progressive) {
                Ok(_) => {}
                // In lossy profiles a failed transcode must not stop the search.
                Err(EvalError::Fatal(..)) if threshold.is_some() => {}
                Err(e) => return Err(e),
            }
        }
        if threshold.is_none() {
            return Ok(());
        }
        // Probe near the expected boundary instead of scoring every higher
        // quality first.
        let start = match policy.profile {
            Profile::WebSharing => 66,
            Profile::MaximumCompression => 80,
            Profile::HighCompression => 86,
            Profile::Balanced => 92,
            _ => 98,
        };
        let Some(hi) = guided_search(
            &mut search,
            ADAPTIVE_QUALITY_RANGE,
            source_cap.min(start),
            |q| params(q, false),
        )?
        else {
            return Ok(());
        };
        // Progressive entropy coding at the chosen quality.
        match search.evaluate(params(hi, true)) {
            Ok(_) | Err(EvalError::Budget) => Ok(()),
            Err(e) => Err(e),
        }
    })();

    match result {
        Ok(()) | Err(EvalError::Budget) => {}
        Err(EvalError::Cancelled) => {
            return skip(
                ReasonCode::Cancelled,
                "cancelled before completion",
                search.evaluated,
            );
        }
        Err(EvalError::Fatal(reason, detail)) => return skip(reason, detail, search.evaluated),
    }

    if cancel.load(Ordering::Relaxed) {
        return skip(
            ReasonCode::Cancelled,
            "cancelled before completion",
            search.evaluated,
        );
    }
    let original_bytes = source_len as u64;
    let Some((selected, bytes)) = search.best.take() else {
        let detail = match threshold {
            Some(t) => {
                let best = search
                    .evaluated
                    .iter()
                    .filter_map(|c| c.score)
                    .fold(f64::NEG_INFINITY, f64::max);
                if best < t {
                    format!("best score {best:.2} below required {t:.1}")
                } else {
                    format!("no candidate passed all regional and HDR checks at threshold {t:.1}")
                }
            }
            None => "lossless transcode did not reproduce identical pixels".to_owned(),
        };
        return skip(ReasonCode::QualityThresholdNotMet, detail, search.evaluated);
    };
    if !policy.min_savings.is_met(original_bytes, selected.bytes) {
        return skip(
            ReasonCode::InsufficientSavings,
            format!(
                "smallest valid candidate {} bytes vs original {original_bytes} bytes",
                selected.bytes
            ),
            search.evaluated,
        );
    }
    let s = &inspection
        .jpeg
        .as_ref()
        .map(|d| d.signals.clone())
        .unwrap_or_default();
    let (pixel_check, fidelity_check, region_check) = match (selected.score, threshold) {
        (Some(score), Some(t)) => (
            check(
                "pixel_exact",
                CheckStatus::NotApplicable,
                Some("lossy re-encode".into()),
            ),
            check(
                "perceptual_fidelity",
                CheckStatus::Passed,
                Some(format!("ssimulacra2 {score:.2} >= {t:.1}; {color_note}")),
            ),
            match selected.worst_region_score {
                Some(w) => check(
                    "regional_fidelity",
                    CheckStatus::Passed,
                    Some(format!(
                        "worst of {region_count} regions {w:.2} >= {:.1}",
                        t - REGION_MARGIN
                    )),
                ),
                None => check(
                    "regional_fidelity",
                    CheckStatus::NotApplicable,
                    Some("image smaller than 2x2 regions".into()),
                ),
            },
        ),
        _ => (
            check(
                "pixel_exact",
                CheckStatus::Passed,
                Some("decoded pixels bit-identical to the original".into()),
            ),
            check(
                "perceptual_fidelity",
                CheckStatus::NotApplicable,
                Some("lossless transcode".into()),
            ),
            check(
                "regional_fidelity",
                CheckStatus::NotApplicable,
                Some("lossless transcode".into()),
            ),
        ),
    };
    let omitted = ultra_hdr.as_ref().is_some_and(|u| u.credential.is_some());
    let mut validation = ValidationReport {
        checks: vec![
            check("container_reparse", CheckStatus::Passed, None),
            if search.comment.is_empty() {
                check(
                    "optimization_comment",
                    CheckStatus::NotApplicable,
                    Some("omitted by policy".into()),
                )
            } else {
                check(
                    "optimization_comment",
                    CheckStatus::Passed,
                    Some(search.comment.clone()),
                )
            },
            check(
                if omitted {
                    "retained_metadata_byte_exact"
                } else {
                    "metadata_prefix_byte_exact"
                },
                CheckStatus::Passed,
                Some(format!(
                    "exif={} xmp={} icc_segments={} iptc={} comments={}",
                    s.exif, s.xmp, s.icc_segments, s.iptc, s.comments
                )),
            ),
            check("full_resolution_decode", CheckStatus::Passed, None),
            pixel_check,
            fidelity_check,
            region_check,
            check("minimum_savings", CheckStatus::Passed, None),
            match &ultra_hdr {
                Some(u) => check(
                    "hdr_gain_map",
                    CheckStatus::Passed,
                    Some(gain_map_detail(data, u, &selected, threshold)),
                ),
                None => check("hdr_gain_map", CheckStatus::NotApplicable, None),
            },
            match &motion {
                Some(m) => check(
                    "motion_payload",
                    CheckStatus::Passed,
                    Some(format!(
                        "{} {} bytes byte-identical after the image (padding {})",
                        m.video_mime,
                        m.video.len(),
                        m.padding
                    )),
                ),
                None => check("motion_payload", CheckStatus::NotApplicable, None),
            },
        ],
    };
    if omitted {
        validation.checks.push(check(
            "content_credentials_omitted",
            CheckStatus::Passed,
            Some("unsigned copy requested".into()),
        ));
    }
    OptimizeOutcome::Optimized(Optimized {
        output_bytes: bytes.len() as u64,
        bytes,
        original_bytes,
        threshold,
        selected,
        evaluated: search.evaluated,
        validation,
    })
}

pub(crate) fn check(
    id: &'static str,
    status: CheckStatus,
    detail: Option<String>,
) -> ValidationCheck {
    ValidationCheck { id, status, detail }
}

/// Metric reference for the HDR rendition of the source: its decoded SDR
/// image with the decoded gain map applied at full boost.
pub(crate) fn hdr_reference(
    data: &[u8],
    u: &UltraHdr,
    image: &DecodedImage,
    color: Option<&ColorProfile>,
) -> Result<MetricReference, String> {
    let bytes = data
        .get(u.gain_map.clone())
        .ok_or("gain map out of range")?;
    let map = decode_jpeg(bytes).map_err(|e| format!("gain map: {e}"))?;
    if (map.width, map.height) != (u.map_width, u.map_height) {
        return Err("gain map decodes to an unexpected size or layout".into());
    }
    let p = u.params;
    let apply = if let Some(channels) = u.rgb_params {
        GainMapApply::rgb(
            map,
            channels.map(|p| GainCurve {
                min: p.min,
                max: p.max,
                gamma: p.gamma,
                offset_sdr: p.offset_sdr,
                offset_hdr: p.offset_hdr,
            }),
        )
    } else {
        GainMapApply::new(map, p.min, p.max, p.gamma, p.offset_sdr, p.offset_hdr)
    }
    .map_err(|e| e.to_string())?;
    MetricReference::with_gain_map(image, color, apply).map_err(|e| e.to_string())
}

/// Validation detail for a preserved gain map.
fn gain_map_detail(
    data: &[u8],
    u: &UltraHdr,
    selected: &CandidateSummary,
    threshold: Option<f64>,
) -> String {
    let bytes = data.get(u.gain_map.clone()).unwrap_or_default();
    let hash = blake3::hash(bytes).to_hex();
    let rendition = match (selected.hdr_score, threshold) {
        (Some(h), Some(t)) => {
            format!("HDR rendition ssimulacra2 {h:.2} >= {t:.1} (PQ proxy, full boost)")
        }
        _ => "pixels identical, so the HDR rendition is identical".to_owned(),
    };
    let moved = if u.relocate.is_empty() {
        ""
    } else {
        " (moved before the image tables)"
    };
    let color_space = if u.params.base_color_space || selected.hdr_score.is_none() {
        ""
    } else {
        "; map declared for the alternate colour space, HDR score computed in the base colour space"
    };
    format!(
        "Ultra HDR gain map {}x{} {} bytes byte-identical (blake3 {}), {} parameters unchanged, MPF index retargeted{moved}; {rendition}{color_space}",
        u.map_width,
        u.map_height,
        bytes.len(),
        &hash.as_str()[..16],
        u.metadata.label()
    )
}

#[cfg(test)]
mod tests {
    mod prepare;
    mod vivo;

    use super::*;
    use crate::policy::CustomProfile;
    use svelpix_codecs::{PixelLayout, synthetic::photo_like};

    #[test]
    fn own_comment_skips_unless_the_profile_is_stronger() {
        let stamp = |p| optimization_comment(p);
        let skipped = |text: &str, p| already_optimized([text], p).is_some();
        // Recorded profile at least as strong as the requested one: skip.
        for (recorded, requested, skip) in [
            (Profile::Balanced, Profile::Balanced, true),
            (Profile::Balanced, Profile::MaximumQuality, true),
            (Profile::Balanced, Profile::Lossless, true),
            (Profile::MaximumCompression, Profile::Balanced, true),
            (Profile::Balanced, Profile::MaximumCompression, false),
            (Profile::HighCompression, Profile::Balanced, true),
            (Profile::Balanced, Profile::HighCompression, false),
            (Profile::MaximumCompression, Profile::HighCompression, true),
            (Profile::HighCompression, Profile::MaximumCompression, false),
            (Profile::WebSharing, Profile::MaximumCompression, true),
            (Profile::MaximumCompression, Profile::WebSharing, false),
            (Profile::Lossless, Profile::MaximumQuality, false),
        ] {
            assert_eq!(
                skipped(&stamp(recorded), requested),
                skip,
                "{recorded:?} then {requested:?}"
            );
        }
        // Custom profiles match only identical parameters.
        let custom = Profile::Custom(CustomProfile::default());
        let other = Profile::Custom(CustomProfile {
            quality: CustomProfile::default().quality - 5,
            ..CustomProfile::default()
        });
        assert!(skipped(&stamp(custom), custom));
        assert!(!skipped(&stamp(custom), other));
        assert!(!skipped(&stamp(custom), Profile::Balanced));
        assert!(!skipped(&stamp(Profile::Balanced), custom));
        // Other comments never count; the last own comment decides.
        assert!(!skipped("Optimized by JPEGmini 3.18", Profile::Lossless));
        assert!(!skipped("a remark", Profile::Lossless));
        let both = [stamp(Profile::MaximumCompression), stamp(Profile::Lossless)];
        assert!(already_optimized(both.iter().map(String::as_str), Profile::Balanced).is_none());
        // Any version of the application counts.
        let older = stamp(Profile::Balanced).replace(crate::identity::ENGINE_VERSION, "0.1.0");
        assert!(skipped(&older, Profile::Balanced));
    }

    fn source_jpeg(quality: u8) -> Vec<u8> {
        let img = photo_like(256, 192);
        let enc = encode_jpeg(
            &img,
            &JpegEncodeParams {
                quality,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode");
        // Insert an EXIF segment right after SOI to test preservation.
        let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0";
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&u16::try_from(exif.len() + 2).expect("len").to_be_bytes());
        out.extend_from_slice(exif);
        out.extend_from_slice(&enc[2..]);
        out
    }

    #[test]
    fn flashpix_screen_nail_stays_byte_exact_even_with_a_repeated_offset() {
        let mut src = source_jpeg(100);
        let prefix = JpegInventory::parse(&src)
            .expect("jpeg")
            .metadata_prefix_end();
        let mut group = Vec::new();
        let mut append = |body: &[u8]| {
            group.extend_from_slice(b"\xff\xe2");
            group.extend_from_slice(&u16::try_from(body.len() + 2).expect("small").to_be_bytes());
            group.extend_from_slice(body);
        };
        let mut list = b"FPXR\0\0\x01\0\x02\0\0\0\x03\0".to_vec();
        list.extend(
            "/\u{5}Extension List\0"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        list.extend_from_slice(b"\0\0\0\x0a\0");
        list.extend(
            "/\u{5}Screen Nail_1234\0"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        append(&list);
        append(b"FPXR\0\0\x02\0\0\0\0\0\0abc");
        append(b"FPXR\0\0\x02\0\x01\0\0\0\x08\xfe\xff\0\0");
        append(b"FPXR\0\0\x02\0\x01\0\0\0\x04data");
        append(b"FPXR\0\0\x02\0\x01\0\0\0\x08\xff\xd9");
        src.splice(prefix..prefix, group);
        let inv = JpegInventory::parse(&src).expect("jpeg");
        assert_eq!(
            inv.segments
                .iter()
                .filter(|s| s.kind == svelpix_container::jpeg::SegmentKind::FlashPix)
                .count(),
            5
        );
        let out = optimized(run_default(&src));
        let end = inv.metadata_prefix_end();
        assert_eq!(src[..end], out.bytes[..end]);
        let mut invalid = src.clone();
        invalid[end - 1] = 0;
        assert_eq!(
            inspect(&invalid, &Default::default()).capability.reason,
            Some(ReasonCode::UnknownAuxiliaryData)
        );
    }

    #[test]
    fn camera_settings_and_pre_scan_comments_are_preserved() {
        let mut src = source_jpeg(100);
        let settings = b"ModuleId: panorama;sceneMode: HDR;cameraType: Main;zoom: 1.0; ";
        let mut app = vec![0xff, 0xe6];
        app.extend_from_slice(&((settings.len() + 2) as u16).to_be_bytes());
        app.extend_from_slice(settings);
        src.splice(2..2, app.iter().copied());
        let inv = JpegInventory::parse(&src).expect("jpeg");
        let sos = inv
            .segments
            .iter()
            .find(|s| s.kind == svelpix_container::jpeg::SegmentKind::StartOfScan)
            .expect("scan")
            .range
            .start;
        let comment = b"\xff\xfe\0\x06note";
        src.splice(sos..sos, comment.iter().copied());
        let out = optimized(run_default(&src));
        assert_eq!(&out.bytes[2..2 + app.len()], app);
        assert_eq!(
            &out.bytes[inv.metadata_prefix_end()..][..comment.len()],
            comment
        );
        for (at, value) in [(3, 0xe7), (6, 0), (settings.len() + 5, 0)] {
            let mut corrupted = src.clone();
            corrupted[at] = value;
            assert_eq!(
                inspect(&corrupted, &Default::default()).capability.reason,
                Some(ReasonCode::UnknownAuxiliaryData)
            );
        }
        let mut late = source_jpeg(100);
        let end = late.len() - 2;
        late.splice(end..end, comment.iter().copied());
        assert_eq!(
            inspect(&late, &Default::default()).capability.reason,
            Some(ReasonCode::UnsupportedMetadataLayout)
        );
    }

    #[test]
    fn custom_profile_is_one_checked_encode() {
        let src = source_jpeg(100);
        let custom = CustomProfile {
            quality: 87,
            min_score: 50,
            sampling: Sampling::Full,
            tables: QuantTables::AnnexK,
            progressive: true,
            adaptive: false,
            min_quality: CustomProfile::lowest_quality(),
            ..CustomProfile::default()
        };
        let run = |p| {
            optimize(
                &src,
                &OptimizationPolicy {
                    profile: Profile::Custom(p),
                    ..Default::default()
                },
                &AtomicBool::new(false),
            )
            .outcome
        };
        let o = optimized(run(custom));
        assert_eq!(o.evaluated.len(), 1);
        assert_eq!(
            o.selected.candidate,
            Candidate::Reencode(JpegEncodeParams {
                quality: 87,
                sampling: ChromaSampling::FULL,
                tables: QuantTables::AnnexK,
                progressive: true,
            })
        );
        assert!(o.validation.all_required_passed());
        assert!(
            matches!(run(CustomProfile {quality:0,..custom}), OptimizeOutcome::Skipped(s) if s.reason==ReasonCode::UnsupportedOperation)
        );
        assert!(
            matches!(run(CustomProfile {quality:5,min_score:99,..custom}), OptimizeOutcome::Skipped(s) if s.reason==ReasonCode::QualityThresholdNotMet)
        );
    }

    #[test]
    fn search_stops_once_no_reencode_can_beat_the_lossless_result() {
        let src = source_jpeg(30);
        let policy = OptimizationPolicy::default();
        // The lossless result of this tiny file saves nothing either.
        let OptimizeOutcome::Skipped(s) = optimize(&src, &policy, &AtomicBool::new(false)).outcome
        else {
            panic!("expected a skip");
        };
        assert_eq!(s.reason, ReasonCode::InsufficientSavings);
        let lossless = s
            .evaluated
            .iter()
            .filter(|c| c.candidate.is_lossless())
            .map(|c| c.bytes)
            .min()
            .expect("lossless candidates");
        // The first failure at or above the lossless size is the last trial.
        let hopeless = s
            .evaluated
            .iter()
            .position(|c| !c.passed && c.bytes >= lossless);
        assert_eq!(hopeless, Some(s.evaluated.len() - 1), "{:?}", s.evaluated);
    }

    #[test]
    fn adaptive_custom_profile_searches_below_its_ceiling() {
        let src = source_jpeg(100);
        let custom = CustomProfile {
            quality: 95,
            min_score: 70,
            sampling: Sampling::Full,
            tables: QuantTables::AnnexK,
            progressive: true,
            adaptive: true,
            min_quality: CustomProfile::lowest_quality(),
            ..CustomProfile::default()
        };
        let policy = OptimizationPolicy {
            profile: Profile::Custom(custom),
            ..Default::default()
        };
        let o = optimized(optimize(&src, &policy, &AtomicBool::new(false)).outcome);
        assert!(o.evaluated.len() > 1, "adaptive must search");
        assert!(o.evaluated.len() <= policy.profile.candidate_budget());
        let Candidate::Reencode(chosen) = o.selected.candidate else {
            panic!("custom profiles never pick a lossless transcode");
        };
        assert!(chosen.quality < 95, "chose {}", chosen.quality);
        assert_eq!(
            (chosen.sampling, chosen.tables, chosen.progressive),
            (ChromaSampling::FULL, QuantTables::AnnexK, true)
        );
        assert!(o.selected.score.is_some_and(|s| s >= 70.0));
        // Every evaluated encode stays at or below the ceiling and keeps the
        // requested parameters; the chosen one is the smallest passing one.
        for c in &o.evaluated {
            let Candidate::Reencode(p) = c.candidate else {
                panic!("unexpected lossless candidate");
            };
            assert!(p.quality <= 95);
            assert_eq!((p.tables, p.progressive), (QuantTables::AnnexK, true));
        }
        let smallest = o
            .evaluated
            .iter()
            .filter(|c| c.passed)
            .map(|c| c.bytes)
            .min();
        assert_eq!(smallest, Some(o.output_bytes));
        assert!(o.validation.all_required_passed());
        assert!(
            matches!(optimize(&src, &OptimizationPolicy { profile: Profile::Custom(CustomProfile { quality: 5, min_score: 99, ..custom }), ..Default::default() }, &AtomicBool::new(false)).outcome, OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::QualityThresholdNotMet)
        );
    }

    #[test]
    fn adaptive_custom_profile_never_goes_below_its_floor() {
        let src = source_jpeg(100);
        // A lenient score would allow far lower qualities; the floor stops it.
        let custom = CustomProfile {
            quality: 95,
            min_score: 50,
            adaptive: true,
            min_quality: 87,
            ..CustomProfile::default()
        };
        let policy = OptimizationPolicy {
            profile: Profile::Custom(custom),
            ..Default::default()
        };
        let o = optimized(optimize(&src, &policy, &AtomicBool::new(false)).outcome);
        let Candidate::Reencode(chosen) = o.selected.candidate else {
            panic!("custom profiles never pick a lossless transcode");
        };
        assert_eq!(chosen.quality, 87);
        for c in &o.evaluated {
            let Candidate::Reencode(p) = c.candidate else {
                panic!("unexpected lossless candidate");
            };
            assert!((87..=95).contains(&p.quality), "tried {}", p.quality);
        }
        // A floor above the ceiling collapses to the ceiling; out of range is invalid.
        let pinned = OptimizationPolicy {
            profile: Profile::Custom(CustomProfile {
                min_quality: 99,
                ..custom
            }),
            ..Default::default()
        };
        let o = optimized(optimize(&src, &pinned, &AtomicBool::new(false)).outcome);
        assert!(
            o.evaluated
                .iter()
                .all(|c| matches!(c.candidate, Candidate::Reencode(p) if p.quality == 95))
        );
        assert!(
            !CustomProfile {
                min_quality: 0,
                ..custom
            }
            .is_valid()
        );
    }

    #[test]
    fn rgb_gain_map_survives_with_per_channel_parameters() {
        let map = source_jpeg(88);
        let shared = gainmap::fixture::with_iso(&map, &gainmap::fixture::iso_body(false));
        let src = gainmap::fixture::ultra_hdr_iso(&source_jpeg(100), &shared, false);
        let out = optimized(run_default(&src));
        assert!(out.bytes.ends_with(&shared));
        let oversized = gainmap::fixture::ultra_hdr_iso(&gain_map_jpeg(), &shared, false);
        assert_eq!(
            inspect(&oversized, &Default::default()).capability.reason,
            Some(ReasonCode::ResourceLimit)
        );
        for common in [false, true] {
            let mut iso = gainmap::fixture::iso_body(common);
            let one = iso[if common { 17 } else { 21 }..].to_vec();
            iso[4] |= 0x80;
            iso.extend_from_slice(&one);
            let third = iso.len();
            iso.extend_from_slice(&one);
            let max = third + if common { 4 } else { 8 };
            iso[max..max + 4]
                .copy_from_slice(&(if common { 192_i32 } else { 6_i32 }).to_be_bytes());
            let make = |body: &[u8]| {
                gainmap::fixture::ultra_hdr_iso(
                    &source_jpeg(100),
                    &gainmap::fixture::with_iso(&map, body),
                    true,
                )
            };
            let src = make(&iso);
            let out = optimized(run_default(&src));
            let inv = JpegInventory::parse(&out.bytes).expect("jpeg");
            let parsed = gainmap::parse(&out.bytes, &inv).expect("hdr");
            assert_eq!(parsed.rgb_params.expect("RGB").map(|p| p.max), [2., 2., 3.]);
            assert!(src.ends_with(&out.bytes[parsed.gain_map]));
            assert!(out.evaluated.iter().any(|c| c.hdr_score.is_some()));
            assert!(
                out.evaluated
                    .iter()
                    .filter(|c| c.passed && !c.candidate.is_lossless())
                    .all(|c| c.hdr_score.is_some_and(|s| s >= 90.))
            );
            assert_eq!(
                inspect(&make(&iso[..iso.len() - 1]), &Default::default())
                    .capability
                    .reason,
                Some(ReasonCode::UnsupportedHdrVariant)
            );
        }
    }

    #[test]
    fn optimizes_high_quality_source_and_preserves_metadata() {
        let src = source_jpeg(100);
        let cancel = AtomicBool::new(false);
        let res = optimize(&src, &OptimizationPolicy::default(), &cancel);
        let OptimizeOutcome::Optimized(o) = res.outcome else {
            panic!("expected optimization, got {:?}", res.outcome);
        };
        assert!(o.output_bytes < o.original_bytes);
        assert!(o.selected.score.is_some_and(|s| s >= 90.0) || o.selected.pixel_exact);
        assert!(o.validation.all_required_passed());
        // Lossless candidates are always tried first in lossy profiles.
        assert!(o.evaluated.iter().any(|c| c.candidate.is_lossless()));
        let inv = JpegInventory::parse(&src).expect("parse");
        let prefix = inv.metadata_prefix_end();
        assert_eq!(&o.bytes[..prefix], &src[..prefix]);
        // Re-inspect output: orientation tag survives.
        let again = inspect(&o.bytes, &Default::default());
        assert_eq!(again.jpeg.expect("jpeg").signals.orientation, Some(6));
    }

    /// Insert a single-chunk ICC profile right after SOI.
    fn with_icc(src: &[u8], icc: &[u8]) -> Vec<u8> {
        let mut body = b"ICC_PROFILE\0\x01\x01".to_vec();
        body.extend_from_slice(icc);
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE2];
        out.extend_from_slice(&u16::try_from(body.len() + 2).expect("len").to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&src[2..]);
        out
    }

    fn run_default(data: &[u8]) -> OptimizeOutcome {
        optimize(
            data,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        )
        .outcome
    }

    fn optimized(outcome: OptimizeOutcome) -> Optimized {
        match outcome {
            OptimizeOutcome::Optimized(o) => o,
            other => panic!("expected optimization, got {other:?}"),
        }
    }

    fn scores(o: &Optimized) -> Vec<Option<f64>> {
        o.evaluated.iter().map(|c| c.score).collect()
    }

    fn fidelity_detail(o: &Optimized) -> String {
        o.validation
            .checks
            .iter()
            .find(|c| c.id == "perceptual_fidelity")
            .and_then(|c| c.detail.clone())
            .unwrap_or_default()
    }

    #[test]
    fn icc_profile_sets_the_metric_colour_interpretation() {
        use svelpix_codecs::color::test_profiles;
        let src = source_jpeg(100);
        let plain = optimized(run_default(&src));
        assert!(fidelity_detail(&plain).contains("no ICC profile"));
        // An sRGB profile scores exactly like an untagged file.
        let srgb = optimized(run_default(&with_icc(&src, &test_profiles::srgb())));
        assert_eq!(scores(&plain), scores(&srgb));
        assert!(fidelity_detail(&srgb).contains("sRGB (ICC profile)"));
        // Display P3: the same samples mean more saturated colours, so the
        // metric sees different differences.
        let p3 = optimized(run_default(&with_icc(&src, &test_profiles::display_p3())));
        assert!(fidelity_detail(&p3).contains("ICC matrix/TRC"));
        assert_ne!(scores(&plain), scores(&p3));
        assert!(p3.validation.all_required_passed());
    }

    #[test]
    fn unusable_icc_profile_skips_scored_profiles_but_not_lossless() {
        use svelpix_codecs::color::test_profiles;
        let src = source_jpeg(90);
        let gray_on_rgb = test_profiles::gray_profile(&test_profiles::srgb_curve());
        for icc in [
            test_profiles::lut_only(),
            gray_on_rgb,
            b"not a profile".to_vec(),
        ] {
            let data = with_icc(&src, &icc);
            match run_default(&data) {
                OptimizeOutcome::Skipped(s) => {
                    assert_eq!(s.reason, ReasonCode::UnsupportedColorProfile, "{s:?}");
                    // Skipped before any candidate was encoded.
                    assert!(s.evaluated.is_empty());
                }
                other => panic!("expected skip, got {other:?}"),
            }
            // Lossless never reinterprets pixels, so the profile does not matter.
            let policy = OptimizationPolicy {
                profile: Profile::Lossless,
                min_savings: crate::policy::MinSavings {
                    percent: 0.0,
                    bytes: 0,
                },
                ..Default::default()
            };
            let res = optimize(&data, &policy, &AtomicBool::new(false));
            assert!(
                matches!(res.outcome, OptimizeOutcome::Optimized(_)),
                "{:?}",
                res.outcome
            );
        }
    }

    #[test]
    fn lossless_profile_keeps_pixels_and_metadata_exactly() {
        let src = source_jpeg(90);
        let policy = OptimizationPolicy {
            profile: Profile::Lossless,
            // Small synthetic file: accept any strict reduction for this test.
            min_savings: crate::policy::MinSavings {
                percent: 0.0,
                bytes: 0,
            },
            ..Default::default()
        };
        let res = optimize(&src, &policy, &AtomicBool::new(false));
        let OptimizeOutcome::Optimized(o) = res.outcome else {
            panic!("expected lossless optimization, got {:?}", res.outcome);
        };
        assert!(o.selected.candidate.is_lossless());
        assert!(o.selected.pixel_exact && o.selected.score.is_none());
        assert!(o.threshold.is_none());
        assert!(o.evaluated.iter().all(|c| c.candidate.is_lossless()));
        assert!(o.output_bytes < o.original_bytes);
        assert!(o.validation.all_required_passed());
        // Independent check: decoded pixels and metadata prefix are identical.
        let before = decode_jpeg(&src).expect("decode src");
        let after = decode_jpeg(&o.bytes).expect("decode out");
        assert!(before.pixels == after.pixels);
        let prefix = JpegInventory::parse(&src)
            .expect("parse")
            .metadata_prefix_end();
        assert_eq!(&o.bytes[..prefix], &src[..prefix]);
    }

    #[test]
    fn lossless_profile_respects_minimum_savings() {
        // jpeg-encoder output already has optimized Huffman tables, so the
        // thresholds 1% and 4 KiB cannot be met on a small file.
        let src = source_jpeg(90);
        let policy = OptimizationPolicy {
            profile: Profile::Lossless,
            min_savings: crate::MinSavings {
                percent: 1.0,
                bytes: 4096,
            },
            ..Default::default()
        };
        let res = optimize(&src, &policy, &AtomicBool::new(false));
        assert!(matches!(
            res.outcome,
            OptimizeOutcome::Skipped(Skipped {
                reason: ReasonCode::InsufficientSavings,
                ..
            })
        ));
    }

    #[test]
    fn cancellation_returns_no_output() {
        let src = source_jpeg(100);
        let res = optimize(&src, &OptimizationPolicy::default(), &AtomicBool::new(true));
        assert!(matches!(
            res.outcome,
            OptimizeOutcome::Skipped(Skipped {
                reason: ReasonCode::Cancelled,
                ..
            })
        ));
    }

    #[test]
    fn hdr_signal_is_skipped_without_decode() {
        let mut src = source_jpeg(95);
        src.extend_from_slice(b"\0\0\0\x18ftypmp42trailing-video");
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(matches!(
            res.outcome,
            OptimizeOutcome::Skipped(Skipped {
                reason: ReasonCode::UnsupportedMotionPhoto,
                ..
            })
        ));
    }

    /// Ultra HDR source: `primary` plus a smooth single-channel gain map.
    fn with_gain_map(primary: &[u8]) -> Vec<u8> {
        let image = gainmap::fixture::gain_map(&gain_map_jpeg(), gainmap::fixture::PARAMS);
        gainmap::fixture::ultra_hdr(primary, &image, 0)
    }

    /// The libultrahdr layout: ISO 21496-1 only, MPF index after the tables.
    fn with_iso_gain_map(primary: &[u8]) -> Vec<u8> {
        let image = gainmap::fixture::with_iso(&gain_map_jpeg(), &gainmap::fixture::iso_body(true));
        gainmap::fixture::ultra_hdr_iso(primary, &image, true)
    }

    fn gain_map_jpeg() -> Vec<u8> {
        let (w, h) = (64u16, 48u16);
        let map = DecodedImage {
            width: w,
            height: h,
            layout: PixelLayout::Gray,
            pixels: (0..usize::from(w) * usize::from(h))
                .map(|i| u8::try_from((i % usize::from(w)) * 4).expect("< 256"))
                .collect(),
        };
        encode_jpeg(
            &map,
            &JpegEncodeParams {
                quality: 90,
                sampling: ChromaSampling::FULL,
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode map")
    }

    #[test]
    fn iso_ultra_hdr_with_a_late_mpf_index_is_optimized() {
        let src = with_iso_gain_map(&source_jpeg(100));
        let src_inv = JpegInventory::parse(&src).expect("parse");
        assert!(!src_inv.metadata_is_leading());
        let src_u = gainmap::parse(&src, &src_inv).expect("ultra hdr");
        assert_eq!(src_u.relocate.len(), 1);
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(res.inspection.capability.optimize_same_format);
        let o = optimized(res.outcome);
        assert!(o.output_bytes < o.original_bytes);
        let inv = JpegInventory::parse(&o.bytes).expect("parse output");
        // The output has the MPF index in its leading metadata.
        assert!(inv.metadata_is_leading());
        let u = gainmap::parse(&o.bytes, &inv).expect("output is Ultra HDR");
        assert!(u.relocate.is_empty());
        assert_eq!(u.metadata, gainmap::MetadataSource::Iso);
        assert_eq!(&o.bytes[u.gain_map.clone()], &src[src_u.gain_map.clone()]);
        assert_eq!(u.params, src_u.params);
        let mpf = |d: &[u8], inv: &JpegInventory| {
            let s = inv
                .segments
                .iter()
                .find(|s| s.kind == svelpix_container::jpeg::SegmentKind::Mpf)
                .expect("mpf");
            d[s.range.clone()].to_vec()
        };
        // Same MPF segment apart from the two retargeted fields.
        let (a, b) = (mpf(&src, &src_inv), mpf(&o.bytes, &inv));
        assert_eq!(a.len(), b.len());
        let differing = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert!((1..=8).contains(&differing), "{differing}");
        let gm = o
            .validation
            .checks
            .iter()
            .find(|c| c.id == "hdr_gain_map")
            .expect("check");
        assert!(
            gm.detail
                .as_deref()
                .is_some_and(|d| d.contains("ISO 21496-1") && d.contains("moved")),
            "{gm:?}"
        );
        decode_jpeg(&o.bytes).expect("primary decodes");
        decode_jpeg(&o.bytes[u.gain_map]).expect("gain map decodes");
    }

    #[test]
    fn ultra_hdr_keeps_its_gain_map_and_checks_the_hdr_rendition() {
        let src = with_gain_map(&source_jpeg(100));
        let src_u =
            gainmap::parse(&src, &JpegInventory::parse(&src).expect("parse")).expect("ultra hdr");
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(res.inspection.hdr_detected);
        let o = optimized(res.outcome);
        assert!(o.output_bytes < o.original_bytes);
        let inv = JpegInventory::parse(&o.bytes).expect("parse output");
        let u = gainmap::parse(&o.bytes, &inv).expect("output is Ultra HDR");
        assert_eq!(&o.bytes[u.gain_map.clone()], &src[src_u.gain_map.clone()]);
        assert_eq!(u.params, src_u.params);
        assert!(o.output_bytes < o.original_bytes);
        let gm = o
            .validation
            .checks
            .iter()
            .find(|c| c.id == "hdr_gain_map")
            .expect("check");
        assert_eq!(gm.status, CheckStatus::Passed);
        assert!(
            gm.detail
                .as_deref()
                .is_some_and(|d| d.contains("byte-identical"))
        );
        // Every lossy candidate that passed the SDR checks was scored as HDR,
        // and only candidates meeting the threshold in both passed.
        let t = OptimizationPolicy::default()
            .profile
            .min_ssimulacra2()
            .expect("scored");
        for c in o.evaluated.iter().filter(|c| !c.candidate.is_lossless()) {
            if c.passed {
                assert!(c.hdr_score.is_some_and(|h| h >= t), "{c:?}");
            }
        }
        // The output decodes as a whole and as a gain map.
        decode_jpeg(&o.bytes).expect("primary decodes");
        decode_jpeg(&o.bytes[u.gain_map]).expect("gain map decodes");
    }

    #[test]
    fn ultra_hdr_with_inconsistent_mpf_is_skipped() {
        let mut src = with_gain_map(&source_jpeg(100));
        let u =
            gainmap::parse(&src, &JpegInventory::parse(&src).expect("parse")).expect("ultra hdr");
        // Corrupt the gain-map offset in the MPF index.
        src[u.mpf.entries + 24] ^= 0x01;
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        let OptimizeOutcome::Skipped(s) = res.outcome else {
            panic!("expected skip");
        };
        assert_eq!(s.reason, ReasonCode::UnsupportedHdrVariant);
        assert!(s.detail.contains("MPF"), "{}", s.detail);
    }
    /// Motion Photo 1.0 source (XMP directory and appended MP4).
    fn with_motion(src: &[u8], video: &[u8], declared_len: usize) -> Vec<u8> {
        let xmp = format!(
            "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
             <rdf:Description rdf:about=\"\" xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\" \
             xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" \
             xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" \
             GCamera:MotionPhoto=\"1\" GCamera:MotionPhotoVersion=\"1\">\
             <Container:Directory><rdf:Seq>\
             <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"image/jpeg\" Item:Semantic=\"Primary\"/></rdf:li>\
             <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"video/mp4\" Item:Semantic=\"MotionPhoto\" Item:Length=\"{declared_len}\"/></rdf:li>\
             </rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&u16::try_from(xmp.len() + 2).expect("len").to_be_bytes());
        out.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(&src[2..]);
        out.extend_from_slice(video);
        out
    }

    fn mp4() -> Vec<u8> {
        let mut v = b"\0\0\0\x18ftypmp42\0\0\0\0isommp42\0\0\0\x08moov".to_vec();
        v.extend_from_slice(b"\0\0\x01\x08mdat");
        v.extend((0..256u32).map(|i| (i * 7 % 251) as u8));
        v
    }

    #[test]
    fn motion_photo_keeps_its_video_byte_exact() {
        let video = mp4();
        let src = with_motion(&source_jpeg(100), &video, video.len());
        for policy in [
            OptimizationPolicy::default(),
            OptimizationPolicy {
                profile: Profile::MaximumCompression,
                ..OptimizationPolicy::default()
            },
        ] {
            let o = optimized(optimize(&src, &policy, &AtomicBool::new(false)).outcome);
            assert!(o.bytes.len() < src.len());
            // Lossless candidates went through the same motion-verified splice.
            assert!(
                o.evaluated
                    .iter()
                    .any(
                        |c| matches!(c.candidate, Candidate::LosslessTranscode { .. }) && c.passed
                    )
            );
            assert!(o.bytes.ends_with(&video), "video kept at the end");
            let inv = JpegInventory::parse(&o.bytes).expect("parse output");
            let m = motion::parse(&o.bytes, &inv).expect("output is a motion photo");
            assert_eq!(&o.bytes[m.video], video.as_slice());
            let check = o
                .validation
                .checks
                .iter()
                .find(|c| c.id == "motion_payload")
                .expect("check");
            assert_eq!(check.status, CheckStatus::Passed);
            assert!(o.validation.all_required_passed());
        }
        // A directory that does not match the bytes after the image is skipped.
        let bad = with_motion(&source_jpeg(100), &video, video.len() + 1);
        match run_default(&bad) {
            OptimizeOutcome::Skipped(s) => {
                assert_eq!(s.reason, ReasonCode::UnsupportedMotionPhoto);
                assert!(s.detail.contains("declares"), "{}", s.detail);
            }
            other => panic!("expected skip, got {other:?}"),
        }
    }

    #[test]
    fn already_compressed_source_is_not_enlarged() {
        let src = source_jpeg(40);
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        if let OptimizeOutcome::Optimized(o) = res.outcome {
            assert!(o.output_bytes < o.original_bytes);
            assert!(o.selected.score.is_some_and(|s| s >= 90.0) || o.selected.pixel_exact);
        }
    }
    #[test]
    fn ultra_hdr_motion_photo_keeps_gain_map_and_video() {
        let video = svelpix_container::motion::fixture::mp4();
        let image = gainmap::fixture::gain_map(&gain_map_jpeg(), gainmap::fixture::PARAMS);
        let src = gainmap::fixture::ultra_hdr_motion(&source_jpeg(100), &image, 0, &video);
        let src_inv = JpegInventory::parse(&src).expect("parse");
        let src_u = gainmap::parse(&src, &src_inv).expect("ultra hdr");
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(res.inspection.hdr_detected && res.inspection.motion_detected);
        assert!(res.inspection.capability.optimize_same_format);
        let o = optimized(res.outcome);
        assert!(o.output_bytes < o.original_bytes);
        let inv = JpegInventory::parse(&o.bytes).expect("parse output");
        let u = gainmap::parse(&o.bytes, &inv).expect("output is Ultra HDR");
        let m = motion::parse(&o.bytes, &inv).expect("output is a motion photo");
        assert_eq!(&o.bytes[u.gain_map.clone()], &src[src_u.gain_map.clone()]);
        assert_eq!(m.gain_map, Some(u.gain_map.clone()));
        assert_eq!(&o.bytes[m.video], video.as_slice());
        for id in ["hdr_gain_map", "motion_payload"] {
            let c = o
                .validation
                .checks
                .iter()
                .find(|c| c.id == id)
                .expect("check");
            assert_eq!(c.status, CheckStatus::Passed, "{c:?}");
        }
        // The independent validator agrees.
        let v = crate::validate(&src, &o.bytes, &OptimizationPolicy::default());
        assert!(v.passed, "{:?}", v.report);
    }
    #[test]
    fn micro_video_keeps_its_video_and_offset() {
        let video = mp4();
        let xmp = format!(
            "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
             <rdf:Description rdf:about=\"\" xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\" \
             GCamera:MicroVideo=\"1\" GCamera:MicroVideoVersion=\"1\" \
             GCamera:MicroVideoOffset=\"{}\"/></rdf:RDF></x:xmpmeta>",
            video.len()
        );
        let mut src = vec![0xFF, 0xD8, 0xFF, 0xE1];
        src.extend_from_slice(&u16::try_from(xmp.len() + 2).expect("len").to_be_bytes());
        src.extend_from_slice(xmp.as_bytes());
        src.extend_from_slice(&source_jpeg(100)[2..]);
        src.extend_from_slice(&video);
        let res = optimize(
            &src,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(res.inspection.motion_detected);
        let o = optimized(res.outcome);
        assert!(o.bytes.len() < src.len());
        // The offset counts from the end of the file, so the unchanged XMP
        // still locates the unchanged video.
        let inv = JpegInventory::parse(&o.bytes).expect("parse output");
        let m = motion::parse(&o.bytes, &inv).expect("output is a MicroVideo");
        assert!(m.micro_video);
        assert_eq!(&o.bytes[m.video], video.as_slice());
    }
}
