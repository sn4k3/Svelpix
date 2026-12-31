//! Batch requests built from the saved settings. The desktop window and its
//! Explorer background mode both start here, so the same settings always give
//! the same result.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svelpix_core::{CustomProfile, ExportFormat, ExportOptions, OptimizationPolicy, Profile};

use crate::naming::profile_text;
use crate::settings::{
    BackupMode, ConvertDestination, ConvertSettings, CopyDestination, Settings, SettingsStore,
    WatchedFolder, backup_folder_name, default_copy_suffix,
};
use crate::watch::WatchOutput;
use crate::{BatchRequest, CollisionPolicy, DiscoveryFilter, Operation};

/// The built-in profiles in the order every list shows them.
pub const BUILTIN_PROFILES: [Profile; 6] = [
    Profile::Lossless,
    Profile::MaximumQuality,
    Profile::Balanced,
    Profile::HighCompression,
    Profile::MaximumCompression,
    Profile::WebSharing,
];

/// A profile by reference: built in, or a saved custom one by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileChoice {
    Builtin(Profile),
    Custom(String),
}

/// Why the settings cannot start a batch yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    #[error("no output folder chosen")]
    OutputRequired,
    #[error("the name or suffix is not usable in a file name")]
    InvalidName,
    #[error("this build or system cannot write the target format")]
    UnsupportedFormat,
}

/// Whether copies are lossless: always for lossless-only formats, and with
/// the Lossless profile for formats that can be either.
pub fn is_lossless_conversion(format: ExportFormat, profile: Profile) -> bool {
    format.always_lossless() || (format.supports_lossless() && profile == Profile::Lossless)
}

/// The profile a conversion really uses: Lossless for lossless copies,
/// otherwise a scored one.
fn conversion_profile(format: ExportFormat, profile: Profile) -> Profile {
    if is_lossless_conversion(format, profile) {
        Profile::Lossless
    } else {
        scored_profile(profile)
    }
}

/// The scored profile for formats without lossless coding: Lossless falls
/// back to Maximum Quality.
pub fn scored_profile(profile: Profile) -> Profile {
    if profile == Profile::Lossless {
        Profile::MaximumQuality
    } else {
        profile
    }
}

impl ConvertSettings {
    pub fn has_invalid_name(&self) -> bool {
        checked(self.copy_name_pattern()).is_err()
    }
}

/// A usable pattern, or the reason the batch cannot start.
fn checked(pattern: Option<String>) -> Result<Option<String>, RequestError> {
    match pattern {
        Some(p) if !crate::naming::is_valid_pattern(&p) => Err(RequestError::InvalidName),
        pattern => Ok(pattern),
    }
}

/// `copy_suffix` and `name_pattern` of a request that writes next to the
/// sources. Plain text is a suffix, which later runs recognize; `usual` is the
/// suffix without a choice.
fn beside_source(name: Option<String>, usual: String) -> (Option<String>, Option<String>) {
    match name {
        Some(suffix) if !suffix.contains('{') => (Some(suffix), None),
        name => (Some(usual), name),
    }
}

impl Settings {
    /// Every profile on offer: the built-in ones, then the custom ones.
    pub fn profile_choices(&self) -> Vec<(ProfileChoice, Profile)> {
        BUILTIN_PROFILES
            .into_iter()
            .map(|profile| (ProfileChoice::Builtin(profile), profile))
            .chain(self.custom_profiles.iter().map(|(name, custom)| {
                (
                    ProfileChoice::Custom(name.clone()),
                    Profile::Custom(*custom),
                )
            }))
            .collect()
    }

    /// Saved custom profiles that can be asked for by name, as the command
    /// line and the MCP server do. A hand-edited profile with values out of
    /// range is left out.
    pub fn named_profiles(&self) -> impl Iterator<Item = (&str, CustomProfile)> {
        self.custom_profiles
            .iter()
            .filter(|(_, custom)| custom.is_valid())
            .map(|(name, custom)| (name.as_str(), *custom))
    }

    /// The chosen profile, or `None` when that custom profile is gone.
    pub fn resolve_profile(&self, choice: &ProfileChoice) -> Option<Profile> {
        match choice {
            ProfileChoice::Builtin(profile) => Some(*profile),
            ProfileChoice::Custom(name) => self
                .custom_profiles
                .get(name)
                .map(|custom| Profile::Custom(*custom)),
        }
    }

