//! Convert a checked still image through a common interleaved raster.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{
    Metadata,
    avif::{self, Avif},
    bmp::{self, Bmp},
    gif::{self, Gif},
    heif::{self, Heif},
    jxl::{self, Jxl},
    png::{self, Png},
    tiff::{self, Tiff},
    webp::{self, Webp},
};
use svelpix_codecs::{
    ChromaSampling, DecodedImage, JpegEncodeParams, PixelLayout, QuantTables, Samples, decode_jpeg,
    resize_samples,
};
use svelpix_container::{
    exif,
    jpeg::{JpegInventory, SegmentKind},
};

use super::raster::{
    Failure, codec, failure, fit, heic_size, lossless, metric, profile, reference, search_range,
    single, visible,
};
use super::{
    ExportFormat, ExportGeometry, ExportOptions, ExportOutcome, ExportResult, Exported, check,
    check_limit, encode_repacked, fidelity, plan_geometry, skip, turns_axes,
};
use crate::formats;
use crate::inspect::{ImageFormat, Inspection, inspect_for_optimization};
use crate::optimize::{CheckStatus, ValidationReport};
use crate::policy::{CustomProfile, OptimizationPolicy, Profile, ResourceLimits, Sampling};
use crate::reason::ReasonCode as R;
use crate::search::{QualitySearch, Start};

mod animation;

const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC: &[u8] = b"ICC_PROFILE\0";

