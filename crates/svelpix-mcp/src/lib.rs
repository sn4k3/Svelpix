//! Local stdio Model Context Protocol server for Svelpix.
//!
//! Tools: `get_capabilities`, `inspect_image`, `validate_image`,
//! `plan_optimization`, `optimize_images`, `export_images`, `get_job_status`,
//! `get_job_results`, `cancel_job`. Waiting submissions send MCP progress
//! notifications when the client supplies a progress token.
//! Optimization runs through the same `svelpix_runtime::run_batch` and output
//! writer as the CLI and desktop app (see docs/MCP.md).
//!
//! Security model:
//! * stdout carries only MCP frames; diagnostics go to stderr.
//! * No network listener. The server lives as long as its stdio connection;
//!   jobs are cancelled when it ends.
//! * Read roots, unrestricted input, copy destinations and replacement
//!   permission come only from the trusted launch configuration.
//! * Replacement additionally needs an explicit per-request opt-in.

mod jobs;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use jobs::{JobManager, JobSpec, SubmitError};
pub use jobs::{JobState, JobStatus, McpFileResult, ResultsPage};

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    Implementation, ProgressNotificationParam, ProgressToken, ServerCapabilities, ServerConfig,
};
use rmcp::schemars::{self, JsonSchema};
use rmcp::service::{Peer, RequestContext};
use rmcp::{
    ErrorData, Json, RoleServer, ServerHandler, ServiceExt, tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportPreset, FormatSet, ImageFormat, OptimizationPolicy, Profile,
    ReasonCode, ResourceLimits, identity, inspect,
};
use svelpix_runtime::Operation;

/// Maximum input paths per request.
pub const MAX_PATHS_PER_REQUEST: usize = 64;
/// Maximum time a submission may wait for its job to finish.
pub const MAX_WAIT_SECONDS: u32 = 120;
const DEFAULT_WAIT_SECONDS: u32 = 30;
const DEFAULT_PAGE: usize = 50;

/// Server launch configuration (from trusted CLI arguments only).
#[derive(Debug, Clone, Default)]
pub struct McpConfig {
    pub allow_read_all: bool,
    /// Set only for --allow-replace. Supplies the journal and backup directory.
    pub replacement_store: Option<svelpix_runtime::SettingsStore>,
    pub allow_read: Vec<PathBuf>,
    pub allow_write: Vec<PathBuf>,
    /// Local history database and preferences. Jobs skip sources that are
    /// earlier outputs and record what they wrote. `None` disables it.
    pub history: Option<(PathBuf, svelpix_runtime::HistorySettings)>,
    /// Settings read, on each request that needs them, for the custom
    /// profiles the user saved. `None` offers the built-in profiles only.
    pub profile_store: Option<svelpix_runtime::SettingsStore>,
}

#[derive(Debug, thiserror::Error)]
pub enum McpServeError {
    #[error("allowed root {0} cannot be resolved: {1}")]
    Root(PathBuf, std::io::Error),
    #[error("runtime error: {0}")]
    Runtime(String),
}

/// Resolved, canonical grants.
#[derive(Debug)]
struct Grants {
    read_all: bool,
    replacement_store: Option<svelpix_runtime::SettingsStore>,
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

fn canonical_roots(roots: &[PathBuf]) -> Result<Vec<PathBuf>, McpServeError> {
    roots
        .iter()
        .map(|r| std::fs::canonicalize(r).map_err(|e| McpServeError::Root(r.clone(), e)))
        .collect()
}

/// `inspect_image` input.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectRequest {
    /// Absolute path of an image inside an allowed read root. A relative
    /// path is resolved against the first allowed read root.
    pub path: String,
}

/// Optimization profile (stable identifiers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProfileId {
    /// Pixel-exact only (lossless transcoding).
    Lossless,
    /// SSIMULACRA2 >= 95, or lossless.
    MaximumQuality,
    /// SSIMULACRA2 >= 90, or lossless.
    #[default]
    Balanced,
    /// SSIMULACRA2 >= 85, or lossless.
    HighCompression,
    /// SSIMULACRA2 >= 80, or lossless.
    MaximumCompression,
    /// SSIMULACRA2 >= 70, or lossless. For copies to share, not to archive.
    WebSharing,
}

impl From<ProfileId> for Profile {
    fn from(p: ProfileId) -> Self {
        match p {
            ProfileId::Lossless => Profile::Lossless,
            ProfileId::MaximumQuality => Profile::MaximumQuality,
            ProfileId::Balanced => Profile::Balanced,
            ProfileId::HighCompression => Profile::HighCompression,
            ProfileId::MaximumCompression => Profile::MaximumCompression,
            ProfileId::WebSharing => Profile::WebSharing,
        }
    }
}

/// What a request's `profile` names: a built-in profile, or a custom profile
/// saved in the desktop app, written by its exact name. A built-in ID wins
/// over a saved profile of the same name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ProfileSelector {
    Builtin(ProfileId),
    Custom(String),
}

impl Default for ProfileSelector {
    fn default() -> Self {
        Self::Builtin(ProfileId::default())
    }
}

impl From<ProfileId> for ProfileSelector {
    fn from(id: ProfileId) -> Self {
        Self::Builtin(id)
    }
}

fn profile_info(id: &str, profile: Profile) -> ProfileInfo {
    ProfileInfo {
        id: id.into(),
        min_ssimulacra2: profile.min_ssimulacra2(),
        candidate_budget: profile.candidate_budget(),
    }
}

fn default_true() -> bool {
    true
}

fn default_wait() -> u32 {
    DEFAULT_WAIT_SECONDS
}

/// Source formats that a request can disable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OptionalFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
    Heif,
    Jxl,
    Tiff,
    Gif,
    Bmp,
    Svg,
    Ico,
    Icns,
    Tga,
    Qoi,
    Pnm,
}

fn enabled_formats(disabled: &[OptionalFormat]) -> FormatSet {
    let mut formats = FormatSet::default();
    for format in disabled {
        let format = match format {
            OptionalFormat::Jpeg => ImageFormat::Jpeg,
            OptionalFormat::Png => ImageFormat::Png,
            OptionalFormat::Webp => ImageFormat::Webp,
            OptionalFormat::Avif => ImageFormat::Avif,
            OptionalFormat::Heif => ImageFormat::Heif,
            OptionalFormat::Jxl => ImageFormat::Jxl,
            OptionalFormat::Tiff => ImageFormat::Tiff,
            OptionalFormat::Gif => ImageFormat::Gif,
            OptionalFormat::Bmp => ImageFormat::Bmp,
            OptionalFormat::Svg => ImageFormat::Svg,
            OptionalFormat::Ico => ImageFormat::Ico,
            OptionalFormat::Icns => ImageFormat::Icns,
            OptionalFormat::Tga => ImageFormat::Tga,
            OptionalFormat::Qoi => ImageFormat::Qoi,
            OptionalFormat::Pnm => ImageFormat::Pnm,
        };
        formats.set(format, false);
    }
    formats
}

fn codec_options(
    png_level: Option<u8>,
    avif_speed: Option<u8>,
    jxl_effort: Option<u8>,
) -> Result<svelpix_core::CodecOptions, ErrorData> {
    let defaults = svelpix_core::CodecOptions::default();
    let options = svelpix_core::CodecOptions {
        png_level: png_level.unwrap_or(defaults.png_level),
        avif_speed: avif_speed.unwrap_or(defaults.avif_speed),
        jxl_effort,
    };
    let mut bounded = options;
    bounded.sanitize();
    if options != bounded {
        return Err(ErrorData::invalid_params(
            "png_level must be 0 to 6, avif_speed 0 to 10, and jxl_effort 1 to 10",
            None,
        ));
    }
    Ok(options)
}

/// `plan_optimization` input: a dry run that measures real candidates
/// in memory and writes nothing.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanRequest {
    /// Skip sources in these formats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_formats: Vec<OptionalFormat>,
    /// PNG optimization level, 0 to 6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 6))]
    pub png_level: Option<u8>,
    /// AVIF encoder speed, 0 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 10))]
    pub avif_speed: Option<u8>,
    /// JPEG XL encoder effort, 1 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 10))]
    pub jxl_effort: Option<u8>,
    /// Files or folders inside allowed read roots (1 to 64). Relative paths
    /// resolve against the first read root.
    pub paths: Vec<String>,
    /// Recurse into subfolders (links and junctions are never followed).
    #[serde(default = "default_true")]
    pub recursive: bool,
    /// A built-in profile ID, or the name of a saved custom profile (see
    /// `get_capabilities`).
    #[serde(default)]
    pub profile: ProfileSelector,
    /// Remove metadata (EXIF, XMP, IPTC, comments). The ICC profile,
    /// orientation and any HDR gain-map or Motion Photo structure are kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip_metadata: bool,
    /// Drop supported HDR gain maps and keep the SDR image.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discard_hdr: bool,
    /// Seconds to wait for completion before returning a running job (0 to 120).
    #[serde(default = "default_wait")]
    pub wait_seconds: u32,
}

/// `optimize_images` input. By default, write separate copies.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeRequest {
    /// Skip sources in these formats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_formats: Vec<OptionalFormat>,
    /// PNG optimization level, 0 to 6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 6))]
    pub png_level: Option<u8>,
    /// AVIF encoder speed, 0 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 10))]
    pub avif_speed: Option<u8>,
    /// JPEG XL encoder effort, 1 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 10))]
    pub jxl_effort: Option<u8>,
    /// Files or folders inside allowed read roots (1 to 64). Relative paths
    /// resolve against the first read root.
    pub paths: Vec<String>,
    /// Destination folder inside an allowed write root. It is created if
    /// missing. Relative paths resolve against the first write root. The
    /// input folder layout is mirrored below it; existing files are never
    /// overwritten (a " (n)" suffix is added instead).
    #[serde(default)]
    pub output_dir: String,
    /// Replace the inputs in place with verified backups. Requires the
    /// server's --allow-replace permission. Omit output_dir in this mode.
    #[serde(default)]
    pub replace_originals: bool,
    #[serde(default = "default_true")]
    pub recursive: bool,
    /// A built-in profile ID, or the name of a saved custom profile (see
    /// `get_capabilities`).
    #[serde(default)]
    pub profile: ProfileSelector,
    /// Remove metadata (EXIF, XMP, IPTC, comments). The ICC profile,
    /// orientation and any HDR gain-map or Motion Photo structure are kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip_metadata: bool,
    /// Drop supported HDR gain maps and keep the SDR image.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub discard_hdr: bool,
    /// Add the "Optimized by" comment (application, version, profile) to
    /// JPEG, PNG and GIF copies, so they can be recognized as already
    /// optimized. On by default.
    #[serde(default = "default_true")]
    pub optimization_comment: bool,
    /// Largest copy to write, in bytes. Copies that are still larger after
    /// optimizing are encoded at a lower quality until they fit; one that
    /// cannot fit is skipped with `SIZE_LIMIT_NOT_MET`. Copies only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max_bytes: Option<u64>,
    /// Remove where the photo was taken (GPS and place fields) and keep all
    /// other metadata. A file whose location cannot be removed is skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip_location: bool,
    /// Optimize earlier copies again when the new request can improve them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reoptimize_copies: bool,
    /// Suffix for the copies, such as `-web`, or their whole name when it has
    /// `{name}`, such as `{date}_{name}`. Placeholders: `{name}`, `{date}`,
    /// `{time}`, `{year}`, `{month}`, `{day}`, `{hour}`, `{minute}`,
    /// `{second}`, `{phone_name}` (a whole name such as
    /// `IMG_20260714_183005`), `{width}`, `{height}`, `{size}`
    /// (width x height), `{folder}`, `{profile}`, `{quality}`, `{score}`,
    /// `{format}`, `{original_format}`, `{camera}`, `{lens}`, `{iso}`,
    /// `{aperture}` and `{focal}`. No folders or extension. Copies only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 128))]
    pub name_pattern: Option<String>,
    /// Seconds to wait for completion before returning a running job (0 to 120).
    #[serde(default = "default_wait")]
    pub wait_seconds: u32,
    /// Optional key (1 to 128 characters) that makes retries safe: the same
    /// key with the same request returns the existing job; with a different
    /// request it is rejected.
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

