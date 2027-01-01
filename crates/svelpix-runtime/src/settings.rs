//! Typed, versioned application settings persisted as TOML.
//!
//! Preferences are stored as *intent* (`language = "system"`,
//! `theme = "system"`), never as the resolved value. The storage directory
//! name is a fixed technical key independent of the display name, so a
//! future rename does not reset settings (see docs/BRANDING.md).

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use svelpix_core::{
    CustomProfile, ExportFormat, FormatSet, MinSavings, Profile, ResizeRules, resize_preset,
};

use crate::batch::ResourceMode;

use crate::history::{HISTORY_FILE_NAME, HistorySettings};
use crate::request::ProfileChoice;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Current settings schema version.
/// 2 added resource, savings, exclusion, scale and accessibility fields;
/// every new field has a default, so version 1 files load unchanged.
pub const SETTINGS_SCHEMA_VERSION: u32 = 2;
/// Storage directory key under the OS configuration directory.
pub const STORAGE_KEY: &str = "svelpix";

/// Reserved for verified originals when the desktop uses a custom location.
pub fn backup_folder_name() -> std::ffi::OsString {
    format!("{STORAGE_KEY}-backups").into()
}
const FILE_NAME: &str = "settings.toml";
const INVALID_BACKUP_NAME: &str = "settings.invalid.toml";
/// Environment variable that overrides the settings folder.
pub const CONFIG_DIR_ENV: &str = "SVELPIX_CONFIG_DIR";

/// UI language preference.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LanguagePref {
    #[default]
    System,
    /// Explicit BCP 47 tag, e.g. `pt-PT`.
    Explicit(String),
}

impl LanguagePref {
    fn as_str(&self) -> &str {
        match self {
            Self::System => "system",
            Self::Explicit(tag) => tag,
        }
    }

    /// Parse a stored value; rejects syntactically invalid tags.
    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("system") {
            return Some(Self::System);
        }
        let valid = !s.is_empty()
            && s.len() <= 35
            && s.split('-').all(|p| {
                (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())
            });
        valid.then(|| Self::Explicit(s.to_owned()))
    }
}

impl Serialize for LanguagePref {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for LanguagePref {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid language tag {s:?}")))
    }
}

/// Appearance preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

/// Scrollbar visibility preference for the desktop app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollbarPref {
    #[default]
    System,
    Always,
    WhileScrolling,
}

/// A system accessibility preference that the user may override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessibilityPref {
    /// Follow the operating system setting where it is exposed.
    #[default]
    System,
    On,
    Off,
}

impl AccessibilityPref {
    /// Resolve against the current system value.
    pub fn resolve(self, system: bool) -> bool {
        match self {
            Self::System => system,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// Interface scale limits, in percent.
pub const UI_SCALE_RANGE: (u16, u16) = (75, 200);

/// Where separate copies are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyDestination {
    /// Next to each source, with a suffix unless `name_pattern` says otherwise.
    #[default]
    SameFolder,
    /// Under the chosen `output_dir`, keeping the folder structure.
    Folder,
}

/// What happens to originals replaced in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupMode {
    /// Verified backup in the backup folder.
    #[default]
    Folder,
    /// Verified backup, then moved to the system trash.
    Trash,
    /// No backup.
    None,
}

/// How the desktop window opens on a normal launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartMode {
    #[default]
    Window,
    Minimized,
    Maximized,
}

/// Suffix for same-folder copies without a name of their own: `-<slug>`.
pub fn default_copy_suffix() -> String {
    format!("-{}", svelpix_core::identity::identity().slug)
}

/// Characters some supported platform refuses in a file name.
pub(crate) fn is_unsafe_in_name(c: char) -> bool {
    c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Size limits offered for copies, in bytes. Decimal units, so a copy also
/// fits where a megabyte means 1,048,576 bytes.
pub const COPY_LIMITS: [u64; 8] = [
    100_000, 250_000, 500_000, 1_000_000, 2_000_000, 5_000_000, 10_000_000, 25_000_000,
];

/// Smallest and largest size limit for copies, in bytes.
pub const COPY_LIMIT_RANGE: (u64, u64) = (1_000, 1_000_000_000);

/// Name or suffix to use for copies, or `None` for the usual names. A suffix
/// may start with a space, such as ` (web)`.
fn pattern(text: &str) -> Option<String> {
    let text = if crate::naming::is_whole_name(text) {
        text.trim()
    } else {
        text.trim_end()
    };
    (!text.is_empty()).then(|| text.to_owned())
}

/// Keep a size limit in range and drop a pattern that cannot name a file.
fn sanitize_copies(limit: &mut Option<u64>, name: &mut String) {
    *limit = limit.map(|n| n.clamp(COPY_LIMIT_RANGE.0, COPY_LIMIT_RANGE.1));
    if pattern(name).is_some_and(|p| !crate::naming::is_valid_pattern(&p)) {
        name.clear();
    }
}

/// Update check preferences (`[updates]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Ask GitHub for a newer release at start and every 12 hours. This is
    /// the only network request; on by default, and it can be turned off.
    pub check_automatically: bool,
    /// Offer prereleases as well.
    pub prereleases: bool,
    /// A version the user chose to skip: no reminder until a newer one.
    pub skipped_version: Option<String>,
    /// Unix time (seconds) of the last successful check.
    pub last_check: Option<u64>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            check_automatically: true,
            prereleases: false,
            skipped_version: None,
            last_check: None,
        }
    }
}

/// Where converted copies are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConvertDestination {
    #[default]
    SameFolder,
    /// Older settings only: the same folder with `copy_suffix`. `sanitize`
    /// turns it into `SameFolder` with a `name_pattern`.
    SameFolderSuffix,
    Folder,
}

/// How the conversion target is stored. 1.2.0 resets every setting when
/// `format` names a target it does not know, so an icon target is kept in
/// `icon_format`, beside a lossless `format` that 1.2.0 reads.
mod stored_format {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use svelpix_core::ExportFormat;

    const STAND_IN: ExportFormat = ExportFormat::Png;

    #[derive(Serialize, Deserialize, Default)]
    #[serde(default)]
    struct Stored {
        format: ExportFormat,
        /// Text, so that a name from a later version is ignored.
        #[serde(skip_serializing_if = "Option::is_none")]
        icon_format: Option<String>,
    }

    pub fn serialize<S: Serializer>(format: &ExportFormat, s: S) -> Result<S::Ok, S::Error> {
        let stored = if format.is_icon() {
            Stored {
                format: STAND_IN,
                icon_format: Some(format.id().to_owned()),
            }
        } else {
            Stored {
                format: *format,
                icon_format: None,
            }
        };
        stored.serialize(s)
    }

    /// Unreleased builds wrote an icon target in `format` itself. A `format`
    /// other than the stand-in was chosen later, so it wins.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ExportFormat, D::Error> {
        let stored = Stored::deserialize(d)?;
        let icon = ExportFormat::ALL
            .into_iter()
            .find(|f| f.is_icon() && stored.icon_format.as_deref() == Some(f.id()));
        Ok(match icon {
            Some(icon) if stored.format == STAND_IN => icon,
            _ => stored.format,
        })
    }
}

/// Options for desktop conversion batches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertSettings {
    #[serde(flatten, with = "stored_format")]
    pub format: ExportFormat,
    /// Built-in profile, used when `active_custom` names no saved profile.
    pub profile: Profile,
    /// A custom profile from `Settings::custom_profiles`, shared with the
    /// queue; Convert keeps its own selection.
    pub active_custom: Option<String>,
    /// Older settings only: the Lossless switch, now the Lossless profile.
    /// Read, moved into `profile` by `sanitize`, never written.
    #[serde(skip_serializing)]
    pub lossless: bool,
    pub active_resize: Option<ResizeChoice>,
    /// Largest converted copy, in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_copy_bytes: Option<u64>,
    /// Suffix or whole name of converted copies (see `naming`); empty keeps
    /// the original name.
    pub name_pattern: String,
    pub strip_metadata: bool,
    /// Remove only the location. Off by default.
    pub strip_location: bool,
    pub optimization_comment: bool,
    pub discard_hdr: bool,
    /// Remove unrecognized JPEG, GIF, WebP and JPEG XL metadata instead of
    /// skipping. Off by default.
    pub drop_unknown_metadata: bool,
    /// Keep a copy only when it is smaller than the original. Off by default:
    /// every file is converted, at the highest quality when the score target
    /// is out of the format's reach.
    pub only_smaller: bool,
    pub replace_transparency: bool,
    pub background: [u8; 3],
    pub copy_destination: ConvertDestination,
    /// Older settings only: the suffix, now part of `name_pattern`. Read,
    /// moved by `sanitize`, never written.
    #[serde(skip_serializing)]
    pub copy_suffix: Option<String>,
    pub output_dir: Option<PathBuf>,
}