pub(super) fn run(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> ExportResult {
    let options = ExportOptions {
        lossless: options.lossless
            || (policy.profile == Profile::Lossless
                && animation::is_animated(ImageFormat::Png, data).unwrap_or(false)),
        ..*options
    };
    let options = &options;
    let policy = OptimizationPolicy {
        profile: Profile::Balanced,
        include_externally_optimized: true,
        ..*policy
    };
    let inspection = inspect_for_optimization(data, &policy);
    let cleaned = options
        .drop_unknown_metadata
        .then(|| match inspection.format {
            ImageFormat::Jpeg => without_unknown_app_segments(data)
                .map(|(bytes, n)| (bytes, format!("{n} unrecognized application segment(s)"))),
            ImageFormat::Gif => gif::without_unknown_applications(data)
                .map(|(bytes, n)| (bytes, format!("{n} unrecognized application extension(s)"))),
            ImageFormat::Webp => webp::without_unknown_chunks(data)
                .map(|(bytes, n)| (bytes, format!("{n} unrecognized chunk(s)"))),
            ImageFormat::Jxl => jxl::without_unknown_boxes(data)
                .map(|(bytes, n)| (bytes, format!("{n} unrecognized box(es)"))),
            _ => None,
        })
        .flatten();
    let converted = match &cleaned {
        // The remaining bytes face every usual rule again; only the dropped
        // blocks themselves are no longer a reason to skip.
        Some((bytes, dropped)) => {
            let inner = inspect_for_optimization(bytes, &policy);
            convert_any(bytes, &inner, options, &policy, cancel).map(|mut image| {
                image.original_bytes = data.len() as u64;
                image.validation.checks.push(check(
                    "unknown_metadata_dropped",
                    CheckStatus::Passed,
                    Some(dropped.clone()),
                ));
                image
            })
        }
        None => convert_any(data, &inspection, options, &policy, cancel),
    };
    let outcome = match converted {
        Ok(image) if options.require_smaller && image.output_bytes >= image.original_bytes => skip(
            R::InsufficientSavings,
            format!(
                "converted copy is {} bytes, not smaller than the original {} bytes",
                image.output_bytes, image.original_bytes
            ),
        ),
        Ok(image) => ExportOutcome::Exported(image),
        Err((reason, detail)) => skip(reason, detail),
    };
    ExportResult {
        inspection,
        outcome,
    }
}

/// A JPEG without its unrecognized APP segments, and how many were removed;
/// `None` when it is not a JPEG or has none. The codestream and any data
/// after the image are kept as they are (trailing data still skips).
fn without_unknown_app_segments(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let inv = JpegInventory::parse(data).ok()?;
    let unknown: Vec<_> = inv
        .segments
        .iter()
        .filter(|s| s.kind == SegmentKind::UnknownApp)
        .map(|s| s.range.clone())
        .collect();
    if unknown.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(data.len());
    let mut pos = 0;
    for range in &unknown {
        out.extend_from_slice(data.get(pos..range.start)?);
        pos = range.end;
    }
    out.extend_from_slice(data.get(pos..)?);
    Some((out, unknown.len()))
}

fn convert_any(
    data: &[u8],
    inspection: &Inspection,
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    if matches!(inspection.format, ImageFormat::Ico | ImageFormat::Icns) {
        check_capability(inspection)?;
        return Err((
            R::MultipleImagesUnsupported,
            "an icon's entries cannot be converted as one picture".into(),
        ));
    }
    if inspection.format == ImageFormat::Png {
        check_capability(inspection)?;
        if !options.format.is_icon() {
            animation::check_apng_default(data)?;
        }
    }
    if options.format == ExportFormat::Auto {
        auto(data, inspection, options, policy, cancel)
    } else {
        convert(data, inspection, options, policy, cancel)
    }
}

/// Tries the Auto candidates and keeps the smallest accepted copy. With a
/// size limit, one that reaches the target wins over one that does not, and
/// among those that do not the best score wins.
/// Each format applies its own rules, so one that cannot keep the image's
/// transparency, metadata or quality target is skipped as it would be on its
/// own. The source format is left out unless transparency is replaced.
fn auto(
    data: &[u8],
    inspection: &Inspection,
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let mut best: Option<Exported> = None;
    let mut failure: Option<Failure> = None;
    let mut tried = Vec::new();
    let mut evaluated = 0;
    let animated = animation::is_animated(inspection.format, data)?;
    let mut targets = if animated {
        vec![ExportFormat::Gif, ExportFormat::Webp, ExportFormat::Png]
    } else {
        ExportFormat::Auto.outputs()
    };
    // Formats sure to be larger only run when nothing else gave a copy, so
    // Auto never ends empty-handed where it used to succeed.
    let lossy_animation = animated
        && inspection.format == ImageFormat::Webp
        && animation::has_lossy_webp_frames(data);
    let larger = |target: ExportFormat| {
        if animated {
            lossy_animation && target == ExportFormat::Png
        } else {
            sure_to_be_larger(target, data, inspection.format, options)
        }
    };
    targets.sort_by_key(|&target| larger(target));
    for target in targets {
        if (options.lossless && !target.supports_lossless() && !animated)
            || (target.image_format() == inspection.format
                && (animated || options.background.is_none()))
        {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err((R::Cancelled, "cancelled".into()));
        }
        if best.is_some() && larger(target) {
            tried.push(format!(
                "{} not tried (a lossless or palette copy of a lossy source is larger)",
                target.id()
            ));
            continue;
        }
        let single = ExportOptions {
            format: target,
            ..*options
        };
        let converted = convert(data, inspection, &single, policy, cancel).and_then(|mut image| {
            // The caller records the check on the chosen copy.
            let checks = image.validation.checks.len();
            check_limit(&mut image, options)?;
            image.validation.checks.truncate(checks);
            Ok(image)
        });
        match converted {
            Ok(image) => {
                evaluated += image.candidates_evaluated;
                tried.push(format!("{} {} bytes", target.id(), image.output_bytes));
                // A copy kept below its target, or with wrong colours, says
                // so in this check.
                let reaches = |image: &Exported| {
                    image.score >= options.min_score
                        && !image.validation.checks.iter().any(|c| {
                            c.id == "perceptual_fidelity" && c.status == CheckStatus::NotApplicable
                        })
                };
                if best.as_ref().is_none_or(|b| {
                    if options.max_bytes.is_none() || (reaches(&image) && reaches(b)) {
                        image.output_bytes < b.output_bytes
                    } else {
                        image.score > b.score
                    }
                }) {
                    best = Some(image);
                }
            }
            Err((R::Cancelled, detail)) => return Err((R::Cancelled, detail)),
            Err((reason, detail)) => {
                tried.push(format!("{} skipped ({})", target.id(), reason.code()));
                // A format's own limits say less about the file than, say,
                // a quality or metadata failure; report the more telling one.
                let limit =
                    |r: R| matches!(r, R::ConversionAlphaUnsupported | R::ConversionSameFormat);
                if failure
                    .as_ref()
                    .is_none_or(|&(kept, _)| limit(kept) && !limit(reason))
                {
                    failure = Some((reason, detail));
                }
            }
        }
    }
    let tried = tried.join(", ");
    match best {
        Some(mut image) => {
            let chosen = image.format.map_or("", ExportFormat::id);
            image.candidates_evaluated = evaluated;
            let choice = if image.score < options.min_score && options.max_bytes.is_some() {
                "best within the size limit"
            } else {
                "smallest"
            };
            image.validation.checks.push(check(
                "auto_format",
                CheckStatus::Passed,
                Some(format!("{choice} is {chosen}: {tried}")),
            ));
            Ok(image)
        }
        None => {
            let (reason, detail) = failure.unwrap_or((
                R::UnsupportedOperation,
                "no supported format can be written".into(),
            ));
            Err((reason, format!("{detail}; auto: {tried}")))
        }
    }
}

fn convert(
    data: &[u8],
    inspection: &Inspection,
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let target = options.format;
    if cancelled() {
        return Err((R::Cancelled, "cancelled".into()));
    }
    let discard = policy.discard_hdr && inspection.hdr_detected;
    if inspection.hdr_detected && !discard {
        return Err((
            R::UnsupportedHdrVariant,
            "conversion cannot carry HDR data".into(),
        ));
    }
    if inspection.motion_detected {
        return Err((
            R::UnsupportedMotionPhoto,
            "conversion cannot carry the Motion Photo video".into(),
        ));
    }
    let animated = animation::is_animated(inspection.format, data)?;
    check_capability(inspection)?;
    if target.is_icon() && animated {
        return Err((
            R::MultipleImagesUnsupported,
            format!(
                "{} conversion requires a single source picture",
                target.image_format().name()
            ),
        ));
    }
    // Optimizing keeps a verified camera layout; another format cannot. Its
    // private segments are dropped only on request (`drop_unknown_metadata`).
    if inspection.format == ImageFormat::Jpeg
        && !discard
        && let Ok(inv) = JpegInventory::parse(data)
    {
        let refuse = |detail: &str| Err((R::UnknownAuxiliaryData, detail.into()));
        if !inv.trailing.is_empty() {
            return refuse("data after the image cannot be carried by a converted copy");
        }
        if inv
            .segments
            .iter()
            .any(|s| s.kind == SegmentKind::UnknownApp)
        {
            return refuse("camera records cannot be carried by a converted copy");
        }
    }
    if discard && !matches!(inspection.format, ImageFormat::Jpeg | ImageFormat::Heif) {
        return Err((
            R::UnsupportedHdrVariant,
            "no supported SDR base image".into(),
        ));
    }
    let same_format = inspection.format == target.image_format();
    if same_format && options.background.is_none() {
        return Err((R::ConversionSameFormat, target.id().into()));
    }
    if !options.is_valid() {
        return Err((
            R::UnsupportedOperation,
            "invalid conversion settings".into(),
        ));
    }
    if animated {
        return animation::convert(inspection.format, data, options, policy, cancel);
    }
    if target == ExportFormat::Heic {
        heif::availability().map_err(|error| {
            let reason = match error {
                heif::SystemError::Codec(_) => R::UnsupportedOperation,
                _ => crate::optimize::lossless::system_failure(error.clone()).0,
            };
            (reason, error.to_string())
        })?;
    }
    if options.lossless && !target.supports_lossless() {
        return Err((
            R::UnsupportedOperation,
            format!("lossless {} conversion is unavailable", target.id()),
        ));
    }

    let budget = policy.limits.memory_budget_bytes;
    // A vector is rendered at the planned size instead of being resampled.
    let vector = inspection.format == ImageFormat::Svg;
    let (source_width, source_height) = if vector {
        let (width, height, _) = formats::svg::dimensions(data)?;
        (width, height)
    } else {
        inspection
            .jpeg
            .as_ref()
            .map(|j| (u32::from(j.width), u32::from(j.height)))
            .or(inspection.dimensions)
            .ok_or((R::InvalidContainer, "missing source dimensions".into()))?
    };
    let size_limit = || {
        (
            R::ResourceLimit,
            "image dimensions or working memory exceed conversion limits".into(),
        )
    };
    let (width, height) = (
        u16::try_from(source_width).map_err(|_| size_limit())?,
        u16::try_from(source_height).map_err(|_| size_limit())?,
    );
    if width == 0
        || height == 0
        || Inspection::raster_memory(
            inspection.format,
            source_width,
            source_height,
            data.len() as u64,
        ) > budget
    {
        return Err(size_limit());
    }
    let prepared = if discard && inspection.format == ImageFormat::Jpeg {
        let prepared = crate::prepare::prepare(data, inspection, policy)?;
        let inner = inspect_for_optimization(&prepared.data, policy);
        check_capability(&inner)?;
        if !prepared.hdr_discarded || inner.hdr_detected {
            return Err((
                R::UnsupportedHdrVariant,
                "cannot isolate the SDR base".into(),
            ));
        }
        Some(prepared)
    } else {
        None
    };
    let source_bytes = prepared.as_ref().map_or(data, |p| p.data.as_ref());
    let strip = policy.strip_metadata;
    let too_large = |geometry: &ExportGeometry| {
        Inspection::raster_memory(
            target.image_format(),
            u32::from(geometry.width),
            u32::from(geometry.height),
            data.len() as u64,
        ) > budget
    };
    let rendered = vector.then(|| formats::svg::plan(width, height, options));
    // A vector may be enlarged, but not past the pixel limit.
    if rendered.as_ref().is_some_and(|g| {
        too_large(g) || u64::from(g.width) * u64::from(g.height) > policy.limits.max_pixels
    }) {
        return Err(size_limit());
    }
    let (mut source, depth, mut metadata, orientation) = match &rendered {
        Some(geometry) => formats::svg::decode_source(
            source_bytes,
            Some(geometry),
            strip,
            &policy.limits,
            cancel,
        )?,
        None => decode_source(
            inspection.format,
            source_bytes,
            strip,
            discard,
            budget,
            cancel,
        )?,
    };
    metadata.icc = metadata.icc.map(declared_icc);
    let expected = rendered.map_or((source_width, source_height), |geometry| {
        (u32::from(geometry.width), u32::from(geometry.height))
    });
    if (source.width, source.height) != expected {
        return Err((
            R::DecodeFailed,
            "source dimensions disagree with its header".into(),
        ));
    }
    // AVIF copies code alpha from exact 8-bit values, and these targets store
    // no more than 8 bits of an AVIF source's alpha.
    let eight_bit_alpha = target == ExportFormat::Avif
        || (inspection.format == ImageFormat::Avif
            && !matches!(
                target,
                ExportFormat::Png | ExportFormat::Tiff | ExportFormat::Jxl
            ));
    if inspection.format == ImageFormat::Avif && eight_bit_alpha {
        quantize_alpha(&mut source);
    }
    if options.background.is_some()
        && inspection.format == ImageFormat::Webp
        && source.alpha
        && !has_alpha(inspection.format, source_bytes, &source)?
    {
        // The WebP decoder adds opaque alpha to RGB files. Preserve the
        // original colour values and profile when there is nothing to blend.
        source.data = source
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [r, g, b])
            .collect();
        source.channels = 3;
        source.alpha = false;
    }
    let background = options.background.filter(|_| source.alpha);
    if same_format && background.is_none() {
        return Err((R::ConversionSameFormat, target.id().into()));
    }
    if background.is_none()
        && !target.supports_alpha()
        && ((target == ExportFormat::Heic && source.alpha) || source.alpha().any(|a| a != u16::MAX))
    {
        return Err((R::ConversionAlphaUnsupported, target.id().into()));
    }
    let gif = target == ExportFormat::Gif;
    if gif && background.is_none() && source.alpha().any(|a| a != 0 && a != u16::MAX) {
        return Err((
            R::ConversionAlphaUnsupported,
            "GIF keeps only fully transparent or fully opaque pixels".into(),
        ));
    }
    if target == ExportFormat::Avif
        && background.is_none()
        && source.alpha().any(|a| a != u16::MAX)
        && source.alpha().any(|a| a % 257 != 0)
    {
        return Err((
            R::ConversionAlphaUnsupported,
            "AVIF copies keep transparency from exact 8-bit values only".into(),
        ));
    }
    let geometry = rendered.unwrap_or_else(|| plan_geometry(width, height, orientation, options));
    let (out_w, out_h) = (u32::from(geometry.width), u32::from(geometry.height));
    if target == ExportFormat::Heic {
        heic_size(out_w, out_h)?;
    }
    if too_large(&geometry) {
        return Err(size_limit());
    }
    if target.is_icon() {
        // The icon writer resamples every size from the source itself. A
        // rendered vector is already cropped, so all of it is the source.
        let geometry = match rendered {
            Some(planned) => ExportGeometry {
                crop: svelpix_codecs::Rect {
                    x: 0,
                    y: 0,
                    width: planned.width,
                    height: planned.height,
                },
                ..planned
            },
            None => geometry,
        };
        return formats::icon::encode(
            formats::icon::Input {
                source_format: inspection.format,
                original_bytes: data.len() as u64,
                samples: source,
                depth,
                metadata,
                orientation,
                geometry,
            },
            options,
            policy,
            cancel,
        );
    }
    let mut resized = if rendered.is_some() || geometry.is_unchanged(width, height) {
        source
    } else {
        let mut resized = resize_samples(&source, geometry.crop, out_w, out_h).map_err(codec)?;
        if background.is_none() {
            resized.quantize(depth);
        }
        resized
    };
    if let Some(orientation @ 2..=8) = orientation {
        resized = orient(resized, orientation);
    }
    if eight_bit_alpha && background.is_none() {
        quantize_alpha(&mut resized);
    }
    let mut profile_converted = false;
    let depth = if let Some(background) = background {
        let color = profile(metadata.icc.as_deref())?;
        profile_converted = color
            .as_ref()
            .is_some_and(|p| p.is_gray() || !p.is_srgb_equivalent());
        resized = svelpix_codecs::color::composite_srgb(resized, background, color.as_ref())
            .map_err(|error| (R::UnsupportedColorProfile, error.to_string()))?;
        if profile_converted {
            metadata.icc = None;
        }
        let depth = depth.max(8);
        resized.quantize(depth);
        depth
    } else {
        depth
    };
    if strip {
        metadata.exif = None;
    } else if let Some(exif) = &mut metadata.exif {
        normalize_exif(exif);
    }
    if target == ExportFormat::Bmp && (metadata.exif.is_some() || metadata.xmp.is_some()) {
        return Err((
            R::UnsupportedMetadataLayout,
            "BMP cannot carry EXIF or XMP; remove metadata to convert".into(),
        ));
    }
    if gif && metadata.exif.is_some() {
        return Err((
            R::UnsupportedMetadataLayout,
            "GIF cannot carry EXIF; remove metadata to convert".into(),
        ));
    }
    if target == ExportFormat::Bmp {
        resized.quantize(8);
    }
    if gif {
        // GIF has no colour profile: its colours are read as sRGB.
        let color = profile(metadata.icc.as_deref())?;
        if color
            .as_ref()
            .is_some_and(|p| p.is_gray() || !p.is_srgb_equivalent())
        {
            if resized.alpha().any(|a| a != u16::MAX) {
                return Err((
                    R::UnsupportedColorProfile,
                    "GIF has no colour profile to keep for transparent pixels".into(),
                ));
            }
            resized =
                svelpix_codecs::color::composite_srgb(with_alpha(resized), [0; 3], color.as_ref())
                    .map_err(|error| (R::UnsupportedColorProfile, error.to_string()))?;
            profile_converted = true;
        }
        metadata.icc = None;
        resized = gif_raster(resized);
    }
    let exact = target.always_lossless() || options.lossless;
    // Only these reference depths map exactly to all their levels on an 8-bit grid.
    let tiff_depth = if matches!(depth, 1 | 2 | 4 | 8) {
        8
    } else {
        16
    };
    let color = if !exact || target == ExportFormat::Webp {
        profile(metadata.icc.as_deref())?
    } else {
        None
    };
    if matches!(target, ExportFormat::Webp | ExportFormat::Heic)
        && color
            .as_ref()
            .is_some_and(svelpix_codecs::ColorProfile::is_gray)
    {
        return Err((
            R::UnsupportedColorProfile,
            format!("{} requires an RGB ICC profile", target.id()),
        ));
    }
    let comment = (!policy.omit_comment
        && !matches!(target, ExportFormat::Tiff | ExportFormat::Bmp))
    .then(|| {
        format!(
            "Exported by {} {} | format={}-{} size={}x{}",
            crate::identity().display_name,
            crate::identity::ENGINE_VERSION,
            inspection.format.id(),
            target.id(),
            resized.width,
            resized.height
        )
    });
    let heic_rgb = if target == ExportFormat::Heic {
        let rgb = resized.metric_image().map_err(metric)?;
        Some(heif::RgbImage {
            width: resized.width,
            height: resized.height,
            pixels: if rgb.layout == PixelLayout::Gray {
                rgb.pixels
                    .into_iter()
                    .flat_map(|sample| [sample; 3])
                    .collect()
            } else {
                rgb.pixels
            },
        })
    } else {
        None
    };
    // Coded once; every quality trial writes the same plane. An image that is
    // opaque everywhere gets none.
    let coded_alpha = (target == ExportFormat::Avif && resized.alpha().any(|a| a != u16::MAX))
        .then(|| {
            let plane: Vec<u8> = resized.alpha().map(svelpix_codecs::resize::to8).collect();
            // A quarter turn swaps the planned sides.
            let (mut width, mut height) = (geometry.width, geometry.height);
            if matches!(orientation, Some(5..=8)) {
                (width, height) = (height, width);
            }
            avif::CodedAlpha::encode(&plane, width, height).map_err(|error| match error {
                svelpix_codecs::lossless::Error::Resource(_) => {
                    (R::ResourceLimit, error.to_string())
                }
                _ => (R::ConversionAlphaUnsupported, error.to_string()),
            })
        })
        .transpose()?;
    if cancelled() {
        return Err((R::Cancelled, "cancelled".into()));
    }
    let custom = options
        .custom
        .map(|profile| profile.for_format(target.image_format()));
    // `half_chroma` applies to JPEG with a built-in profile.
    let encode = |quality, half_chroma: bool| -> Result<Vec<u8>, Failure> {
        if let Some(rgb) = &heic_rgb {
            let bytes = heif::encode_heic(rgb, f32::from(quality) / 100., None, &|| cancelled())
                .map_err(|error| match error {
                    heif::SystemError::Codec(_) => (R::EncodeFailed, error.to_string()),
                    other => crate::optimize::lossless::system_failure(other),
                })?;
            return heif::attach_metadata(bytes, &metadata).map_err(|error| {
                let fields = [
                    ("ICC", metadata.icc.is_some()),
                    ("EXIF", metadata.exif.is_some()),
                    ("XMP", metadata.xmp.is_some()),
                ];
                let fields = fields
                    .into_iter()
                    .filter_map(|(name, present)| present.then_some(name))
                    .collect::<Vec<_>>()
                    .join(", ");
                (
                    R::MetadataIntegrityFailed,
                    format!("cannot carry {fields} into HEIC: {error}"),
                )
            });
        }
        match target {
            ExportFormat::Heic => Err((R::EncodeFailed, "missing HEIC RGB samples".into())),
            ExportFormat::Auto => {
                Err((R::UnsupportedOperation, "auto is not a file format".into()))
            }
            ExportFormat::Gif => {
                let mut bytes = Gif::encode_rgba(&resized).map_err(failure)?;
                if let Some(text) = comment.as_deref() {
                    bytes = Gif::parse(&bytes)
                        .and_then(|gif| gif.optimize(budget, false, Some(text), cancelled))
                        .map_err(failure)?;
                }
                match &metadata.xmp {
                    Some(xmp) => Gif::parse(&bytes)
                        .and_then(|gif| gif.with_xmp(xmp))
                        .map_err(|error| (R::UnsupportedMetadataLayout, error.to_string())),
                    None => Ok(bytes),
                }
            }
            ExportFormat::Jpeg => jpeg_encode(
                &resized.metric_image().map_err(metric)?,
                jpeg_params(custom, quality, resized.channels <= 2, half_chroma),
                // A custom profile chooses between baseline and progressive.
                custom.map_or(&[false, true], |p| {
                    if p.progressive { &[true] } else { &[false] }
                }),
                &metadata,
                comment.as_deref(),
            ),
            ExportFormat::Png => png::encode(
                &resized,
                if depth <= 8 { 8 } else { 16 },
                policy.codecs.png_level,
                &metadata,
                comment.as_deref(),
            )
            .map_err(failure),
            ExportFormat::Tiff => {
                tiff::encode(&resized, tiff_depth, &metadata, cancelled).map_err(failure)
            }
            ExportFormat::Bmp => {
                bmp::encode(&resized, metadata.icc.as_deref(), cancelled).map_err(failure)
            }
            ExportFormat::Webp => {
                webp::encode(&resized, exact, quality, &metadata).map_err(failure)
            }
            ExportFormat::Ico | ExportFormat::Icns => Err((
                R::UnsupportedOperation,
                "icons are written from the source sizes".into(),
            )),
            ExportFormat::Avif => {
                let quantizer = 1 + (u16::from(100 - quality) * 254 / 99) as u8;
                avif::encode_with_alpha(
                    &resized.metric_image().map_err(metric)?,
                    quantizer,
                    policy.codecs.avif_speed,
                    &metadata,
                    coded_alpha.as_ref(),
                )
                .map_err(failure)
            }
            ExportFormat::Jxl => jxl::encode(
                &resized,
                depth,
                (!exact).then(|| 0.01 + f32::from(100 - quality) * 0.08),
                &metadata,
                cancel,
                policy.codecs.jxl_effort,
            )
            .map_err(failure),
        }
    };
    let decode_other = |bytes: &[u8]| -> Result<(Samples, [bool; 3]), Failure> {
        let (samples, actual) = if target == ExportFormat::Heic {
            let container = Heif::parse(bytes, false).map_err(failure)?;
            let actual =
                self::metadata(container.icc, container.exif_tiff(), container.xmp(), false);
            let image = heif::decode_heic(bytes, u64::from(out_w) * u64::from(out_h), &|| {
                cancel.load(Ordering::Relaxed)
            })
            .map_err(|error| {
                let reason = match error {
                    heif::SystemError::Codec(_) => R::DecodeFailed,
                    _ => crate::optimize::lossless::system_failure(error.clone()).0,
                };
                (reason, error.to_string())
            })?;
            (heic_samples(image), actual)
        } else {
            let (samples, _, actual, _) =
                decode_source(target.image_format(), bytes, false, false, budget, cancel)?;
            (samples, actual)
        };
        // libjxl may store a matrix/curve profile it recognises as the colour
        // space's JPEG XL name. That keeps the colours, not the profile bytes.
        let named = || -> Result<bool, Failure> {
            let (ExportFormat::Jxl, None, Some(source)) =
                (target, &actual.icc, metadata.icc.as_deref())
            else {
                return Ok(false);
            };
            let Some(named) = Jxl::parse(bytes)
                .and_then(|jxl| jxl.named_colour_icc())
                .map_err(failure)?
            else {
                return Ok(false);
            };
            Ok(match (profile(Some(source))?, profile(Some(&named))) {
                (Some(source), Ok(Some(named))) => source.same_colour(&named),
                _ => false,
            })
        };
        Ok((
            samples,
            [
                actual.icc != metadata.icc
                    && (target != ExportFormat::Heic || metadata.icc.is_some())
                    && !named()?,
                actual.exif != metadata.exif,
                actual.xmp != metadata.xmp,
            ],
        ))
    };
    let mut thumbnail_dropped = false;
    let mut decode = |bytes: &[u8]| -> Result<Samples, Failure> {
        let (samples, changed) = if target == ExportFormat::Tiff {
            let tiff = Tiff::parse_conversion_output(bytes).map_err(failure)?;
            let (samples, depth) = tiff.samples(budget).map_err(failure)?;
            if depth != tiff_depth
                || samples.channels != resized.channels
                || samples.alpha != resized.alpha
            {
                return Err((
                    R::QualityThresholdNotMet,
                    "the resized copy does not decode to the resized pixels".into(),
                ));
            }
            let checked = tiff.check_conversion_metadata(&metadata).map_err(failure)?;
            thumbnail_dropped = checked.thumbnail_dropped;
            (
                samples,
                [
                    !checked.icc_matches,
                    !checked.exif_matches,
                    !checked.xmp_matches,
                ],
            )
        } else if target == ExportFormat::Bmp {
            let bmp = Bmp::parse(bytes).map_err(failure)?;
            let samples = bmp.samples(budget).map_err(failure)?;
            if samples.alpha != resized.alpha().any(|alpha| alpha != u16::MAX) {
                return Err((
                    R::QualityThresholdNotMet,
                    "conversion changed transparency".into(),
                ));
            }
            (
                samples,
                [
                    bmp.icc != bmp::embedded_profile(metadata.icc.as_deref()),
                    false,
                    false,
                ],
            )
        } else {
            decode_other(bytes)?
        };
        let mut samples = samples;
        if let Some(alpha) = &coded_alpha {
            if !samples.alpha().eq(alpha.expected()) {
                return Err((
                    R::ConversionAlphaUnsupported,
                    "the AVIF copy does not decode to the source transparency".into(),
                ));
            }
            // The plane is exact; compare it as the 8-bit values it came from.
            quantize_alpha(&mut samples);
        }
        if changed.into_iter().any(|changed| changed) {
            let fields = ["ICC", "EXIF", "XMP"]
                .into_iter()
                .zip(changed)
                .filter_map(|(name, changed)| changed.then_some(name))
                .collect::<Vec<_>>()
                .join(", ");
            return Err((
                R::MetadataIntegrityFailed,
                format!("{fields} changed during conversion"),
            ));
        }
        if background.is_some() && has_alpha(target.image_format(), bytes, &samples)? {
            return Err((
                R::QualityThresholdNotMet,
                "conversion retained an alpha channel".into(),
            ));
        }
        Ok(samples)
    };
    let mut chroma = "";
    let encoded = if exact {
        let bytes = encode(100, false)?;
        let back = decode(&bytes)?;
        lossless(bytes, back.same_pixels(&resized))?
    } else if gif {
        // GIF has no quality setting: one palette encoding, exact when the
        // image has at most 256 colours.
        let bytes = encode(100, false)?;
        let back = decode(&bytes)?;
        if !alpha_equal(&back, &resized) {
            return Err((
                R::QualityThresholdNotMet,
                "conversion changed transparency".into(),
            ));
        }
        if back.same_pixels(&resized) {
            lossless(bytes, true)?
        } else {
            let reference = reference(&visible(&resized)?, color.as_ref())?;
            let score = reference.score(&visible(&back)?).map_err(metric)?;
            single(bytes, score, options.min_score, options.best_effort())?
        }
    } else {
        let reference = reference(&visible(&resized)?, color.as_ref())?;
        // At quality 1.0, macOS ImageIO writes a HEVC coding that HEIC
        // rebuilding refuses, so HEIC stays in the range its resize uses.
        let (low, high) = custom_range(custom, target.quality_range());
        let search = match target {
            ExportFormat::Avif => {
                QualitySearch::starting_at(low, high, Start::avif(options.min_score))
            }
            ExportFormat::Jxl => {
                QualitySearch::starting_at(low, high, Start::jxl(options.min_score))
            }
            _ => QualitySearch::new(low, high),
        };
        let mut trial = |quality, half_chroma| {
            let bytes = encode(quality, half_chroma)?;
            let back = decode(&bytes)?;
            if !alpha_equal(&back, &resized) {
                return Err((
                    R::QualityThresholdNotMet,
                    "conversion changed transparency".into(),
                ));
            }
            let score = reference.score(&visible(&back)?).map_err(metric)?;
            Ok((bytes, score))
        };
        let mut encoded = search_range(
            options.min_score,
            options.best_effort(),
            cancel,
            search,
            |quality| trial(quality, false),
        )?;
        // A JPEG copy may also halve the colour resolution. It is smaller for
        // many photos, but loses more, so it needs at least the same quality.
        if target == ExportFormat::Jpeg
            && custom.is_none()
            && resized.channels > 2
            && encoded.score.passes(options.min_score)
        {
            chroma = "; 4:4:4 chroma";
            match search_range(
                options.min_score,
                false,
                cancel,
                QualitySearch::new(encoded.quality, high),
                |quality| trial(quality, true),
            ) {
                Ok(mut half) => {
                    let candidates = encoded.candidates + half.candidates;
                    if half.bytes.len() < encoded.bytes.len() {
                        chroma = "; 4:2:0 chroma";
                        std::mem::swap(&mut encoded, &mut half);
                    }
                    encoded.candidates = candidates;
                }
                // The highest quality misses the target: that was one trial.
                Err((R::QualityThresholdNotMet, _)) => encoded.candidates += 1,
                Err(error) => return Err(error),
            }
        }
        // Halved colour resolution saves more than it costs once quality has
        // to drop. A custom profile keeps its own, and its adaptive floor.
        let half = target == ExportFormat::Jpeg && custom.is_none() && resized.channels > 2;
        let lowest = custom.filter(|p| p.adaptive).map_or(1, |_| low);
        fit(options.max_bytes, lowest, cancel, encoded, |quality| {
            if half {
                chroma = "; 4:2:0 chroma";
            }
            trial(quality, half)
        })?
    };
    if cancelled() {
        return Err((R::Cancelled, "cancelled".into()));
    }
    let mut validation = ValidationReport {
        checks: vec![
            check(
                "container_reparse",
                CheckStatus::Passed,
                Some(target.id().into()),
            ),
            check("metadata_carried", CheckStatus::Passed, None),
            check(
                "resize",
                CheckStatus::Passed,
                Some(format!(
                    "{width}x{height} -> {}x{}; {}",
                    resized.width,
                    resized.height,
                    if vector {
                        "rendered from the vector at this size"
                    } else {
                        "never upscaled"
                    }
                )),
            ),
            check("full_resolution_decode", CheckStatus::Passed, None),
            if encoded.exact.is_some() {
                check("decoded_pixels_exact", CheckStatus::Passed, None)
            } else {
                fidelity(
                    options,
                    encoded.quality,
                    encoded.score,
                    &format!("the conversion reference{chroma}"),
                )
            },
        ],
    };
    if coded_alpha.is_some() {
        validation
            .checks
            .push(check("transparency_exact", CheckStatus::Passed, None));
    }
    if let Some(prepared) = &prepared {
        crate::optimize::note_preparation(&mut validation, prepared);
    } else if discard {
        validation
            .checks
            .push(check("hdr_discarded", CheckStatus::Passed, None));
    }
    if profile_converted {
        validation.checks.push(check(
            "color_profile_converted",
            CheckStatus::Passed,
            Some("source profile rendered to sRGB for compositing".into()),
        ));
    }
    if thumbnail_dropped {
        validation
            .checks
            .push(check("exif_thumbnail_dropped", CheckStatus::Passed, None));
    }
    Ok(Exported {
        original_bytes: data.len() as u64,
        output_bytes: encoded.bytes.len() as u64,
        bytes: encoded.bytes,
        source_width: width,
        source_height: height,
        width: resized.width as u16,
        height: resized.height as u16,
        quality: encoded.quality,
        score: encoded.score.ssimulacra2,
        candidates_evaluated: encoded.candidates,
        validation,
        format: Some(target),
    })
}

