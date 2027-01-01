//! Explicit export: resized and converted copies.
//!
//! Same-format JPEG export is handled here. [`raster`] resizes other source
//! formats, and [`conversion`] handles explicitly chosen target formats.
//!
//! Exports are a separate, opt-in operation, never the optimizer default.
//! They change the pixel dimensions, so files whose auxiliary data depends
//! on the primary image geometry (Ultra HDR gain maps, Motion Photo videos)
//! are refused rather than silently degraded. Leading metadata (EXIF, ICC,
//! XMP, IPTC) is kept byte for byte; EXIF pixel-dimension tags then describe
//! the original size, as documented in `docs/USER_GUIDE.md`.
//!
//! Quality is chosen adaptively: the lowest JPEG quality whose decoded
//! output scores at least the preset's SSIMULACRA2 target against the
//! resized image. The output may be larger than the source; exports do not
//! apply the minimum-savings rule. A size limit (`ExportOptions::max_bytes`)
//! turns the target into a goal: a copy that is too big is encoded again at
//! the highest quality that fits.

use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use svelpix_codecs::{
    ChromaSampling, CodecError, ColorProfile, DecodedImage, JpegEncodeParams, MetricReference,
    QuantTables, Rect, Score, decode_jpeg, encode_jpeg, fit_within, resize, transcode_lossless,
};
use svelpix_container::jpeg::{FrameCoding, JpegInventory};
use svelpix_container::splice_with_comment;

use crate::inspect::{ImageFormat, Inspection, inspect_for_optimization, inspect_with_stamp_check};
use crate::location;
use crate::optimize::{CheckStatus, Skipped, ValidationCheck, ValidationReport};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;

pub(crate) mod conversion;
pub(crate) mod raster;

/// Conversion targets. [`ExportFormat::Auto`] is not a file format: it
/// tries compatible size-optimized formats and keeps the smallest copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Jpeg,
    Png,
    Avif,
    Jxl,
    Webp,
    Heic,
    /// At most 256 colours and on-or-off transparency; no ICC, EXIF or XMP.
    Gif,
    Tiff,
    Bmp,
    /// An icon with the usual sizes, up to 256 pixels. Always lossless.
    Ico,
    /// A macOS icon with the usual sizes, up to 1024 pixels. Always lossless.
    Icns,
    /// Smallest accepted copy among the supported formats.
    Auto,
}

impl ExportFormat {
    /// Every file format a conversion can write (not [`Self::Auto`]).
    pub const ALL: [Self; 11] = [
        Self::Jpeg,
        Self::Avif,
        Self::Jxl,
        Self::Webp,
        Self::Png,
        Self::Gif,
        Self::Tiff,
        Self::Bmp,
        Self::Heic,
        Self::Ico,
        Self::Icns,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
            Self::Avif => "avif",
            Self::Jxl => "jxl",
            Self::Webp => "webp",
            Self::Heic => "heic",
            Self::Gif => "gif",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
            Self::Icns => "icns",
            Self::Auto => "auto",
        }
    }

    /// Whether this build can write the format.
    pub fn supported(self) -> bool {
        match self {
            Self::Heic => svelpix_codecs::lossless::heif::availability().is_ok(),
            Self::Ico => crate::formats::ico::CAN_CREATE,
            _ => true,
        }
    }

    /// Formats this target writes: itself, or the candidates for [`Self::Auto`].
    pub fn outputs(self) -> Vec<Self> {
        match self {
            Self::Auto => Self::ALL
                .into_iter()
                .filter(|f| !matches!(f, Self::Tiff | Self::Bmp) && !f.is_icon() && f.supported())
                .collect(),
            format => vec![format],
        }
    }

    /// Qualities a scored conversion searches. JPEG and HEIC stay in the
    /// range resizing uses; a custom profile narrows it.
    pub fn quality_range(self) -> (u8, u8) {
        if matches!(self, Self::Jpeg | Self::Heic) {
            QUALITY_RANGE
        } else {
            (1, 100)
        }
    }

    pub fn supports_lossless(self) -> bool {
        matches!(
            self,
            Self::Png
                | Self::Jxl
                | Self::Webp
                | Self::Tiff
                | Self::Bmp
                | Self::Ico
                | Self::Icns
                | Self::Auto
        )
    }

    pub fn always_lossless(self) -> bool {
        matches!(self, Self::Png | Self::Tiff | Self::Bmp) || self.is_icon()
    }

    /// An icon holding one picture at several sizes.
    pub fn is_icon(self) -> bool {
        matches!(self, Self::Ico | Self::Icns)
    }

    /// Whether transparency can be kept. GIF keeps only fully transparent
    /// or fully opaque pixels; Auto picks among the formats that keep it.
    pub fn supports_alpha(self) -> bool {
        matches!(
            self,
            Self::Png
                | Self::Avif
                | Self::Jxl
                | Self::Webp
                | Self::Gif
                | Self::Tiff
                | Self::Bmp
                | Self::Ico
                | Self::Icns
                | Self::Auto
        )
    }

    /// File extension; Auto has none until a format is chosen.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Tiff => "tif",
            Self::Auto => "*",
            _ => self.id(),
        }
    }

    /// Container format written; [`ImageFormat::Unknown`] for Auto.
    pub fn image_format(self) -> ImageFormat {
        match self {
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Png => ImageFormat::Png,
            Self::Avif => ImageFormat::Avif,
            Self::Jxl => ImageFormat::Jxl,
            Self::Webp => ImageFormat::Webp,
            Self::Heic => ImageFormat::Heif,
            Self::Gif => ImageFormat::Gif,
            Self::Tiff => ImageFormat::Tiff,
            Self::Bmp => ImageFormat::Bmp,
            Self::Ico => ImageFormat::Ico,
            Self::Icns => ImageFormat::Icns,
            Self::Auto => ImageFormat::Unknown,
        }
    }
}