/// Input of the job query tools.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobRef {
    /// Opaque job ID returned by `optimize_images` or `plan_optimization`.
    pub job_id: String,
}

/// `get_job_results` input.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultsRequest {
    pub job_id: String,
    /// Opaque cursor from a previous page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Page size (1 to 200, default 50).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// `cancel_job` result. Cancellation completes asynchronously: files in
/// progress finish or are discarded safely; written outputs are kept.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CancelResponse {
    pub schema_version: String,
    pub job_id: String,
    /// `cancelling` until the job stops, or the terminal state if it had
    /// already finished.
    pub state: JobState,
}

/// Metadata presence flags. Values (GPS, camera serials, ...) are never
/// returned.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MetadataPresence {
    pub exif: bool,
    pub xmp: bool,
    pub icc_profile: bool,
    pub iptc: bool,
    pub orientation: Option<u16>,
}

/// `inspect_image` result.
#[derive(Debug, Serialize, JsonSchema)]
pub struct InspectResponse {
    pub schema_version: String,
    pub format: String,
    pub file_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub components: Option<u8>,
    pub coding: Option<String>,
    /// Best-fit IJG quality (1–100) of the source luma quantization table.
    /// An estimate for information and search ordering, not a guarantee.
    pub estimated_quality: Option<u8>,
    /// True when the luma table is exactly an IJG-scaled Annex K table.
    pub standard_quant_tables: Option<bool>,
    pub hdr_detected: bool,
    pub motion_detected: bool,
    /// True if same-format optimization is supported for this file.
    pub optimizable: bool,
    /// Stable reason code when not optimizable (e.g. `UNSUPPORTED_HDR_VARIANT`).
    pub reason: Option<String>,
    pub detail: Option<String>,
    pub metadata: Option<MetadataPresence>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FormatCapability {
    pub format: String,
    /// Whether this source format can be included in `disabled_formats`.
    pub can_disable: bool,
    pub inspect: bool,
    pub optimize_same_format: bool,
    /// `ultra_hdr_v1`: Ultra HDR v1 gain maps are kept byte-exact with a
    /// checked HDR rendition; every other gain-map variant is inspect-only.
    pub hdr_gain_map: String,
    /// `motion_photo_v1`: Motion Photo 1.0 videos (also after an Ultra HDR
    /// gain map) and strict MicroVideo v1 videos are kept byte-exact; every
    /// other motion variant is inspect-only.
    pub motion_photo: String,
    pub lossless: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProfileInfo {
    pub id: String,
    pub min_ssimulacra2: Option<f64>,
    pub candidate_budget: usize,
}

/// `get_capabilities` result. Contains no filesystem paths.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CapabilitiesResponse {
    pub schema_version: String,
    pub server: String,
    pub engine_version: String,
    pub encoder: String,
    pub decoder: String,
    pub metric: String,
    pub metric_version: String,
    pub formats: Vec<FormatCapability>,
    /// Explicit export operations (`export_images`).
    pub exports: Vec<ExportCapability>,
    pub profiles: Vec<ProfileInfo>,
    /// Custom profiles the user saved in the desktop app. `id` is the name to
    /// pass as `profile`; one named like a built-in ID cannot be selected.
    pub custom_profiles: Vec<ProfileInfo>,
    pub tools: Vec<String>,
    pub allow_read_all: bool,
    pub allow_replace: bool,
    /// True when copy output or replacement is enabled.
    pub write_tools_enabled: bool,
    pub max_paths_per_request: usize,
    pub max_files_per_job: u64,
    pub max_active_jobs: usize,
    pub allowed_read_roots: usize,
    pub allowed_write_roots: usize,
    pub max_file_bytes: u64,
    pub max_pixels: u64,
}

/// `validate_image` input.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValidateRequest {
    /// Skip sources in these formats.
    #[serde(default)]
    pub disabled_formats: Vec<OptionalFormat>,
    /// Apply the metadata stripping policy when validating the copy.
    #[serde(default)]
    pub strip_metadata: bool,
    /// Original image inside an allowed read root.
    pub original: String,
    /// Candidate (e.g. an optimized copy) inside an allowed read root.
    pub candidate: String,
    /// Profile whose thresholds apply: a built-in ID or the name of a saved
    /// custom profile.
    #[serde(default)]
    pub profile: ProfileSelector,
}

/// Informational metric value (never a pass/fail gate).
#[derive(Debug, Serialize, JsonSchema)]
pub struct McpSecondaryMetric {
    pub id: String,
    pub version: String,
    pub value: f64,
}

/// `validate_image` result. `passed` is true only when every required
/// check passed; `not_evaluated` checks are never passes.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ValidateResponse {
    pub schema_version: String,
    pub passed: bool,
    /// Stable reason code of the first failed check.
    pub reason: Option<String>,
    pub profile: String,
    pub original_bytes: u64,
    pub candidate_bytes: u64,
    pub saved_bytes: u64,
    pub score: Option<f64>,
    pub threshold: Option<f64>,
    pub worst_region_score: Option<f64>,
    pub hdr_score: Option<f64>,
    pub pixel_exact: Option<bool>,
    pub hdr_detected: bool,
    pub motion_detected: bool,
    pub metric: String,
    pub metric_version: String,
    pub secondary_metric: Option<McpSecondaryMetric>,
    pub checks: Vec<jobs::McpCheck>,
}

/// Export presets (stable identifiers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportPresetId {
    /// Long edge at most 2560 px, SSIMULACRA2 target 80.
    #[default]
    Web,
    /// Long edge at most 1600 px, SSIMULACRA2 target 70.
    Email,
    /// Same dimensions, SSIMULACRA2 target 90.
    OriginalSize,
    /// Use max_width, max_height and min_score.
    Custom,
}

/// Still image conversion targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormatId {
    #[default]
    Jpeg,
    Png,
    Avif,
    Jxl,
    Webp,
    Heic,
    /// At most 256 colours and on-or-off transparency. Sources with EXIF or
    /// XMP are skipped: GIF cannot carry them.
    Gif,
    Tiff,
    Bmp,
    /// An icon with the usual sizes, up to 256 pixels.
    Ico,
    /// A macOS icon with the usual sizes, up to 1024 pixels.
    Icns,
    /// Keeps the smallest accepted copy, excluding TIFF, BMP, ICO and ICNS.
    Auto,
}

/// `export_images` input for resized or converted copies in a write root.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    /// Skip sources in these formats before checking export eligibility.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_formats: Vec<OptionalFormat>,
    /// Files or folders inside allowed read roots (1 to 64).
    pub paths: Vec<String>,
    /// Destination folder inside an allowed write root (required).
    pub output_dir: String,
    /// Must be true to confirm a resized or converted copy.
    pub confirm_transform: bool,
    #[serde(default)]
    pub preset: Option<ExportPresetId>,
    #[serde(default)]
    pub format: ExportFormatId,
    /// Convert even when the target is the default JPEG. Other targets
    /// opt in automatically.
    #[serde(default)]
    pub convert: bool,
    /// Require exact decoded pixels. GIF supports this for animated sources.
    #[serde(default)]
    pub lossless: bool,
    /// Bounding box in pixels (0 = unlimited); overrides the preset. Never upscales.
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
    /// SSIMULACRA2 target against the resized image (50 to 100).
    #[serde(default)]
    pub min_score: Option<f64>,
    /// Built-in resize rules: `web`, `email`, `full_hd`, `uhd_4k`,
    /// `max_12mp`, `square`, `portrait_4_5`, `wallpaper_16_9`, `print_3_2`.
    /// When set, the preset's own box is not applied; the fields below
    /// refine the rules.
    #[serde(default)]
    pub resize: Option<String>,
    /// Longest side in pixels (0 = unlimited). Never upscales.
    #[serde(default)]
    pub long_edge: Option<u32>,
    /// Pixel count limit in megapixels (0 = unlimited).
    #[serde(default)]
    pub max_megapixels: Option<f64>,
    /// Centre-crop to an aspect ratio, written `W:H` (such as `4:5`).
    #[serde(default)]
    pub aspect: Option<String>,
    /// Apply `aspect` and the box as given instead of turning them with each
    /// photo's orientation.
    #[serde(default)]
    pub fixed_orientation: bool,
    /// Largest copy to write, in bytes. `min_score` is then a goal: the
    /// quality is lowered until the copy fits, never the pixel size. A copy
    /// that cannot fit is skipped with `SIZE_LIMIT_NOT_MET`.
    #[serde(default)]
    #[schemars(range(min = 1))]
    pub max_bytes: Option<u64>,
    /// Remove where the photo was taken (GPS and place fields) and keep all
    /// other metadata. A file whose location cannot be removed is skipped.
    #[serde(default)]
    pub strip_location: bool,
    /// Remove metadata (EXIF, XMP, IPTC, comments). The ICC profile and
    /// orientation are kept.
    #[serde(default)]
    pub strip_metadata: bool,
    /// Drop supported HDR gain maps and write SDR copies.
    #[serde(default)]
    pub discard_hdr: bool,
    /// Colour that replaces transparency, written `#RRGGBB`. Conversions
    /// only: set `format` or `convert`.
    #[serde(default)]
    #[schemars(regex(pattern = r"^#?[0-9A-Fa-f]{6}$"))]
    pub background: Option<String>,
    /// Remove unrecognised data (such as private camera segments) instead of
    /// skipping the file. Data after the image still skips. Conversions only:
    /// set `format` or `convert`.
    #[serde(default)]
    pub drop_unknown_metadata: bool,
    /// Suffix for the copies, such as `-web`, or their whole name when it has
    /// `{name}`, such as `{name}-{size}`. Placeholders: `{name}`, `{date}`,
    /// `{time}`, `{year}`, `{month}`, `{day}`, `{hour}`, `{minute}`,
    /// `{second}`, `{phone_name}` (a whole name such as
    /// `IMG_20260714_183005`), `{width}`, `{height}`, `{size}`
    /// (width x height), `{folder}`, `{profile}`, `{quality}`, `{score}`,
    /// `{format}`, `{original_format}`, `{camera}`, `{lens}`, `{iso}`,
    /// `{aperture}` and `{focal}`. No folders or extension.
    #[serde(default)]
    #[schemars(length(min = 1, max = 128))]
    pub name_pattern: Option<String>,
    #[serde(default = "default_true")]
    pub recursive: bool,
    /// Evaluate in memory and write nothing.
    #[serde(default)]
    pub dry_run: bool,
    /// Seconds to wait for completion before returning a running job (0 to 120).
    #[serde(default = "default_wait")]
    pub wait_seconds: u32,
}