/// Whether `target` is sure to give a larger copy than Auto's scored lossy
/// formats: a pixel-exact (PNG) or palette (GIF) copy of a source that is
/// already lossy-coded keeps its coding noise at full cost, while JPEG,
/// WebP, AVIF, JPEG XL and HEIC encode it at the profile's score.
fn sure_to_be_larger(
    target: ExportFormat,
    data: &[u8],
    source: ImageFormat,
    options: &ExportOptions,
) -> bool {
    if options.lossless || !matches!(target, ExportFormat::Png | ExportFormat::Gif) {
        return false;
    }
    match source {
        ImageFormat::Jpeg | ImageFormat::Heif | ImageFormat::Avif => true,
        ImageFormat::Webp => Webp::parse(data).is_ok_and(|webp| !webp.lossless),
        ImageFormat::Jxl => Jxl::parse(data).is_ok_and(|jxl| jxl.uses_xyb()),
        _ => false,
    }
}

fn check_capability(inspection: &Inspection) -> Result<(), Failure> {
    if let Some(reason) = inspection.capability.reason.filter(|&reason| {
        reason != R::AlreadyOptimized
            && !(reason == R::UnsupportedFormat
                && inspection.format.is_conversion_only()
                && inspection.dimensions.is_some())
    }) {
        return Err((
            reason,
            inspection.capability.detail.clone().unwrap_or_default(),
        ));
    }
    Ok(())
}