/// Named export presets. Serialized names are a machine contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPreset {
    /// Long edge at most 2560 px, SSIMULACRA2 target 80.
    #[default]
    Web,
    /// Long edge at most 1600 px, SSIMULACRA2 target 70.
    Email,
    /// Same dimensions, SSIMULACRA2 target 90 (a re-encode, not the optimizer).
    OriginalSize,
    /// Dimensions and target given explicitly.
    Custom,
}

impl ExportPreset {
    pub const ALL: [Self; 4] = [Self::Web, Self::Email, Self::OriginalSize, Self::Custom];

    pub fn id(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Email => "email",
            Self::OriginalSize => "original_size",
            Self::Custom => "custom",
        }
    }

    /// Default options of the preset.
    pub fn options(self) -> ExportOptions {
        let (edge, target) = match self {
            Self::Web => (2560, 80.0),
            Self::Email => (1600, 70.0),
            Self::OriginalSize | Self::Custom => (0, 90.0),
        };
        ExportOptions {
            preset: self,
            format: ExportFormat::Jpeg,
            max_width: edge,
            max_height: edge,
            min_score: target,
            rules: ResizeRules::default(),
            optimize_fallback: false,
            convert: false,
            lossless: false,
            background: None,
            drop_unknown_metadata: false,
            always_convert: false,
            require_smaller: false,
            max_bytes: None,
            custom: None,
        }
    }
}

/// An aspect ratio such as 4:5. Both terms must be positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AspectRatio {
    pub width: u16,
    pub height: u16,
}

impl AspectRatio {
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// Parse `W:H` (or `WxH`), such as `4:5`.
    pub fn parse(text: &str) -> Option<Self> {
        let (w, h) = text.trim().split_once([':', 'x', 'X'])?;
        let ratio = Self::new(w.trim().parse().ok()?, h.trim().parse().ok()?);
        ratio.is_valid().then_some(ratio)
    }

    pub fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0
    }
}

impl std::fmt::Display for AspectRatio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.width, self.height)
    }
}

/// Geometry rules of an export, applied in the photo's displayed
/// orientation (EXIF rotation included). Every limit is optional (0 or
/// `None`); together they never upscale.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResizeRules {
    /// Bounding box in pixels; 0 = unlimited.
    pub max_width: u32,
    pub max_height: u32,
    /// Longest side in pixels; 0 = unlimited.
    pub long_edge: u32,
    /// Pixel count in megapixels; 0 = unlimited.
    pub max_megapixels: f64,
    /// Centre-crop to this ratio before resizing.
    pub aspect: Option<AspectRatio>,
    /// Apply `aspect` and the box exactly as given. By default both turn
    /// with the photo: a 4:5 ratio becomes 5:4 for a landscape photo, and a
    /// 1920×1080 box becomes 1080×1920 for a portrait one.
    pub fixed_orientation: bool,
}

impl ResizeRules {
    pub fn is_valid(&self) -> bool {
        self.max_megapixels.is_finite()
            && self.max_megapixels >= 0.0
            && self.aspect.is_none_or(AspectRatio::is_valid)
    }

    /// Whether any rule is set.
    pub fn is_empty(&self) -> bool {
        self.max_width == 0
            && self.max_height == 0
            && self.long_edge == 0
            && self.max_megapixels == 0.0
            && self.aspect.is_none()
    }
}

/// Built-in resize rules, by stable id (interfaces localize the names).
pub const RESIZE_PRESETS: [(&str, ResizeRules); 9] = {
    const NONE: ResizeRules = ResizeRules {
        max_width: 0,
        max_height: 0,
        long_edge: 0,
        max_megapixels: 0.0,
        aspect: None,
        fixed_orientation: false,
    };
    [
        (
            "web",
            ResizeRules {
                long_edge: 2560,
                ..NONE
            },
        ),
        (
            "email",
            ResizeRules {
                long_edge: 1600,
                ..NONE
            },
        ),
        (
            "full_hd",
            ResizeRules {
                max_width: 1920,
                max_height: 1080,
                ..NONE
            },
        ),
        (
            "uhd_4k",
            ResizeRules {
                max_width: 3840,
                max_height: 2160,
                ..NONE
            },
        ),
        (
            "max_12mp",
            ResizeRules {
                max_megapixels: 12.0,
                ..NONE
            },
        ),
        (
            "square",
            ResizeRules {
                max_width: 1080,
                max_height: 1080,
                aspect: Some(AspectRatio::new(1, 1)),
                ..NONE
            },
        ),
        (
            "portrait_4_5",
            ResizeRules {
                max_width: 1080,
                max_height: 1350,
                aspect: Some(AspectRatio::new(4, 5)),
                fixed_orientation: true,
                ..NONE
            },
        ),
        (
            "wallpaper_16_9",
            ResizeRules {
                max_width: 3840,
                max_height: 2160,
                aspect: Some(AspectRatio::new(16, 9)),
                fixed_orientation: true,
                ..NONE
            },
        ),
        (
            "print_3_2",
            ResizeRules {
                aspect: Some(AspectRatio::new(3, 2)),
                ..NONE
            },
        ),
    ]
};

