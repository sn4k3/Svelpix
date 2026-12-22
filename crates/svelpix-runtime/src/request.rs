//! Batch requests built from the saved settings. The desktop window and its
//! Explorer background mode both start here, so the same settings always give
//! the same result.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svelpix_core::{ExportFormat, ExportOptions, OptimizationPolicy, Profile};

use crate::settings::{
    BackupMode, ConvertDestination, ConvertSettings, CopyDestination, Settings, SettingsStore,
    backup_folder_name, is_valid_copy_suffix,
};
use crate::{BatchRequest, CollisionPolicy, DiscoveryFilter, Operation};

/// The built-in profiles in the order every list shows them.
pub const BUILTIN_PROFILES: [Profile; 5] = [
    Profile::Lossless,
    Profile::MaximumQuality,
    Profile::Balanced,
    Profile::HighCompression,
    Profile::MaximumCompression,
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
    #[error("the copy suffix is not usable in a file name")]
    InvalidSuffix,
    #[error("this build or system cannot write the target format")]
    UnsupportedFormat,
}

/// Whether copies are lossless: always for lossless-only formats, and with
/// the Lossless profile for formats that can be either.
pub fn is_lossless_conversion(format: ExportFormat, profile: Profile) -> bool {
    format.always_lossless() || (format.supports_lossless() && profile == Profile::Lossless)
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
    pub fn has_invalid_suffix(&self) -> bool {
        self.copy_destination == ConvertDestination::SameFolderSuffix
            && !is_valid_copy_suffix(&self.copy_suffix)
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
        let local = || store.map(SettingsStore::backup_dir);
        match self.backup_mode {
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
        if self.same_folder_copies() && !is_valid_copy_suffix(&self.copy_suffix) {
            return Err(RequestError::InvalidSuffix);
        }
        let mut req = BatchRequest {
            output_dir: self.copy_output_dir().cloned(),
            copy_suffix: self.same_folder_copies().then(|| self.copy_suffix.clone()),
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
                keep_debug_data: !self.strip_debug_data,
                include_externally_optimized: !self.skip_externally_optimized,
                omit_comment: !self.optimization_comment,
                discard_hdr: self.discard_hdr,
                ..Default::default()
            },
            unsigned_in_place: self.replace_originals && self.unsigned_in_place,
            ..self.base_request(roots)
        };
        // Resize rules apply to copies only; photos they leave untouched are
        // optimized as usual.
        if !self.replace_originals
            && let Some(rules) = self.selected_resize()
        {
            let target = profile.min_ssimulacra2().unwrap_or(95.0);
            req.operation = Operation::Export(ExportOptions {
                optimize_fallback: true,
                ..ExportOptions::with_rules(rules, target)
            });
        }
        Ok(req)
    }

    /// Convert `roots` to `format` with `profile`. Never touches originals.
    pub fn convert_request(
        &self,
        roots: Vec<PathBuf>,
        format: ExportFormat,
        profile: Profile,
    ) -> Result<BatchRequest, RequestError> {
        let settings = &self.convert;
        if settings.has_invalid_suffix() {
            return Err(RequestError::InvalidSuffix);
        }
        if !format.supported() {
            return Err(RequestError::UnsupportedFormat);
        }
        let (copy_suffix, output_dir) = match settings.copy_destination {
            ConvertDestination::SameFolder => (Some(String::new()), None),
            ConvertDestination::SameFolderSuffix => (Some(settings.copy_suffix.clone()), None),
            ConvertDestination::Folder => (
                None,
                Some(
                    settings
                        .output_dir
                        .clone()
                        .ok_or(RequestError::OutputRequired)?,
                ),
            ),
        };
        let mut options = ExportOptions::conversion(format);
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
        Ok(BatchRequest {
            output_dir,
            copy_suffix,
            policy: OptimizationPolicy {
                codecs: self.codecs,
                profile: if options.lossless {
                    Profile::Lossless
                } else {
                    scored
                },
                strip_metadata: settings.strip_metadata,
                discard_hdr: settings.discard_hdr,
                omit_comment: !settings.optimization_comment,
                ..Default::default()
            },
            operation: Operation::Export(options),
            ..self.base_request(roots)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<PathBuf> {
        vec![PathBuf::from("photo.jpg")]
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
        s.copy_suffix = "a/b".into();
        s.convert.copy_destination = ConvertDestination::SameFolderSuffix;
        s.convert.copy_suffix = String::new();
        assert_eq!(optimize(&s).err(), Some(RequestError::InvalidSuffix));
        assert_eq!(convert(&s).err(), Some(RequestError::InvalidSuffix));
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
        assert_eq!(req.copy_suffix.as_deref(), Some(s.copy_suffix.as_str()));
        assert!(req.output_dir.is_none());
    }

    #[test]
    fn replacing_never_carries_a_copy_destination_or_resize() {
        let s = Settings {
            replace_originals: true,
            active_resize: Some(crate::ResizeChoice::Preset("web".into())),
            output_dir: Some("out".into()),
            ..Settings::default()
        };
        assert!(s.selected_resize().is_some());
        let req = s
            .optimize_request(roots(), Profile::Balanced)
            .expect("request");
        assert!(req.output_dir.is_none() && req.copy_suffix.is_none());
        assert_eq!(req.operation, Operation::Optimize);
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