fn has_alpha(format: ImageFormat, bytes: &[u8], samples: &Samples) -> Result<bool, Failure> {
    if format == ImageFormat::Gif {
        // The GIF decoder always returns RGBA; only real transparency counts.
        return Ok(samples.alpha().any(|a| a != u16::MAX));
    }
    if format == ImageFormat::Webp {
        // WebP decoding expands even opaque RGB to RGBA. Validate alpha
        // against the container as well as the decoded pixels.
        return Ok(Webp::parse(bytes).map_err(failure)?.has_alpha()
            || samples.alpha().any(|a| a != u16::MAX));
    }
    Ok(samples.alpha)
}

fn alpha_equal(a: &Samples, b: &Samples) -> bool {
    match (a.alpha, b.alpha) {
        (true, true) => a.alpha().eq(b.alpha()),
        (true, false) => a.alpha().all(|v| v == u16::MAX),
        (false, true) => b.alpha().all(|v| v == u16::MAX),
        (false, false) => true,
    }
}

/// Round the alpha channel, and only it, to 8 bits.
fn quantize_alpha(image: &mut Samples) {
    use svelpix_codecs::resize::{from8, to8};
    if !image.alpha {
        return;
    }
    let channels = image.channels;
    for pixel in image.data.chunks_exact_mut(channels) {
        pixel[channels - 1] = from8(to8(pixel[channels - 1]));
    }
}