/// Built-in resize rules by id.
pub fn resize_preset(id: &str) -> Option<ResizeRules> {
    RESIZE_PRESETS
        .iter()
        .find(|(preset, _)| *preset == id)
        .map(|(_, rules)| *rules)
}

/// Complete export settings for one file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExportOptions {
    pub preset: ExportPreset,
    #[serde(default)]
    pub format: ExportFormat,
    /// Bounding box in pixels; 0 = unlimited. Never upscales.
    pub max_width: u32,
    pub max_height: u32,
    /// SSIMULACRA2 target of the encode against the resized image (50–100).
    pub min_score: f64,
    /// Further geometry rules (crop, long edge, megapixels). The box above
    /// is combined with `rules.max_width`/`rules.max_height` (smaller wins).
    #[serde(default)]
    pub rules: ResizeRules,
    /// Batches optimize the file as usual instead when the rules leave the
    /// geometry unchanged or the export is skipped (HDR gain map, motion
    /// photo, Content Credential, data after the image). The result's
    /// `detail` then starts with `not resized:`.
    #[serde(default)]
    pub optimize_fallback: bool,
    /// Opt in to conversion, including when targeting the legacy default JPEG.
    #[serde(default)]
    pub convert: bool,
    /// Require exact decoded pixels at the resized sample depth. PNG always
    /// uses lossless coding.
    #[serde(default)]
    pub lossless: bool,
    /// Composite transparency over this sRGB colour during conversion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<[u8; 3]>,
    /// Conversion only, opt-in: remove unrecognized JPEG APP segments
    /// (private camera data, a Content Credential another tool invalidated)
    /// and unrecognized GIF application extensions, WebP chunks and JPEG XL
    /// boxes instead of skipping the file. The rest is inspected with every usual rule; data after the
    /// image still skips.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drop_unknown_metadata: bool,
    /// Conversion only, opt-in: when even the highest quality misses
    /// `min_score`, keep that encode instead of skipping. The result reports
    /// the score reached, with the `perceptual_fidelity` check not applicable.
    /// Transparency, metadata and every other rule still skip.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always_convert: bool,
    /// Conversion only, opt-in: skip with `INSUFFICIENT_SAVINGS` when the
    /// output is not smaller than the original.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_smaller: bool,
    /// Largest file to write, in bytes. `min_score` is then a goal: a copy
    /// that reaches it but is too big is encoded again at the highest quality
    /// that fits, down to a score of [`MIN_FITTED_SCORE`]. A copy that cannot
    /// fit (or a lossless one that does not) is skipped with
    /// `SIZE_LIMIT_NOT_MET`. The pixel size never changes for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// Conversion only, desktop: a custom profile bounds the quality search
    /// (its one quality, or its adaptive range) and sets the encoder options
    /// of JPEG copies. `min_score` stays the target. Not part of the MCP or
    /// CLI schema.
    #[serde(skip)]
    pub custom: Option<crate::policy::CustomProfile>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportPreset::Web.options()
    }
}

impl ExportOptions {
    /// Convert at the original size, with the original-size quality target.
    pub fn conversion(format: ExportFormat) -> Self {
        Self {
            format,
            convert: true,
            ..ExportPreset::OriginalSize.options()
        }
    }

    pub fn is_conversion(&self) -> bool {
        self.convert
            || self.format != ExportFormat::Jpeg
            || self.lossless
            || self.background.is_some()
    }

    /// Custom export with `rules` and a quality target.
    pub fn with_rules(rules: ResizeRules, min_score: f64) -> Self {
        Self {
            preset: ExportPreset::Custom,
            max_width: 0,
            max_height: 0,
            min_score,
            rules,
            ..ExportPreset::Custom.options()
        }
    }

    /// Optimize as usual, and encode again at a lower quality only the copies
    /// that are still larger than `max_bytes`.
    pub fn optimize_to_fit(target: f64, max_bytes: u64) -> Self {
        Self {
            optimize_fallback: true,
            max_bytes: Some(max_bytes),
            ..Self::with_rules(ResizeRules::default(), target)
        }
    }

    pub fn is_valid(&self) -> bool {
        (50.0..=100.0).contains(&self.min_score)
            && self.rules.is_valid()
            && self.max_bytes != Some(0)
    }

    /// Whether the options can only change the file, never its pixel size.
    pub fn keeps_geometry(&self) -> bool {
        self.effective_rules().is_empty()
    }

    /// Keep an encode that misses `min_score`.
    fn best_effort(&self) -> bool {
        self.always_convert || self.max_bytes.is_some()
    }

    /// Effective rules: the box is the smaller of both boxes per side.
    fn effective_rules(&self) -> ResizeRules {
        let side = |a: u32, b: u32| match (a, b) {
            (0, x) | (x, 0) => x,
            (a, b) => a.min(b),
        };
        ResizeRules {
            max_width: side(self.max_width, self.rules.max_width),
            max_height: side(self.max_height, self.rules.max_height),
            ..self.rules
        }
    }
}

/// Where an export crops (in stored pixels) and the size it writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportGeometry {
    pub crop: Rect,
    pub width: u16,
    pub height: u16,
}

impl ExportGeometry {
    /// Whether the export keeps the source's full frame and size.
    pub fn is_unchanged(&self, width: u16, height: u16) -> bool {
        self.crop
            == Rect {
                x: 0,
                y: 0,
                width,
                height,
            }
            && (self.width, self.height) == (width, height)
    }
}

/// EXIF orientations 5–8 rotate the stored image by 90°.
fn turns_axes(orientation: Option<u16>) -> bool {
    matches!(orientation, Some(5..=8))
}

