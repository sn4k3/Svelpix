//! Optimization profiles and policy.

use serde::{Deserialize, Serialize};
pub use svelpix_codecs::QuantTables;

/// JPEG sampling in a fixed-quality profile. Grayscale always stays grayscale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    Source,
    Full,
    HalfHorizontal,
    HalfBoth,
}

/// The quality one format uses instead of a custom profile's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FormatQuality {
    pub quality: u8,
    /// Floor of the adaptive search, as in [`CustomProfile::min_quality`].
    #[serde(default = "CustomProfile::lowest_quality")]
    pub min_quality: u8,
}

/// Per-format qualities of a custom profile. Every encoder has its own
/// quality scale, so one number rarely suits them all. `None` uses the
/// profile's quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatQualities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jpeg: Option<FormatQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webp: Option<FormatQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avif: Option<FormatQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jxl: Option<FormatQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heif: Option<FormatQuality>,
}

impl FormatQualities {
    /// The formats with a quality setting, by displayed name.
    pub const FORMATS: [crate::ImageFormat; 5] = [
        crate::ImageFormat::Avif,
        crate::ImageFormat::Heif,
        crate::ImageFormat::Jpeg,
        crate::ImageFormat::Jxl,
        crate::ImageFormat::Webp,
    ];

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `None` for formats without a quality setting.
    pub fn slot(&mut self, format: crate::ImageFormat) -> Option<&mut Option<FormatQuality>> {
        use crate::ImageFormat as F;
        match format {
            F::Jpeg => Some(&mut self.jpeg),
            F::Webp => Some(&mut self.webp),
            F::Avif => Some(&mut self.avif),
            F::Jxl => Some(&mut self.jxl),
            F::Heif => Some(&mut self.heif),
            _ => None,
        }
    }

    pub fn get(mut self, format: crate::ImageFormat) -> Option<FormatQuality> {
        self.slot(format).and_then(|slot| *slot)
    }
}

/// An explicitly configured encode. All integrity checks still apply.
///
/// Fixed (`adaptive = false`): exactly one encode at `quality`.
/// Adaptive: the lowest quality from `min_quality` up to `quality` whose
/// output still meets `min_score`, with the same sampling, tables and coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CustomProfile {
    pub quality: u8,
    pub min_score: u8,
    pub progressive: bool,
    pub sampling: Sampling,
    pub tables: QuantTables,
    /// Search the quality instead of using it as given. Absent in older
    /// settings, which keep the fixed behaviour.
    #[serde(default)]
    pub adaptive: bool,
    /// Floor of the adaptive search (ignored when fixed; a floor above
    /// `quality` acts as `quality`). Absent in older settings, which search
    /// down to the engine's lowest quality.
    #[serde(default = "CustomProfile::lowest_quality")]
    pub min_quality: u8,
    /// Qualities that replace the two above for single formats. Absent in
    /// older settings.
    #[serde(default, skip_serializing_if = "FormatQualities::is_empty")]
    pub format_qualities: FormatQualities,
}

impl Default for CustomProfile {
    fn default() -> Self {
        Self {
            quality: 90,
            min_score: 80,
            progressive: false,
            sampling: Sampling::Source,
            tables: QuantTables::Robidoux,
            adaptive: false,
            min_quality: Self::lowest_quality(),
            format_qualities: FormatQualities::default(),
        }
    }
}

impl CustomProfile {
    /// Lowest quality the adaptive search tries.
    pub fn lowest_quality() -> u8 {
        crate::optimize::ADAPTIVE_QUALITY_RANGE.0
    }

    pub fn is_valid(self) -> bool {
        let valid = |quality: u8, min_quality: u8| {
            (1..=100).contains(&quality) && (1..=100).contains(&min_quality)
        };
        valid(self.quality, self.min_quality)
            && (50..=100).contains(&self.min_score)
            && FormatQualities::FORMATS
                .into_iter()
                .filter_map(|format| self.format_qualities.get(format))
                .all(|own| valid(own.quality, own.min_quality))
    }