/// The image with an opaque alpha channel added when it has none.
fn with_alpha(image: Samples) -> Samples {
    if image.alpha {
        return image;
    }
    let channels = image.channels;
    let data = image
        .data
        .chunks_exact(channels)
        .flat_map(|pixel| pixel.iter().copied().chain([u16::MAX]))
        .collect();
    Samples {
        channels: channels + 1,
        alpha: true,
        data,
        ..image
    }
}

/// 8-bit RGBA with on-or-off alpha, the most a GIF holds, so the decoded
/// copy can be compared with it. Resizing softens the edges of on-or-off
/// transparency; they are rounded at one half, as the GIF encoder does.
fn gif_raster(image: Samples) -> Samples {
    use svelpix_codecs::resize::{from8, to8};
    let image = with_alpha(image);
    let gray = image.channels == 2;
    let data = image
        .data
        .chunks_exact(image.channels)
        .flat_map(|pixel| {
            let (rgb, alpha) = if gray {
                ([pixel[0]; 3], pixel[1])
            } else {
                ([pixel[0], pixel[1], pixel[2]], pixel[3])
            };
            if to8(alpha) < 128 {
                [0; 4]
            } else {
                let [r, g, b] = rgb.map(|v| from8(to8(v)));
                [r, g, b, u16::MAX]
            }
        })
        .collect();
    Samples {
        channels: 4,
        alpha: true,
        data,
        ..image
    }
}