/// One export capability.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ExportCapability {
    pub format: String,
    pub supported: bool,
    pub lossless: bool,
    pub alpha: bool,
    /// Gain-map and Motion Photo files are always refused by exports.
    pub hdr: bool,
    pub motion: bool,
    pub presets: Vec<String>,
}

fn check_max_bytes(max_bytes: Option<u64>) -> Result<(), ErrorData> {
    if max_bytes == Some(0) {
        return Err(ErrorData::invalid_params(
            "max_bytes must be at least 1",
            None,
        ));
    }
    Ok(())
}

fn check_name_pattern(pattern: Option<&str>) -> Result<(), ErrorData> {
    if pattern.is_some_and(|p| !svelpix_runtime::naming::is_valid_pattern(p)) {
        return Err(ErrorData::invalid_params(
            format!(
                "name_pattern must be a suffix or a name with {{name}}, without folders, and with only these placeholders: {}",
                svelpix_runtime::naming::PLACEHOLDERS.join(" ")
            ),
            None,
        ));
    }
    Ok(())
}

fn progress(context: &RequestContext<RoleServer>) -> Option<(Peer<RoleServer>, ProgressToken)> {
    context
        .meta
        .get_progress_token()
        .map(|t| (context.peer.clone(), t))
}

/// The Svelpix MCP server.
#[derive(Debug, Clone)]
pub struct SvelpixServer {
    grants: Arc<Grants>,
    limits: ResourceLimits,
    profile_store: Option<svelpix_runtime::SettingsStore>,
    jobs: Arc<JobManager>,
    tool_router: ToolRouter<Self>,
}

fn tool_error(code: ReasonCode, message: impl Into<String>) -> ErrorData {
    ErrorData::invalid_params(
        format!("{}: {}", code.code(), message.into()),
        Some(serde_json::json!({ "reason": code.code() })),
    )
}

impl SvelpixServer {
    /// Build a server from trusted launch configuration.
    pub fn new(config: &McpConfig) -> Result<Self, McpServeError> {
        let mut tool_router = Self::tool_router();
        if config.replacement_store.is_some()
            && let Some(route) = tool_router.map.get_mut("optimize_images")
            && let Some(annotations) = route.attr.annotations.as_mut()
        {
            annotations.destructive_hint = Some(true);
        }
        Ok(Self {
            grants: Arc::new(Grants {
                read_all: config.allow_read_all,
                replacement_store: config.replacement_store.clone(),
                read: canonical_roots(&config.allow_read)?,
                write: canonical_roots(&config.allow_write)?,
            }),
            limits: ResourceLimits::default(),
            profile_store: config.profile_store.clone(),
            jobs: Arc::new(match &config.history {
                Some((path, settings)) => JobManager::with_history(path.clone(), settings.clone()),
                None => JobManager::default(),
            }),
            tool_router,
        })
    }

    /// The user's settings as saved now, so profiles added while the server
    /// runs are seen too.
    fn saved_settings(&self) -> svelpix_runtime::Settings {
        let Some(store) = &self.profile_store else {
            return Default::default();
        };
        let (settings, warning) = store.load();
        if let Some(warning) = warning {
            eprintln!("{warning}");
        }
        settings
    }

    /// The profile of a request, with its name when it is a custom one.
    fn resolve_profile(
        &self,
        selector: &ProfileSelector,
    ) -> Result<(Profile, Option<String>), ErrorData> {
        let name = match selector {
            ProfileSelector::Builtin(id) => return Ok((Profile::from(*id), None)),
            ProfileSelector::Custom(name) => name,
        };
        let settings = self.saved_settings();
        if let Some((_, custom)) = settings.named_profiles().find(|(saved, _)| saved == name) {
            return Ok((Profile::Custom(custom), Some(name.clone())));
        }
        let available: Vec<&str> = Profile::ALL
            .iter()
            .map(|p| p.id())
            .chain(
                settings
                    .named_profiles()
                    .map(|(saved, _)| saved)
                    .filter(|saved| Profile::from_id(saved).is_none()),
            )
            .collect();
        Err(ErrorData::invalid_params(
            format!(
                "unknown profile `{name}`; available: {}",
                available.join(", ")
            ),
            None,
        ))
    }