    /// The profile as `format` uses it: its own quality, if set, becomes the
    /// profile's, and no per-format qualities remain.
    #[must_use]
    pub fn for_format(self, format: crate::ImageFormat) -> Self {
        let own = self.format_qualities.get(format).unwrap_or(FormatQuality {
            quality: self.quality,
            min_quality: self.min_quality,
        });
        Self {
            quality: own.quality,
            min_quality: own.min_quality,
            format_qualities: FormatQualities::default(),
            ..self
        }
    }
}

/// Optimization profile. Serialized names are a stable machine contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    Lossless,
    MaximumQuality,
    #[default]
    Balanced,
    /// Between Balanced and Maximum Compression.
    HighCompression,
    MaximumCompression,
    /// Copies to send or publish, not to archive.
    WebSharing,
    Custom(CustomProfile),
}

impl Profile {
    /// Built-in profiles available by ID. Custom profiles require parameters.
    pub const ALL: [Self; 6] = [
        Self::Lossless,
        Self::MaximumQuality,
        Self::Balanced,
        Self::HighCompression,
        Self::MaximumCompression,
        Self::WebSharing,
    ];

    /// Stable identifier (`balanced`, ...).
    pub fn id(self) -> &'static str {
        match self {
            Self::Lossless => "lossless",
            Self::MaximumQuality => "maximum_quality",
            Self::Balanced => "balanced",
            Self::HighCompression => "high_compression",
            Self::MaximumCompression => "maximum_compression",
            Self::WebSharing => "web_sharing",
            Self::Custom(_) => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// See [`CustomProfile::for_format`]; built-in profiles are unchanged.
    #[must_use]
    pub fn for_format(self, format: crate::ImageFormat) -> Self {
        match self {
            Self::Custom(p) => Self::Custom(p.for_format(format)),
            built_in => built_in,
        }
    }

    /// Provisional minimum SDR SSIMULACRA2 score (uncalibrated; see
    /// docs/ROADMAP.md). `None` for lossless.
    pub fn min_ssimulacra2(self) -> Option<f64> {
        match self {
            Self::Lossless => None,
            Self::MaximumQuality => Some(95.0),
            Self::Balanced => Some(90.0),
            Self::HighCompression => Some(85.0),
            Self::MaximumCompression => Some(80.0),
            Self::WebSharing => Some(70.0),
            Self::Custom(p) => Some(f64::from(p.min_score)),
        }
    }

    /// Maximum number of lossy re-encode evaluations. The built-in profiles
    /// also evaluate two lossless transcodes outside this budget.
    pub fn candidate_budget(self) -> usize {
        match self {
            Self::Lossless => 0,
            Self::MaximumQuality => 14,
            Self::Balanced => 12,
            Self::HighCompression => 13,
            Self::MaximumCompression | Self::WebSharing => 14,
            Self::Custom(p) if p.adaptive => 12,
            Self::Custom(_) => 1,
        }
    }
}

/// Minimum savings required to keep an optimized file. Both thresholds must
/// be met, and the output must always be strictly smaller.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MinSavings {
    pub percent: f64,
    pub bytes: u64,
}

impl Default for MinSavings {
    fn default() -> Self {
        // Any size: small files keep a copy that saves 1% too.
        Self {
            percent: 1.0,
            bytes: 0,
        }
    }
}

impl MinSavings {
    pub fn is_met(&self, original: u64, output: u64) -> bool {
        if output >= original {
            return false;
        }
        let saved = original - output;
        let pct = saved as f64 * 100.0 / original as f64;
        saved >= self.bytes && pct >= self.percent
    }
}

/// Limits enforced before any large allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceLimits {
    /// Maximum source file size in bytes.
    pub max_file_bytes: u64,
    /// Maximum decoded pixel count (width × height).
    pub max_pixels: u64,
    /// Working memory all files of a batch may reserve at once (see
    /// [`estimate_job_memory`]). A file whose estimate exceeds it is skipped.
    pub memory_budget_bytes: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 512 * 1024 * 1024,
            // 268 MP covers 200 MP sensors with margin.
            max_pixels: 268_435_456,
            // Room for about 200 MP scored at once (see estimate_job_memory).
            memory_budget_bytes: 8 * 1024 * 1024 * 1024,
        }
    }
}