impl Default for ConvertSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::default(),
            profile: Profile::Balanced,
            active_custom: None,
            lossless: false,
            active_resize: None,
            max_copy_bytes: None,
            name_pattern: String::new(),
            strip_metadata: false,
            strip_location: false,
            optimization_comment: true,
            discard_hdr: false,
            drop_unknown_metadata: false,
            only_smaller: false,
            replace_transparency: false,
            background: [255; 3],
            copy_destination: ConvertDestination::SameFolder,
            copy_suffix: None,
            output_dir: None,
        }
    }
}

impl ConvertSettings {
    /// Pattern that names converted copies, if one is set.
    pub fn copy_name_pattern(&self) -> Option<String> {
        pattern(&self.name_pattern)
    }
}

/// A folder the desktop app watches, with its own Optimize settings. It
/// writes copies to `output_dir` unless `replace_originals` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchedFolder {
    pub path: PathBuf,
    pub enabled: bool,
    /// Folder choices are independent of the app-wide format switches.
    /// Stored under a name of its own, which tells a saved choice apart from
    /// a folder saved before there was one (see `migrate_watched_formats`).
    #[serde(rename = "chosen_formats")]
    pub formats: FormatSet,
    pub recursive: bool,
    /// Also process images already there when watching starts.
    pub initial_scan: bool,
    /// Kept, but not written to, while originals are replaced.
    pub output_dir: Option<PathBuf>,
    /// Replace each image instead of writing a copy (explicit opt-in, never
    /// taken from the Optimize settings).
    pub replace_originals: bool,
    /// What happens to the originals this folder replaces.
    pub backup_mode: BackupMode,
    /// Parent of the managed backup folder. Defaults to the Optimize location.
    pub backup_folder: Option<PathBuf>,
    pub max_copy_bytes: Option<u64>,
    pub name_pattern: String,
    pub strip_metadata: bool,
    pub strip_location: bool,
    pub strip_debug_data: bool,
    pub discard_hdr: bool,
    pub optimization_comment: bool,
    pub skip_externally_optimized: bool,
    pub reoptimize_copies: bool,
    pub unsigned_copies: bool,
    /// Like [`Settings::unsigned_in_place`], for this folder.
    pub unsigned_in_place: bool,
    pub profile: ProfileChoice,
    pub resize: Option<ResizeChoice>,
}

impl Default for WatchedFolder {
    fn default() -> Self {
        Settings::default().watched_folder(PathBuf::new())
    }
}

/// The one group of folders that development builds of 1.2.0 saved.
#[derive(Deserialize)]
struct WatchedGroup {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    folders: Vec<PathBuf>,
    output_dir: Option<PathBuf>,
    #[serde(default = "watched_group_recursive")]
    recursive: bool,
    #[serde(default)]
    initial_scan: bool,
}

fn watched_group_recursive() -> bool {
    true
}

/// What watched folders processed up to 1.2.0.
fn formats_before_1_3() -> FormatSet {
    FormatSet {
        svg: false,
        ico: false,
        icns: false,
        tga: false,
        qoi: false,
        pnm: false,
        ..FormatSet::default()
    }
}

/// Give folders saved before 1.3.0 only the formats they already processed,
/// so that an update never starts replacing other files. 1.2.0 saved no
/// formats for a folder. Unreleased builds saved `formats`, with every box
/// ticked unless the user changed one, so an untouched one counts as old too.
fn migrate_watched_formats(table: &mut toml::Table) -> Result<(), toml::de::Error> {
    let Some(toml::Value::Array(folders)) = table.get_mut("watched_folders") else {
        return Ok(());
    };
    for folder in folders.iter_mut().filter_map(toml::Value::as_table_mut) {
        if folder.contains_key("chosen_formats") {
            continue;
        }
        let chosen = folder
            .remove("formats")
            .map(toml::Value::try_into::<FormatSet>)
            .transpose()?
            .filter(|formats| *formats != FormatSet::default())
            .unwrap_or_else(formats_before_1_3);
        let chosen = toml::Value::try_from(chosen).map_err(serde::de::Error::custom)?;
        folder.insert("chosen_formats".into(), chosen);
    }
    Ok(())
}

/// Deserialize settings text while migrating older layouts:
/// - a `[watched_folders]` table from 1.2.0 dev builds becomes the folder list;
/// - watched folders without a saved format choice keep the 1.2.0 formats;
/// - `start_maximized` and `start_mode = "tray"` fold into `start_mode`,
///   preferring the visible window on conflict.
///
/// Returns the parsed settings and whether the old file had `start_mode = "tray"`
/// (used on Windows to migrate an existing sign-in startup entry).
fn deserialize_settings(text: &str) -> Result<(Settings, bool), toml::de::Error> {
    let mut table: toml::Table = toml::from_str(text)?;
    let watched_group = if table
        .get("watched_folders")
        .is_some_and(toml::Value::is_table)
    {
        table
            .remove("watched_folders")
            .map(|value| value.try_into::<WatchedGroup>())
            .transpose()?
    } else {
        None
    };
    migrate_watched_formats(&mut table)?;
    let start_maximized = match table.remove("start_maximized") {
        Some(value) => Some(value.as_bool().ok_or_else(|| {
            serde::de::Error::custom("invalid type for start_maximized, expected boolean")
        })?),
        None => None,
    };
    let raw_start_mode = match table.get("start_mode") {
        Some(toml::Value::String(mode)) => Some(mode.clone()),
        Some(_) => None,
        None => None,
    };
    let start_mode_was_tray = raw_start_mode.as_deref() == Some("tray");
    if start_mode_was_tray {
        table.insert("start_mode".into(), toml::Value::String("window".into()));
    }
    let mut settings: Settings = table.try_into()?;
    if let Some(group) = watched_group {
        settings.watched_folders = group
            .folders
            .into_iter()
            .map(|path| WatchedFolder {
                enabled: group.enabled,
                recursive: group.recursive,
                initial_scan: group.initial_scan,
                output_dir: group.output_dir.clone(),
                formats: formats_before_1_3(),
                ..settings.watched_folder(path)
            })
            .collect();
    }
    settings.start_mode = migrate_start_mode(raw_start_mode.as_deref(), start_maximized);
    Ok((settings, start_mode_was_tray))
}

fn migrate_start_mode(raw_mode: Option<&str>, start_maximized: Option<bool>) -> StartMode {
    match (raw_mode, start_maximized) {
        (Some("window") | None, Some(true)) => StartMode::Maximized,
        (Some("maximized"), _) => StartMode::Maximized,
        // Conflicts (minimized + maximized, tray + maximized) fall back to the
        // visible window. A normal start option of tray also becomes Window.
        (Some("minimized"), Some(true)) | (Some("tray"), _) => StartMode::Window,
        (Some("minimized"), _) => StartMode::Minimized,
        _ => StartMode::Window,
    }
}