    /// Name of the saved custom profile with these values, `preferred` first.
    fn custom_name(&self, profile: Profile, preferred: Option<&String>) -> Option<String> {
        let Profile::Custom(custom) = profile else {
            return None;
        };
        preferred
            .and_then(|name| self.custom_profiles.get_key_value(name))
            .into_iter()
            .chain(&self.custom_profiles)
            .find(|(_, saved)| **saved == custom)
            .map(|(name, _)| name.clone())
    }

    /// What `{profile}` stands for in the names of optimized copies.
    pub fn copy_profile_text(&self) -> String {
        let profile = self.selected_profile();
        let name = self.custom_name(profile, self.active_custom.as_ref());
        profile_text(profile, name.as_deref())
    }

    /// What `{profile}` stands for in the names of converted copies.
    pub fn convert_profile_text(&self) -> String {
        let profile = conversion_profile(self.convert.format, self.convert_profile());
        let name = self.custom_name(profile, self.convert.active_custom.as_ref());
        profile_text(profile, name.as_deref())
    }

    /// Optimized copies go next to their sources.
    pub fn same_folder_copies(&self) -> bool {
        !self.replace_originals && self.copy_destination == CopyDestination::SameFolder
    }

    /// Chosen output folder, only when copies go to a folder.
    pub fn copy_output_dir(&self) -> Option<&PathBuf> {
        self.output_dir
            .as_ref()
            .filter(|_| !self.replace_originals && self.copy_destination == CopyDestination::Folder)
    }

    /// Copies go to a folder that has not been chosen yet.
    pub fn needs_output_dir(&self) -> bool {
        !self.replace_originals
            && self.copy_destination == CopyDestination::Folder
            && self.output_dir.is_none()
    }

    /// Where replaced originals are backed up, or `None` without backups.
    pub fn backup_directory(&self, store: Option<&SettingsStore>) -> Option<PathBuf> {
        self.backup_directory_for(self.backup_mode, store)
    }

    /// Where this watched folder backs up replaced originals.
    pub fn watched_backup_directory(
        &self,
        folder: &WatchedFolder,
        store: Option<&SettingsStore>,
    ) -> Option<PathBuf> {
        if folder.backup_mode == BackupMode::Folder
            && let Some(parent) = &folder.backup_folder
        {
            return Some(parent.join(backup_folder_name()));
        }
        self.backup_directory_for(folder.backup_mode, store)
    }

    /// Where replacements using this mode are backed up by default.
    pub fn backup_directory_for(
        &self,
        mode: BackupMode,
        store: Option<&SettingsStore>,
    ) -> Option<PathBuf> {
        let local = || store.map(SettingsStore::backup_dir);
        match mode {
            BackupMode::None => None,
            BackupMode::Trash => local(),
            BackupMode::Folder => self
                .backup_folder
                .as_ref()
                .map(|p| p.join(backup_folder_name()))
                .or_else(local),
        }
    }