/// Measured peak working set per pixel, with margin (docs/BENCHMARKS.md):
/// about 31–33 B/px when candidates are scored (12–100 MP), 8–11 B/px for
/// lossless.
const SCORED_BYTES_PER_PIXEL: u64 = 40;
/// Scored gain-map (Ultra HDR) files also keep a reference of the HDR
/// rendition: about 47 B/px measured at 12 and 50 MP.
const SCORED_HDR_BYTES_PER_PIXEL: u64 = 56;
const LOSSLESS_BYTES_PER_PIXEL: u64 = 24;
/// Fixed overhead per file (codec state, per-thread and per-row buffers).
const JOB_BASE_BYTES: u64 = 24 * 1024 * 1024;

/// Conservative working-memory estimate for optimizing one image, used to
/// reserve memory before decoding. Includes two copies of the file bytes
/// (source and best candidate). `hdr`: the file keeps a gain map whose HDR
/// rendition is scored too.
pub fn estimate_job_memory(
    width: u32,
    height: u32,
    file_bytes: u64,
    profile: Profile,
    hdr: bool,
) -> u64 {
    let per_pixel = if profile.min_ssimulacra2().is_none() {
        LOSSLESS_BYTES_PER_PIXEL
    } else if hdr {
        SCORED_HDR_BYTES_PER_PIXEL
    } else {
        SCORED_BYTES_PER_PIXEL
    };
    (u64::from(width) * u64::from(height))
        .saturating_mul(per_pixel)
        .saturating_add(file_bytes.saturating_mul(2))
        .saturating_add(JOB_BASE_BYTES)
}

/// Same-format processing switches. Missing settings inherit the enabled default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatSet {
    pub jpeg: bool,
    pub png: bool,
    pub webp: bool,
    pub avif: bool,
    pub heif: bool,
    pub jxl: bool,
    pub tiff: bool,
    pub gif: bool,
    pub bmp: bool,
    pub svg: bool,
    pub ico: bool,
    pub icns: bool,
    pub tga: bool,
    pub qoi: bool,
    pub pnm: bool,
}

impl Default for FormatSet {
    fn default() -> Self {
        Self {
            jpeg: true,
            png: true,
            webp: true,
            avif: true,
            heif: true,
            jxl: true,
            tiff: true,
            gif: true,
            bmp: true,
            svg: true,
            ico: true,
            icns: true,
            tga: true,
            qoi: true,
            pnm: true,
        }
    }
}

impl FormatSet {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn switch(&self, format: crate::ImageFormat) -> Option<&bool> {
        use crate::ImageFormat as F;
        match format {
            F::Jpeg => Some(&self.jpeg),
            F::Png => Some(&self.png),
            F::Webp => Some(&self.webp),
            F::Avif => Some(&self.avif),
            F::Heif => Some(&self.heif),
            F::Jxl => Some(&self.jxl),
            F::Tiff => Some(&self.tiff),
            F::Gif => Some(&self.gif),
            F::Bmp => Some(&self.bmp),
            F::Svg => Some(&self.svg),
            F::Ico => Some(&self.ico),
            F::Icns => Some(&self.icns),
            F::Tga => Some(&self.tga),
            F::Qoi => Some(&self.qoi),
            F::Pnm => Some(&self.pnm),
            F::Unknown => None,
        }
    }

    pub fn enabled(&self, format: crate::ImageFormat) -> bool {
        self.switch(format).copied().unwrap_or(true)
    }