/// Persisted settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub language: LanguagePref,
    pub theme: ThemePref,
    pub scrollbars: ScrollbarPref,
    pub profile: Profile,
    #[serde(default)]
    pub formats: FormatSet,
    #[serde(
        default,
        skip_serializing_if = "svelpix_core::CodecOptions::is_default"
    )]
    pub codecs: svelpix_core::CodecOptions,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_profiles: BTreeMap<String, CustomProfile>,
    pub active_custom: Option<String>,
    /// Custom resize rules by name, kept apart from compression profiles.
    pub resize_profiles: BTreeMap<String, ResizeRules>,
    /// Resize applied to optimized copies (never to replaced originals);
    /// `None` keeps every photo's size.
    pub active_resize: Option<ResizeChoice>,
    /// Largest optimized copy, in bytes (never for replaced originals).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_copy_bytes: Option<u64>,
    /// Suffix or whole name of optimized copies (see `naming`); empty adds
    /// the default suffix in the same folder and keeps the name elsewhere.
    pub name_pattern: String,
    /// Output folder; `None` until confirmed by the user.
    pub output_dir: Option<PathBuf>,
    /// Where copies go when originals are not replaced.
    pub copy_destination: CopyDestination,
    /// Older settings only: the suffix, now part of `name_pattern`. Read,
    /// moved by `sanitize`, never written.
    #[serde(skip_serializing)]
    pub copy_suffix: Option<String>,
    /// Parent of the desktop's managed backup folder.
    pub backup_folder: Option<PathBuf>,
    /// Desktop replacement mode, restored on the next start.
    pub replace_originals: bool,
    pub backup_mode: BackupMode,
    /// Days to keep verified in-place replacement backups; zero keeps them forever.
    pub backup_retention_days: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub watched_folders: Vec<WatchedFolder>,
    /// Automatic replacement. Kept apart from `auto_optimize`, so enabling
    /// replacement never inherits automatic runs from copy mode.
    pub auto_replace: bool,
    pub auto_optimize: bool,
    /// Desktop opt-in for separate copies only. Never applies to replacement.
    pub unsigned_copies: bool,
    /// Desktop opt-in to omit C2PA Content Credentials when replacing
    /// originals. Separate from `unsigned_copies`, so switching to replacement
    /// never inherits it.
    pub unsigned_in_place: bool,
    /// Remove metadata from outputs (ICC, orientation and HDR/Motion Photo
    /// structure are kept). Off by default.
    pub strip_metadata: bool,
    /// Remove only where photos were taken; other metadata is kept. Off by
    /// default.
    pub strip_location: bool,
    /// Remove only camera debug data (other metadata is kept). On by
    /// default.
    pub strip_debug_data: bool,
    /// Skip photos that another optimizer already compressed (recognized by
    /// its signature comment). On by default.
    pub skip_externally_optimized: bool,
    /// Optimize the application's own copies again when there is a benefit.
    pub reoptimize_copies: bool,
    /// Add the "Optimized by" comment to JPEG, PNG and GIF copies. On by
    /// default; files saved before this setting existed keep it on.
    pub optimization_comment: bool,
    /// Write HDR gain-map photos as SDR only. Off by default.
    pub discard_hdr: bool,
    pub recursive: bool,
    pub onboarding_complete: bool,
    pub history: HistorySettings,
    /// Worker scheduling (spec §11).
    pub resource_mode: ResourceMode,
    /// Upper bound on workers; 0 = decided by `resource_mode`.
    pub max_workers: usize,
    /// Savings a file must reach to be kept.
    pub min_savings: MinSavings,
    /// Exclusion patterns for discovered files (see `DiscoveryFilter`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Interface scale in percent, on top of the display scale.
    pub ui_scale: u16,
    pub high_contrast: AccessibilityPref,
    pub reduced_motion: AccessibilityPref,
    /// Restore unfinished queue entries after a restart.
    pub restore_queue: bool,
    /// Compare before and after in one pane with a draggable divider.
    pub preview_slider: bool,
    /// Maximize the window while comparing and restore it afterwards. On by
    /// default.
    pub preview_maximize: bool,
    /// Keep the main window's restored size and maximized state on this device.
    pub restore_window_size: bool,
    /// Show an icon in the system tray (menu bar on macOS). On by default.
    pub tray_icon: bool,
    /// Closing the main window hides it while the tray icon is shown.
    pub close_to_tray: bool,
    pub start_mode: StartMode,
    /// Show optimization profiles in a dropdown in the queue panel.
    pub profile_dropdown: bool,
    /// Device-local restored window size in logical pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_window_size: Option<(u32, u32, bool)>,
    /// Windows Explorer menu, chosen by the user on this computer; `None`
    /// follows the installer. Not taken from an imported file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explorer_menu: Option<bool>,
    pub updates: UpdateSettings,
    #[serde(default)]
    pub convert: ConvertSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            language: LanguagePref::System,
            theme: ThemePref::System,
            scrollbars: ScrollbarPref::System,
            profile: Profile::Balanced,
            formats: FormatSet::default(),
            codecs: svelpix_core::CodecOptions::default(),
            custom_profiles: BTreeMap::new(),
            active_custom: None,
            resize_profiles: BTreeMap::new(),
            active_resize: None,
            max_copy_bytes: None,
            name_pattern: String::new(),
            output_dir: None,
            copy_destination: CopyDestination::SameFolder,
            copy_suffix: None,
            backup_folder: None,
            replace_originals: false,
            backup_mode: BackupMode::Folder,
            backup_retention_days: 0,
            watched_folders: Vec::new(),
            auto_replace: false,
            // Auto-optimize only takes effect once an output folder exists.
            auto_optimize: true,
            unsigned_copies: false,
            unsigned_in_place: false,
            strip_metadata: false,
            strip_location: false,
            strip_debug_data: true,
            skip_externally_optimized: true,
            reoptimize_copies: false,
            optimization_comment: true,
            discard_hdr: false,
            recursive: true,
            onboarding_complete: false,
            history: HistorySettings::default(),
            resource_mode: ResourceMode::Balanced,
            max_workers: 0,
            min_savings: MinSavings::default(),
            exclude: Vec::new(),
            ui_scale: 100,
            high_contrast: AccessibilityPref::System,
            reduced_motion: AccessibilityPref::System,
            restore_queue: true,
            preview_slider: false,
            preview_maximize: true,
            restore_window_size: false,
            tray_icon: true,
            close_to_tray: false,
            start_mode: StartMode::Window,
            profile_dropdown: false,
            saved_window_size: None,
            explorer_menu: None,
            updates: UpdateSettings::default(),
            convert: ConvertSettings::default(),
        }
    }
}

impl Settings {
    /// Clamp values a hand-edited or imported file may have out of range.
    pub fn sanitize(&mut self) {
        self.saved_window_size = self.saved_window_size.filter(|&(width, height, _)| {
            width > 0 && height > 0 && width <= 16_384 && height <= 16_384
        });
        self.codecs.sanitize();
        self.ui_scale = self.ui_scale.clamp(UI_SCALE_RANGE.0, UI_SCALE_RANGE.1);
        self.max_workers = self.max_workers.min(64);
        if !self.min_savings.percent.is_finite() {
            self.min_savings.percent = MinSavings::default().percent;
        }
        self.min_savings.percent = self.min_savings.percent.clamp(0.0, 90.0);
        self.exclude.retain(|p| {
            !p.trim().is_empty() && p.chars().count() <= crate::discover::MAX_PATTERN_CHARS
        });
        self.exclude.truncate(64);
        // Older settings kept the suffix apart, and used it in the same
        // folder only.
        if let Some(suffix) = self.copy_suffix.take()
            && self.copy_destination == CopyDestination::SameFolder
            && self.name_pattern.trim().is_empty()
            && suffix != default_copy_suffix()
        {
            self.name_pattern = suffix;
        }
        let suffix = self.convert.copy_suffix.take();
        if self.convert.copy_destination == ConvertDestination::SameFolderSuffix {
            self.convert.copy_destination = ConvertDestination::SameFolder;
            if self.convert.name_pattern.trim().is_empty() {
                self.convert.name_pattern = suffix.unwrap_or_else(|| "-converted".into());
            }
        }
        sanitize_copies(&mut self.max_copy_bytes, &mut self.name_pattern);
        sanitize_copies(
            &mut self.convert.max_copy_bytes,
            &mut self.convert.name_pattern,
        );
        self.resize_profiles
            .retain(|name, rules| is_valid_profile_name(name) && rules.is_valid());
        while self.resize_profiles.len() > MAX_RESIZE_PROFILES {
            self.resize_profiles.pop_last();
        }
        if self.active_resize.is_some() && self.selected_resize().is_none() {
            self.active_resize = None;
        }
        if self.convert.active_resize.is_some()
            && self
                .resize_rules(self.convert.active_resize.as_ref())
                .is_none()
        {
            self.convert.active_resize = None;
        }
        self.sanitize_convert_profile();
        let mut folders = std::mem::take(&mut self.watched_folders);
        for folder in &mut folders {
            sanitize_copies(&mut folder.max_copy_bytes, &mut folder.name_pattern);
            if self.resolve_profile(&folder.profile).is_none() {
                folder.profile = ProfileChoice::Builtin(self.profile);
            }
            if self.resize_rules(folder.resize.as_ref()).is_none() {
                folder.resize = None;
            }
        }
        folders.retain(|folder| !folder.path.as_os_str().is_empty());
        self.watched_folders = folders;
        if self
            .updates
            .skipped_version
            .as_ref()
            .is_some_and(|v| v.len() > 64 || v.chars().any(char::is_control))
        {
            self.updates.skipped_version = None;
        }
    }

    /// Suffix or whole name of optimized copies, if one is set.
    pub fn copy_name_pattern(&self) -> Option<String> {
        pattern(&self.name_pattern).filter(|_| !self.replace_originals)
    }

    /// Resize rules of the saved selection, if it still exists.
    pub fn selected_resize(&self) -> Option<ResizeRules> {
        self.resize_rules(self.active_resize.as_ref())
    }

    /// Resolve a resize selection from either desktop worklist.
    pub fn resize_rules(&self, choice: Option<&ResizeChoice>) -> Option<ResizeRules> {
        match choice? {
            ResizeChoice::Preset(id) => resize_preset(id),
            ResizeChoice::Custom(name) => self.resize_profiles.get(name).copied(),
        }
    }

    /// Whether this folder can optimize any of its selected formats.
    pub fn watched_has_formats(&self, folder: &WatchedFolder) -> bool {
        svelpix_core::ImageFormat::SWITCHABLE
            .into_iter()
            .any(|format| {
                self.formats.enabled(format)
                    && folder.formats.enabled(format)
                    && format.supports_optimization()
            })
    }

    /// A new watched folder, starting with the current Optimize settings.
    pub fn watched_folder(&self, path: PathBuf) -> WatchedFolder {
        WatchedFolder {
            path,
            enabled: true,
            formats: FormatSet::default(),
            recursive: true,
            initial_scan: false,
            output_dir: None,
            replace_originals: false,
            backup_mode: BackupMode::Folder,
            backup_folder: None,
            max_copy_bytes: self.max_copy_bytes,
            name_pattern: self.name_pattern.clone(),
            strip_metadata: self.strip_metadata,
            strip_location: self.strip_location,
            strip_debug_data: self.strip_debug_data,
            discard_hdr: self.discard_hdr,
            optimization_comment: self.optimization_comment,
            skip_externally_optimized: self.skip_externally_optimized,
            reoptimize_copies: self.reoptimize_copies,
            unsigned_copies: self.unsigned_copies,
            unsigned_in_place: false,
            profile: self
                .active_custom
                .clone()
                .map_or(ProfileChoice::Builtin(self.profile), ProfileChoice::Custom),
            resize: self.active_resize.clone(),
        }
    }