    fn authorize_input(&self, path: &str, replacing: bool) -> Result<PathBuf, ErrorData> {
        let denied = || tool_error(ReasonCode::PathNotAllowed, "path not found or not allowed");
        if path.trim().is_empty() || (!self.grants.read_all && self.grants.read.is_empty()) {
            return Err(denied());
        }
        let raw = Path::new(path);
        let joined = if let Some(first) = self.grants.read.first().filter(|_| !raw.is_absolute()) {
            first.join(raw)
        } else {
            raw.to_path_buf()
        };
        if replacing {
            let meta = std::fs::symlink_metadata(&joined).map_err(|_| denied())?;
            if meta.is_symlink() {
                return Err(denied());
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return Err(denied());
                }
            }
        }
        let real = std::fs::canonicalize(&joined).map_err(|_| denied())?;
        if !real.is_file() && !real.is_dir() {
            return Err(denied());
        }
        if !self.grants.read_all && !self.grants.read.iter().any(|root| real.starts_with(root)) {
            return Err(denied());
        }
        Ok(real)
    }

    /// Resolve an output folder inside an allowed write root. The folder may
    /// not exist yet: its deepest existing ancestor is canonicalized and the
    /// remaining components must be plain names.
    fn authorize_output(&self, path: &str) -> Result<PathBuf, ErrorData> {
        let Some(first_root) = self.grants.write.first() else {
            return Err(tool_error(
                ReasonCode::PathNotAllowed,
                "no write roots configured; launch with --allow-write <dir>",
            ));
        };
        let raw = Path::new(path);
        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            first_root.join(raw)
        };
        let denied = || tool_error(ReasonCode::PathNotAllowed, "output folder not allowed");
        let mut existing = joined.as_path();
        let mut tail = Vec::new();
        let base = loop {
            match std::fs::canonicalize(existing) {
                Ok(c) => break c,
                Err(_) => {
                    let name = existing.file_name().ok_or_else(denied)?;
                    tail.push(name.to_os_string());
                    existing = existing.parent().ok_or_else(denied)?;
                }
            }
        };
        let mut resolved = base;
        for name in tail.iter().rev() {
            if !matches!(
                Path::new(name).components().next(),
                Some(Component::Normal(_))
            ) {
                return Err(denied());
            }
            resolved.push(name);
        }
        if !self
            .grants
            .write
            .iter()
            .any(|root| resolved.starts_with(root))
        {
            return Err(denied());
        }
        if resolved.exists() && !resolved.is_dir() {
            return Err(tool_error(
                ReasonCode::PathNotAllowed,
                "output path is not a folder",
            ));
        }
        Ok(resolved)
    }

    fn authorize_inputs(
        &self,
        paths: &[String],
        replacing: bool,
    ) -> Result<Vec<PathBuf>, ErrorData> {
        if paths.is_empty() || paths.len() > MAX_PATHS_PER_REQUEST {
            return Err(ErrorData::invalid_params(
                format!("paths must contain 1 to {MAX_PATHS_PER_REQUEST} entries"),
                None,
            ));
        }
        paths
            .iter()
            .map(|p| self.authorize_input(p, replacing))
            .collect()
    }

    /// Originals of earlier copies follow the same grants as named inputs.
    fn original_roots(&self) -> Option<Vec<PathBuf>> {
        (!self.grants.read_all).then(|| self.grants.read.clone())
    }

    async fn submit(
        &self,
        spec: JobSpec,
        wait_seconds: u32,
        idempotency: Option<(String, String)>,
        progress: Option<(Peer<RoleServer>, ProgressToken)>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        if wait_seconds > MAX_WAIT_SECONDS {
            return Err(ErrorData::invalid_params(
                format!("wait_seconds must be 0 to {MAX_WAIT_SECONDS}"),
                None,
            ));
        }
        let job = self.jobs.submit(spec, idempotency).map_err(|e| match e {
            SubmitError::TooManyActiveJobs => tool_error(
                ReasonCode::ResourceLimit,
                format!("at most {} jobs may run at once", jobs::MAX_ACTIVE_JOBS),
            ),
            SubmitError::IdempotencyConflict => ErrorData::invalid_params(
                "idempotency_key was already used for a different request",
                None,
            ),
            SubmitError::Spawn(e) => ErrorData::internal_error(e, None),
        })?;
        let timeout = Duration::from_secs(u64::from(wait_seconds));
        match progress {
            None => JobManager::wait(&job, timeout).await,
            Some((peer, token)) => {
                // Actual processed/discovered counts; `total` is omitted while
                // discovery may still find more files.
                let deadline = std::time::Instant::now() + timeout;
                let mut last = None;
                while std::time::Instant::now() < deadline {
                    let (state, done, found) = job.progress();
                    let completed = state == jobs::JobState::Completed;
                    if completed || last != Some((done, found)) {
                        last = Some((done, found));
                        let mut p = ProgressNotificationParam::new(token.clone(), done as f64)
                            .with_message(format!("{done} of {found} files processed"));
                        if completed {
                            p = p.with_total(found as f64);
                        }
                        // A client that stopped listening does not stop the job.
                        let _ = peer.notify_progress(p).await;
                    }
                    if state.is_terminal() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
        Ok(Json(job.status()))
    }

    fn job(&self, id: &str) -> Result<Arc<jobs::Job>, ErrorData> {
        // Unknown and foreign IDs are indistinguishable.
        self.jobs
            .get(id)
            .ok_or_else(|| ErrorData::invalid_params("unknown job_id", None))
    }

    /// Cancel running jobs and wait for them (called when the client leaves).
    pub fn shutdown(&self) {
        self.jobs.shutdown();
    }

    /// Resolve `path` and require it to be inside an allowed read root.
    fn authorize_read(&self, path: &str) -> Result<PathBuf, ErrorData> {
        let real = self.authorize_input(path, false)?;
        if !real.is_file() {
            return Err(tool_error(ReasonCode::PathNotAllowed, "not a regular file"));
        }
        Ok(real)
    }
}

fn inspect_file(path: &Path, limits: ResourceLimits) -> Result<InspectResponse, ErrorData> {
    let len = std::fs::metadata(path)
        .map_err(|e| tool_error(ReasonCode::ReadFailed, e.to_string()))?
        .len();
    if len > limits.max_file_bytes {
        return Err(tool_error(ReasonCode::ResourceLimit, "file too large"));
    }
    let data =
        std::fs::read(path).map_err(|e| tool_error(ReasonCode::ReadFailed, e.to_string()))?;
    let i = inspect(&data, &limits);
    let jpeg = i.jpeg.as_ref();
    let dimensions = i
        .dimensions
        .or_else(|| jpeg.map(|d| (u32::from(d.width), u32::from(d.height))));
    Ok(InspectResponse {
        schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
        format: i.format.id().into(),
        file_bytes: i.file_bytes,
        width: dimensions.map(|(w, _)| w),
        height: dimensions.map(|(_, h)| h),
        components: jpeg.map(|d| d.components),
        coding: jpeg.map(|d| format!("{:?}", d.coding).to_ascii_lowercase()),
        estimated_quality: jpeg.and_then(|d| d.estimated_quality).map(|e| e.quality),
        standard_quant_tables: jpeg.and_then(|d| d.estimated_quality).map(|e| e.exact),
        hdr_detected: i.hdr_detected,
        motion_detected: i.motion_detected,
        optimizable: i.capability.optimize_same_format,
        reason: i.capability.reason.map(|r| r.code().to_owned()),
        detail: i.capability.detail.clone(),
        metadata: jpeg.map(|d| MetadataPresence {
            exif: d.signals.exif,
            xmp: d.signals.xmp,
            icc_profile: d.signals.icc_segments > 0,
            iptc: d.signals.iptc,
            orientation: d.signals.orientation,
        }),
    })
}

/// Tool names (stable contract).
pub const TOOL_NAMES: [&str; 9] = [
    "get_capabilities",
    "inspect_image",
    "validate_image",
    "plan_optimization",
    "optimize_images",
    "export_images",
    "get_job_status",
    "get_job_results",
    "cancel_job",
];

#[tool_router(router = tool_router)]
impl SvelpixServer {
    /// Report supported formats, operations, profiles and limits.
    #[tool(
        name = "get_capabilities",
        description = "Report supported image formats, operations, optimization profiles and limits. Read-only; returns no file paths.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn get_capabilities(&self) -> Result<Json<CapabilitiesResponse>, ErrorData> {
        let engine = svelpix_core::EngineInfo::current();
        Ok(Json(CapabilitiesResponse {
            schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
            server: identity().slug.clone(),
            engine_version: engine.engine_version.into(),
            encoder: engine.encoder.into(),
            decoder: engine.decoder.into(),
            metric: engine.metric.into(),
            metric_version: engine.metric_version.into(),
            formats: ImageFormat::SWITCHABLE
                .into_iter()
                .map(|format| {
                    let supported = format.supports_optimization();
                    let jpeg = format == ImageFormat::Jpeg;
                    FormatCapability {
                        format: format.id().into(),
                        can_disable: true,
                        inspect: format.supports_inspection(),
                        optimize_same_format: supported,
                        hdr_gain_map: if jpeg { "ultra_hdr_v1" } else { "unsupported" }.into(),
                        motion_photo: if jpeg {
                            "motion_photo_v1"
                        } else {
                            "unsupported"
                        }
                        .into(),
                        lossless: supported
                            && !matches!(format, ImageFormat::Avif | ImageFormat::Heif),
                    }
                })
                .collect(),
            exports: ExportFormat::ALL
                .iter()
                .map(|f| ExportCapability {
                    format: f.id().into(),
                    supported: f.supported(),
                    lossless: f.supports_lossless(),
                    alpha: f.supports_alpha(),
                    hdr: false,
                    motion: false,
                    presets: if f.supported() {
                        ExportPreset::ALL
                            .iter()
                            .map(|p| p.id().to_owned())
                            .collect()
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
            profiles: Profile::ALL
                .iter()
                .map(|p| profile_info(p.id(), *p))
                .collect(),
            custom_profiles: self
                .saved_settings()
                .named_profiles()
                .filter(|(name, _)| Profile::from_id(name).is_none())
                .map(|(name, custom)| profile_info(name, Profile::Custom(custom)))
                .collect(),
            tools: TOOL_NAMES.iter().map(|t| (*t).to_owned()).collect(),
            allow_read_all: self.grants.read_all,
            allow_replace: self.grants.replacement_store.is_some(),
            write_tools_enabled: !self.grants.write.is_empty()
                || self.grants.replacement_store.is_some(),
            max_paths_per_request: MAX_PATHS_PER_REQUEST,
            max_files_per_job: jobs::MAX_FILES_PER_JOB,
            max_active_jobs: jobs::MAX_ACTIVE_JOBS,
            allowed_read_roots: self.grants.read.len(),
            allowed_write_roots: self.grants.write.len(),
            max_file_bytes: self.limits.max_file_bytes,
            max_pixels: self.limits.max_pixels,
        }))
    }

    /// Inspect one image inside an allowed read root.
    #[tool(
        name = "inspect_image",
        description = "Read-only inspection of one image inside an allowed read root: format, dimensions, HDR gain-map and motion-photo detection, metadata presence and whether it can be optimized (with a stable reason code if not). Never returns metadata values or image bytes.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn inspect_image(
        &self,
        Parameters(req): Parameters<InspectRequest>,
    ) -> Result<Json<InspectResponse>, ErrorData> {
        let path = self.authorize_read(&req.path)?;
        let limits = self.limits;
        tokio::task::spawn_blocking(move || inspect_file(&path, limits))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            .map(Json)
    }

    /// Dry run: measure real candidates in memory, write nothing.
    #[tool(
        name = "plan_optimization",
        description = "Dry run over files or folders inside allowed read roots: runs the real candidate search in memory and reports per-file outcomes (status would_optimize/skipped) with measured sizes and scores. Writes nothing. Returns a job; poll get_job_status / get_job_results if it is still running.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn plan_optimization(
        &self,
        params: Parameters<PlanRequest>,
        context: RequestContext<RoleServer>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        self.plan_with(params, progress(&context)).await
    }

    async fn plan_with(
        &self,
        Parameters(req): Parameters<PlanRequest>,
        progress: Option<(Peer<RoleServer>, ProgressToken)>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        let (profile, custom_profile) = self.resolve_profile(&req.profile)?;
        let roots = self.authorize_inputs(&req.paths, false)?;
        let spec = JobSpec {
            replacement_store: None,
            roots,
            original_roots: self.original_roots(),
            formats: enabled_formats(&req.disabled_formats),
            codecs: codec_options(req.png_level, req.avif_speed, req.jxl_effort)?,
            recursive: req.recursive,
            omit_comment: false,
            strip_location: false,
            strip_metadata: req.strip_metadata,
            discard_hdr: req.discard_hdr,
            reoptimize_copies: false,
            name_pattern: None,
            output_dir: None,
            profile,
            custom_profile,
            dry_run: true,
            operation: Operation::Optimize,
        };
        self.submit(spec, req.wait_seconds, None, progress).await
    }

    /// Optimize copies or explicitly request authorized replacement.
    #[tool(
        name = "optimize_images",
        description = "Optimize authorized images or folders. Supply output_dir within a write root for separate copies. Only when get_capabilities allows replacement and the user explicitly requests it, set replace_originals=true and omit output_dir to replace eligible originals with verified backups. Returns a job.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn optimize_images(
        &self,
        params: Parameters<OptimizeRequest>,
        context: RequestContext<RoleServer>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        self.optimize_with(params, progress(&context)).await
    }

    async fn optimize_with(
        &self,
        Parameters(req): Parameters<OptimizeRequest>,
        progress: Option<(Peer<RoleServer>, ProgressToken)>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        let idempotency = match &req.idempotency_key {
            None => None,
            Some(k) if k.is_empty() || k.chars().count() > 128 => {
                return Err(ErrorData::invalid_params(
                    "idempotency_key must be 1 to 128 characters",
                    None,
                ));
            }
            Some(k) => Some((
                k.clone(),
                serde_json::to_string(&req)
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?,
            )),
        };
        check_max_bytes(req.max_bytes)?;
        check_name_pattern(req.name_pattern.as_deref())?;
        if req.replace_originals && (req.max_bytes.is_some() || req.name_pattern.is_some()) {
            return Err(ErrorData::invalid_params(
                "max_bytes and name_pattern apply to copies, not to replaced originals",
                None,
            ));
        }
        let (output_dir, replacement_store) = if req.replace_originals {
            let store = self.grants.replacement_store.clone().ok_or_else(|| {
                tool_error(
                    ReasonCode::PathNotAllowed,
                    "replacement requires --allow-replace",
                )
            })?;
            if !req.output_dir.is_empty() {
                return Err(ErrorData::invalid_params(
                    "omit output_dir when replacing originals",
                    None,
                ));
            }
            (None, Some(store))
        } else {
            if req.output_dir.trim().is_empty() {
                return Err(ErrorData::invalid_params(
                    "output_dir is required for copies",
                    None,
                ));
            }
            (Some(self.authorize_output(&req.output_dir)?), None)
        };
        let roots = self.authorize_inputs(&req.paths, req.replace_originals)?;
        let (profile, custom_profile) = self.resolve_profile(&req.profile)?;
        let operation = req.max_bytes.map_or(Operation::Optimize, |limit| {
            let target = profile.min_ssimulacra2().unwrap_or(95.0);
            Operation::Export(ExportOptions::optimize_to_fit(target, limit))
        });
        let spec = JobSpec {
            replacement_store,
            roots,
            original_roots: self.original_roots(),
            formats: enabled_formats(&req.disabled_formats),
            codecs: codec_options(req.png_level, req.avif_speed, req.jxl_effort)?,
            recursive: req.recursive,
            omit_comment: !req.optimization_comment,
            strip_location: req.strip_location,
            strip_metadata: req.strip_metadata,
            discard_hdr: req.discard_hdr,
            reoptimize_copies: req.reoptimize_copies,
            name_pattern: req.name_pattern,
            output_dir,
            profile,
            custom_profile,
            dry_run: false,
            operation,
        };
        self.submit(spec, req.wait_seconds, idempotency, progress)
            .await
    }

    /// Compare a candidate with its original (read-only).
    #[tool(
        name = "validate_image",
        description = "Read-only, independent comparison of a candidate image with its original under a profile: container, byte-exact metadata, full-resolution decode, SSIMULACRA2 (global and regional), HDR gain map and Motion Photo video integrity, and minimum savings. Both paths must be inside allowed read roots. Returns per-check results; checks that could not run are 'not_evaluated', never passed.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn validate_image(
        &self,
        Parameters(req): Parameters<ValidateRequest>,
    ) -> Result<Json<ValidateResponse>, ErrorData> {
        let original = self.authorize_read(&req.original)?;
        let candidate = self.authorize_read(&req.candidate)?;
        let policy = OptimizationPolicy {
            formats: enabled_formats(&req.disabled_formats),
            strip_metadata: req.strip_metadata,
            profile: self.resolve_profile(&req.profile)?.0,
            limits: self.limits,
            ..Default::default()
        };
        let max = self.limits.max_file_bytes;
        tokio::task::spawn_blocking(move || -> Result<ValidateResponse, ErrorData> {
            let read = |p: &Path| -> Result<Vec<u8>, ErrorData> {
                let len = std::fs::metadata(p)
                    .map_err(|e| tool_error(ReasonCode::ReadFailed, e.to_string()))?
                    .len();
                if len > max {
                    return Err(tool_error(ReasonCode::ResourceLimit, "file too large"));
                }
                std::fs::read(p).map_err(|e| tool_error(ReasonCode::ReadFailed, e.to_string()))
            };
            let (a, b) = (read(&original)?, read(&candidate)?);
            let v = svelpix_core::validate(&a, &b, &policy);
            let engine = svelpix_core::EngineInfo::current();
            Ok(ValidateResponse {
                schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
                passed: v.passed,
                reason: v.reason.map(|r| r.code().to_owned()),
                profile: v.profile.into(),
                original_bytes: v.original_bytes,
                candidate_bytes: v.candidate_bytes,
                saved_bytes: v.saved_bytes,
                score: v.score,
                threshold: v.threshold,
                worst_region_score: v.worst_region_score,
                hdr_score: v.hdr_score,
                pixel_exact: v.pixel_exact,
                hdr_detected: v.original.hdr_detected,
                motion_detected: v.original.motion_detected,
                metric: engine.metric.into(),
                metric_version: engine.metric_version.into(),
                secondary_metric: v.secondary_metric.map(|m| McpSecondaryMetric {
                    id: m.id.into(),
                    version: m.version.into(),
                    value: m.value,
                }),
                checks: v.report.checks.iter().map(jobs::McpCheck::from).collect(),
            })
        })
        .await
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
        .map(Json)
    }

    /// Explicit resized or converted copies into a write root.
    #[tool(
        name = "export_images",
        description = "Write resized or converted copies of authorized files into output_dir inside a write root. Requires confirm_transform=true. Conversion targets are jpeg, png, webp, avif, jxl, gif, tiff, bmp and heic when the system codec is available. Set convert=true to convert to JPEG. Lossless output is available for PNG, WebP, JPEG XL, TIFF and BMP. Conversion keeps the original size unless resize rules or a preset set limits. Originals are preserved. Conversions can replace transparency with a background colour and drop unrecognised data. HDR Motion Photos are refused for conversion, and HDR gain maps too unless discard_hdr is set. Returns a job.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn export_images(
        &self,
        params: Parameters<ExportRequest>,
        context: RequestContext<RoleServer>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        self.export_with(params, progress(&context)).await
    }

    async fn export_with(
        &self,
        Parameters(req): Parameters<ExportRequest>,
        progress: Option<(Peer<RoleServer>, ProgressToken)>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        if !req.confirm_transform {
            return Err(ErrorData::invalid_params(
                "confirm_transform must be true for resize or conversion",
                None,
            ));
        }
        let format = match req.format {
            ExportFormatId::Jpeg => ExportFormat::Jpeg,
            ExportFormatId::Png => ExportFormat::Png,
            ExportFormatId::Avif => ExportFormat::Avif,
            ExportFormatId::Jxl => ExportFormat::Jxl,
            ExportFormatId::Webp => ExportFormat::Webp,
            ExportFormatId::Heic => ExportFormat::Heic,
            ExportFormatId::Gif => ExportFormat::Gif,
            ExportFormatId::Tiff => ExportFormat::Tiff,
            ExportFormatId::Bmp => ExportFormat::Bmp,
            ExportFormatId::Ico => ExportFormat::Ico,
            ExportFormatId::Icns => ExportFormat::Icns,
            ExportFormatId::Auto => ExportFormat::Auto,
        };
        if !format.supported() {
            return Err(tool_error(
                ReasonCode::UnsupportedOperation,
                format!("export to {} is not available in this build", format.id()),
            ));
        }
        let convert = req.convert || format != ExportFormat::Jpeg || req.lossless;
        let preset = match req.preset.unwrap_or(if convert {
            ExportPresetId::OriginalSize
        } else {
            ExportPresetId::Web
        }) {
            ExportPresetId::Web => ExportPreset::Web,
            ExportPresetId::Email => ExportPreset::Email,
            ExportPresetId::OriginalSize => ExportPreset::OriginalSize,
            ExportPresetId::Custom => ExportPreset::Custom,
        };
        let defaults = preset.options();
        let mut rules = match req.resize.as_deref() {
            None => svelpix_core::ResizeRules::default(),
            Some(id) => svelpix_core::resize_preset(id).ok_or_else(|| {
                ErrorData::invalid_params(format!("unknown resize rules `{id}`"), None)
            })?,
        };
        rules.long_edge = req.long_edge.unwrap_or(rules.long_edge);
        rules.max_megapixels = req.max_megapixels.unwrap_or(rules.max_megapixels);
        if let Some(text) = req.aspect.as_deref() {
            rules.aspect = Some(svelpix_core::AspectRatio::parse(text).ok_or_else(|| {
                ErrorData::invalid_params("aspect must be W:H with positive terms", None)
            })?);
        }
        rules.fixed_orientation |= req.fixed_orientation;
        let (box_w, box_h) = if req.resize.is_some() {
            (0, 0)
        } else {
            (defaults.max_width, defaults.max_height)
        };
        if !convert && (req.background.is_some() || req.drop_unknown_metadata) {
            return Err(ErrorData::invalid_params(
                "background and drop_unknown_metadata apply to conversions: set format or convert=true",
                None,
            ));
        }
        let background = req
            .background
            .as_deref()
            .map(|text| {
                svelpix_core::parse_colour(text).ok_or_else(|| {
                    ErrorData::invalid_params("background must be a colour written #RRGGBB", None)
                })
            })
            .transpose()?;
        let options = ExportOptions {
            preset,
            format,
            max_width: req.max_width.unwrap_or(box_w),
            max_height: req.max_height.unwrap_or(box_h),
            min_score: req.min_score.unwrap_or(defaults.min_score),
            rules,
            optimize_fallback: false,
            convert,
            lossless: req.lossless,
            background,
            drop_unknown_metadata: req.drop_unknown_metadata,
            always_convert: false,
            require_smaller: false,
            max_bytes: req.max_bytes,
            custom: None,
        };
        check_max_bytes(req.max_bytes)?;
        check_name_pattern(req.name_pattern.as_deref())?;
        if !options.is_valid() {
            return Err(ErrorData::invalid_params(
                "min_score must be 50 to 100 and max_megapixels 0 or more",
                None,
            ));
        }
        if req.output_dir.trim().is_empty() {
            return Err(ErrorData::invalid_params("output_dir is required", None));
        }
        let output_dir = self.authorize_output(&req.output_dir)?;
        let roots = self.authorize_inputs(&req.paths, false)?;
        let spec = JobSpec {
            replacement_store: None,
            roots,
            original_roots: self.original_roots(),
            formats: enabled_formats(&req.disabled_formats),
            codecs: Default::default(),
            recursive: req.recursive,
            omit_comment: false,
            strip_location: req.strip_location,
            strip_metadata: req.strip_metadata,
            discard_hdr: req.discard_hdr,
            reoptimize_copies: false,
            name_pattern: req.name_pattern,
            output_dir: Some(output_dir),
            profile: Profile::Balanced,
            custom_profile: None,
            dry_run: req.dry_run,
            operation: Operation::Export(options),
        };
        self.submit(spec, req.wait_seconds, None, progress).await
    }

    #[tool(
        name = "get_job_status",
        description = "Lifecycle state and totals of a job started in this session.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn get_job_status(
        &self,
        Parameters(req): Parameters<JobRef>,
    ) -> Result<Json<JobStatus>, ErrorData> {
        Ok(Json(self.job(&req.job_id)?.status()))
    }

    #[tool(
        name = "get_job_results",
        description = "Page through per-file results of a job (completion order). Includes stable reason codes, validation checks, sizes and output paths inside allowed roots.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn get_job_results(
        &self,
        Parameters(req): Parameters<ResultsRequest>,
    ) -> Result<Json<ResultsPage>, ErrorData> {
        let job = self.job(&req.job_id)?;
        job.results_page(req.cursor.as_deref(), req.limit.unwrap_or(DEFAULT_PAGE))
            .map(Json)
            .map_err(|e| ErrorData::invalid_params(e, None))
    }

    #[tool(
        name = "cancel_job",
        description = "Request cancellation of a running job. Files in progress stop at a safe point; outputs already written are kept. Returns 'cancelling' until the job has stopped.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn cancel_job(
        &self,
        Parameters(req): Parameters<JobRef>,
    ) -> Result<Json<CancelResponse>, ErrorData> {
        let job = self.job(&req.job_id)?;
        let state = job.request_cancel();
        Ok(Json(CancelResponse {
            schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
            job_id: req.job_id,
            state,
        }))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for SvelpixServer {
    fn get_info(&self) -> ServerConfig {
        let id = identity();
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new(id.slug.clone(), svelpix_core::identity::ENGINE_VERSION)
                    .with_title(id.display_name.clone()),
            )
            .with_instructions(format!(
                "{} local image optimizer and converter. Check get_capabilities for server permissions. Use plan_optimization for a dry run. Prefer separate copies. Only request replacement when explicitly authorized by the user.",
                id.display_name
            ))
    }
}