    pub fn set(&mut self, format: crate::ImageFormat, enabled: bool) {
        use crate::ImageFormat as F;
        match format {
            F::Jpeg => self.jpeg = enabled,
            F::Png => self.png = enabled,
            F::Webp => self.webp = enabled,
            F::Avif => self.avif = enabled,
            F::Heif => self.heif = enabled,
            F::Jxl => self.jxl = enabled,
            F::Tiff => self.tiff = enabled,
            F::Gif => self.gif = enabled,
            F::Bmp => self.bmp = enabled,
            F::Svg => self.svg = enabled,
            F::Ico => self.ico = enabled,
            F::Icns => self.icns = enabled,
            F::Tga => self.tga = enabled,
            F::Qoi => self.qoi = enabled,
            F::Pnm => self.pnm = enabled,
            F::Unknown => {}
        }
    }
}

/// Encoder presets for same-format optimization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodecOptions {
    pub png_level: u8,
    pub avif_speed: u8,
    /// None selects the codec default for the source mode.
    pub jxl_effort: Option<u8>,
}

impl Default for CodecOptions {
    fn default() -> Self {
        Self {
            png_level: svelpix_codecs::lossless::png::DEFAULT_LEVEL,
            avif_speed: svelpix_codecs::lossless::avif::DEFAULT_SPEED,
            jxl_effort: None,
        }
    }
}

impl CodecOptions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitize(&mut self) {
        self.png_level = self.png_level.min(6);
        self.avif_speed = self.avif_speed.min(10);
        self.jxl_effort = self.jxl_effort.map(|effort| effort.clamp(1, 10));
    }
}

/// Complete optimization policy for one job.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct OptimizationPolicy {
    #[serde(default, skip_serializing_if = "FormatSet::is_default")]
    pub formats: FormatSet,
    #[serde(default, skip_serializing_if = "CodecOptions::is_default")]
    pub codecs: CodecOptions,
    /// Omit a recognized camera C2PA manifest from the output. Batches apply it
    /// to copies, and to replaced originals only with a separate opt-in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsigned_copies: bool,
    /// Remove metadata from the output: only the ICC profile, the EXIF
    /// orientation and what an HDR gain map or Motion Photo needs to stay
    /// valid are kept. A recognized camera C2PA manifest still needs
    /// `unsigned_copies`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip_metadata: bool,
    /// Remove only where the photo was taken: the EXIF GPS directory, the
    /// location fields of XMP and IPTC, and the location atoms of a Motion
    /// Photo video. Every other field is kept. A file whose metadata cannot
    /// be edited reliably is skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip_location: bool,
    /// Keep recognized camera debug data (such as Qualcomm
    /// `QTI Debug Metadata`) byte for byte. By default it is removed and
    /// every other metadata segment is kept; `strip_metadata` removes it
    /// regardless. Records that a verified camera layout depends on are
    /// always kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_debug_data: bool,
    /// Also process photos that another optimizer (JPEGmini,
    /// jpeg-recompress) marked with its signature comment. By default they
    /// are skipped with `OPTIMIZED_BY_OTHER_TOOL`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_externally_optimized: bool,
    /// Optimize an earlier copy again when the new request can improve it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reoptimize_copies: bool,
    /// Leave out the "Optimized by" comment that JPEG, PNG and GIF89a copies
    /// otherwise carry (application, engine version and profile).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub omit_comment: bool,
    /// Write HDR gain-map photos as SDR only: the gain map, its index and
    /// the HDR XMP packet are dropped. Motion Photos with a gain map are
    /// skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discard_hdr: bool,
    pub profile: Profile,
    pub min_savings: MinSavings,
    pub limits: ResourceLimits,
}