    /// Keep watched folders on a renamed custom profile, or move them to the
    /// built-in one when it is deleted.
    pub fn replace_watched_profile(&mut self, old: &str, new: Option<&str>) {
        let choice = new.map_or(ProfileChoice::Builtin(self.profile), |name| {
            ProfileChoice::Custom(name.to_owned())
        });
        for folder in &mut self.watched_folders {
            if matches!(&folder.profile, ProfileChoice::Custom(name) if name == old) {
                folder.profile = choice.clone();
            }
        }
    }

    /// The same for resize profiles; without one, sizes are kept.
    pub fn replace_watched_resize(&mut self, old: &str, new: Option<&str>) {
        for folder in &mut self.watched_folders {
            if matches!(&folder.resize, Some(ResizeChoice::Custom(name)) if name == old) {
                folder.resize = new.map(|name| ResizeChoice::Custom(name.to_owned()));
            }
        }
    }

    /// Reset language and appearance only; optimization choices stay.
    pub fn reset_appearance(&mut self) {
        let d = Self::default();
        self.language = d.language;
        self.theme = d.theme;
        self.scrollbars = d.scrollbars;
        self.ui_scale = d.ui_scale;
        self.high_contrast = d.high_contrast;
        self.reduced_motion = d.reduced_motion;
        self.restore_window_size = d.restore_window_size;
        self.tray_icon = d.tray_icon;
        self.close_to_tray = d.close_to_tray;
        self.start_mode = d.start_mode;
        self.profile_dropdown = d.profile_dropdown;
        self.saved_window_size = d.saved_window_size;
    }

    /// Reset everything except the onboarding flag (and therefore never
    /// asks first-run questions again).
    pub fn reset_all(&mut self) {
        *self = Self {
            onboarding_complete: self.onboarding_complete,
            ..Self::default()
        };
    }

    /// Settings read from an exported file, made safe to apply: destructive
    /// choices (replacing originals, automatic replacement) are never
    /// imported, folders that do not exist on this computer are dropped and
    /// out-of-range values are clamped.
    pub fn for_import(mut self) -> Self {
        self.saved_window_size = None;
        self.replace_originals = false;
        self.auto_replace = false;
        // Automatic deletion of backups is never turned on by an import.
        self.backup_retention_days = 0;
        self.watched_folders.clear();
        if self.backup_mode == BackupMode::None {
            self.backup_mode = BackupMode::Folder;
        }
        let exists = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| p.is_dir());
        if !exists(&self.output_dir) {
            self.output_dir = None;
        }
        if !exists(&self.convert.output_dir) {
            self.convert.output_dir = None;
        }
        if !exists(&self.backup_folder) {
            self.backup_folder = None;
        }
        self.sanitize();
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        self
    }

    /// Convert shares the queue's profiles. Older settings stored the
    /// Lossless switch apart, or a copy of a profile's values: the switch
    /// becomes the Lossless profile, a copy selects the saved profile with
    /// the same values or else the built-in profile with its score, and an
    /// unknown name selects the built-in profile.
    fn sanitize_convert_profile(&mut self) {
        let convert = &mut self.convert;
        if std::mem::take(&mut convert.lossless) {
            convert.profile = Profile::Lossless;
            convert.active_custom = None;
        }
        if let Profile::Custom(copy) = convert.profile {
            convert.active_custom = self
                .custom_profiles
                .iter()
                .find(|(_, saved)| **saved == copy)
                .map(|(name, _)| name.clone());
            convert.profile = match copy.min_score {
                95.. => Profile::MaximumQuality,
                90.. => Profile::Balanced,
                85.. => Profile::HighCompression,
                80.. => Profile::MaximumCompression,
                _ => Profile::WebSharing,
            };
        }
        if convert
            .active_custom
            .as_ref()
            .is_some_and(|name| !self.custom_profiles.contains_key(name))
        {
            convert.active_custom = None;
        }
        // Lossless is offered only for targets that can be lossless.
        if convert.profile == Profile::Lossless && !convert.format.supports_lossless() {
            convert.profile = Profile::MaximumQuality;
        }
    }

    /// The profile conversions use, resolved like [`Self::selected_profile`].
    pub fn convert_profile(&self) -> Profile {
        self.convert
            .active_custom
            .as_ref()
            .and_then(|name| self.custom_profiles.get(name))
            .map_or(self.convert.profile, |p| Profile::Custom(*p))
    }

    /// Resolve a saved selection once per batch. Unknown names fall back
    /// to the last built-in selection.
    pub fn selected_profile(&self) -> Profile {
        self.active_custom
            .as_ref()
            .and_then(|name| self.custom_profiles.get(name))
            .map_or(self.profile, |p| Profile::Custom(*p))
    }
}

/// The selected resize rules: a built-in preset by id or a custom profile
/// by name. Serialized names are part of the settings file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeChoice {
    Preset(String),
    Custom(String),
}

/// Upper bound on saved resize profiles.
pub const MAX_RESIZE_PROFILES: usize = 64;

/// Profile names: 1 to 48 characters, no control characters, not only spaces.
pub fn is_valid_profile_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 48 && !name.chars().any(char::is_control)
}

/// Non-fatal problem while loading settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsWarning {
    /// The file could not be parsed; defaults are in use. A copy of the
    /// invalid file is kept as `settings.invalid.toml` next to it.
    Invalid(String),
    /// The file was written by a newer version; values were read best-effort.
    NewerSchema(u32),
    Unreadable(String),
}

impl fmt::Display for SettingsWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(e) => write!(f, "invalid settings file, using defaults: {e}"),
            Self::NewerSchema(v) => write!(f, "settings schema {v} is newer than supported"),
            Self::Unreadable(e) => write!(f, "settings unreadable, using defaults: {e}"),
        }
    }
}

/// See [`SettingsStore::instance_key`].
fn folder_key(folder: &Path, usual: Option<&Path>) -> Option<String> {
    // The usual path as it is needs no look at the disk, which could change
    // between two looks while another copy creates the folder.
    if usual == Some(folder) {
        return None;
    }
    let folder = real_folder(folder);
    if usual.is_some_and(|usual| real_folder(usual) == folder) {
        return None;
    }
    Some(digest(&folder))
}

/// The folder as the disk names it, or the nearest to that for one that is
/// not there.
fn real_folder(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| {
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        // Rebuilt from its parts, without a trailing separator.
        let folder: PathBuf = folder.components().collect();
        match folder.to_str() {
            Some(text) if cfg!(any(windows, target_os = "macos")) => text.to_lowercase().into(),
            _ => folder,
        }
    })
}

/// The same for every build: two versions of the app must agree on it.
fn digest(folder: &Path) -> String {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt as _;
        folder.as_os_str().as_bytes().to_vec()
    };
    #[cfg(windows)]
    let bytes: Vec<u8> = {
        use std::os::windows::ffi::OsStrExt as _;
        let units = folder.as_os_str().encode_wide();
        units.flat_map(u16::to_le_bytes).collect()
    };
    blake3::hash(&bytes).to_hex()[..16].to_owned()
}