/// Crop and output size for a `width`×`height` stored image with the given
/// EXIF orientation. Rules are applied in the displayed orientation.
pub fn plan_geometry(
    width: u16,
    height: u16,
    orientation: Option<u16>,
    options: &ExportOptions,
) -> ExportGeometry {
    let rules = options.effective_rules();
    let turned = turns_axes(orientation);
    let (dw, dh) = if turned {
        (height, width)
    } else {
        (width, height)
    };
    let landscape = |w: f64, h: f64| w >= h;
    // Centre crop in display space.
    let (cw, ch) = match rules.aspect.filter(|a| a.is_valid()) {
        None => (dw, dh),
        Some(a) => {
            let (mut rw, mut rh) = (f64::from(a.width), f64::from(a.height));
            if !rules.fixed_orientation
                && rw != rh
                && landscape(f64::from(dw), f64::from(dh)) != landscape(rw, rh)
            {
                std::mem::swap(&mut rw, &mut rh);
            }
            let ratio = rw / rh;
            let (w, h) = (f64::from(dw), f64::from(dh));
            let side = |v: f64, max: u16| (v.round() as u16).clamp(1, max);
            if w / h > ratio {
                (side(h * ratio, dw), dh)
            } else {
                (dw, side(w / ratio, dh))
            }
        }
    };
    // Size limits in display space.
    let (mut bw, mut bh) = (rules.max_width, rules.max_height);
    if !rules.fixed_orientation
        && bw > 0
        && bh > 0
        && bw != bh
        && landscape(f64::from(cw), f64::from(ch)) != landscape(f64::from(bw), f64::from(bh))
    {
        std::mem::swap(&mut bw, &mut bh);
    }
    let (mut ow, mut oh) = fit_within(cw, ch, bw, bh);
    if rules.long_edge > 0 {
        (ow, oh) = fit_within(ow, oh, rules.long_edge, rules.long_edge);
    }
    let pixels = f64::from(ow) * f64::from(oh);
    let cap = rules.max_megapixels * 1_000_000.0;
    if cap >= 1.0 && pixels > cap {
        let scale = (cap / pixels).sqrt();
        let side = |v: u16| ((f64::from(v) * scale).floor() as u16).max(1);
        (ow, oh) = (side(ow), side(oh));
    }
    // Back to stored space; the crop is centred, so mirroring is irrelevant.
    let ((sw, sh), (ow, oh)) = if turned {
        ((ch, cw), (oh, ow))
    } else {
        ((cw, ch), (ow, oh))
    };
    ExportGeometry {
        crop: Rect {
            x: (width - sw) / 2,
            y: (height - sh) / 2,
            width: sw,
            height: sh,
        },
        width: ow,
        height: oh,
    }
}

/// Geometry `options` would give `data`, or `None` when it is not an image
/// the export would read. Cheap: parses the container only.
pub fn planned_geometry(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
) -> Option<(ExportGeometry, u16, u16)> {
    if !options.is_valid() {
        return None;
    }
    let inspection = inspect_for_optimization(data, policy);
    let Some(desc) = inspection.jpeg.as_ref() else {
        return raster::planned(inspection.format, data, options, policy).ok();
    };
    if desc.width == 0 || desc.height == 0 {
        return None;
    }
    let geometry = plan_geometry(desc.width, desc.height, desc.signals.orientation, options);
    Some((geometry, desc.width, desc.height))
}

/// An accepted export.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exported {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub original_bytes: u64,
    pub output_bytes: u64,
    pub source_width: u16,
    pub source_height: u16,
    pub width: u16,
    pub height: u16,
    pub quality: u8,
    pub score: f64,
    pub candidates_evaluated: usize,
    pub validation: ValidationReport,
    /// Format written by a conversion (the one chosen for Auto); `None`
    /// when the export keeps the source format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<ExportFormat>,
}

