//! Read-only access to the same conversions that a Convert batch writes.

use std::io::Read as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_core::export::Exported;
use svelpix_core::optimize::CopyOptimization;
use svelpix_core::{ExportFormat, ExportOutcome, ImageFormat, Profile, ReasonCode, export};

use crate::Settings;
use crate::batch::{MemoryBudget, conversion_memory, working_memory};
use crate::request::{is_lossless_conversion, scored_profile};

/// Display and processing order. The original, if listed here, is skipped.
pub const TARGETS: [ExportFormat; 9] = [
    ExportFormat::Jpeg,
    ExportFormat::Png,
    ExportFormat::Webp,
    ExportFormat::Avif,
    ExportFormat::Jxl,
    ExportFormat::Heic,
    ExportFormat::Gif,
    ExportFormat::Tiff,
    ExportFormat::Bmp,
];

/// Whether converting to `format` with either profile gives the same result.
/// Lossless and Maximum Quality are the same for a format that needs a score.
/// An `exact` result of a format that is always lossless fits every profile.
pub fn same_conversion(format: ExportFormat, a: Profile, b: Profile, exact: bool) -> bool {
    match [a, b].map(|profile| is_lossless_conversion(format, profile)) {
        [false, false] => scored_profile(a) == scored_profile(b),
        [true, true] => exact || a == b,
        _ => false,
    }
}

/// A snapshot of one input and its Convert settings. Targets can be converted
/// at the same time: they share one memory budget, as the files of a batch do.
/// Callers decide which encoded results to keep for preview.
#[derive(Debug)]
pub struct ComparisonSource {
    data: Vec<u8>,
    format: ImageFormat,
    settings: Settings,
    budget: MemoryBudget,
}

impl ComparisonSource {
    pub fn read(path: &Path, settings: Settings, cancel: &AtomicBool) -> Result<Self, ReasonCode> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ReasonCode::Cancelled);
        }
        let (_, policy) =
            settings.conversion_settings(ExportFormat::Jpeg, settings.convert_profile());
        let meta = std::fs::symlink_metadata(path).map_err(|_| ReasonCode::ReadFailed)?;
        if meta.file_type().is_symlink() {
            return Err(ReasonCode::LinkSkipped);
        }
        if !meta.is_file() {
            return Err(ReasonCode::ReadFailed);
        }
        let limit = policy.limits.max_file_bytes;
        if meta.len() > limit {
            return Err(ReasonCode::ResourceLimit);
        }
        let mut file = std::fs::File::open(path)
            .map_err(|_| ReasonCode::ReadFailed)?
            .take(limit.saturating_add(1));
        let mut data = Vec::new();
        let mut chunk = vec![0; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(ReasonCode::Cancelled);
            }
            let read = file.read(&mut chunk).map_err(|_| ReasonCode::ReadFailed)?;
            if read == 0 {
                break;
            }
            if data.len() as u64 + read as u64 > limit {
                return Err(ReasonCode::ResourceLimit);
            }
            data.extend_from_slice(&chunk[..read]);
        }
        Ok(Self {
            format: svelpix_core::sniff_format(&data),
            data,
            settings,
            budget: MemoryBudget::new(policy.limits.memory_budget_bytes),
        })
    }

    pub fn format(&self) -> ImageFormat {
        self.format
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// The score a conversion to `format` aims for. A copy can miss it when
    /// Convert keeps every result or limits the file size.
    pub fn target_score(&self, format: ExportFormat, profile: Profile) -> f64 {
        self.settings
            .conversion_settings(format, profile)
            .0
            .min_score
    }

    pub fn convert(
        &self,
        format: ExportFormat,
        profile: Profile,
        cancel: &AtomicBool,
    ) -> Result<Exported, ReasonCode> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ReasonCode::Cancelled);
        }
        if format == ExportFormat::Auto || format.image_format() == self.format {
            return Err(if format == ExportFormat::Auto {
                ReasonCode::UnsupportedOperation
            } else {
                ReasonCode::ConversionSameFormat
            });
        }
        if !format.supported() {
            return Err(ReasonCode::CodecUnavailable);
        }
        let (options, policy) = self.settings.conversion_settings(format, profile);
        if !policy.formats.enabled(self.format) {
            return Err(ReasonCode::FormatDisabled);
        }
        let copy = CopyOptimization::new(&self.data, &policy, None);
        let header = copy.inspect();
        let need = working_memory(&header, self.data.len() as u64, policy.profile, false)
            .max(conversion_memory(&self.data, &options, &policy, &header));
        if need > policy.limits.memory_budget_bytes {
            return Err(ReasonCode::ResourceLimit);
        }
        let Some(_reserved) = self.budget.reserve(need, cancel) else {
            return Err(ReasonCode::Cancelled);
        };
        let result = export(&self.data, &options, &policy, cancel);
        if cancel.load(Ordering::Relaxed) {
            return Err(ReasonCode::Cancelled);
        }
        match result.outcome {
            ExportOutcome::Exported(copy) => Ok(copy),
            ExportOutcome::Skipped(skip) => Err(skip.reason),
        }
    }
}