/// Settings file location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// Default per-user location (`%APPDATA%\svelpix\settings.toml` on
    /// Windows), or `<dir>\settings.toml` when the [`CONFIG_DIR_ENV`]
    /// environment variable names a folder (portable use, tests).
    pub fn default_location() -> Option<Self> {
        if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV).filter(|dir| !dir.is_empty()) {
            // Absolute, so stored paths (journal, backups) never depend on
            // the working directory of a later run.
            let dir = PathBuf::from(dir);
            let dir = std::path::absolute(&dir).unwrap_or(dir);
            return Some(Self {
                path: dir.join(FILE_NAME),
            });
        }
        directories::BaseDirs::new().map(|d| Self::under_config_dir(d.config_dir()))
    }

    fn under_config_dir(base: &Path) -> Self {
        Self::at(base.join(STORAGE_KEY).join(FILE_NAME))
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Tells apart the settings folders of programs running at the same time:
    /// `None` for this user's usual folder, else 16 hex digits that name this
    /// one without showing its path. Every spelling of a folder that exists
    /// (links, short names, `..`, a trailing separator, letter case where the
    /// disk ignores it) gives the same answer. Nothing is created.
    pub fn instance_key(&self) -> Option<String> {
        let folder = self.path.parent()?;
        let usual = directories::BaseDirs::new().map(|d| d.config_dir().join(STORAGE_KEY));
        folder_key(folder, usual.as_deref())
    }

    /// History database next to the settings file.
    pub fn history_path(&self) -> PathBuf {
        self.path.with_file_name(HISTORY_FILE_NAME)
    }

    /// In-place replacement journal, next to the settings (kept separate from
    /// the history so clearing history never affects recovery).
    pub fn journal_path(&self) -> PathBuf {
        self.path.with_file_name(crate::replace::JOURNAL_FILE_NAME)
    }

    /// Folder for backups of replaced originals.
    pub fn backup_dir(&self) -> PathBuf {
        self.path.with_file_name(crate::replace::BACKUP_DIR_NAME)
    }

    /// Persistent desktop queue, next to the settings.
    pub fn queue_path(&self) -> PathBuf {
        self.path.with_file_name(crate::queue::QUEUE_FILE_NAME)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load settings, recovering from any error with defaults and a warning.
    pub fn load(&self) -> (Settings, Option<SettingsWarning>) {
        let (settings, warning, _) = self.load_with_legacy_tray();
        (settings, warning)
    }

    /// Like [`Self::load`], also reporting whether the file contained the
    /// removed `start_mode = "tray"` value so Windows can migrate its sign-in
    /// startup entry.
    pub fn load_with_legacy_tray(&self) -> (Settings, Option<SettingsWarning>, bool) {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Settings::default(), None, false);
            }
            Err(e) => {
                return (
                    Settings::default(),
                    Some(SettingsWarning::Unreadable(e.to_string())),
                    false,
                );
            }
        };
        let (settings, mut warning, legacy_tray) = parse_with_legacy_tray(&text);
        if let Some(SettingsWarning::Invalid(message)) = &mut warning {
            // Keep the damaged file for the user before the next save replaces it.
            let backup = self.path.with_file_name(INVALID_BACKUP_NAME);
            match std::fs::write(&backup, text.as_bytes()) {
                Ok(()) => message.push_str(&format!(" (copy kept at {})", backup.display())),
                Err(e) => message.push_str(&format!(" (could not keep a copy: {e})")),
            }
        }
        (settings, warning, legacy_tray)
    }

    /// Atomically write settings (temporary file + rename).
    pub fn save(&self, settings: &Settings) -> std::io::Result<()> {
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)?;
        let text = toml::to_string_pretty(&Settings {
            schema_version: SETTINGS_SCHEMA_VERSION,
            ..settings.clone()
        })
        .map_err(std::io::Error::other)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(".settings-")
            .tempfile_in(dir)?;
        std::io::Write::write_all(&mut tmp, text.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.path).map_err(|e| e.error)?;
        Ok(())
    }
}

/// Largest settings file accepted by [`import_settings`].
const MAX_IMPORT_BYTES: u64 = 1024 * 1024;

