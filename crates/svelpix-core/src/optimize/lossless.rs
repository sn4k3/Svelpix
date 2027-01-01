//! Shared inspection and validation for raster codecs.
pub(crate) mod avif;
mod heif;
mod jxl;
mod webp;

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{
    Error, ExifRewrite,
    animation::PIXEL_LIMIT,
    avif::Avif,
    gif::Gif,
    heif::Heif,
    icns::Icon as Icns,
    ico::Icon as Ico,
    jxl::Jxl,
    png::{Apng, Png},
    svg::Svg,
    tiff::{Tiff, TiffDocument},
    webp::{AnimatedWebp, Webp},
};

use svelpix_container::exif;

use crate::formats;
use crate::inspect::{Capability, ImageFormat, Inspection};
use crate::policy::{MinSavings, OptimizationPolicy, Profile};
use crate::validate::{
    Checks, ValidationOutcome, push_savings, validate, validate_with_source_size,
};

use super::{
    Candidate, CandidateSummary, CheckStatus, OptimizeOutcome, Optimized, ReasonCode, check,
    optimization_comment_prefix, skip,
};

pub(crate) fn exif_rewrite(strip: bool) -> Option<ExifRewrite> {
    strip.then_some(|bytes| {
        let tiff = bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes);
        let orientation = exif::orientation(tiff).filter(|value| (2..=8).contains(value))?;
        let mut payload = exif::orientation_only(orientation);
        Some(payload.split_off(b"Exif\0\0".len()))
    })
}