/// Run the server on stdin/stdout until the client disconnects.
pub fn serve_stdio_blocking(config: &McpConfig) -> Result<(), McpServeError> {
    let server = SvelpixServer::new(config)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| McpServeError::Runtime(e.to_string()))?;
    let handle = server.clone();
    let result = runtime.block_on(async move {
        let service = server
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| McpServeError::Runtime(e.to_string()))?;
        service
            .waiting()
            .await
            .map_err(|e| McpServeError::Runtime(e.to_string()))?;
        Ok(())
    });
    // The client is gone: stop accepting work and cancel running jobs. Only
    // complete, verified outputs exist; nothing is resumed later.
    handle.shutdown();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_name_every_format() {
        for format in ImageFormat::SWITCHABLE {
            let id: OptionalFormat = serde_json::from_value(format.id().into())
                .unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert!(!enabled_formats(&[id]).enabled(format), "{format:?}");
        }
        for format in ExportFormat::ALL {
            let id: ExportFormatId = serde_json::from_value(format.id().into())
                .unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!(serde_json::to_value(id).expect("id"), format.id());
        }
    }

    impl SvelpixServer {
        async fn optimize_t(
            &self,
            p: Parameters<OptimizeRequest>,
        ) -> Result<Json<JobStatus>, ErrorData> {
            self.optimize_with(p, None).await
        }

        async fn plan_t(&self, p: Parameters<PlanRequest>) -> Result<Json<JobStatus>, ErrorData> {
            self.plan_with(p, None).await
        }

        async fn export_t(
            &self,
            p: Parameters<ExportRequest>,
        ) -> Result<Json<JobStatus>, ErrorData> {
            self.export_with(p, None).await
        }
    }

    fn denied<T>(r: Result<T, ErrorData>) -> ErrorData {
        match r {
            Ok(_) => panic!("expected the request to be denied"),
            Err(e) => e,
        }
    }

    fn server_with_root(root: &Path) -> SvelpixServer {
        SvelpixServer::new(&McpConfig {
            history: None,
            allow_read: vec![root.to_path_buf()],
            allow_write: vec![],
            ..Default::default()
        })
        .expect("server")
    }

    #[tokio::test]
    async fn denies_without_grants_and_outside_roots() {
        let dir = tempfile::tempdir().expect("tmp");
        let allowed = dir.path().join("allowed");
        std::fs::create_dir_all(&allowed).expect("mkdir");
        let secret = dir.path().join("secret.jpg");
        std::fs::write(&secret, b"\xFF\xD8\xFF").expect("w");

        let none = SvelpixServer::new(&McpConfig::default()).expect("server");
        let err = denied(
            none.inspect_image(Parameters(InspectRequest {
                path: secret.display().to_string(),
            }))
            .await,
        );
        assert!(err.message.contains("PATH_NOT_ALLOWED"));

        let s = server_with_root(&allowed);
        for p in [
            secret.display().to_string(),
            "../secret.jpg".into(),
            "missing.jpg".into(),
        ] {
            let err = denied(
                s.inspect_image(Parameters(InspectRequest { path: p.clone() }))
                    .await,
            );
            assert!(
                err.message.contains("PATH_NOT_ALLOWED"),
                "{p}: {}",
                err.message
            );
        }
    }

    #[tokio::test]
    async fn inspects_allowed_file_without_metadata_values() {
        let dir = tempfile::tempdir().expect("tmp");
        let img = svelpix_codecs::synthetic::photo_like(64, 48);
        let bytes = svelpix_codecs::encode_jpeg(
            &img,
            &svelpix_codecs::JpegEncodeParams {
                quality: 90,
                sampling: svelpix_codecs::ChromaSampling { h: 2, v: 2 },
                tables: svelpix_codecs::QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("enc");
        std::fs::write(dir.path().join("a.jpg"), bytes).expect("w");
        let s = server_with_root(dir.path());
        let Json(r) = s
            .inspect_image(Parameters(InspectRequest {
                path: "a.jpg".into(),
            }))
            .await
            .expect("ok");
        assert_eq!(r.format, "jpeg");
        assert_eq!((r.width, r.height), (Some(64), Some(48)));
        assert!(r.optimizable);
        assert!(!r.hdr_detected);
    }

    fn write_jpeg(path: &Path, quality: u8) {
        let img = svelpix_codecs::synthetic::photo_like(256, 192);
        let bytes = svelpix_codecs::encode_jpeg(
            &img,
            &svelpix_codecs::JpegEncodeParams {
                quality,
                sampling: svelpix_codecs::ChromaSampling { h: 2, v: 2 },
                tables: svelpix_codecs::QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("enc");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, bytes).expect("w");
    }

    fn rw_server(read: &Path, write: &Path) -> SvelpixServer {
        SvelpixServer::new(&McpConfig {
            history: None,
            allow_read: vec![read.to_path_buf()],
            allow_write: vec![write.to_path_buf()],
            ..Default::default()
        })
        .expect("server")
    }

    fn optimize_req(paths: &[&str], output_dir: &str) -> OptimizeRequest {
        OptimizeRequest {
            disabled_formats: Vec::new(),
            png_level: None,
            avif_speed: None,
            jxl_effort: None,
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            output_dir: output_dir.into(),
            replace_originals: false,
            recursive: true,
            profile: ProfileId::Balanced.into(),
            strip_metadata: false,
            discard_hdr: false,
            optimization_comment: true,
            max_bytes: None,
            strip_location: false,
            reoptimize_copies: false,
            name_pattern: None,
            wait_seconds: MAX_WAIT_SECONDS,
            idempotency_key: None,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn copies_take_a_size_limit_and_a_name_pattern() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("a.jpg"), 98);
        let size = std::fs::metadata(input.join("a.jpg")).expect("meta").len();
        let s = rw_server(&input, &out);
        let limit = size / 5;
        let fit = |name: &str| OptimizeRequest {
            max_bytes: Some(limit),
            name_pattern: Some(name.into()),
            strip_location: true,
            ..optimize_req(&["a.jpg"], "fit")
        };
        for bad in ["", "../{name}", "{name}{unknown}"] {
            assert!(s.optimize_t(Parameters(fit(bad))).await.is_err(), "{bad}");
        }
        let mut zero = fit("{name}");
        zero.max_bytes = Some(0);
        assert!(s.optimize_t(Parameters(zero)).await.is_err());
        let Json(status) = s
            .optimize_t(Parameters(fit("-small")))
            .await
            .expect("optimize");
        assert_eq!(status.summary.optimized, 1, "{status:?}");
        let copy = std::fs::metadata(out.join("fit/a-small.jpg")).expect("copy");
        assert!(copy.len() <= limit);

        let mut export = export_req(&["a.jpg"], "web");
        export.name_pattern = Some("{name}-{size}".into());
        export.max_bytes = Some(limit);
        let Json(status) = s.export_t(Parameters(export)).await.expect("export");
        assert_eq!(status.summary.exported, 1, "{status:?}");
        assert!(out.join("web/a-128x96.jpg").is_file());
        let mut tiny = export_req(&["a.jpg"], "web");
        tiny.max_bytes = Some(50);
        let Json(status) = s.export_t(Parameters(tiny)).await.expect("export");
        assert_eq!(status.summary.skipped, 1, "{status:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn read_all_and_replacement_are_independent_grants() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let file = input.join("photo.jpg");
        write_jpeg(&file, 100);
        let original = std::fs::read(&file).expect("original");
        let path = file.to_str().expect("path");
        let reader = SvelpixServer::new(&McpConfig {
            allow_read_all: true,
            ..Default::default()
        })
        .expect("reader");
        assert!(reader.authorize_read(path).is_ok());
        let Json(caps) = reader.get_capabilities().await.expect("caps");
        assert!(caps.allow_read_all && !caps.allow_replace && !caps.write_tools_enabled);
        let request = |path: &str, output: &str| {
            Parameters(OptimizeRequest {
                replace_originals: true,
                ..optimize_req(&[path], output)
            })
        };
        denied(reader.optimize_t(request(path, "")).await);
        let store = svelpix_runtime::SettingsStore::at(dir.path().join("cfg/settings.toml"));
        let server = SvelpixServer::new(&McpConfig {
            allow_read: vec![input],
            replacement_store: Some(store.clone()),
            ..Default::default()
        })
        .expect("server");
        let outside = dir.path().join("outside.jpg");
        write_jpeg(&outside, 100);
        denied(
            server
                .optimize_t(request(outside.to_str().expect("path"), ""))
                .await,
        );
        denied(server.optimize_t(request(path, "out")).await);
        denied(
            server
                .optimize_t(Parameters(optimize_req(&[path], "")))
                .await,
        );
        assert_eq!(std::fs::read(&file).expect("unchanged"), original);
        let Json(job) = server.optimize_t(request(path, "")).await.expect("replace");
        assert_eq!(job.summary.optimized, 1, "{job:?}");
        let Json(page) = server
            .get_job_results(Parameters(ResultsRequest {
                job_id: job.job_id,
                cursor: None,
                limit: None,
            }))
            .await
            .expect("result");
        assert!(page.results[0].replaced_original);
        let optimized = std::fs::read(&file).expect("result");
        assert!(optimized.len() < original.len());
        let stamp = format!(
            "Optimized by {} {} | profile=balanced",
            svelpix_core::identity().display_name,
            svelpix_core::identity::ENGINE_VERSION
        );
        assert!(
            optimized
                .windows(stamp.len())
                .any(|s| s == stamp.as_bytes())
        );
        assert!(
            std::fs::read_dir(store.backup_dir())
                .expect("backups")
                .flatten()
                .any(|entry| std::fs::read(entry.path().join("photo.jpg"))
                    .is_ok_and(|data| data == original))
        );
    }

    #[tokio::test]
    async fn optimize_requires_write_grant_and_contained_output() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("a.jpg"), 100);

        let read_only = server_with_root(&input);
        let err = denied(
            read_only
                .optimize_t(Parameters(optimize_req(&["a.jpg"], "x")))
                .await,
        );
        assert!(err.message.contains("PATH_NOT_ALLOWED"), "{}", err.message);

        let s = rw_server(&input, &out);
        let outside = dir.path().join("elsewhere").display().to_string();
        let file_as_dir = input.join("a.jpg").display().to_string();
        for bad in [
            "../escape",
            "new/../../escape",
            outside.as_str(),
            file_as_dir.as_str(),
        ] {
            let err = denied(
                s.optimize_t(Parameters(optimize_req(&["a.jpg"], bad)))
                    .await,
            );
            assert!(
                err.message.contains("PATH_NOT_ALLOWED"),
                "{bad}: {}",
                err.message
            );
        }
        // Too many inputs is an argument error.
        let many: Vec<&str> = std::iter::repeat_n("a.jpg", MAX_PATHS_PER_REQUEST + 1).collect();
        assert!(
            s.optimize_t(Parameters(optimize_req(&many, "x")))
                .await
                .is_err()
        );
        // Nothing was written anywhere.
        assert_eq!(std::fs::read_dir(&out).expect("ls").count(), 0);
        assert!(!dir.path().join("escape").exists() && !dir.path().join("elsewhere").exists());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn optimizes_into_output_and_pages_results() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("trip/a.jpg"), 100);
        write_jpeg(&input.join("trip/sub/b.jpg"), 100);
        let original = std::fs::read(input.join("trip/a.jpg")).expect("read");

        let s = rw_server(&input, &out);
        let Json(status) = s
            .optimize_t(Parameters(optimize_req(&["trip"], "result")))
            .await
            .expect("submit");
        assert_eq!(status.state, JobState::Completed, "{status:?}");
        assert_eq!(status.summary.processed, 2);
        assert_eq!(status.summary.optimized, 2);
        assert!(status.summary.saved_bytes > 0);
        assert!(status.job_id.starts_with("job_") && status.job_id.len() > 20);
        assert_eq!(
            std::fs::read(input.join("trip/a.jpg")).expect("read"),
            original
        );

        // Page size 1: two pages, then no cursor.
        let Json(p1) = s
            .get_job_results(Parameters(ResultsRequest {
                job_id: status.job_id.clone(),
                cursor: None,
                limit: Some(1),
            }))
            .await
            .expect("page 1");
        assert_eq!(p1.results.len(), 1);
        let Json(p2) = s
            .get_job_results(Parameters(ResultsRequest {
                job_id: status.job_id.clone(),
                cursor: p1.next_cursor.clone(),
                limit: Some(1),
            }))
            .await
            .expect("page 2");
        assert_eq!(p2.results.len(), 1);
        assert!(p2.next_cursor.is_none());
        for r in p1.results.iter().chain(&p2.results) {
            assert_eq!(r.status, "optimized");
            assert_eq!(r.validation.as_deref(), Some("passed"));
            let written = PathBuf::from(r.output_path.as_deref().expect("output path"));
            assert!(written.is_file());
            let canon_out = std::fs::canonicalize(&out).expect("canon");
            assert!(
                std::fs::canonicalize(&written)
                    .expect("canon")
                    .starts_with(&canon_out)
            );
        }
        assert!(out.join("result/trip/sub/b.jpg").is_file());

        // Unknown job IDs are rejected.
        assert!(
            s.get_job_status(Parameters(JobRef {
                job_id: "job_nope".into()
            }))
            .await
            .is_err()
        );
        // Cancelling a finished job reports its terminal state.
        let Json(c) = s
            .cancel_job(Parameters(JobRef {
                job_id: status.job_id.clone(),
            }))
            .await
            .expect("cancel");
        assert_eq!(c.state, JobState::Completed);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn idempotency_and_dry_run() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("a.jpg"), 100);
        let s = rw_server(&input, &out);

        let Json(plan) = s
            .plan_t(Parameters(PlanRequest {
                disabled_formats: Vec::new(),
                png_level: None,
                avif_speed: None,
                jxl_effort: None,
                paths: vec!["a.jpg".into()],
                recursive: true,
                profile: ProfileId::Lossless.into(),
                strip_metadata: false,
                discard_hdr: false,
                wait_seconds: MAX_WAIT_SECONDS,
            }))
            .await
            .expect("plan");
        assert_eq!(plan.state, JobState::Completed);
        assert!(plan.dry_run);
        assert_eq!(
            std::fs::read_dir(&out).expect("ls").count(),
            0,
            "dry run wrote files"
        );

        let mut req = optimize_req(&["a.jpg"], "o");
        req.idempotency_key = Some("k1".into());
        let Json(first) = s.optimize_t(Parameters(req)).await.expect("first");
        let mut again = optimize_req(&["a.jpg"], "o");
        again.idempotency_key = Some("k1".into());
        let Json(second) = s.optimize_t(Parameters(again)).await.expect("retry");
        assert_eq!(first.job_id, second.job_id);
        let mut different = optimize_req(&["a.jpg"], "other");
        different.idempotency_key = Some("k1".into());
        assert!(s.optimize_t(Parameters(different)).await.is_err());
        // Only one output exists: the retry did not run the job twice.
        assert_eq!(std::fs::read_dir(out.join("o")).expect("ls").count(), 1);
    }

    #[tokio::test]
    async fn capabilities_contain_no_paths() {
        let dir = tempfile::tempdir().expect("tmp");
        let s = server_with_root(dir.path());
        let Json(c) = s.get_capabilities().await.expect("caps");
        let text = serde_json::to_string(&c).expect("json");
        assert!(!text.contains(&dir.path().display().to_string()));
        assert!(!c.write_tools_enabled);
        assert_eq!(c.allowed_read_roots, 1);
        assert_eq!(
            c.formats.first().map(|format| format.format.as_str()),
            Some("jpeg")
        );
        for format in c.formats {
            assert!(format.can_disable);
            if matches!(format.format.as_str(), "avif" | "bmp") {
                assert!(format.inspect);
                assert!(!format.lossless);
            }
            if format.format == "jxl" {
                assert!(format.inspect);
                assert!(format.lossless);
            }
            // Added formats are switched on by their own modules.
            let added = [ImageFormat::Svg, ImageFormat::Ico, ImageFormat::Icns]
                .into_iter()
                .find(|added| added.id() == format.format);
            let expected = if let Some(added) = added {
                added.supports_optimization()
            } else if format.format == "heif" {
                assert!(format.inspect);
                assert!(!format.lossless);
                svelpix_codecs::lossless::heif::availability().is_ok()
            } else {
                matches!(
                    format.format.as_str(),
                    "jpeg" | "png" | "gif" | "webp" | "tiff" | "avif" | "jxl"
                )
            };
            assert_eq!(format.optimize_same_format, expected);
        }
    }

    #[tokio::test]
    async fn plan_accepts_typed_encoder_options_and_rejects_out_of_range() {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("a.gif"), b"GIF89a").expect("GIF signature");
        let server = server_with_root(dir.path());
        let make_request = |jxl_effort| {
            serde_json::from_value(serde_json::json!({
                "paths": ["a.gif"], "png_level": 6, "avif_speed": 5, "jxl_effort": jxl_effort,
            }))
            .expect("typed request")
        };
        assert!(server.plan_t(Parameters(make_request(10))).await.is_ok());
        assert!(server.plan_t(Parameters(make_request(11))).await.is_err());
    }

    #[tokio::test]
    async fn plan_accepts_typed_format_disables() {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("a.gif"), b"GIF89a").expect("GIF signature");
        std::fs::write(dir.path().join("b.jpg"), b"\xff\xd8\xff").expect("JPEG signature");
        let server = server_with_root(dir.path());
        let request = serde_json::from_value(serde_json::json!({
            "paths": ["a.gif", "b.jpg"],
            "disabled_formats": ["gif", "jpeg"]
        }))
        .expect("typed request");
        let Json(plan) = server.plan_t(Parameters(request)).await.expect("plan");
        let results = server
            .job(&plan.job_id)
            .expect("job")
            .results_page(None, 2)
            .expect("results page");
        assert_eq!(results.results.len(), 2);
        assert!(
            results
                .results
                .iter()
                .all(|result| result.reason.as_deref() == Some("FORMAT_DISABLED"))
        );
    }

    fn export_req(paths: &[&str], output_dir: &str) -> ExportRequest {
        ExportRequest {
            disabled_formats: Vec::new(),
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            output_dir: output_dir.into(),
            confirm_transform: true,
            preset: Some(ExportPresetId::Custom),
            format: ExportFormatId::Jpeg,
            convert: false,
            lossless: false,
            max_width: Some(128),
            max_height: Some(128),
            min_score: Some(70.0),
            resize: None,
            long_edge: None,
            max_megapixels: None,
            aspect: None,
            fixed_orientation: false,
            max_bytes: None,
            strip_location: false,
            strip_metadata: false,
            discard_hdr: false,
            background: None,
            drop_unknown_metadata: false,
            name_pattern: None,
            recursive: true,
            dry_run: false,
            wait_seconds: MAX_WAIT_SECONDS,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn export_requires_confirmation_and_writes_resized_copies() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("a.jpg"), 95);
        let original = std::fs::read(input.join("a.jpg")).expect("read");
        let s = rw_server(&input, &out);

        let mut unconfirmed = export_req(&["a.jpg"], "web");
        unconfirmed.confirm_transform = false;
        assert!(s.export_t(Parameters(unconfirmed)).await.is_err());
        let mut png = export_req(&["a.jpg"], "web");
        png.format = ExportFormatId::Png;
        png.lossless = true;
        let Json(converted) = s.export_t(Parameters(png)).await.expect("convert");
        assert_eq!(converted.summary.exported, 1, "{converted:?}");
        assert!(out.join("web/a.png").is_file());
        let mut bad_score = export_req(&["a.jpg"], "web");
        bad_score.min_score = Some(20.0);
        assert!(s.export_t(Parameters(bad_score)).await.is_err());
        // Output outside the write roots is refused.
        assert!(
            s.export_t(Parameters(export_req(&["a.jpg"], "../escape")))
                .await
                .is_err()
        );

        let Json(status) = s
            .export_t(Parameters(export_req(&["a.jpg"], "web")))
            .await
            .expect("export");
        assert_eq!(status.state, JobState::Completed, "{status:?}");
        assert_eq!(status.summary.exported, 1, "{status:?}");
        let Json(page) = s
            .get_job_results(Parameters(ResultsRequest {
                job_id: status.job_id.clone(),
                cursor: None,
                limit: None,
            }))
            .await
            .expect("results");
        let r = &page.results[0];
        assert_eq!(r.status, "exported");
        let [w, h] = r.export_size.expect("size");
        assert!(w <= 128 && h <= 128 && (w == 128 || h == 128), "{w}x{h}");
        let written = PathBuf::from(r.output_path.as_deref().expect("output"));
        let decoded =
            svelpix_codecs::decode_jpeg(&std::fs::read(&written).expect("read")).expect("decode");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(std::fs::read(input.join("a.jpg")).expect("read"), original);

        // Resize rules: unknown ids and malformed ratios are refused; a
        // square crop with a 96 px long edge gives a 96x96 copy.
        let mut unknown = export_req(&["a.jpg"], "sq");
        unknown.resize = Some("poster".into());
        assert!(s.export_t(Parameters(unknown)).await.is_err());
        let mut bad_aspect = export_req(&["a.jpg"], "sq");
        bad_aspect.aspect = Some("4:0".into());
        assert!(s.export_t(Parameters(bad_aspect)).await.is_err());
        let mut square = export_req(&["a.jpg"], "sq");
        square.resize = Some("square".into());
        square.long_edge = Some(96);
        let Json(status) = s.export_t(Parameters(square)).await.expect("square");
        assert_eq!(status.summary.exported, 1, "{status:?}");
        let Json(page) = s
            .get_job_results(Parameters(ResultsRequest {
                job_id: status.job_id.clone(),
                cursor: None,
                limit: None,
            }))
            .await
            .expect("results");
        assert_eq!(page.results[0].export_size, Some([96, 96]));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn validate_image_compares_within_read_roots() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        write_jpeg(&input.join("a.jpg"), 100);
        write_jpeg(&input.join("b.jpg"), 85);
        let s = server_with_root(&input);
        let req = |original: &str, candidate: &str| {
            Parameters(ValidateRequest {
                disabled_formats: Vec::new(),
                strip_metadata: false,
                original: original.into(),
                candidate: candidate.into(),
                profile: ProfileId::Balanced.into(),
            })
        };
        let Json(same) = s.validate_image(req("a.jpg", "a.jpg")).await.expect("same");
        // Identical bytes save nothing, so the savings check fails.
        assert!(!same.passed);
        assert_eq!(same.reason.as_deref(), Some("INSUFFICIENT_SAVINGS"));
        assert!(same.checks.iter().any(|c| c.status == "passed"));
        let Json(smaller) = s.validate_image(req("a.jpg", "b.jpg")).await.expect("b");
        assert!(smaller.saved_bytes > 0);
        assert!(smaller.score.is_some());
        assert!(smaller.secondary_metric.is_some());
        assert!(s.validate_image(req("a.jpg", "../x.jpg")).await.is_err());
    }

    /// `jpeg` with an APP segment inserted right after SOI.
    fn with_segment(jpeg: &[u8], marker: u8, payload: &[u8]) -> Vec<u8> {
        let length = u16::try_from(payload.len() + 2)
            .expect("small segment")
            .to_be_bytes();
        [&jpeg[..2], &[0xFF, marker], &length, payload, &jpeg[2..]].concat()
    }

    fn with_xmp(jpeg: &[u8], description: &str) -> Vec<u8> {
        let payload = format!(
            "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
             xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description \
             {description}/></rdf:RDF></x:xmpmeta>"
        );
        with_segment(jpeg, 0xE1, payload.as_bytes())
    }

    /// An Ultra HDR photo whose gain map another tool already removed: the
    /// XMP and the two-image index are left. It is refused unless HDR may be
    /// discarded.
    fn stale_hdr(jpeg: &[u8]) -> Vec<u8> {
        let mut mpf = b"MPF\0MM\0\x2A\0\0\0\x08\0\x03".to_vec();
        // Version 0100, two images, their 32 bytes of entries at offset 50.
        mpf.extend_from_slice(b"\xB0\0\0\x07\0\0\0\x040100");
        mpf.extend_from_slice(b"\xB0\x01\0\x04\0\0\0\x01\0\0\0\x02");
        mpf.extend_from_slice(b"\xB0\x02\0\x07\0\0\0\x20\0\0\0\x32");
        mpf.extend_from_slice(&[0; 4 + 32]);
        let indexed = with_segment(jpeg, 0xE2, &mpf);
        with_xmp(
            &indexed,
            "xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\"",
        )
    }

    async fn first_result(server: &SvelpixServer, job: &JobStatus) -> McpFileResult {
        let Json(mut page) = server
            .get_job_results(Parameters(ResultsRequest {
                job_id: job.job_id.clone(),
                cursor: None,
                limit: None,
            }))
            .await
            .expect("results");
        page.results.remove(0)
    }

    fn contains(data: &[u8], needle: &[u8]) -> bool {
        data.windows(needle.len()).any(|w| w == needle)
    }

    fn typed<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Parameters<T> {
        Parameters(serde_json::from_value(value).expect("typed request"))
    }

    #[test]
    fn requests_without_the_newer_fields_keep_their_defaults() {
        let plan: PlanRequest =
            serde_json::from_value(serde_json::json!({ "paths": ["a.jpg"] })).expect("plan");
        assert_eq!(plan.profile, ProfileSelector::default());
        assert!(!plan.strip_metadata && !plan.discard_hdr);
        let optimize: OptimizeRequest = serde_json::from_value(
            serde_json::json!({ "paths": ["a.jpg"], "profile": "maximum_quality" }),
        )
        .expect("optimize");
        assert_eq!(optimize.profile, ProfileId::MaximumQuality.into());
        assert!(!optimize.strip_metadata && !optimize.discard_hdr);
        // The idempotency fingerprint of an old request is unchanged.
        let fingerprint = serde_json::to_value(&optimize).expect("fingerprint");
        assert_eq!(fingerprint["profile"], "maximum_quality");
        assert!(fingerprint.get("strip_metadata").is_none());
        assert!(fingerprint.get("discard_hdr").is_none());
        let export: ExportRequest = serde_json::from_value(serde_json::json!({
            "paths": ["a.jpg"], "output_dir": "o", "confirm_transform": true
        }))
        .expect("export");
        assert!(!export.strip_metadata && !export.discard_hdr);
        assert!(export.background.is_none() && !export.drop_unknown_metadata);
        let validate: ValidateRequest = serde_json::from_value(
            serde_json::json!({ "original": "a.jpg", "candidate": "b.jpg" }),
        )
        .expect("validate");
        assert_eq!(validate.profile, ProfileSelector::default());
        for wrong in [
            serde_json::json!({ "paths": ["a.jpg"], "strip_metadata": "yes" }),
            serde_json::json!({ "paths": ["a.jpg"], "profile": 3 }),
        ] {
            assert!(serde_json::from_value::<PlanRequest>(wrong).is_err());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn plan_and_optimize_remove_metadata_and_discard_hdr() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("plain.jpg"), 100);
        let plain = std::fs::read(input.join("plain.jpg")).expect("read");
        let credit = format!(
            "xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" photoshop:Credit=\"{}\"",
            "Someone".repeat(400)
        );
        std::fs::write(input.join("tagged.jpg"), with_xmp(&plain, &credit)).expect("w");
        std::fs::write(input.join("hdr.jpg"), stale_hdr(&plain)).expect("w");
        let s = rw_server(&input, &out);

        for (strip, folder) in [(false, "kept"), (true, "stripped")] {
            let args = serde_json::json!({
                "paths": ["tagged.jpg"], "strip_metadata": strip, "wait_seconds": 120
            });
            let Json(plan) = s.plan_t(typed(args.clone())).await.expect("plan");
            let planned = first_result(&s, &plan).await;
            assert_eq!(planned.status, "would_optimize", "{planned:?}");
            let mut args = args;
            args["output_dir"] = folder.into();
            let Json(job) = s.optimize_t(typed(args)).await.expect("optimize");
            assert_eq!(job.summary.optimized, 1, "{job:?}");
            let copy = std::fs::read(out.join(folder).join("tagged.jpg")).expect("copy");
            assert_eq!(contains(&copy, b"Someone"), !strip, "{folder}");
            assert_eq!(planned.output_bytes, Some(copy.len() as u64), "{folder}");
        }

        for (discard, folder) in [(false, "hdr-kept"), (true, "hdr-discarded")] {
            let args = serde_json::json!({
                "paths": ["hdr.jpg"], "discard_hdr": discard, "wait_seconds": 120
            });
            let Json(plan) = s.plan_t(typed(args.clone())).await.expect("plan");
            let planned = first_result(&s, &plan).await;
            let mut args = args;
            args["output_dir"] = folder.into();
            let Json(job) = s.optimize_t(typed(args)).await.expect("optimize");
            let written = first_result(&s, &job).await;
            if discard {
                assert_eq!(planned.status, "would_optimize", "{planned:?}");
                assert_eq!(written.status, "optimized", "{written:?}");
                let copy = std::fs::read(out.join(folder).join("hdr.jpg")).expect("copy");
                assert!(!contains(&copy, b"hdrgm"));
                assert_eq!(planned.output_bytes, Some(copy.len() as u64));
            } else {
                for result in [planned, written] {
                    assert_eq!(
                        result.reason.as_deref(),
                        Some("UNSUPPORTED_HDR_VARIANT"),
                        "{result:?}"
                    );
                }
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exports_remove_metadata_discard_hdr_fill_transparency_and_drop_unknown_data() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("plain.jpg"), 95);
        let plain = std::fs::read(input.join("plain.jpg")).expect("read");
        let credit =
            "xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" photoshop:Credit=\"Someone\"";
        std::fs::write(input.join("tagged.jpg"), with_xmp(&plain, credit)).expect("w");
        std::fs::write(input.join("hdr.jpg"), stale_hdr(&plain)).expect("w");
        std::fs::write(
            input.join("private.jpg"),
            with_segment(&plain, 0xE9, b"PRIVATE\0camera data"),
        )
        .expect("w");
        let clear = svelpix_codecs::lossless::png::encode(
            &svelpix_codecs::Samples {
                width: 32,
                height: 32,
                channels: 4,
                alpha: true,
                data: vec![0; 32 * 32 * 4],
            },
            8,
            0,
            &Default::default(),
            None,
        )
        .expect("png");
        std::fs::write(input.join("clear.png"), clear).expect("w");
        let s = rw_server(&input, &out);
        let export = async |name: &str, folder: &str, extra: serde_json::Value| {
            let mut args = serde_json::json!({
                "paths": [name], "output_dir": folder, "confirm_transform": true,
                "preset": "original_size", "wait_seconds": 120
            });
            for (key, value) in extra.as_object().expect("object") {
                args[key] = value.clone();
            }
            let Json(job) = s.export_t(typed(args)).await.expect("export");
            first_result(&s, &job).await
        };
        let output = |result: &McpFileResult| {
            let path = result.output_path.as_deref().expect("output path");
            std::fs::read(path).expect("copy")
        };

        let png = serde_json::json!({ "format": "png" });
        let kept = export("tagged.jpg", "kept", png.clone()).await;
        assert!(contains(&output(&kept), b"Someone"), "{kept:?}");
        let stripped = export(
            "tagged.jpg",
            "stripped",
            serde_json::json!({ "format": "png", "strip_metadata": true }),
        )
        .await;
        assert!(!contains(&output(&stripped), b"Someone"), "{stripped:?}");

        let refused = export("hdr.jpg", "hdr", png.clone()).await;
        assert_eq!(refused.status, "skipped", "{refused:?}");
        let discarded = export(
            "hdr.jpg",
            "hdr",
            serde_json::json!({ "format": "png", "discard_hdr": true }),
        )
        .await;
        assert_eq!(discarded.status, "exported", "{discarded:?}");

        let jpeg = serde_json::json!({ "convert": true });
        let refused = export("clear.png", "clear", jpeg).await;
        assert_eq!(
            refused.reason.as_deref(),
            Some("CONVERSION_ALPHA_UNSUPPORTED")
        );
        let filled = export(
            "clear.png",
            "clear",
            serde_json::json!({ "convert": true, "background": "#FF0000" }),
        )
        .await;
        let pixels = svelpix_codecs::decode_jpeg(&output(&filled))
            .expect("decode")
            .pixels;
        assert!(
            pixels[0] > 240 && pixels[1] < 16 && pixels[2] < 16,
            "{:?}",
            &pixels[..3]
        );

        let refused = export("private.jpg", "private", png).await;
        assert_eq!(refused.reason.as_deref(), Some("UNKNOWN_AUXILIARY_DATA"));
        let dropped = export(
            "private.jpg",
            "private",
            serde_json::json!({ "format": "png", "drop_unknown_metadata": true }),
        )
        .await;
        assert!(
            dropped
                .checks
                .iter()
                .any(|c| c.id == "unknown_metadata_dropped"),
            "{dropped:?}"
        );

        for bad in [
            serde_json::json!({ "format": "png", "background": "red" }),
            serde_json::json!({ "format": "png", "background": "#12345" }),
            serde_json::json!({ "format": "png", "background": "#GG0000" }),
            serde_json::json!({ "background": "#FF0000" }),
            serde_json::json!({ "drop_unknown_metadata": true }),
        ] {
            let mut args = serde_json::json!({
                "paths": ["plain.jpg"], "output_dir": "bad", "confirm_transform": true
            });
            for (key, value) in bad.as_object().expect("object") {
                args[key] = value.clone();
            }
            assert!(s.export_t(typed(args)).await.is_err(), "{bad}");
        }
        assert!(!out.join("bad").exists());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn saved_custom_profiles_are_used_by_name() {
        let dir = tempfile::tempdir().expect("tmp");
        let input = dir.path().join("in");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        write_jpeg(&input.join("a.jpg"), 98);
        let store = svelpix_runtime::SettingsStore::at(dir.path().join("cfg/settings.toml"));
        let s = SvelpixServer::new(&McpConfig {
            allow_read: vec![input.clone()],
            allow_write: vec![out.clone()],
            profile_store: Some(store.clone()),
            ..Default::default()
        })
        .expect("server");
        // Saved while the server is already running.
        let tiny = svelpix_core::CustomProfile {
            quality: 40,
            min_score: 50,
            tables: svelpix_codecs::QuantTables::AnnexK,
            ..Default::default()
        };
        store
            .save(&svelpix_runtime::Settings {
                custom_profiles: [("Tiny one".into(), tiny), ("balanced".into(), tiny)].into(),
                ..Default::default()
            })
            .expect("save");

        let Json(caps) = s.get_capabilities().await.expect("caps");
        let names: Vec<&str> = caps.custom_profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(names, ["Tiny one"]);
        assert_eq!(caps.profiles.len(), Profile::ALL.len());

        for (profile, folder, id) in [
            ("Tiny one", "custom", "custom"),
            // The built-in profile wins over the saved one of the same name.
            ("balanced", "built-in", "balanced"),
        ] {
            let Json(job) = s
                .optimize_t(typed(serde_json::json!({
                    "paths": ["a.jpg"], "output_dir": folder, "profile": profile,
                    "name_pattern": "{name}-{profile}", "wait_seconds": 120
                })))
                .await
                .expect("optimize");
            assert_eq!(job.profile, id);
            let result = first_result(&s, &job).await;
            assert_eq!(result.status, "optimized", "{result:?}");
            assert_eq!(result.quality == Some(40), id == "custom", "{result:?}");
            let copy = PathBuf::from(result.output_path.expect("output path"));
            let name = copy
                .file_stem()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            assert_eq!(name.contains("Tiny"), id == "custom", "{name}");
        }
        let Json(plan) = s
            .plan_t(typed(
                serde_json::json!({ "paths": ["a.jpg"], "profile": "Tiny one" }),
            ))
            .await
            .expect("plan");
        assert_eq!(plan.profile, "custom");
        let Json(valid) = s
            .validate_image(typed(serde_json::json!({
                "original": "a.jpg", "candidate": "a.jpg", "profile": "Tiny one"
            })))
            .await
            .expect("validate");
        assert_eq!(valid.threshold, Some(50.0));

        let err = denied(
            s.plan_t(typed(
                serde_json::json!({ "paths": ["a.jpg"], "profile": "tiny one" }),
            ))
            .await,
        );
        assert!(
            err.message.contains("unknown profile `tiny one`")
                && err.message.contains("maximum_compression")
                && err.message.ends_with("web_sharing, Tiny one"),
            "{}",
            err.message
        );
    }

    #[test]
    fn tool_names_are_unique_and_include_new_tools() {
        let mut names = TOOL_NAMES.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TOOL_NAMES.len());
        assert!(names.contains(&"validate_image") && names.contains(&"export_images"));
    }
}