fn heic_samples(image: heif::RgbImage) -> Samples {
    Samples {
        width: image.width,
        height: image.height,
        channels: 3,
        alpha: false,
        data: image
            .pixels
            .into_iter()
            .map(svelpix_codecs::resize::from8)
            .collect(),
    }
}

fn from_8bit(image: DecodedImage) -> Samples {
    Samples {
        width: u32::from(image.width),
        height: u32::from(image.height),
        channels: if image.layout == PixelLayout::Rgb {
            3
        } else {
            1
        },
        alpha: false,
        data: image
            .pixels
            .into_iter()
            .map(svelpix_codecs::resize::from8)
            .collect(),
    }
}

fn metadata(icc: Option<&[u8]>, exif: Option<&[u8]>, xmp: Option<&[u8]>, strip: bool) -> Metadata {
    Metadata {
        icc: icc.map(<[u8]>::to_vec),
        exif: exif.map(<[u8]>::to_vec),
        xmp: xmp.filter(|_| !strip).map(<[u8]>::to_vec),
    }
}

fn decode_source(
    format: ImageFormat,
    data: &[u8],
    strip: bool,
    discard_hdr: bool,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<(Samples, u32, Metadata, Option<u16>), Failure> {
    let (samples, depth, mut metadata, container_orientation) = match format {
        ImageFormat::Jpeg => (
            from_8bit(decode_jpeg(data).map_err(metric)?),
            8,
            jpeg_metadata(data, strip)?,
            None,
        ),
        ImageFormat::Png => {
            let png = Png::parse(data).map_err(failure)?;
            let metadata = png
                .conversion_metadata(strip, budget / 16)
                .map_err(failure)?;
            let (samples, depth) = png.samples(budget).map_err(failure)?;
            (samples, depth, metadata, None)
        }
        ImageFormat::Gif => {
            let gif = Gif::parse(data).map_err(failure)?;
            (
                gif.single_frame(budget).map_err(failure)?,
                8,
                metadata(None, None, gif.xmp().map_err(failure)?, strip),
                None,
            )
        }
        ImageFormat::Webp => {
            let webp = Webp::parse(data).map_err(failure)?;
            (
                webp.samples().map_err(failure)?,
                8,
                metadata(webp.icc, webp.exif(), webp.xmp(), strip),
                None,
            )
        }
        ImageFormat::Tiff => {
            let tiff = Tiff::parse(data).map_err(failure)?;
            let (samples, depth) = tiff.samples(budget).map_err(failure)?;
            (
                samples,
                depth,
                tiff.conversion_metadata(strip).map_err(failure)?,
                tiff.orientation(),
            )
        }
        ImageFormat::Avif => {
            let avif = Avif::parse(data).map_err(failure)?;
            if avif.transformed {
                return Err((
                    R::UnsupportedOperation,
                    "AVIF container transforms are unsupported for conversion".into(),
                ));
            }
            let (samples, depth) = avif.decode().map_err(failure)?.conversion_samples();
            (
                samples,
                depth,
                metadata(avif.icc, avif.exif_tiff(), avif.xmp(), strip),
                None,
            )
        }
        ImageFormat::Jxl => {
            let jxl = Jxl::parse(data).map_err(failure)?;
            let raster = jxl.decode(budget, cancel, false, false).map_err(failure)?;
            let depth = if raster.lossless { raster.depth } else { 16 };
            let mut metadata = jxl.conversion_metadata(strip).map_err(failure)?;
            metadata.icc = raster.original_icc.clone();
            (raster.into_samples(), depth, metadata, None)
        }
        ImageFormat::Heif => {
            let heif = Heif::parse(data, discard_hdr).map_err(failure)?;
            if heif.transformed {
                return Err((
                    R::UnsupportedOperation,
                    "HEIF container transforms are unsupported for conversion".into(),
                ));
            }
            let image = heif
                .decode(|| cancel.load(Ordering::Relaxed))
                .map_err(failure)?
                .image;
            (
                heic_samples(image),
                8,
                metadata(heif.icc, heif.exif_tiff(), heif.xmp(), strip),
                None,
            )
        }
        ImageFormat::Bmp => {
            let bmp = Bmp::parse(data).map_err(failure)?;
            (
                bmp.samples(budget).map_err(failure)?,
                8,
                metadata(bmp.icc, None, None, strip),
                None,
            )
        }
        ImageFormat::Svg => {
            let limits = ResourceLimits {
                memory_budget_bytes: budget,
                ..Default::default()
            };
            formats::svg::decode_source(data, None, strip, &limits, cancel)?
        }
        ImageFormat::Ico => formats::ico::decode_source(data, strip, budget, cancel)?,
        ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
            formats::simple::decode_source(format, data, strip, budget, cancel)?
        }
        // Written, never read: the sniffer does not name it.
        ImageFormat::Icns => formats::icns::decode_source(data, strip, budget, cancel)?,
        ImageFormat::Unknown => {
            return Err((R::UnsupportedFormat, format.name().into()));
        }
    };
    if let Some(exif) = &mut metadata.exif
        && exif.starts_with(EXIF)
    {
        exif.drain(..EXIF.len());
    }
    let orientation =
        container_orientation.or_else(|| metadata.exif.as_deref().and_then(exif::orientation));
    Ok((samples, depth, metadata, orientation))
}