/// Write `settings` to `path` as a schema-versioned TOML export.
pub fn export_settings(settings: &Settings, path: &Path) -> std::io::Result<()> {
    let text = toml::to_string_pretty(&Settings {
        schema_version: SETTINGS_SCHEMA_VERSION,
        ..settings.clone()
    })
    .map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// Read an exported settings file. Unlike [`SettingsStore::load`], invalid
/// files are an error (nothing is applied), and the result has passed
/// [`Settings::for_import`].
pub fn import_settings(path: &Path) -> Result<Settings, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_IMPORT_BYTES {
        return Err("file too large for a settings export".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (settings, _) = deserialize_settings(&text).map_err(|e| e.message().to_owned())?;
    if settings.schema_version > SETTINGS_SCHEMA_VERSION {
        return Err(format!(
            "settings schema {} is newer than supported ({SETTINGS_SCHEMA_VERSION})",
            settings.schema_version
        ));
    }
    Ok(settings.for_import())
}

/// Parse settings text with migration and recovery.
pub fn parse(text: &str) -> (Settings, Option<SettingsWarning>) {
    let (settings, warning, _) = parse_with_legacy_tray(text);
    (settings, warning)
}

fn parse_with_legacy_tray(text: &str) -> (Settings, Option<SettingsWarning>, bool) {
    match deserialize_settings(text) {
        Ok((mut s, legacy_tray)) => {
            let warning = (s.schema_version > SETTINGS_SCHEMA_VERSION)
                .then_some(SettingsWarning::NewerSchema(s.schema_version));
            // Schema 0 (pre-versioned) and 1 share the same fields; missing
            // fields take defaults via `#[serde(default)]`.
            s.schema_version = SETTINGS_SCHEMA_VERSION;
            s.sanitize();
            (s, warning, legacy_tray)
        }
        Err(e) => (
            Settings::default(),
            Some(SettingsWarning::Invalid(e.message().to_owned())),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_settings_default_and_roundtrip() {
        let (legacy, warning) = parse("schema_version = 2\nprofile = 'lossless'");
        assert!(warning.is_none());
        assert_eq!(legacy.convert, ConvertSettings::default());

        let (partial, warning) = parse("schema_version = 2\n[convert]\nformat = 'png'");
        assert!(warning.is_none());
        assert_eq!(
            partial.convert,
            ConvertSettings {
                format: ExportFormat::Png,
                ..ConvertSettings::default()
            }
        );

        let settings = Settings {
            convert: ConvertSettings {
                format: ExportFormat::Tiff,
                profile: Profile::Lossless,
                active_custom: None,
                lossless: false,
                active_resize: Some(ResizeChoice::Preset("web".into())),
                max_copy_bytes: Some(2_000_000),
                name_pattern: "{date}_{name}".into(),
                strip_metadata: true,
                strip_location: true,
                optimization_comment: false,
                discard_hdr: true,
                drop_unknown_metadata: true,
                only_smaller: true,
                replace_transparency: true,
                background: [12, 34, 56],
                copy_destination: ConvertDestination::Folder,
                copy_suffix: None,
                output_dir: Some(PathBuf::from("converted")),
            },
            ..Settings::default()
        };
        let text = toml::to_string_pretty(&settings).expect("serialize conversion settings");
        assert!(text.contains("format = \"tiff\""));
        let (loaded, warning) = parse(&text);
        assert!(warning.is_none());
        assert_eq!(loaded, settings);

        let bmp = text.replace("format = \"tiff\"", "format = \"bmp\"");
        let (loaded, warning) = parse(&bmp);
        assert!(warning.is_none());
        assert_eq!(loaded.convert.format, ExportFormat::Bmp);
        assert_eq!(
            toml::to_string_pretty(&loaded).expect("serialize BMP settings"),
            bmp
        );
    }

    #[test]
    fn convert_shares_the_queue_profiles() {
        let (old, _) = parse(
            "schema_version = 2\n[convert]\nformat = 'webp'\nprofile = 'balanced'\nlossless = true",
        );
        assert_eq!(old.convert.profile, Profile::Lossless);
        assert!(!old.convert.lossless);
        let (jpeg, _) =
            parse("schema_version = 2\n[convert]\nformat = 'jpeg'\nprofile = 'lossless'");
        assert_eq!(jpeg.convert.profile, Profile::MaximumQuality);
        let text = toml::to_string_pretty(&old).expect("serialize");
        assert!(!text.contains("lossless = "));

        let saved = CustomProfile {
            quality: 70,
            min_score: 85,
            ..CustomProfile::default()
        };
        let mut settings = Settings {
            custom_profiles: BTreeMap::from([("Web".into(), saved)]),
            ..Settings::default()
        };
        settings.convert.profile = Profile::Custom(saved);
        settings.sanitize();
        assert_eq!(settings.convert.active_custom.as_deref(), Some("Web"));
        assert_eq!(settings.convert_profile(), Profile::Custom(saved));
        // The queue keeps its own selection.
        assert_eq!(settings.selected_profile(), Profile::Balanced);

        // A copy with no saved match falls back to the built-in profile
        // with its score; an unknown name to the built-in selection.
        settings.convert.active_custom = Some("Gone".into());
        settings.convert.profile = Profile::Custom(CustomProfile {
            min_score: 92,
            ..saved
        });
        settings.sanitize();
        assert_eq!(settings.convert.active_custom, None);
        assert_eq!(settings.convert_profile(), Profile::Balanced);
        for (min_score, expected) in [(80, Profile::MaximumCompression), (70, Profile::WebSharing)]
        {
            settings.convert.profile = Profile::Custom(CustomProfile { min_score, ..saved });
            settings.sanitize();
            assert_eq!(settings.convert_profile(), expected);
        }
    }

    #[test]
    fn storage_and_its_journal_history_and_backups_stay_together() {
        let base = Path::new("config");
        let store = SettingsStore::under_config_dir(base);
        let dir = base.join(STORAGE_KEY);
        assert_eq!(store.path(), dir.join(FILE_NAME));
        assert!(store.history_path().starts_with(&dir));
        assert!(store.journal_path().starts_with(&dir));
        assert!(store.backup_dir().starts_with(&dir));
    }

    #[test]
    fn the_usual_folder_has_no_instance_key() {
        let base = directories::BaseDirs::new().expect("user folders");
        assert_eq!(
            SettingsStore::under_config_dir(base.config_dir()).instance_key(),
            None
        );
    }

    #[test]
    fn one_folder_has_one_key_however_it_is_spelled() {
        let dir = tempfile::tempdir().expect("tmp");
        let folder = dir.path().join("Own Settings");
        let other = dir.path().join("Other Settings");
        std::fs::create_dir_all(folder.join("inside")).expect("folder");
        std::fs::create_dir(&other).expect("other");
        let key = |folder: &Path| folder_key(folder, None).expect("not the usual folder");
        let expected = key(&folder);
        assert_eq!(expected.len(), 16);
        assert!(expected.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(key(&other), expected);

        let mut trailing = folder.clone().into_os_string();
        trailing.push(std::path::MAIN_SEPARATOR_STR);
        let mut spellings = vec![
            PathBuf::from(trailing),
            folder.join("."),
            folder.join("inside").join(".."),
        ];
        if cfg!(any(windows, target_os = "macos")) {
            spellings.push(dir.path().join("own settings"));
        }
        let link = dir.path().join("link");
        link_folder(&folder, &link);
        spellings.push(link.clone());
        for spelling in spellings {
            assert_eq!(key(&spelling), expected, "{}", spelling.display());
        }
        // The usual folder, reached another way, is still the usual folder.
        assert_eq!(folder_key(&link, Some(&folder)), None);
        assert_eq!(folder_key(&other, Some(&folder)), Some(key(&other)));
        // A folder that is not there yet still gets a steady key.
        let missing = dir.path().join("missing");
        assert_eq!(key(&missing), key(&missing.join("")));
    }

    /// A junction on Windows, which needs no special rights.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).expect("link");
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .stdout(std::process::Stdio::null())
                .status()
                .expect("mklink")
                .success()
        );
    }

    #[test]
    fn the_key_does_not_change_between_builds() {
        let (folder, expected) = if cfg!(windows) {
            (r"C:\Svelpix\Settings", "c0f57a896474cc48")
        } else {
            ("/srv/svelpix/settings", "7c9a6897203e746f")
        };
        assert_eq!(digest(Path::new(folder)), expected);
    }

    #[test]
    fn roundtrip_and_intent_storage() {
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("sub/settings.toml"));
        let s = Settings {
            language: LanguagePref::Explicit("pt-PT".into()),
            theme: ThemePref::Dark,
            unsigned_copies: true,
            reoptimize_copies: true,
            custom_profiles: BTreeMap::from([("Web 4:4:4".into(), CustomProfile::default())]),
            active_custom: Some("Web 4:4:4".into()),
            output_dir: Some(PathBuf::from("C:/Photos/Optimized")),
            ..Settings::default()
        };
        store.save(&s).expect("save");
        let text = std::fs::read_to_string(store.path()).expect("read");
        assert!(text.contains("language = \"pt-PT\""));
        assert!(text.contains("theme = \"dark\""));
        assert_eq!(
            store.load().0.selected_profile(),
            Profile::Custom(CustomProfile::default())
        );
        assert_eq!(
            parse("profile = 'lossless'").0.selected_profile(),
            Profile::Lossless
        );
        assert_eq!(store.load(), (s, None));
        assert!(!parse("profile = 'balanced'").0.unsigned_copies);
        assert!(!parse("profile = 'balanced'").0.reoptimize_copies);
    }

    #[test]
    fn resize_profiles_persist_and_unknown_selections_are_dropped() {
        use svelpix_core::AspectRatio;
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("settings.toml"));
        let rules = ResizeRules {
            long_edge: 2048,
            aspect: Some(AspectRatio::new(4, 5)),
            ..ResizeRules::default()
        };
        let mut s = Settings {
            resize_profiles: BTreeMap::from([("Blog".into(), rules)]),
            active_resize: Some(ResizeChoice::Custom("Blog".into())),
            ..Settings::default()
        };
        store.save(&s).expect("save");
        let loaded = store.load().0;
        assert_eq!(loaded.selected_resize(), Some(rules));
        assert_eq!(loaded, s);

        s.active_resize = Some(ResizeChoice::Preset("web".into()));
        assert_eq!(s.selected_resize(), resize_preset("web"));
        s.active_resize = Some(ResizeChoice::Preset("poster".into()));
        s.resize_profiles.insert(
            "Bad".into(),
            ResizeRules {
                max_megapixels: -1.0,
                ..ResizeRules::default()
            },
        );
        s.sanitize();
        assert_eq!(s.active_resize, None);
        assert!(!s.resize_profiles.contains_key("Bad"));
        assert!(s.resize_profiles.contains_key("Blog"));
        assert_eq!(parse("profile = 'balanced'").0.active_resize, None);
    }

    #[test]
    fn history_retention_defaults_to_forever_and_keeps_saved_values() {
        assert_eq!(
            parse("[history]\nenabled = true").0.history.retention_days,
            0
        );
        assert_eq!(
            parse("[history]\nretention_days = 365")
                .0
                .history
                .retention_days,
            365
        );
    }

    #[test]
    fn window_preferences_round_trip_reset_and_stay_device_local() {
        let mut settings = Settings {
            restore_window_size: true,
            profile_dropdown: true,
            saved_window_size: Some((1100, 840, true)),
            tray_icon: false,
            close_to_tray: true,
            start_mode: StartMode::Maximized,
            ..Settings::default()
        };
        let encoded = toml::to_string(&settings).expect("serialize");
        assert!(!encoded.contains("start_maximized"));
        let loaded: Settings = toml::from_str(&encoded).expect("deserialize");
        assert_eq!(loaded.restore_window_size, settings.restore_window_size);
        assert_eq!(loaded.profile_dropdown, settings.profile_dropdown);
        assert_eq!(loaded.saved_window_size, Some((1100, 840, true)));
        assert!(!loaded.tray_icon && loaded.close_to_tray);
        assert_eq!(loaded.start_mode, StartMode::Maximized);
        assert_eq!(loaded.clone().for_import().saved_window_size, None);

        settings.saved_window_size = Some((0, 1, false));
        settings.sanitize();
        assert_eq!(settings.saved_window_size, None);
        settings.reset_appearance();
        assert!(!settings.restore_window_size);
        assert!(!settings.profile_dropdown);
        assert_eq!(settings.saved_window_size, None);
        assert!(settings.tray_icon && !settings.close_to_tray);
        assert_eq!(settings.start_mode, StartMode::Window);
    }

    #[test]
    fn migrates_legacy_start_settings_without_errors() {
        let cases = [
            // Released 1.1.0 (no start_mode, no tray fields).
            ("schema_version = 2\n", StartMode::Window, false),
            (
                "schema_version = 2\nstart_maximized = false\n",
                StartMode::Window,
                false,
            ),
            (
                "schema_version = 2\nstart_maximized = true\n",
                StartMode::Maximized,
                false,
            ),
            // Current 1.2.0 pre-release tree combinations.
            (
                "schema_version = 2\nstart_mode = 'window'\nstart_maximized = true\n",
                StartMode::Maximized,
                false,
            ),
            (
                "schema_version = 2\nstart_mode = 'minimized'\nstart_maximized = false\n",
                StartMode::Minimized,
                false,
            ),
            (
                "schema_version = 2\nstart_mode = 'minimized'\nstart_maximized = true\n",
                StartMode::Window,
                false,
            ),
            (
                "schema_version = 2\nstart_mode = 'tray'\n",
                StartMode::Window,
                true,
            ),
            (
                "schema_version = 2\nstart_mode = 'tray'\nstart_maximized = true\n",
                StartMode::Window,
                true,
            ),
            (
                "schema_version = 2\nstart_mode = 'maximized'\n",
                StartMode::Maximized,
                false,
            ),
        ];
        for (input, expected_mode, expected_legacy_tray) in cases {
            let (settings, warning, legacy_tray) = parse_with_legacy_tray(input);
            assert!(warning.is_none(), "unexpected warning for {input:?}");
            assert_eq!(settings.start_mode, expected_mode, "for {input:?}");
            assert_eq!(legacy_tray, expected_legacy_tray, "for {input:?}");
            let written = toml::to_string_pretty(&settings).expect("serialize");
            assert!(!written.contains("start_maximized"));
            assert!(!written.contains("start_mode = \"tray\""));
        }

        // Import also migrates old files cleanly.
        let dir = tempfile::tempdir().expect("tmp");
        let export = dir.path().join("old-1.1.0.toml");
        std::fs::write(&export, "schema_version = 2\nstart_maximized = true\n").expect("write");
        assert_eq!(
            import_settings(&export).expect("import").start_mode,
            StartMode::Maximized
        );
        std::fs::write(&export, "schema_version = 2\nstart_mode = 'tray'\n").expect("write");
        assert_eq!(
            import_settings(&export).expect("import").start_mode,
            StartMode::Window
        );
        std::fs::write(
            &export,
            "schema_version = 2\nstart_mode = 'minimized'\nstart_maximized = true\n",
        )
        .expect("write");
        assert_eq!(
            import_settings(&export).expect("import").start_mode,
            StartMode::Window
        );

        // Invalid types/variants are still rejected cleanly.
        let (_, warning) = parse("start_mode = 'bogus'");
        assert!(matches!(warning, Some(SettingsWarning::Invalid(_))));
        let (_, warning) = parse("start_maximized = 'yes'");
        assert!(matches!(warning, Some(SettingsWarning::Invalid(_))));
    }

    #[test]
    fn copy_and_replacement_choices_persist_with_safe_defaults() {
        let s = Settings::default();
        assert_eq!(s.copy_destination, CopyDestination::SameFolder);
        assert_eq!(s.copy_name_pattern(), None);
        assert!(!s.replace_originals && !s.auto_replace);
        assert_eq!(s.backup_mode, BackupMode::Folder);
        assert_eq!(s.backup_retention_days, 0);
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("settings.toml"));
        let s = Settings {
            copy_destination: CopyDestination::Folder,
            name_pattern: "_small".into(),
            replace_originals: true,
            backup_mode: BackupMode::Trash,
            backup_retention_days: 30,
            auto_replace: true,
            ..Settings::default()
        };
        store.save(&s).expect("save");
        assert_eq!(store.load(), (s, None));
        // Files written before these fields existed keep the safe defaults.
        std::fs::write(&store.path, "output_dir = 'C:/Out'\nauto_optimize = true")
            .expect("write previous settings");
        let (old, warning) = store.load();
        assert!(warning.is_none());
        assert!(!old.replace_originals && !old.auto_replace);
        assert_eq!(old.copy_destination, CopyDestination::SameFolder);
        assert_eq!(old.backup_retention_days, 0);
    }

    #[test]
    fn older_suffixes_become_the_name_pattern() {
        let names = |text: &str| {
            let (s, warning) = parse(text);
            assert!(warning.is_none());
            assert_eq!((&s.copy_suffix, &s.convert.copy_suffix), (&None, &None));
            assert_ne!(
                s.convert.copy_destination,
                ConvertDestination::SameFolderSuffix
            );
            let written = toml::to_string_pretty(&s).expect("write");
            assert!(!written.contains("copy_suffix"));
            assert_eq!(parse(&written).0, s);
            (s.copy_name_pattern(), s.convert.copy_name_pattern())
        };
        let some = |text: &str| Some(text.to_owned());
        // The files 1.0 wrote, with untouched and with edited suffixes.
        assert_eq!(
            names(&format!(
                "copy_suffix = '{}'\n[convert]\ncopy_destination = 'same_folder'\n\
                 copy_suffix = '-converted'",
                default_copy_suffix()
            )),
            (None, None)
        );
        assert_eq!(
            names(
                "copy_suffix = ' (web)'\n[convert]\n\
                 copy_destination = 'same_folder_suffix'\ncopy_suffix = '_c'"
            ),
            (some(" (web)"), some("_c"))
        );
        assert_eq!(
            names("[convert]\ncopy_destination = 'same_folder_suffix'"),
            (None, some("-converted"))
        );
        // Copies in another folder never had the suffix.
        assert_eq!(
            names("copy_destination = 'folder'\ncopy_suffix = '-x'"),
            (None, None)
        );
        assert_eq!(names("copy_suffix = 'a/b'"), (None, None));
    }

    #[test]
    fn size_limits_and_name_patterns_are_kept_in_range() {
        let (s, warning) = parse(
            "max_copy_bytes = 5\nname_pattern = 'a/{name}'\n\
             [convert]\nmax_copy_bytes = 3000000\nname_pattern = ' {name}-{width}w '",
        );
        assert!(warning.is_none());
        assert_eq!(s.max_copy_bytes, Some(COPY_LIMIT_RANGE.0));
        assert_eq!(s.copy_name_pattern(), None);
        assert_eq!(s.convert.max_copy_bytes, Some(3_000_000));
        assert_eq!(
            s.convert.copy_name_pattern().as_deref(),
            Some("{name}-{width}w")
        );
        let old = parse("profile = 'balanced'").0;
        assert_eq!((old.max_copy_bytes, old.strip_location), (None, false));
    }

    #[test]
    fn missing_file_gives_defaults_without_warning() {
        let dir = tempfile::tempdir().expect("tmp");
        let (s, w) = SettingsStore::at(dir.path().join("none.toml")).load();
        assert_eq!(s, Settings::default());
        assert_eq!(s.language, LanguagePref::System);
        assert_eq!(s.theme, ThemePref::System);
        assert!(w.is_none());
    }

    #[test]
    fn legacy_settings_and_partial_format_tables_default_to_enabled() {
        let (legacy, warning) = parse("schema_version = 1\nrecursive = false");
        assert!(warning.is_none());
        assert!(!legacy.recursive);
        assert_eq!(legacy.formats, FormatSet::default());
        assert_eq!(legacy.codecs.png_level, 2);
        assert_eq!(legacy.codecs.avif_speed, 8);
        assert_eq!(legacy.codecs.jxl_effort, None);
        assert!(legacy.formats.jpeg);
        // A format table written before these formats existed keeps them on.
        let (older, warning) = parse("schema_version = 2\n[formats]\njpeg = true\nbmp = false");
        assert!(warning.is_none());
        for format in [
            svelpix_core::ImageFormat::Svg,
            svelpix_core::ImageFormat::Ico,
            svelpix_core::ImageFormat::Tga,
            svelpix_core::ImageFormat::Qoi,
            svelpix_core::ImageFormat::Pnm,
        ] {
            assert!(older.formats.enabled(format), "{format:?}");
        }
        let (mut settings, warning) = parse("schema_version = 2\n[formats]\ngif = false");
        assert!(warning.is_none());
        assert_eq!(
            settings.formats,
            FormatSet {
                gif: false,
                ..Default::default()
            }
        );
        assert!(settings.formats.jpeg);
        settings.formats.jpeg = false;
        settings.formats.bmp = false;
        settings.codecs = svelpix_core::CodecOptions {
            png_level: 6,
            avif_speed: 4,
            jxl_effort: Some(10),
        };
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("export.toml");
        export_settings(&settings, &path).expect("export");
        assert_eq!(
            import_settings(&path).expect("import").formats,
            settings.formats
        );
        assert_eq!(
            import_settings(&path).expect("import codec options").codecs,
            settings.codecs
        );
        settings.reset_all();
        assert_eq!(settings.formats, FormatSet::default());
        assert_eq!(settings.codecs, svelpix_core::CodecOptions::default());
    }

    #[test]
    fn invalid_values_recover_with_warning() {
        let (s, w) = parse("language = \"not a tag!\"\ntheme = \"dark\"");
        assert_eq!(s, Settings::default());
        assert!(matches!(w, Some(SettingsWarning::Invalid(_))));
        let (_, w) = parse("theme = \"purple\"");
        assert!(matches!(w, Some(SettingsWarning::Invalid(_))));
    }

    #[test]
    fn invalid_file_is_backed_up_before_defaults_are_saved() {
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("settings.toml"));
        std::fs::write(store.path(), "theme = \"purple\"").expect("write");
        let (s, w) = store.load();
        assert_eq!(s, Settings::default());
        assert!(matches!(w, Some(SettingsWarning::Invalid(ref m)) if m.contains("copy kept")));
        store.save(&s).expect("save");
        let backup = std::fs::read_to_string(dir.path().join(INVALID_BACKUP_NAME)).expect("backup");
        assert_eq!(backup, "theme = \"purple\"");
    }

    #[test]
    fn watched_folders_round_trip_and_default_off_for_old_files() {
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("settings.toml"));
        let old = parse("schema_version = 1\ntheme = \"dark\"").0;
        assert!(old.watched_folders.is_empty());
        assert_eq!(old.theme, ThemePref::Dark);
        let mut settings = Settings {
            custom_profiles: BTreeMap::from([("Web".into(), CustomProfile::default())]),
            ..old
        };
        settings.watched_folders = vec![
            WatchedFolder {
                output_dir: Some(dir.path().join("Optimized")),
                formats: FormatSet {
                    jpeg: false,
                    ..FormatSet::default()
                },
                replace_originals: true,
                backup_mode: BackupMode::Trash,
                backup_folder: Some(dir.path().join("Photo backups")),
                recursive: false,
                initial_scan: true,
                max_copy_bytes: Some(2_000_000),
                name_pattern: "-web".into(),
                strip_location: true,
                profile: ProfileChoice::Custom("Web".into()),
                resize: Some(ResizeChoice::Preset("web".into())),
                ..settings.watched_folder(dir.path().join("Férias"))
            },
            WatchedFolder {
                enabled: false,
                ..settings.watched_folder(dir.path().join("offline"))
            },
        ];
        store.save(&settings).expect("save");
        let (loaded, warning) = store.load();
        assert!(warning.is_none());
        assert_eq!(loaded.watched_folders, settings.watched_folders);
        // Migrating a removed start option keeps everything else.
        let text = toml::to_string_pretty(&loaded).expect("serialize");
        let migrated = parse(&format!("start_maximized = true\n{text}"));
        let expected = Settings {
            start_mode: StartMode::Maximized,
            ..loaded
        };
        assert_eq!(migrated, (expected, None));

        settings.replace_watched_profile("Web", Some("Small"));
        let choice = |s: &Settings| s.watched_folders[0].profile.clone();
        assert_eq!(choice(&settings), ProfileChoice::Custom("Small".into()));
        // A profile that is gone falls back to the built-in selection.
        settings.sanitize();
        assert_eq!(choice(&settings), ProfileChoice::Builtin(Profile::Balanced));
    }

    /// What a watched folder processed in 1.2.0.
    const BEFORE_1_3: FormatSet = FormatSet {
        jpeg: true,
        png: true,
        webp: true,
        avif: true,
        heif: true,
        jxl: true,
        tiff: true,
        gif: true,
        bmp: true,
        svg: false,
        ico: false,
        icns: false,
        tga: false,
        qoi: false,
        pnm: false,
    };

    /// 1.2.0 saved no formats for a folder. Unreleased builds saved every box,
    /// all ticked unless the user changed one.
    #[test]
    fn folders_saved_before_1_3_keep_the_formats_they_processed() {
        let all = toml::to_string(&FormatSet::default()).expect("formats");
        let (settings, warning) = parse(&format!(
            "[[watched_folders]]\npath = '1.2.0'\nreplace_originals = true\n\
             [[watched_folders]]\npath = 'untouched'\n[watched_folders.formats]\n{all}\
             [[watched_folders]]\npath = 'chosen'\n\
             [watched_folders.formats]\njpeg = false\nfuture_format = false",
        ));
        assert!(warning.is_none(), "{warning:?}");
        let formats: Vec<_> = settings.watched_folders.iter().map(|f| f.formats).collect();
        assert_eq!(
            formats,
            [
                BEFORE_1_3,
                BEFORE_1_3,
                FormatSet {
                    jpeg: false,
                    ..FormatSet::default()
                }
            ]
        );
    }

    #[test]
    fn a_new_watched_folder_processes_every_format_and_stays_that_way() {
        let mut settings = Settings::default();
        let folder = settings.watched_folder("new".into());
        assert_eq!(folder.formats, FormatSet::default());
        assert!(settings.watched_has_formats(&folder));
        settings.watched_folders = vec![folder];
        let (loaded, warning) = parse(&toml::to_string_pretty(&settings).expect("serialize"));
        assert!(warning.is_none(), "{warning:?}");
        assert_eq!(loaded.watched_folders, settings.watched_folders);

        let folder = &mut settings.watched_folders[0];
        for format in svelpix_core::ImageFormat::SWITCHABLE {
            folder.formats.set(format, false);
        }
        assert!(!settings.watched_has_formats(&settings.watched_folders[0]));
    }

    /// 1.2.0 resets every setting when Convert names a format it does not
    /// know, so the icon targets travel beside one it does.
    #[test]
    fn icon_targets_are_stored_in_a_way_1_2_0_can_read() {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Known {
            Png,
        }
        #[derive(Deserialize)]
        struct OldConvert {
            format: Known,
        }
        #[derive(Deserialize)]
        struct Old {
            convert: OldConvert,
        }

        for format in [ExportFormat::Ico, ExportFormat::Icns] {
            let mut settings = Settings::default();
            settings.convert.format = format;
            let text = toml::to_string_pretty(&settings).expect("serialize");
            let old: Old = toml::from_str(&text).expect("1.2.0 reads it");
            assert!(matches!(old.convert.format, Known::Png));
            let (loaded, warning) = parse(&text);
            assert!(warning.is_none(), "{warning:?}");
            assert_eq!(loaded.convert, settings.convert);
        }
        // Written by unreleased builds.
        for (stored, format) in [("ico", ExportFormat::Ico), ("icns", ExportFormat::Icns)] {
            let (loaded, warning) = parse(&format!("[convert]\nformat = '{stored}'"));
            assert!(warning.is_none(), "{warning:?}");
            assert_eq!(loaded.convert.format, format);
        }
        // A format chosen since wins over a leftover icon name, and a name
        // from a later version is not an error.
        for text in [
            "[convert]\nformat = 'webp'\nicon_format = 'ico'",
            "[convert]\nformat = 'webp'\nicon_format = 'future'",
        ] {
            let (loaded, warning) = parse(text);
            assert!(warning.is_none(), "{warning:?}");
            assert_eq!(loaded.convert.format, ExportFormat::Webp);
        }
    }

    #[test]
    fn a_group_of_watched_folders_keeps_its_options_and_the_optimize_settings() {
        let (settings, warning) = parse(
            "schema_version = 2\ntheme = 'dark'\nprofile = 'lossless'\nstrip_location = true
             [watched_folders]\nenabled = true\nfolders = ['a', 'b']\noutput_dir = 'out'
             recursive = false\ninitial_scan = false",
        );
        assert!(warning.is_none());
        assert_eq!(settings.theme, ThemePref::Dark);
        let [a, b] = settings.watched_folders.as_slice() else {
            panic!("two folders");
        };
        assert_eq!((a.path.to_str(), b.path.to_str()), (Some("a"), Some("b")));
        assert!(a.enabled && !a.recursive && a.strip_location);
        assert!(!a.replace_originals);
        assert_eq!(a.output_dir, Some("out".into()));
        assert_eq!(a.backup_folder, None);
        assert_eq!(a.profile, ProfileChoice::Builtin(Profile::Lossless));
    }

    #[test]
    fn import_drops_destructive_choices_and_clamps_values() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("export.toml");
        let s = Settings {
            replace_originals: true,
            auto_replace: true,
            backup_mode: BackupMode::None,
            backup_retention_days: 45,
            watched_folders: vec![Settings::default().watched_folder(dir.path().into())],
            output_dir: Some(dir.path().join("missing")),
            ui_scale: 500,
            theme: ThemePref::Dark,
            scrollbars: ScrollbarPref::WhileScrolling,
            resource_mode: ResourceMode::Quiet,
            exclude: vec!["*.tmp".into(), "  ".into()],
            ..Settings::default()
        };
        export_settings(&s, &path).expect("export");
        let imported = import_settings(&path).expect("import");
        assert!(!imported.replace_originals && !imported.auto_replace);
        assert_eq!(imported.backup_mode, BackupMode::Folder);
        assert_eq!(imported.backup_retention_days, 0);
        assert!(imported.watched_folders.is_empty());
        assert_eq!(imported.output_dir, None);
        assert_eq!(imported.ui_scale, UI_SCALE_RANGE.1);
        assert_eq!(imported.theme, ThemePref::Dark);
        assert_eq!(imported.scrollbars, ScrollbarPref::WhileScrolling);
        assert_eq!(imported.resource_mode, ResourceMode::Quiet);
        assert_eq!(imported.exclude, vec!["*.tmp".to_owned()]);

        std::fs::write(&path, "theme = \"purple\"").expect("w");
        assert!(import_settings(&path).is_err());
        std::fs::write(&path, "schema_version = 99").expect("w");
        assert!(import_settings(&path).is_err());
    }

    #[test]
    fn scrollbar_preference_loads_legacy_settings_and_round_trips() {
        let dir = tempfile::tempdir().expect("tmp");
        let store = SettingsStore::at(dir.path().join("settings.toml"));
        std::fs::write(store.path(), "schema_version = 2\ntheme = 'dark'").expect("legacy");
        let (mut settings, warning) = store.load();
        assert!(warning.is_none());
        assert_eq!(settings.theme, ThemePref::Dark);
        assert_eq!(settings.scrollbars, ScrollbarPref::System);

        for pref in [
            ScrollbarPref::Always,
            ScrollbarPref::WhileScrolling,
            ScrollbarPref::System,
        ] {
            settings.scrollbars = pref;
            store.save(&settings).expect("save");
            let (loaded, warning) = store.load();
            assert!(warning.is_none());
            assert_eq!(loaded.scrollbars, pref);
        }
    }

    #[test]
    fn resets_keep_their_scope() {
        let mut s = Settings {
            theme: ThemePref::Dark,
            scrollbars: ScrollbarPref::Always,
            ui_scale: 150,
            profile: Profile::Lossless,
            onboarding_complete: true,
            ..Settings::default()
        };
        s.reset_appearance();
        assert_eq!(s.scrollbars, ScrollbarPref::System);
        assert_eq!(
            (s.theme, s.ui_scale, s.profile),
            (ThemePref::System, 100, Profile::Lossless)
        );
        s.scrollbars = ScrollbarPref::WhileScrolling;
        s.reset_all();
        assert_eq!(s.scrollbars, ScrollbarPref::System);
        assert_eq!(s.profile, Profile::Balanced);
        assert!(s.onboarding_complete);
    }

    #[test]
    fn version_one_files_load_with_new_defaults() {
        let (s, w) = parse("schema_version = 1\ntheme = \"dark\"");
        assert!(w.is_none());
        assert_eq!(s.schema_version, 2);
        assert_eq!(s.ui_scale, 100);
        assert_eq!(s.resource_mode, ResourceMode::Balanced);
        assert!(s.restore_queue);
        // Closing still quits after an update that brings the tray icon.
        assert!(s.tray_icon && !s.close_to_tray);
        assert_eq!(s.start_mode, StartMode::Window);
    }

    #[test]
    fn migrates_unversioned_and_partial_files() {
        let (s, w) = parse("theme = \"light\"");
        assert!(w.is_none());
        assert_eq!(s.theme, ThemePref::Light);
        assert_eq!(s.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(s.language, LanguagePref::System);
    }
}