impl OptimizationPolicy {
    /// This policy with the profile resolved by [`Profile::for_format`].
    #[must_use]
    pub(crate) fn for_format(&self, format: crate::ImageFormat) -> Self {
        Self {
            profile: self.profile.for_format(format),
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_quality_replaces_only_that_formats_quality() {
        use crate::ImageFormat as F;
        let plain = CustomProfile::default();
        let own = FormatQuality {
            quality: 60,
            min_quality: 30,
        };
        let custom = CustomProfile {
            format_qualities: FormatQualities {
                avif: Some(own),
                ..FormatQualities::default()
            },
            ..plain
        };
        assert_eq!(custom.for_format(F::Jpeg), plain);
        assert_eq!(custom.for_format(F::Png), plain);
        let avif = custom.for_format(F::Avif);
        assert_eq!((avif.quality, avif.min_quality), (60, 30));
        assert_eq!(avif.for_format(F::Avif), avif);
        assert!(custom.is_valid());
        let mut invalid = custom;
        *invalid.format_qualities.slot(F::Avif).expect("slot") =
            Some(FormatQuality { quality: 0, ..own });
        assert!(!invalid.is_valid());

        // Settings without the field, and with a quality but no floor.
        let old = serde_json::to_string(&plain).expect("json");
        assert!(!old.contains("format_qualities"));
        assert_eq!(
            serde_json::from_str::<CustomProfile>(&old).expect("old"),
            plain
        );
        let part: FormatQualities =
            serde_json::from_str(r#"{"webp":{"quality":85}}"#).expect("partial");
        assert_eq!(
            part.get(F::Webp).map(|q| q.min_quality),
            Some(CustomProfile::lowest_quality())
        );
    }

    #[test]
    fn min_savings_requires_both_thresholds() {
        let defaults = MinSavings::default();
        assert_eq!((defaults.percent, defaults.bytes), (1.0, 0));
        assert!(defaults.is_met(10_000, 9_900)); // 1% of a small file
        assert!(!defaults.is_met(10_000, 10_000));
        let m = MinSavings {
            percent: 1.0,
            bytes: 4096,
        };
        assert!(!m.is_met(100_000, 100_000));
        assert!(!m.is_met(100_000, 110_000));
        assert!(!m.is_met(100_000, 97_000)); // 3% but < 4 KiB
        assert!(m.is_met(100_000, 95_000));
        assert!(!m.is_met(10_000_000, 9_950_000)); // 50 KB but 0.5%
    }

    #[test]
    fn memory_estimate_tracks_measurements() {
        const MIB: u64 = 1024 * 1024;
        // Measured peaks (Balanced): 0.3 MP 29 MiB, 12 MP 383 MiB,
        // 100.8 MP 2,993 MiB; Lossless 12 MP 127 MiB.
        let small = estimate_job_memory(640, 480, 70_000, Profile::Balanced, false);
        let scored = estimate_job_memory(4000, 3000, 4_500_000, Profile::Balanced, false);
        let large = estimate_job_memory(14_000, 7_200, 28_700_000, Profile::Balanced, false);
        let lossless = estimate_job_memory(4000, 3000, 4_500_000, Profile::Lossless, false);
        assert!(small > 29 * MIB && small < 64 * MIB);
        assert!(scored > 383 * MIB && scored < 1024 * MIB);
        assert!(large > 2_993 * MIB && large < 4_500 * MIB);
        assert!(lossless > 127 * MIB && lossless < 512 * MIB);
        // Ultra HDR (Balanced, 1 worker): 12 MP 565 MiB, 50 MP 2,280 MiB.
        let hdr12 = estimate_job_memory(4000, 3000, 4_600_000, Profile::Balanced, true);
        let hdr50 = estimate_job_memory(8160, 6120, 18_900_000, Profile::Balanced, true);
        assert!(hdr12 > 565 * MIB && hdr12 < 1024 * MIB);
        assert!(hdr50 > 2_280 * MIB && hdr50 < 3_500 * MIB);
        // Lossless needs no HDR reference.
        assert_eq!(
            estimate_job_memory(4000, 3000, 4_500_000, Profile::Lossless, true),
            lossless
        );
        // A 200 MP photo fits the default budget on its own.
        let limits = ResourceLimits::default();
        assert!(
            estimate_job_memory(16_330, 12_250, 120_000_000, Profile::Balanced, false)
                < limits.memory_budget_bytes
        );
        assert_eq!(
            estimate_job_memory(u32::MAX, u32::MAX, u64::MAX, Profile::Balanced, false),
            u64::MAX
        );
    }

    #[test]
    fn profile_ids_roundtrip() {
        for p in Profile::ALL {
            assert_eq!(Profile::from_id(p.id()), Some(p));
        }
    }
}