/// The profile as long as its header declares. Some phones pad the ICC
/// segment past the profile's end (one appends the start of a FlashPix
/// record). Those bytes are not part of the profile, and strict readers such
/// as jxl-oxide refuse a profile whose length disagrees with its header.
fn declared_icc(mut icc: Vec<u8>) -> Vec<u8> {
    if let Some(size) = icc.first_chunk::<4>().map(|b| u32::from_be_bytes(*b))
        && let Ok(size) = usize::try_from(size)
        && (128..icc.len()).contains(&size)
    {
        icc.truncate(size);
    }
    icc
}

fn jpeg_metadata(data: &[u8], strip: bool) -> Result<Metadata, Failure> {
    let inv = JpegInventory::parse(data).map_err(|e| (R::InvalidContainer, e.to_string()))?;
    if !inv.metadata_is_leading() {
        return Err((
            R::UnsupportedMetadataLayout,
            "JPEG metadata after the image tables".into(),
        ));
    }
    let mut metadata = Metadata {
        icc: inv.icc_profile(data),
        ..Metadata::default()
    };
    for segment in &inv.segments {
        let (field, prefix) = match segment.kind {
            SegmentKind::Exif => (&mut metadata.exif, EXIF),
            SegmentKind::Xmp if !strip => (&mut metadata.xmp, XMP),
            SegmentKind::ExtendedXmp if !strip => {
                return Err((
                    R::UnsupportedMetadataLayout,
                    "JPEG extended XMP cannot be carried".into(),
                ));
            }
            _ => continue,
        };
        let bytes = data[segment.payload.clone()].strip_prefix(prefix).ok_or((
            R::InvalidContainer,
            "invalid JPEG metadata identifier".into(),
        ))?;
        if field.replace(bytes.to_vec()).is_some() {
            return Err((
                R::UnsupportedMetadataLayout,
                "multiple JPEG metadata segments of the same kind".into(),
            ));
        }
    }
    Ok(metadata)
}