    fn base_request(&self, roots: Vec<PathBuf>) -> BatchRequest {
        BatchRequest {
            roots,
            recursive: self.recursive,
            collision: CollisionPolicy::Rename,
            workers: self.resource_mode.workers(self.max_workers),
            filter: DiscoveryFilter {
                exclude: self.exclude.clone(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Optimize `roots` with `profile`. With `replace_originals` the caller
    /// must also set `BatchRequest::in_place`; without it nothing is written.
    pub fn optimize_request(
        &self,
        roots: Vec<PathBuf>,
        profile: Profile,
    ) -> Result<BatchRequest, RequestError> {
        if self.needs_output_dir() {
            return Err(RequestError::OutputRequired);
        }
        let name_pattern = checked(self.copy_name_pattern())?;
        let (copy_suffix, name_pattern) = if self.same_folder_copies() {
            beside_source(name_pattern, default_copy_suffix())
        } else {
            (None, name_pattern)
        };
        let mut req = BatchRequest {
            name_pattern,
            profile_name: self.custom_name(profile, self.active_custom.as_ref()),
            output_dir: self.copy_output_dir().cloned(),
            copy_suffix,
            policy: OptimizationPolicy {
                formats: self.formats,
                codecs: self.codecs,
                unsigned_copies: if self.replace_originals {
                    self.unsigned_in_place
                } else {
                    self.unsigned_copies
                },
                profile,
                min_savings: self.min_savings,
                strip_metadata: self.strip_metadata,
                strip_location: self.strip_location,
                keep_debug_data: !self.strip_debug_data,
                include_externally_optimized: !self.skip_externally_optimized,
                reoptimize_copies: self.reoptimize_copies,
                omit_comment: !self.optimization_comment,
                discard_hdr: self.discard_hdr,
                ..Default::default()
            },
            unsigned_in_place: self.replace_originals && self.unsigned_in_place,
            ..self.base_request(roots)
        };
        // Resize rules and the size limit apply to copies only; photos they
        // leave untouched are optimized as usual.
        if !self.replace_originals {
            let target = profile.min_ssimulacra2().unwrap_or(95.0);
            let options = match (self.selected_resize(), self.max_copy_bytes) {
                (Some(rules), max_bytes) => Some(ExportOptions {
                    optimize_fallback: true,
                    max_bytes,
                    ..ExportOptions::with_rules(rules, target)
                }),
                (None, Some(limit)) => Some(ExportOptions::optimize_to_fit(target, limit)),
                (None, None) => None,
            };
            if let Some(options) = options {
                req.operation = Operation::Export(options);
            }
        }
        Ok(req)
    }

    /// Inputs already discovered in a watched folder, with that folder's
    /// settings. Limits shared by every batch still apply. To replace them the
    /// caller must also set `BatchRequest::in_place`; without it nothing is
    /// written.
    pub fn watched_request(
        &self,
        folder: &WatchedFolder,
        output: WatchOutput,
    ) -> Result<BatchRequest, RequestError> {
        let folder = folder.clone();
        let profile = self
            .resolve_profile(&folder.profile)
            .unwrap_or(self.profile);
        let (replace_originals, output_dir) = match output {
            WatchOutput::Folder(path) => (false, Some(path)),
            WatchOutput::Replace => (true, None),
        };
        let mut formats = self.formats;
        for format in svelpix_core::ImageFormat::SWITCHABLE {
            formats.set(
                format,
                formats.enabled(format) && folder.formats.enabled(format),
            );
        }
        let settings = Self {
            replace_originals,
            formats,
            copy_destination: CopyDestination::Folder,
            output_dir,
            active_custom: match folder.profile {
                ProfileChoice::Custom(name) => Some(name),
                ProfileChoice::Builtin(_) => None,
            },
            active_resize: folder.resize,
            max_copy_bytes: folder.max_copy_bytes,
            name_pattern: folder.name_pattern,
            strip_metadata: folder.strip_metadata,
            strip_location: folder.strip_location,
            strip_debug_data: folder.strip_debug_data,
            discard_hdr: folder.discard_hdr,
            optimization_comment: folder.optimization_comment,
            skip_externally_optimized: folder.skip_externally_optimized,
            reoptimize_copies: folder.reoptimize_copies,
            unsigned_copies: folder.unsigned_copies,
            unsigned_in_place: folder.unsigned_in_place,
            ..self.clone()
        };
        settings.optimize_request(Vec::new(), profile)
    }

    /// Convert `roots` to `format` with `profile`. Never touches originals.
    pub fn convert_request(
        &self,
        roots: Vec<PathBuf>,
        format: ExportFormat,
        profile: Profile,
    ) -> Result<BatchRequest, RequestError> {
        let settings = &self.convert;
        let name_pattern = checked(settings.copy_name_pattern())?;
        if !format.supported() {
            return Err(RequestError::UnsupportedFormat);
        }
        let (output_dir, (copy_suffix, name_pattern)) = match settings.copy_destination {
            ConvertDestination::SameFolder | ConvertDestination::SameFolderSuffix => {
                (None, beside_source(name_pattern, String::new()))
            }
            ConvertDestination::Folder => {
                let folder = settings.output_dir.clone();
                (
                    Some(folder.ok_or(RequestError::OutputRequired)?),
                    (None, name_pattern),
                )
            }
        };
        let (options, policy) = self.conversion_settings(format, profile);
        Ok(BatchRequest {
            output_dir,
            copy_suffix,
            name_pattern,
            profile_name: self.custom_name(policy.profile, settings.active_custom.as_ref()),
            policy,
            operation: Operation::Export(options),
            ..self.base_request(roots)
        })
    }

    /// Settings shared by written conversions and in-memory comparisons.
    pub(crate) fn conversion_settings(
        &self,
        format: ExportFormat,
        profile: Profile,
    ) -> (ExportOptions, OptimizationPolicy) {
        let settings = &self.convert;
        let mut options = ExportOptions::conversion(format);
        options.max_bytes = settings.max_copy_bytes;
        options.lossless = is_lossless_conversion(format, profile);
        options.background = settings.replace_transparency.then_some(settings.background);
        options.drop_unknown_metadata = settings.drop_unknown_metadata;
        // Either every file is converted, or only smaller copies that meet the score.
        options.always_convert = !settings.only_smaller;
        options.require_smaller = settings.only_smaller;
        let scored = scored_profile(profile);
        options.min_score = scored.min_ssimulacra2().unwrap_or(95.);
        // A custom profile also sets the quality and the JPEG encoder options.
        options.custom = match scored {
            Profile::Custom(custom) => Some(custom),
            _ => None,
        };
        options.rules = self
            .resize_rules(settings.active_resize.as_ref())
            .unwrap_or_default();
        (
            options,
            OptimizationPolicy {
                codecs: self.codecs,
                profile: conversion_profile(format, profile),
                strip_metadata: settings.strip_metadata,
                strip_location: settings.strip_location,
                discard_hdr: settings.discard_hdr,
                omit_comment: !settings.optimization_comment,
                ..Default::default()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<PathBuf> {
        vec![PathBuf::from("photo.jpg")]
    }

    #[test]
    fn custom_profiles_are_named_in_requests() {
        let mut s = Settings::default();
        let custom = svelpix_core::CustomProfile::default();
        s.custom_profiles.insert("A".into(), custom);
        s.custom_profiles.insert("B".into(), custom);
        let name = |s: &Settings, profile| {
            let request = s.optimize_request(roots(), profile).expect("request");
            request.profile_name
        };
        assert_eq!(name(&s, Profile::Balanced), None);
        assert_eq!(name(&s, Profile::Custom(custom)).as_deref(), Some("A"));
        s.active_custom = Some("B".into());
        assert_eq!(name(&s, Profile::Custom(custom)).as_deref(), Some("B"));
        assert_eq!(s.copy_profile_text(), "B");
        // A lossless format does not use the chosen profile.
        s.convert.active_custom = Some("B".into());
        s.convert.format = ExportFormat::Png;
        let request = s
            .convert_request(roots(), ExportFormat::Png, Profile::Custom(custom))
            .expect("request");
        assert_eq!(request.profile_name, None);
        assert_eq!(s.convert_profile_text(), "lossless");
    }

    #[test]
    fn requests_need_a_usable_destination() {
        let mut s = Settings {
            copy_destination: CopyDestination::Folder,
            ..Settings::default()
        };
        s.convert.copy_destination = ConvertDestination::Folder;
        let optimize = |s: &Settings| s.optimize_request(roots(), Profile::Balanced);
        let convert =
            |s: &Settings| s.convert_request(roots(), ExportFormat::Webp, Profile::Balanced);
        assert_eq!(optimize(&s).err(), Some(RequestError::OutputRequired));
        assert_eq!(convert(&s).err(), Some(RequestError::OutputRequired));

        s.copy_destination = CopyDestination::SameFolder;
        s.name_pattern = "a/b".into();
        s.convert.copy_destination = ConvertDestination::SameFolder;
        s.convert.name_pattern = "{name}?".into();
        assert_eq!(optimize(&s).err(), Some(RequestError::InvalidName));
        assert_eq!(convert(&s).err(), Some(RequestError::InvalidName));
    }

    #[test]
    fn a_name_without_the_original_one_is_a_suffix() {
        let mut s = Settings::default();
        let names = |s: &Settings| {
            let optimize = s.optimize_request(roots(), Profile::Balanced);
            let convert = s.convert_request(roots(), ExportFormat::Webp, Profile::Balanced);
            [optimize, convert].map(|req| {
                let req = req.expect("request");
                (req.copy_suffix, req.name_pattern)
            })
        };
        let some = |text: &str| Some(text.to_owned());
        let usual = Some(default_copy_suffix());
        assert_eq!(names(&s), [(usual.clone(), None), (some(""), None)]);
        // Plain text stays a suffix that later runs recognize.
        s.name_pattern = " (web) ".into();
        s.convert.name_pattern = "-c".into();
        assert_eq!(names(&s), [(some(" (web)"), None), (some("-c"), None)]);
        s.name_pattern = "-{size}".into();
        s.convert.name_pattern = " {date}_{name}".into();
        assert_eq!(
            names(&s),
            [(usual, some("-{size}")), (some(""), some("{date}_{name}"))]
        );
        // The same field names copies in another folder.
        s.copy_destination = CopyDestination::Folder;
        s.output_dir = Some("out".into());
        s.name_pattern = "-web".into();
        assert_eq!(names(&s)[0], (None, some("-web")));
        s.name_pattern.clear();
        assert_eq!(names(&s)[0], (None, None));
    }

    #[test]
    fn chosen_profile_wins_over_the_saved_one() {
        let s = Settings {
            profile: Profile::Lossless,
            ..Settings::default()
        };
        let req = s
            .optimize_request(roots(), Profile::MaximumCompression)
            .expect("request");
        assert_eq!(req.policy.profile, Profile::MaximumCompression);
        assert_eq!(req.copy_suffix, Some(default_copy_suffix()));
        assert!(req.output_dir.is_none());
    }

    #[test]
    fn replacing_never_carries_a_copy_destination_or_resize() {
        let s = Settings {
            replace_originals: true,
            active_resize: Some(crate::ResizeChoice::Preset("web".into())),
            output_dir: Some("out".into()),
            max_copy_bytes: Some(500_000),
            name_pattern: "{date}_{name}".into(),
            ..Settings::default()
        };
        assert!(s.selected_resize().is_some());
        let req = s
            .optimize_request(roots(), Profile::Balanced)
            .expect("request");
        assert!(req.output_dir.is_none() && req.copy_suffix.is_none());
        assert_eq!(req.operation, Operation::Optimize);
        assert_eq!(req.name_pattern, None);
    }

    #[test]
    fn copies_carry_the_size_limit_name_and_location_choices() {
        assert!(!Settings::default().reoptimize_copies);
        let mut s = Settings {
            max_copy_bytes: Some(500_000),
            name_pattern: "{date}_{name}".into(),
            strip_location: true,
            reoptimize_copies: true,
            ..Settings::default()
        };
        s.convert.max_copy_bytes = Some(2_000_000);
        s.convert.name_pattern = "{name}-{width}w".into();
        let limit = |req: &BatchRequest| match req.operation {
            Operation::Export(options) => options.max_bytes,
            Operation::Optimize => None,
        };
        let optimize = |s: &Settings| s.optimize_request(roots(), Profile::Balanced);
        let req = optimize(&s).expect("request");
        assert_eq!(limit(&req), Some(500_000));
        assert_eq!(req.name_pattern.as_deref(), Some("{date}_{name}"));
        assert!(req.policy.strip_location);
        assert!(req.policy.reoptimize_copies);
        // The limit also holds for resized copies.
        s.active_resize = Some(crate::ResizeChoice::Preset("web".into()));
        assert_eq!(limit(&optimize(&s).expect("request")), Some(500_000));

        let req = s
            .convert_request(roots(), ExportFormat::Webp, Profile::Balanced)
            .expect("request");
        assert_eq!(limit(&req), Some(2_000_000));
        assert_eq!(req.name_pattern.as_deref(), Some("{name}-{width}w"));
        assert!(!req.policy.strip_location, "Convert has its own choice");
        assert!(!req.policy.reoptimize_copies);

        s.name_pattern = "{unknown}".into();
        assert_eq!(optimize(&s).err(), Some(RequestError::InvalidName));
    }

    #[test]
    fn a_watched_folder_uses_its_own_settings() {
        let custom = svelpix_core::CustomProfile::default();
        let mut s = Settings {
            replace_originals: true,
            strip_metadata: true,
            max_copy_bytes: Some(500_000),
            ..Settings::default()
        };
        s.custom_profiles.insert("Web".into(), custom);
        let folder = WatchedFolder {
            profile: ProfileChoice::Custom("Web".into()),
            strip_metadata: false,
            strip_location: true,
            max_copy_bytes: None,
            name_pattern: "-web".into(),
            ..s.watched_folder("in".into())
        };
        let req = s
            .watched_request(&folder, WatchOutput::Folder("out".into()))
            .expect("request");
        assert_eq!(req.output_dir, Some("out".into()));
        assert_eq!(req.name_pattern.as_deref(), Some("-web"));
        assert_eq!(req.profile_name.as_deref(), Some("Web"));
        assert_eq!(req.policy.profile, Profile::Custom(custom));
        assert!(req.policy.strip_location && !req.policy.strip_metadata);
        assert_eq!(req.operation, Operation::Optimize);
        assert!(!req.unsigned_in_place);
    }

    #[test]
    fn conversion_is_lossless_only_where_the_format_can_be() {
        let s = Settings::default();
        let options = |format, profile| {
            let req = s
                .convert_request(roots(), format, profile)
                .expect("request");
            match req.operation {
                Operation::Export(options) => (options.lossless, req.policy.profile),
                Operation::Optimize => panic!("conversion must export"),
            }
        };
        assert_eq!(
            options(ExportFormat::Webp, Profile::Lossless),
            (true, Profile::Lossless)
        );
        assert_eq!(
            options(ExportFormat::Png, Profile::Balanced),
            (true, Profile::Lossless)
        );
        assert_eq!(
            options(ExportFormat::Avif, Profile::Lossless),
            (false, Profile::MaximumQuality)
        );
    }
}