impl Exported {
    /// Whether a JPEG copy uses progressive scans; `None` for other formats.
    pub fn progressive(&self) -> Option<bool> {
        JpegInventory::parse(&self.bytes)
            .ok()
            .map(|inv| inv.frame.coding == FrameCoding::Progressive)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ExportOutcome {
    Exported(Exported),
    Skipped(Skipped),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportResult {
    pub inspection: Inspection,
    pub outcome: ExportOutcome,
}

const QUALITY_RANGE: (u8, u8) = (40, 95);

/// Lowest SSIMULACRA2 score a copy may drop to in order to fit
/// `ExportOptions::max_bytes`. Below it, damage is obvious.
pub const MIN_FITTED_SCORE: f64 = 50.0;

fn skip(reason: ReasonCode, detail: impl Into<String>) -> ExportOutcome {
    ExportOutcome::Skipped(Skipped {
        reason,
        detail: detail.into(),
        evaluated: Vec::new(),
    })
}

pub(crate) fn check(
    id: &'static str,
    status: CheckStatus,
    detail: Option<String>,
) -> ValidationCheck {
    ValidationCheck { id, status, detail }
}

/// The score of a lossy copy against its target. Only a size limit or
/// `always_convert` lets a copy below the target through, and the check then
/// says so instead of passing.
fn fidelity(options: &ExportOptions, quality: u8, score: Score, against: &str) -> ValidationCheck {
    let target = options.min_score;
    let colour = score.colour_note();
    let passed = score.passes(target);
    let score = score.ssimulacra2;
    let (status, detail) = if passed {
        (
            CheckStatus::Passed,
            format!("ssimulacra2 {score:.2} >= {target:.1} against {against}"),
        )
    } else {
        let why = match options.max_bytes {
            Some(limit) => format!("size limit of {limit} bytes: ssimulacra2 {score:.2} at"),
            None => format!("always convert: ssimulacra2 {score:.2} at the highest"),
        };
        let missed = match colour.filter(|_| score >= target) {
            Some(note) => format!("{why} quality {quality}, but {note}"),
            None => format!("{why} quality {quality} is below the target {target:.1}"),
        };
        (CheckStatus::NotApplicable, missed)
    };
    check("perceptual_fidelity", status, Some(detail))
}

/// Refuse a copy over the size limit; record one that fits.
fn check_limit(image: &mut Exported, options: &ExportOptions) -> Result<(), raster::Failure> {
    let Some(limit) = options.max_bytes else {
        return Ok(());
    };
    let size = image.output_bytes;
    if size > limit {
        return Err((
            ReasonCode::SizeLimitNotMet,
            format!("the copy is {size} bytes, over the limit of {limit} bytes"),
        ));
    }
    image.validation.checks.push(check(
        "size_limit",
        CheckStatus::Passed,
        Some(format!("{size} of {limit} bytes")),
    ));
    Ok(())
}

/// An sRGB colour written `#RRGGBB`, with or without the `#`, as used by
/// [`ExportOptions::background`].
pub fn parse_colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// Export one in-memory image. `policy` supplies the resource limits.
pub fn export(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> ExportResult {
    let resizing_copy = policy.reoptimize_copies
        && !options.is_conversion()
        && !options.keeps_geometry()
        && planned_geometry(data, options, policy).is_some_and(|(g, w, h)| !g.is_unchanged(w, h));
    let cleaned = match location::clean(data, policy, || {
        inspect_with_stamp_check(data, policy, !resizing_copy)
    }) {
        Ok(cleaned) => cleaned,
        Err(refused) => {
            let (inspection, (reason, detail)) = *refused;
            return ExportResult {
                inspection,
                outcome: skip(reason, detail),
            };
        }
    };
    let source = cleaned.as_deref().unwrap_or(data);
    let mut result = export_source(source, options, policy, cancel, !resizing_copy);
    if let ExportOutcome::Exported(image) = &mut result.outcome {
        image.original_bytes = data.len() as u64;
        let mut checked = check_limit(image, options);
        if policy.strip_location && checked.is_ok() {
            checked = location::verify(&image.bytes, cleaned.is_some(), &mut image.validation);
        }
        if let Err((reason, detail)) = checked {
            result.outcome = skip(reason, detail);
        }
    }
    result
}

fn export_source(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    check_stamp: bool,
) -> ExportResult {
    if options.is_conversion() {
        return conversion::run(data, options, policy, cancel);
    }
    if crate::inspect::sniff_format(data) != ImageFormat::Jpeg {
        return export_raster(data, options, policy, cancel, check_stamp);
    }
    // An export keeps the metadata prefix byte for byte, so a camera
    // credential can only go when preparation removes it.
    let policy = OptimizationPolicy {
        unsigned_copies: (policy.discard_hdr || policy.strip_metadata) && policy.unsigned_copies,
        ..*policy
    };
    let inspection = inspect_with_stamp_check(data, &policy, check_stamp);
    if inspection.format != ImageFormat::Jpeg {
        let outcome = skip(
            inspection
                .capability
                .reason
                .unwrap_or(ReasonCode::UnsupportedFormat),
            inspection
                .capability
                .detail
                .clone()
                .unwrap_or_else(|| inspection.format.name().into()),
        );
        return ExportResult {
            inspection,
            outcome,
        };
    }
    let outcome = match crate::prepare::prepare(data, &inspection, &policy) {
        Err((reason, detail)) => skip(reason, detail),
        Ok(p) if !p.changed() => run(data, options, &inspection, cancel),
        Ok(p) => {
            let inner = inspect_with_stamp_check(&p.data, &policy, check_stamp);
            let mut outcome = run(&p.data, options, &inner, cancel);
            if let ExportOutcome::Exported(e) = &mut outcome {
                e.original_bytes = data.len() as u64;
                crate::optimize::note_preparation(&mut e.validation, &p);
            }
            outcome
        }
    };
    ExportResult {
        inspection,
        outcome,
    }
}

/// Resize a non-JPEG image in its own format. The quality target comes from
/// the export, so a lossless optimizer profile does not block scored formats.
fn export_raster(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
    check_stamp: bool,
) -> ExportResult {
    let scored = OptimizationPolicy {
        profile: if policy.profile == crate::policy::Profile::Lossless {
            crate::policy::Profile::Balanced
        } else {
            policy.profile
        },
        ..*policy
    };
    let inspection = inspect_with_stamp_check(data, &scored, check_stamp);
    let supported = inspection
        .capability
        .reason
        .is_none_or(|reason| reason == ReasonCode::AlreadyOptimized);
    let animated = supported
        && match inspection.format {
            ImageFormat::Png => matches!(
                svelpix_codecs::lossless::png::Png::parse(data),
                Err(svelpix_codecs::lossless::Error::Unsupported("animated PNG"))
            ),
            ImageFormat::Webp => svelpix_codecs::lossless::webp::has_animation_flag(data),
            _ => false,
        };
    let outcome = if animated {
        if options.optimize_fallback && options.keeps_geometry() && options.max_bytes.is_some() {
            skip(
                ReasonCode::SizeLimitNotMet,
                "animation exceeds the size limit",
            )
        } else {
            skip(ReasonCode::UnsupportedOperation, "animation resizing")
        }
    } else if let Some(reason) = inspection.capability.reason {
        skip(
            reason,
            inspection
                .capability
                .detail
                .clone()
                .unwrap_or_else(|| inspection.format.name().into()),
        )
    } else if !options.format.supported() {
        skip(
            ReasonCode::UnsupportedOperation,
            format!(
                "export to {} is not available in this build",
                options.format.id()
            ),
        )
    } else if !options.is_valid() {
        skip(ReasonCode::UnsupportedOperation, "invalid export settings")
    } else {
        raster::run(inspection.format, data, options, &scored, cancel)
    };
    ExportResult {
        inspection,
        outcome,
    }
}

/// Encode `image`, then rebuild only the entropy coding in each of `modes`
/// (`true` = progressive) and keep the smallest file. The encoder shares its
/// Huffman tables between progressive scans, which can cost more than 10%.
/// The pixels do not change; a failed repack leaves the encoded file.
fn encode_repacked(
    image: &DecodedImage,
    params: &JpegEncodeParams,
    modes: &[bool],
) -> Result<Vec<u8>, CodecError> {
    let mut best = encode_jpeg(image, params)?;
    for &progressive in modes {
        if let Ok(repacked) = transcode_lossless(&best, progressive)
            && repacked.len() < best.len()
        {
            best = repacked;
        }
    }
    Ok(best)
}

fn run(
    data: &[u8],
    options: &ExportOptions,
    inspection: &Inspection,
    cancel: &AtomicBool,
) -> ExportOutcome {
    if !options.format.supported() {
        return skip(
            ReasonCode::UnsupportedOperation,
            format!(
                "export to {} is not available in this build",
                options.format.id()
            ),
        );
    }
    if !options.is_valid() {
        return skip(ReasonCode::UnsupportedOperation, "invalid export settings");
    }
    if inspection.format != ImageFormat::Jpeg || !inspection.capability.optimize_same_format {
        return skip(
            inspection
                .capability
                .reason
                .unwrap_or(ReasonCode::UnsupportedFormat),
            inspection.capability.detail.clone().unwrap_or_default(),
        );
    }
    if inspection.hdr_detected {
        return skip(
            ReasonCode::UnsupportedOperation,
            "export would separate the HDR gain map from the resized image; use optimize instead",
        );
    }
    if inspection.motion_detected {
        return skip(
            ReasonCode::UnsupportedOperation,
            "export would drop the Motion Photo video; use optimize instead",
        );
    }
    let Some(desc) = inspection.jpeg.as_ref() else {
        return skip(ReasonCode::InvalidContainer, "missing JPEG descriptor");
    };
    let inv = match JpegInventory::parse(data) {
        Ok(inv) => inv,
        Err(e) => return skip(ReasonCode::InvalidContainer, e.to_string()),
    };
    if !inv.trailing.is_empty() {
        return skip(
            ReasonCode::UnknownAuxiliaryData,
            "data after the image cannot be kept with a resized image",
        );
    }
    if !inv.metadata_is_leading() {
        return skip(
            ReasonCode::UnsupportedMetadataLayout,
            "metadata after the image tables",
        );
    }
    let color = match inv.icc_profile(data) {
        None => None,
        Some(icc) => match ColorProfile::from_icc(&icc) {
            Ok(p) => Some(p),
            Err(e) => return skip(ReasonCode::UnsupportedColorProfile, e.to_string()),
        },
    };
    let image = match decode_jpeg(data) {
        Ok(i) => i,
        Err(e) => return skip(ReasonCode::DecodeFailed, e.to_string()),
    };
    let geometry = plan_geometry(image.width, image.height, desc.signals.orientation, options);
    let (width, height) = (geometry.width, geometry.height);
    let cropped = if geometry.crop.width == image.width && geometry.crop.height == image.height {
        image
    } else {
        match image.crop(geometry.crop) {
            Some(c) => c,
            None => return skip(ReasonCode::EncodeFailed, "crop outside the image"),
        }
    };
    let resized = match resize(&cropped, width, height) {
        Ok(r) => r,
        Err(e) => return skip(ReasonCode::EncodeFailed, e.to_string()),
    };
    drop(cropped);
    let reference = match MetricReference::with_profile(&resized, color.as_ref()) {
        Ok(r) => r,
        Err(e) => return skip(ReasonCode::DecodeFailed, e.to_string()),
    };
    let sampling = if desc.components == 3 {
        ChromaSampling {
            h: desc.luma_sampling.0.clamp(1, 2),
            v: desc.luma_sampling.1.clamp(1, 2),
        }
    } else {
        ChromaSampling::FULL
    };
    let comment = format!(
        "Exported by {} {} | preset={} size={}x{} target={:.0}",
        crate::identity().display_name,
        crate::identity::ENGINE_VERSION,
        options.preset.id(),
        width,
        height,
        options.min_score
    );
    let encode = |quality: u8| -> Result<(Vec<u8>, Score), (ReasonCode, String)> {
        let params = JpegEncodeParams {
            quality,
            sampling,
            tables: QuantTables::Robidoux,
            progressive: true,
        };
        let encoded = encode_repacked(&resized, &params, &[false, true])
            .map_err(|e| (ReasonCode::EncodeFailed, e.to_string()))?;
        let full = splice_with_comment(data, &inv, &encoded, &[], &comment)
            .map_err(|e| (ReasonCode::MetadataIntegrityFailed, e.to_string()))?;
        let out_inv = JpegInventory::parse(&full)
            .map_err(|e| (ReasonCode::MetadataIntegrityFailed, e.to_string()))?;
        let lead = inv.metadata_prefix_end();
        if full.get(..lead) != data.get(..lead) || !out_inv.trailing.is_empty() {
            return Err((
                ReasonCode::MetadataIntegrityFailed,
                "metadata prefix changed".into(),
            ));
        }
        let decoded = decode_jpeg(&full).map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))?;
        if (decoded.width, decoded.height, decoded.layout) != (width, height, resized.layout) {
            return Err((
                ReasonCode::MetadataIntegrityFailed,
                "output geometry differs from the target".into(),
            ));
        }
        let score = reference
            .score(&decoded)
            .map_err(|e| (ReasonCode::DecodeFailed, e.to_string()))?;
        Ok((full, score))
    };
    let raster::Encoded {
        bytes,
        quality,
        score,
        candidates,
        ..
    } = match raster::search(options, cancel, encode) {
        Ok(encoded) => encoded,
        Err((reason, detail)) => return skip(reason, detail),
    };
    let s = &desc.signals;
    let validation = ValidationReport {
        checks: vec![
            check("container_reparse", CheckStatus::Passed, None),
            check(
                "metadata_prefix_byte_exact",
                CheckStatus::Passed,
                Some(format!(
                    "exif={} xmp={} icc_segments={} iptc={}; EXIF dimension tags still describe the source",
                    s.exif, s.xmp, s.icc_segments, s.iptc
                )),
            ),
            check(
                "resize",
                CheckStatus::Passed,
                Some(format!(
                    "{}x{} -> crop {}x{} at {},{} -> {width}x{height}, Lanczos-3 in linear light, never upscaled",
                    desc.width,
                    desc.height,
                    geometry.crop.width,
                    geometry.crop.height,
                    geometry.crop.x,
                    geometry.crop.y
                )),
            ),
            check("full_resolution_decode", CheckStatus::Passed, None),
            fidelity(options, quality, score, "the resized image"),
            check(
                "hdr_gain_map",
                CheckStatus::NotApplicable,
                Some("HDR files are not exported".into()),
            ),
            check(
                "motion_payload",
                CheckStatus::NotApplicable,
                Some("Motion Photos are not exported".into()),
            ),
        ],
    };
    ExportOutcome::Exported(Exported {
        original_bytes: data.len() as u64,
        output_bytes: bytes.len() as u64,
        bytes,
        source_width: desc.width,
        source_height: desc.height,
        width,
        height,
        quality,
        score: score.ssimulacra2,
        candidates_evaluated: candidates,
        validation,
        format: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_codecs::synthetic::photo_like;

    fn source(w: u16, h: u16) -> Vec<u8> {
        encode_jpeg(
            &photo_like(w, h),
            &JpegEncodeParams {
                quality: 95,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode")
    }

    #[test]
    fn resizes_within_bounds_and_meets_the_target() {
        let src = source(640, 480);
        let opts = ExportOptions {
            preset: ExportPreset::Custom,
            max_width: 320,
            max_height: 320,
            min_score: 75.0,
            ..Default::default()
        };
        let r = export(
            &src,
            &opts,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        let ExportOutcome::Exported(e) = r.outcome else {
            panic!("{:?}", r.outcome);
        };
        assert_eq!((e.width, e.height), (320, 240));
        assert!(e.score >= 75.0);
        assert!((QUALITY_RANGE.0..=QUALITY_RANGE.1).contains(&e.quality));
        assert!(e.validation.all_required_passed());
        let d = decode_jpeg(&e.bytes).expect("decode");
        assert_eq!((d.width, d.height), (320, 240));
    }

    fn rules(rules: ResizeRules) -> ExportOptions {
        ExportOptions::with_rules(rules, 80.0)
    }

    #[test]
    fn geometry_crops_and_limits_in_display_orientation() {
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        // Centre square crop of a landscape photo.
        let square = rules(ResizeRules {
            aspect: Some(AspectRatio::new(1, 1)),
            ..Default::default()
        });
        let g = plan_geometry(4000, 3000, None, &square);
        assert_eq!(g.crop, rect(500, 0, 3000, 3000));
        assert_eq!((g.width, g.height), (3000, 3000));

        // Stored landscape, displayed portrait (EXIF 6): a fixed 4:5 crop and
        // 1080x1350 box apply to the displayed image, written back rotated.
        let portrait = resize_preset("portrait_4_5").expect("preset");
        let g = plan_geometry(4000, 3000, Some(6), &rules(portrait));
        assert_eq!(g.crop, rect(125, 0, 3750, 3000));
        assert_eq!((g.width, g.height), (1350, 1080));
        // Without the rotation the same fixed 4:5 crop cuts the width.
        let g = plan_geometry(4000, 3000, None, &rules(portrait));
        assert_eq!(g.crop, rect(800, 0, 2400, 3000));
        assert_eq!((g.width, g.height), (1080, 1350));

        // A following box turns with the photo: Full HD on a portrait photo.
        let full_hd = rules(resize_preset("full_hd").expect("preset"));
        let g = plan_geometry(3000, 4000, None, &full_hd);
        assert_eq!((g.width, g.height), (1080, 1440));
        let g = plan_geometry(4000, 3000, None, &full_hd);
        assert_eq!((g.width, g.height), (1440, 1080));
        // A following ratio turns too: 3:2 on a portrait photo crops to 2:3.
        let print = rules(resize_preset("print_3_2").expect("preset"));
        let g = plan_geometry(3000, 4000, None, &print);
        assert_eq!(g.crop, rect(166, 0, 2667, 4000));
        assert_eq!((g.width, g.height), (2667, 4000));

        // Megapixel cap, long edge, and never upscaling.
        let g = plan_geometry(
            6000,
            4000,
            None,
            &rules(resize_preset("max_12mp").expect("preset")),
        );
        assert!(u32::from(g.width) * u32::from(g.height) <= 12_000_000);
        assert_eq!((g.width, g.height), (4242, 2828));
        let g = plan_geometry(
            6000,
            4000,
            None,
            &rules(ResizeRules {
                long_edge: 1600,
                ..Default::default()
            }),
        );
        assert_eq!((g.width, g.height), (1600, 1067));
        let web = rules(resize_preset("web").expect("preset"));
        assert!(plan_geometry(800, 600, None, &web).is_unchanged(800, 600));
        assert!(!plan_geometry(800, 600, None, &square).is_unchanged(800, 600));

        // Both boxes combine, smaller side wins.
        let both = ExportOptions {
            max_width: 1000,
            max_height: 1000,
            rules: ResizeRules {
                long_edge: 500,
                ..Default::default()
            },
            ..ExportOptions::with_rules(ResizeRules::default(), 80.0)
        };
        assert_eq!(plan_geometry(4000, 2000, None, &both).width, 500);
    }

    #[test]
    fn aspect_ratios_parse_and_reject_zero() {
        assert_eq!(AspectRatio::parse("4:5"), Some(AspectRatio::new(4, 5)));
        assert_eq!(AspectRatio::parse(" 16x9 "), Some(AspectRatio::new(16, 9)));
        assert_eq!(AspectRatio::parse("0:5"), None);
        assert_eq!(AspectRatio::parse("square"), None);
        assert_eq!(AspectRatio::new(3, 2).to_string(), "3:2");
        assert!(
            !ResizeRules {
                max_megapixels: f64::NAN,
                ..Default::default()
            }
            .is_valid()
        );
        assert!(
            RESIZE_PRESETS
                .iter()
                .all(|(_, r)| r.is_valid() && !r.is_empty())
        );
    }

    #[test]
    fn exports_a_centre_crop() {
        let src = source(640, 480);
        let opts = rules(ResizeRules {
            max_width: 200,
            max_height: 200,
            aspect: Some(AspectRatio::new(1, 1)),
            ..Default::default()
        });
        let r = export(
            &src,
            &opts,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        let ExportOutcome::Exported(e) = r.outcome else {
            panic!("{:?}", r.outcome);
        };
        assert_eq!((e.width, e.height), (200, 200));
        let d = decode_jpeg(&e.bytes).expect("decode");
        assert_eq!((d.width, d.height), (200, 200));
        assert!(e.validation.all_required_passed());
    }

    #[test]
    fn repacks_resized_jpegs_without_changing_pixels() {
        // Black and white stored as RGB: the empty chroma scans made the
        // progressive copy larger than the uncropped file.
        let mut image = photo_like(640, 480);
        for pixel in image.pixels.as_chunks_mut::<3>().0 {
            *pixel = [pixel[1]; 3];
        }
        let params = |quality, progressive| JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::Robidoux,
            progressive,
        };
        let src = encode_jpeg(&image, &params(95, false)).expect("encode");
        let opts = rules(ResizeRules {
            aspect: Some(AspectRatio::new(1, 1)),
            ..Default::default()
        });
        let r = export(
            &src,
            &opts,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        let ExportOutcome::Exported(e) = r.outcome else {
            panic!("{:?}", r.outcome);
        };
        let cropped = decode_jpeg(&src)
            .expect("decode")
            .crop(Rect {
                x: 80,
                y: 0,
                width: 480,
                height: 480,
            })
            .expect("crop");
        let pixels = decode_jpeg(&e.bytes).expect("decode").pixels;
        for progressive in [false, true] {
            let plain = encode_jpeg(&cropped, &params(e.quality, progressive)).expect("encode");
            assert!(
                e.bytes.len() < plain.len(),
                "progressive={progressive}: {} >= {}",
                e.bytes.len(),
                plain.len()
            );
            assert!(pixels == decode_jpeg(&plain).expect("decode").pixels);
        }
    }

    #[test]
    fn never_upscales() {
        let src = source(200, 100);
        let r = export(
            &src,
            &ExportPreset::Web.options(),
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        let ExportOutcome::Exported(e) = r.outcome else {
            panic!("{:?}", r.outcome);
        };
        assert_eq!((e.width, e.height), (200, 100));
    }

    #[test]
    fn refuses_motion_photos() {
        use svelpix_container::motion::fixture;
        let video = fixture::mp4();
        let xmp = fixture::xmp(video.len(), None);
        let base = source(64, 48);
        let mut file = vec![0xFF, 0xD8, 0xFF, 0xE1];
        file.extend_from_slice(&u16::try_from(xmp.len() + 2).expect("len").to_be_bytes());
        file.extend_from_slice(&xmp);
        file.extend_from_slice(&base[2..]);
        file.extend_from_slice(&video);
        let r = export(
            &file,
            &ExportPreset::Web.options(),
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(r.inspection.motion_detected, "{:?}", r.inspection);
        assert!(matches!(r.outcome, ExportOutcome::Skipped(_)));
        let r = export(
            &file,
            &ExportOptions::conversion(ExportFormat::Png),
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        );
        assert!(matches!(
            r.outcome,
            ExportOutcome::Skipped(Skipped {
                reason: ReasonCode::UnsupportedMotionPhoto,
                ..
            })
        ));
    }
}