/// The quality search range: the format's own, narrowed to a custom
/// profile's quality (fixed) or range (adaptive) where they overlap. A
/// profile entirely outside the format's range uses the nearest end.
fn custom_range(custom: Option<CustomProfile>, (low, high): (u8, u8)) -> (u8, u8) {
    let Some(p) = custom else {
        return (low, high);
    };
    let top = p.quality.clamp(low, high);
    let floor = if p.adaptive {
        p.min_quality.min(p.quality)
    } else {
        p.quality
    };
    (floor.clamp(low, top), top)
}

/// JPEG encoder options: a custom profile's, or full or halved
/// (`half_chroma`) colour resolution with Robidoux tables.
/// Converted copies have no source subsampling to keep, so "source" in a
/// custom profile means full resolution.
fn jpeg_params(
    custom: Option<CustomProfile>,
    quality: u8,
    grey: bool,
    half_chroma: bool,
) -> JpegEncodeParams {
    let Some(p) = custom else {
        return JpegEncodeParams {
            quality,
            sampling: if half_chroma && !grey {
                ChromaSampling { h: 2, v: 2 }
            } else {
                ChromaSampling::FULL
            },
            tables: QuantTables::Robidoux,
            progressive: true,
        };
    };
    JpegEncodeParams {
        quality,
        sampling: match p.sampling {
            _ if grey => ChromaSampling::FULL,
            Sampling::Source | Sampling::Full => ChromaSampling::FULL,
            Sampling::HalfHorizontal => ChromaSampling { h: 2, v: 1 },
            Sampling::HalfBoth => ChromaSampling { h: 2, v: 2 },
        },
        tables: p.tables,
        progressive: p.progressive,
    }
}

fn jpeg_encode(
    image: &DecodedImage,
    params: JpegEncodeParams,
    modes: &[bool],
    metadata: &Metadata,
    comment: Option<&str>,
) -> Result<Vec<u8>, Failure> {
    let encoded = encode_repacked(image, &params, modes).map_err(codec)?;
    let inv = JpegInventory::parse(&encoded).map_err(|e| (R::InvalidContainer, e.to_string()))?;
    let (prefix, rest) = encoded.split_at(inv.metadata_prefix_end());
    let mut output = prefix.to_vec();
    let mut marker = |id, fields: &[&[u8]]| -> Result<(), Failure> {
        let size = u16::try_from(2 + fields.iter().map(|bytes| bytes.len()).sum::<usize>())
            .map_err(|_| {
                (
                    R::UnsupportedMetadataLayout,
                    "metadata exceeds JPEG marker capacity".into(),
                )
            })?;
        output.extend([0xff, id]);
        output.extend(size.to_be_bytes());
        for bytes in fields {
            output.extend_from_slice(bytes);
        }
        Ok(())
    };
    if let Some(exif) = &metadata.exif {
        marker(0xe1, &[EXIF, exif])?;
    }
    if let Some(xmp) = &metadata.xmp {
        marker(0xe1, &[XMP, xmp])?;
    }
    if let Some(icc) = &metadata.icc {
        let chunks = icc.chunks(usize::from(u16::MAX) - 16);
        let count = u8::try_from(chunks.len()).map_err(|_| {
            (
                R::UnsupportedMetadataLayout,
                "ICC profile exceeds JPEG marker capacity".into(),
            )
        })?;
        for (index, bytes) in chunks.enumerate() {
            marker(0xe2, &[ICC, &[index as u8 + 1, count], bytes])?;
        }
    }
    if let Some(comment) = comment {
        marker(0xfe, &[comment.as_bytes()])?;
    }
    output.extend_from_slice(rest);
    Ok(output)
}

/// Rewrite only the validated inline IFD0 Orientation value. The offsets
/// and all other EXIF bytes retain their original meaning.
fn normalize_exif(tiff: &mut [u8]) {
    if !matches!(exif::orientation(tiff), Some(2..=8)) {
        return;
    }
    let little = tiff.starts_with(b"II");
    let header = [tiff[4], tiff[5], tiff[6], tiff[7]];
    let ifd = if little {
        u32::from_le_bytes(header)
    } else {
        u32::from_be_bytes(header)
    } as usize;
    let tag = if little { [0x12, 1] } else { [1, 0x12] };
    let one = if little { [1, 0] } else { [0, 1] };
    for entry in tiff[ifd + 2..].as_chunks_mut::<12>().0 {
        if entry[..2] == tag {
            entry[8..10].copy_from_slice(&one);
            break;
        }
    }
}

pub(crate) fn orient(mut image: Samples, orientation: u16) -> Samples {
    let (w, h) = (image.width as usize, image.height as usize);
    let (ow, oh) = if turns_axes(Some(orientation)) {
        (h, w)
    } else {
        (w, h)
    };
    let mut pixels = Vec::with_capacity(image.data.len());
    for y in 0..oh {
        for x in 0..ow {
            let (sx, sy) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                8 => (w - 1 - y, x),
                _ => (x, y),
            };
            let start = (sy * w + sx) * image.channels;
            pixels.extend_from_slice(&image.data[start..start + image.channels]);
        }
    }
    image.width = ow as u32;
    image.height = oh as u32;
    image.data = pixels;
    image
}