#[derive(Debug)]
pub(super) enum Raster<'a> {
    Png(Png<'a>),
    Apng(Apng<'a>),
    Gif(Gif<'a>),
    Webp(Webp<'a>),
    AnimatedWebp(AnimatedWebp<'a>),
    Avif(Box<Avif<'a>>),
    Tiff(Tiff<'a>),
    TiffPages(TiffDocument<'a>),
    Jxl(Box<Jxl<'a>>),
    Heif(Box<Heif<'a>>),
}

impl<'a> Raster<'a> {
    pub(super) fn parse(
        format: ImageFormat,
        data: &'a [u8],
        discard_hdr: bool,
    ) -> Result<Self, Error> {
        match format {
            ImageFormat::Png => match Png::parse(data) {
                Err(Error::Unsupported("animated PNG")) => Apng::parse(data).map(Self::Apng),
                result => result.map(Self::Png),
            },
            ImageFormat::Gif => Gif::parse(data).map(Self::Gif),
            ImageFormat::Tiff => match Tiff::parse(data) {
                Err(Error::Unsupported("multi-page TIFF")) => {
                    TiffDocument::parse(data).map(Self::TiffPages)
                }
                result => result.map(Self::Tiff),
            },
            ImageFormat::Webp => match Webp::parse(data) {
                Err(Error::Unsupported("animated WebP")) => {
                    AnimatedWebp::parse(data).map(Self::AnimatedWebp)
                }
                result => result.map(Self::Webp),
            },
            ImageFormat::Avif => Avif::parse(data).map(Box::new).map(Self::Avif),
            ImageFormat::Jxl => Jxl::parse(data).map(Box::new).map(Self::Jxl),
            ImageFormat::Heif => Heif::parse(data, discard_hdr).map(Box::new).map(Self::Heif),
            _ => Err(Error::Unsupported("same-format lossless codec unavailable")),
        }
    }

    pub(super) fn comments(&self) -> Vec<String> {
        match self {
            Self::Png(png) => png.comments(),
            Self::Apng(png) => png.comments(),
            Self::Gif(gif) => gif
                .comments()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|text| String::from_utf8(text).ok())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The format's name, when the file carries a Content Credential.
    fn credential(&self) -> Option<&'static str> {
        let (name, signed) = match self {
            Self::Png(png) => ("PNG", png.has_credentials()),
            Self::Apng(png) => ("PNG", png.has_credentials()),
            Self::Tiff(tiff) => ("TIFF", tiff.has_credentials()),
            Self::TiffPages(tiff) => ("TIFF", tiff.has_credentials()),
            Self::Jxl(jxl) => ("JPEG XL", jxl.credentials),
            Self::Heif(heif) => ("HEIF", heif.credentials),
            Self::Gif(_) | Self::Webp(_) | Self::AnimatedWebp(_) | Self::Avif(_) => return None,
        };
        signed.then_some(name)
    }

    /// A still PNG whose `iDOT` chunk an earlier rewrite left behind. Taking
    /// it out is worth doing however little it saves.
    fn has_outdated_idot(&self) -> bool {
        matches!(self, Self::Png(png) if png.has_outdated_idot())
    }

    fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Png(p) => (p.width, p.height),
            Self::Apng(p) => p.dimensions,
            Self::Tiff(t) => t.dimensions,
            Self::TiffPages(t) => t.page_info().next().map_or((0, 0), |(size, _)| size),
            Self::Webp(w) => w.dimensions,
            Self::AnimatedWebp(w) => w.dimensions,
            Self::Avif(avif) => avif.dimensions,
            Self::Jxl(jxl) => jxl.dimensions,
            Self::Heif(heif) => heif.dimensions,
            Self::Gif(g) => (u32::from(g.width), u32::from(g.height)),
        }
    }

    fn animation_work(&self, pixels: u64) -> u64 {
        let frames = match self {
            Self::Apng(png) => u64::from(png.frames),
            Self::AnimatedWebp(webp) => webp.frames.len() as u64,
            _ => 0,
        };
        pixels.saturating_mul(frames)
    }
}

pub(crate) fn reason(error: &Error) -> ReasonCode {
    match error {
        Error::Invalid(_) => ReasonCode::InvalidContainer,
        Error::Layout(_) => ReasonCode::UnsupportedMetadataLayout,
        Error::Unsupported(_) => ReasonCode::UnsupportedOperation,
        Error::Hdr(_) => ReasonCode::UnsupportedHdrVariant,
        Error::Color(_) => ReasonCode::UnsupportedColorProfile,
        Error::Auxiliary(_) => ReasonCode::UnknownAuxiliaryData,
        Error::Decode(_) => ReasonCode::DecodeFailed,
        Error::Encode(_) => ReasonCode::EncodeFailed,
        Error::Resource(_) => ReasonCode::ResourceLimit,
        Error::Stalled(_) => ReasonCode::CodecNotResponding,
        Error::Cancelled => ReasonCode::Cancelled,
    }
}

/// Why the system HEIC codec cannot be used.
pub(crate) fn system_failure(
    error: svelpix_codecs::lossless::heif::SystemError,
) -> (ReasonCode, String) {
    use svelpix_codecs::lossless::heif::SystemError;
    let reason = match error {
        SystemError::Codec(_) => ReasonCode::CodecUnavailable,
        SystemError::Stalled(_) => ReasonCode::CodecNotResponding,
        SystemError::Cancelled => ReasonCode::Cancelled,
    };
    (reason, error.to_string())
}

pub(crate) fn inspect(
    format: ImageFormat,
    data: &[u8],
    policy: &OptimizationPolicy,
    check_stamp: bool,
) -> Inspection {
    inspect_with_probe(format, data, policy, check_stamp, || {
        svelpix_codecs::lossless::heif::availability().map_err(system_failure)
    })
}

fn inspect_with_probe(
    format: ImageFormat,
    data: &[u8],
    policy: &OptimizationPolicy,
    check_stamp: bool,
    probe: impl FnOnce() -> Result<(), (ReasonCode, String)>,
) -> Inspection {
    let limits = &policy.limits;
    let len = data.len() as u64;
    let mut dimensions = None;
    let mut hdr_detected = false;
    let blocked = if len > limits.max_file_bytes {
        Some((ReasonCode::ResourceLimit, "file too large".into()))
    } else {
        match Raster::parse(format, data, policy.discard_hdr) {
            Err(error) => Some((reason(&error), error.to_string())),
            Ok(raster) => {
                let (w, h) = raster.dimensions();
                dimensions = Some((w, h));
                hdr_detected = matches!(&raster, Raster::Heif(heif) if heif.hdr_discarded);
                let pixels = u64::from(w) * u64::from(h);
                let signed = || {
                    let name = raster.credential().filter(|_| !policy.unsigned_copies)?;
                    Some((
                        ReasonCode::ContentCredentials,
                        format!("recompression invalidates the {name} credential"),
                    ))
                };
                if pixels > limits.max_pixels {
                    Some((
                        ReasonCode::ResourceLimit,
                        "pixel count exceeds limit".into(),
                    ))
                } else if let Raster::TiffPages(tiff) = &raster {
                    tiff.check_limits(limits.max_pixels, limits.memory_budget_bytes)
                        .err()
                        .map(|error| (reason(&error), error.to_string()))
                        .or_else(signed)
                } else if raster.animation_work(pixels) > PIXEL_LIMIT {
                    Some((
                        ReasonCode::ResourceLimit,
                        "animation pixel count exceeds limit".into(),
                    ))
                } else if Inspection::raster_memory(format, w, h, len) > limits.memory_budget_bytes
                    || matches!(&raster, Raster::Tiff(t) if t.scratch > limits.memory_budget_bytes / 2)
                    || matches!(&raster, Raster::Heif(h) if h.working_pixels.saturating_sub(pixels) > limits.max_pixels || h.working_pixels.saturating_mul(88) > limits.memory_budget_bytes)
                {
                    Some((
                        ReasonCode::ResourceLimit,
                        "image exceeds working memory budget".into(),
                    ))
                } else if let Some(refused) = signed() {
                    Some(refused)
                } else if let Raster::Heif(_) = &raster {
                    if let Err(refused) = probe() {
                        Some(refused)
                    } else if policy.profile == Profile::Lossless {
                        Some((
                            ReasonCode::UnsupportedOperation,
                            "HEVC re-encoding requires a scored profile".into(),
                        ))
                    } else {
                        None
                    }
                } else if matches!(&raster, Raster::Jxl(jxl) if jxl.uses_xyb() && policy.profile == Profile::Lossless)
                {
                    Some((
                        ReasonCode::UnsupportedOperation,
                        "lossy JPEG XL requires a scored profile".into(),
                    ))
                } else if format == ImageFormat::Avif && policy.profile == Profile::Lossless {
                    Some((
                        ReasonCode::UnsupportedOperation,
                        "AVIF re-encoding requires a scored profile".into(),
                    ))
                } else if policy.profile == Profile::Lossless
                    && (matches!(&raster, Raster::Webp(webp) if !webp.lossless)
                        || matches!(&raster, Raster::AnimatedWebp(webp) if webp.frames.iter().all(|frame| !frame.lossless)))
                {
                    Some((
                        ReasonCode::UnsupportedOperation,
                        "lossy WebP requires re-encoding with a scored profile".into(),
                    ))
                } else if check_stamp && !raster.has_outdated_idot() {
                    // Last, so that only a file that passes every other rule reports it.
                    let comments = raster.comments();
                    super::already_optimized(comments.iter().map(String::as_str), policy.profile)
                        .map(|detail| (ReasonCode::AlreadyOptimized, detail))
                } else {
                    None
                }
            }
        }
    };
    Inspection {
        format,
        file_bytes: len,
        jpeg: None,
        dimensions,
        hdr_detected: hdr_detected
            || blocked
                .as_ref()
                .is_some_and(|(reason, _)| *reason == ReasonCode::UnsupportedHdrVariant),
        motion_detected: false,
        capability: Capability {
            inspect: true,
            optimize_same_format: blocked.is_none(),
            reason: blocked.as_ref().map(|(reason, _)| *reason),
            detail: blocked.map(|(_, detail)| detail),
        },
    }
}

pub(super) fn optimize(
    original: &[u8],
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    inspection: &Inspection,
    copy: &super::CopyOptimization<'_>,
) -> OptimizeOutcome {
    if let Some(reason) = inspection.capability.reason {
        return skip(
            reason,
            inspection.capability.detail.clone().unwrap_or_default(),
            Vec::new(),
        );
    }
    let cancelled = || cancel.load(Ordering::Relaxed);
    let budget = policy.limits.memory_budget_bytes;
    if cancelled() {
        return skip(ReasonCode::Cancelled, "cancelled", Vec::new());
    }
    let raster = match Raster::parse(inspection.format, original, policy.discard_hdr) {
        Ok(source) => source,
        Err(error) => return skip(reason(&error), error.to_string(), Vec::new()),
    };
    if let Raster::Webp(source) = &raster
        && !source.lossless
    {
        return webp::optimize(original, source, policy, cancel);
    }
    if let Raster::AnimatedWebp(source) = &raster
        && policy.profile != Profile::Lossless
        && source.frames.iter().any(|frame| !frame.lossless)
    {
        return webp::optimize_animation(original, source, policy, cancel);
    }
    if let Raster::Avif(source) = &raster {
        return avif::optimize(original, source, policy, cancel);
    }
    if let Raster::Heif(source) = &raster {
        return heif::optimize(original, source, policy, cancel);
    }
    if let Raster::Jxl(source) = &raster {
        return jxl::optimize(original, source, policy, cancel);
    }
    let cleaned = if copy.drop_stamp() {
        let prefix = optimization_comment_prefix();
        match &raster {
            Raster::Png(png) => Some(png.without_comments(&prefix)),
            Raster::Apng(png) => Some(png.without_comments(&prefix)),
            Raster::Gif(gif) => match gif.without_comments(&prefix) {
                Ok(bytes) => Some(bytes),
                Err(error) => return skip(reason(&error), error.to_string(), Vec::new()),
            },
            _ => None,
        }
    } else {
        None
    };
    let source = cleaned.as_deref().unwrap_or(original);
    let raster = if cleaned.is_some() {
        match Raster::parse(inspection.format, source, policy.discard_hdr) {
            Ok(raster) => raster,
            Err(error) => return skip(reason(&error), error.to_string(), Vec::new()),
        }
    } else {
        raster
    };
    // A copy that only needs its outdated `iDOT` taken out keeps its comment.
    // A second one would be larger than what that saves.
    let earlier = raster
        .has_outdated_idot()
        .then(|| raster.comments())
        .and_then(|comments| {
            super::last_own_stamp(comments.iter().map(String::as_str)).map(str::to_owned)
        });
    let marked = earlier.is_some() && !policy.strip_metadata;
    let comment =
        earlier.unwrap_or_else(|| super::output_comment(policy.profile, copy.recorded_profile()));
    let stamped = !policy.omit_comment
        && !marked
        && match &raster {
            Raster::Png(_) | Raster::Apng(_) => true,
            Raster::Gif(gif) => gif.takes_comments(),
            _ => false,
        };
    let stamp = stamped.then_some(comment.as_str());
    let encode = || {
        match raster {
            Raster::Png(png) => {
                // Classify corrupt image data before the optimizer processes it.
                png.decode(budget)?;
                png.optimize_with_level(
                    exif_rewrite(policy.strip_metadata),
                    policy.codecs.png_level,
                    stamp,
                )
            }
            Raster::Apng(png) => png.optimize(
                budget,
                exif_rewrite(policy.strip_metadata),
                policy.codecs.png_level,
                stamp,
                cancelled,
            ),
            Raster::Gif(gif) => gif.optimize(budget, policy.strip_metadata, stamp, cancelled),
            Raster::Tiff(tiff) => tiff.optimize(budget, policy.strip_metadata, cancelled),
            Raster::TiffPages(tiff) => tiff.optimize(budget, policy.strip_metadata, cancelled),
            Raster::Webp(webp) => {
                webp.encode(&webp.decode()?, 100, exif_rewrite(policy.strip_metadata))
            }
            Raster::AnimatedWebp(webp) => {
                webp.check_images(cancelled)?;
                webp.optimize(None, exif_rewrite(policy.strip_metadata), cancelled)
            }
            Raster::Avif(_) | Raster::Jxl(_) | Raster::Heif(_) => {
                Err(Error::Unsupported("lossless encoder unavailable"))
            }
        }
    };
    let bytes = match encode() {
        Ok(bytes) => bytes,
        Err(error) => return skip(reason(&error), error.to_string(), Vec::new()),
    };
    if cancelled() {
        return skip(ReasonCode::Cancelled, "cancelled", Vec::new());
    }
    let original_bytes =
        if inspection.format == ImageFormat::Tiff && TiffDocument::has_pages(source) {
            copy.data.len()
        } else {
            original.len()
        };
    accept(source, bytes, original_bytes as u64, stamp, policy, cancel)
}

/// Validate a re-encoded `bytes` against `source` and accept it. `stamp` is
/// the optimization comment the output must carry, if any, and
/// `original_bytes` the size of the file before any cleaning.
pub(crate) fn accept(
    source: &[u8],
    bytes: Vec<u8>,
    original_bytes: u64,
    stamp: Option<&str>,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> OptimizeOutcome {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let validation = validate_with_source_size(source, &bytes, policy, cancel, original_bytes);
    if cancelled() {
        return skip(ReasonCode::Cancelled, "cancelled", Vec::new());
    }
    let summary = CandidateSummary {
        candidate: Candidate::LosslessReencode,
        bytes: bytes.len() as u64,
        score: None,
        worst_region_score: None,
        hdr_score: None,
        pixel_exact: validation.pixel_exact == Some(true),
        passed: validation.passed,
    };
    if let Some(reason) = validation.reason {
        let detail = validation
            .report
            .checks
            .iter()
            .find(|c| c.status == CheckStatus::Failed)
            .and_then(|c| c.detail.clone())
            .unwrap_or_default();
        return skip(reason, detail, vec![summary]);
    }
    let found = validation
        .report
        .checks
        .iter()
        .find(|c| c.id == "optimization_comment")
        .and_then(|c| c.detail.as_deref());
    if found != stamp {
        return skip(
            ReasonCode::MetadataIntegrityFailed,
            "optimization comment",
            vec![summary],
        );
    }
    OptimizeOutcome::Optimized(Optimized {
        bytes,
        original_bytes: validation.original_bytes,
        output_bytes: validation.candidate_bytes,
        threshold: None,
        selected: summary.clone(),
        evaluated: vec![summary],
        validation: validation.report,
    })
}

/// Whether a PNG, TIFF, SVG or icon file carries a Content Credential.
fn has_credentials(format: ImageFormat, data: &[u8]) -> bool {
    match format {
        ImageFormat::Png | ImageFormat::Tiff => {
            Raster::parse(format, data, false).is_ok_and(|raster| raster.credential().is_some())
        }
        ImageFormat::Svg => Svg::parse(data).is_ok_and(|svg| svg.facts().credentials),
        ImageFormat::Ico => Ico::parse(data).is_ok_and(|icon| icon.has_credentials()),
        ImageFormat::Icns => Icns::parse(data).is_ok_and(|icon| icon.has_credentials()),
        _ => false,
    }
}

pub(crate) fn checks(
    original: &[u8],
    candidate: &[u8],
    policy: &OptimizationPolicy,
    out: &mut ValidationOutcome,
    cancel: &AtomicBool,
) -> Checks {
    let mut checks = Vec::new();
    for (id, inspection) in [
        ("original_supported", &out.original),
        ("container_reparse", &out.candidate),
    ] {
        let mut reason = inspection.capability.reason;
        if inspection.format != out.original.format {
            reason = Some(ReasonCode::InvalidContainer);
        }
        checks.push((
            check(
                id,
                if reason.is_none() {
                    CheckStatus::Passed
                } else {
                    CheckStatus::Failed
                },
                reason.and(inspection.capability.detail.clone()),
            ),
            reason.unwrap_or(ReasonCode::InvalidContainer),
        ));
        if reason.is_some() {
            return checks;
        }
    }

    let format = out.original.format;
    let budget = policy.limits.memory_budget_bytes;
    // A signed source needs permission and a copy without the credential.
    // JPEG XL reports the same check with its own.
    if has_credentials(format, original) {
        let omitted = policy.unsigned_copies && !has_credentials(format, candidate);
        checks.push((
            check(
                "content_credentials_omitted",
                if omitted {
                    CheckStatus::Passed
                } else {
                    CheckStatus::Failed
                },
                None,
            ),
            ReasonCode::ContentCredentials,
        ));
    }
    let cleaned = if policy.strip_location
        && match format {
            ImageFormat::Png => matches!(
                Png::parse(original),
                Err(Error::Unsupported("animated PNG"))
            ),
            ImageFormat::Webp => svelpix_codecs::lossless::webp::has_animation_flag(original),
            ImageFormat::Tiff => TiffDocument::has_pages(original),
            _ => false,
        } {
        match crate::location::clean(original, policy, || {
            crate::inspect::inspect_for_optimization(original, policy)
        }) {
            Ok(cleaned) => cleaned,
            Err(error) => {
                let (_, (reason, detail)) = *error;
                checks.push((
                    check("location_removed", CheckStatus::Failed, Some(detail)),
                    reason,
                ));
                return checks;
            }
        }
    } else {
        None
    };
    let original = cleaned.as_deref().unwrap_or(original);
    // An outdated `iDOT` is some 40 bytes, far below the usual minimum.
    let mut savings = *policy;
    if format == ImageFormat::Png && Png::parse(original).is_ok_and(|png| png.has_outdated_idot()) {
        savings.min_savings = MinSavings {
            percent: 0.0,
            bytes: 0,
        };
    }
    if format == ImageFormat::Heif {
        heif::checks(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Jxl {
        jxl::checks(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Avif {
        avif::checks(original, candidate, policy, out, &mut checks);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Webp {
        webp::validate(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Svg {
        formats::svg::checks(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Ico {
        formats::ico::checks(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    if format == ImageFormat::Icns {
        formats::icns::checks(original, candidate, policy, out, &mut checks, cancel);
        push_savings(policy, out, &mut checks);
        return checks;
    }
    // Like JPEG's COM marker, one added optimization comment is allowed.
    let prefix = optimization_comment_prefix();
    let compare = || match (
        Raster::parse(format, original, policy.discard_hdr)?,
        Raster::parse(format, candidate, policy.discard_hdr)?,
    ) {
        (Raster::Png(a), Raster::Png(b)) => {
            let (ai, ap) = a.decode(budget)?;
            let (bi, bp) = b.decode(budget)?;
            let exact = ai.width == bi.width
                && ai.height == bi.height
                && ai.bit_depth == bi.bit_depth
                && ai.color_type == bi.color_type
                && ap == bp;
            let rewrite = exif_rewrite(policy.strip_metadata);
            let stamp = b
                .last_comment()
                .filter(|text| text.starts_with(&prefix))
                .filter(|text| a.retained_chunks_equal(b, rewrite, Some(text)));
            let metadata = stamp.is_some() || a.retained_chunks_equal(b, rewrite, None);
            Ok((Some(exact), metadata, stamp))
        }
        (Raster::Apng(a), Raster::Apng(b)) => {
            let rewrite = exif_rewrite(policy.strip_metadata);
            let stamp = b
                .last_comment()
                .filter(|text| text.starts_with(&prefix))
                .filter(|text| a.retained_chunks_equal(&b, rewrite, Some(text)));
            let metadata = stamp.is_some() || a.retained_chunks_equal(&b, rewrite, None);
            let exact = metadata
                .then(|| a.samples_equal(&b, budget, || cancel.load(Ordering::Relaxed)))
                .transpose()?;
            Ok((exact, metadata, stamp))
        }
        (Raster::TiffPages(a), Raster::TiffPages(b)) => {
            let metadata = a.metadata_equal(&b, policy.strip_metadata);
            let exact =
                metadata && a.samples_equal(&b, budget, || cancel.load(Ordering::Relaxed))?;
            Ok((Some(exact), metadata, None))
        }
        (Raster::Tiff(a), Raster::Tiff(b)) => Ok((
            Some(a.dimensions == b.dimensions && a.decode(budget)? == b.decode(budget)?),
            a.metadata_equal(&b, policy.strip_metadata),
            None,
        )),
        (Raster::Gif(a), Raster::Gif(b)) => {
            let kept = if policy.strip_metadata {
                Vec::new()
            } else {
                a.comments()?
            };
            let comments = b.comments()?;
            let stamp = match comments.split_last() {
                Some((last, earlier)) if earlier == kept.as_slice() => std::str::from_utf8(last)
                    .ok()
                    .filter(|text| text.starts_with(&prefix))
                    .map(str::to_owned),
                _ => None,
            };
            let xmp = if policy.strip_metadata {
                None
            } else {
                a.xmp()?
            };
            let metadata = (stamp.is_some() || comments == kept) && b.xmp()? == xmp;
            Ok((Some(a.frames_equal(b, budget)?), metadata, stamp))
        }
        _ => Err(Error::Invalid("candidate")),
    };
    match compare() {
        Ok((exact, metadata, stamp)) => {
            let check_id = if format == ImageFormat::Gif {
                "composited_frames_and_timing_exact"
            } else {
                "decoded_pixels_exact"
            };
            // A GIF control mismatch prevents proving equality of its display
            // frames, even if an individual frame's samples were unchanged.
            if let Some(exact) = exact {
                out.pixel_exact = (exact || format != ImageFormat::Gif).then_some(exact);
                checks.push((
                    check(
                        check_id,
                        if exact {
                            CheckStatus::Passed
                        } else {
                            CheckStatus::Failed
                        },
                        None,
                    ),
                    ReasonCode::QualityThresholdNotMet,
                ));
            }
            if let Some(stamp) = stamp {
                checks.push((
                    check("optimization_comment", CheckStatus::Passed, Some(stamp)),
                    ReasonCode::MetadataIntegrityFailed,
                ));
            }
            checks.push((
                check(
                    match format {
                        ImageFormat::Tiff => "retained_tags_equal",
                        ImageFormat::Gif => "retained_comments_equal",
                        _ => "retained_chunks_byte_exact",
                    },
                    if metadata {
                        CheckStatus::Passed
                    } else {
                        CheckStatus::Failed
                    },
                    None,
                ),
                ReasonCode::MetadataIntegrityFailed,
            ));
            push_savings(&savings, out, &mut checks);
        }
        Err(error) => checks.push((
            check("decode", CheckStatus::Failed, Some(error.to_string())),
            reason(&error),
        )),
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heic_unavailable_probe_and_resource_gate() {
        if let Err(error) = svelpix_syscodec::availability() {
            assert!(
                std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
                "{error}"
            );
            eprintln!("HEIC fixture skipped: {error}");
            return;
        }
        let data = svelpix_syscodec::encode_heic(
            &svelpix_syscodec::RgbImage {
                width: 64,
                height: 64,
                pixels: vec![128; 64 * 64 * 3],
            },
            0.9,
            None,
            &|| false,
        )
        .expect("HEIC fixture");
        let mut policy = OptimizationPolicy::default();
        let unavailable = inspect_with_probe(ImageFormat::Heif, &data, &policy, true, || {
            Err((
                ReasonCode::CodecUnavailable,
                "Microsoft HEVC Video Extensions".into(),
            ))
        });
        assert_eq!(
            unavailable.capability.reason,
            Some(ReasonCode::CodecUnavailable)
        );
        assert_eq!(
            unavailable.capability.detail.as_deref(),
            Some("Microsoft HEVC Video Extensions")
        );

        policy.limits.max_pixels = 1024;
        let limited = inspect_with_probe(ImageFormat::Heif, &data, &policy, true, || {
            panic!("probe after resource check")
        });
        assert_eq!(limited.capability.reason, Some(ReasonCode::ResourceLimit));
    }
}
