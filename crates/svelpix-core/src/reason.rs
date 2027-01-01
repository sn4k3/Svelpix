//! Stable, language-neutral reason codes for skips and failures.
//!
//! The serialized form (`SCREAMING_SNAKE_CASE`) is a public machine contract
//! shared by the CLI JSON output, MCP results and history. Never rename a
//! variant; add new ones instead. Localized messages live in `svelpix-i18n`
//! under `reason.<code-in-kebab-case>` keys.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReasonCode {
    UnsupportedFormat,
    InvalidContainer,
    UnsupportedJpegVariant,
    UnsupportedHdrVariant,
    ContentCredentials,
    UnsupportedMotionPhoto,
    UnknownAuxiliaryData,
    UnsupportedMetadataLayout,
    UnsupportedOperation,
    HdrValidationUnavailable,
    QualityThresholdNotMet,
    InsufficientSavings,
    MetadataIntegrityFailed,
    DecodeFailed,
    EncodeFailed,
    SourceChanged,
    ResourceLimit,
    OutputCollision,
    ReadFailed,
    WriteFailed,
    PathNotAllowed,
    LinkSkipped,
    Cancelled,
    /// The source is byte-identical to an output this app wrote earlier
    /// (local history), so it is not recompressed.
    AlreadyOptimized,
    /// The embedded ICC profile cannot be interpreted for quality scoring
    /// (LUT-based, CMYK, Lab connection space or malformed). Lossless
    /// optimization is still possible.
    UnsupportedColorProfile,
    /// A file with the output name already holds exactly the bytes this run
    /// produced (an earlier copy with the same settings), so no duplicate
    /// is written.
    IdenticalOutputExists,
    /// Another optimizer (for example JPEGmini) left its signature comment,
    /// so the photo is already compressed. Skipped unless the policy
    /// includes such files.
    OptimizedByOtherTool,
    FormatDisabled,
    CodecUnavailable,
    ConversionSameFormat,
    ConversionAlphaUnsupported,
    /// No acceptable copy fits the requested file size.
    SizeLimitNotMet,
    /// A font the image names is not installed, so it would render
    /// differently.
    FontUnavailable,
    /// The image needs a file or address outside itself, which is never
    /// fetched.
    ExternalReference,
    /// The image holds scripts or animation that a copy could not reproduce.
    ActiveContent,
    /// The file holds several images and the operation keeps only one.
    MultipleImagesUnsupported,
    /// The picture has fewer pixels a side than the output format's codec
    /// can write.
    ImageTooSmall,
    /// A system codec gave no answer within its time limit, which happens
    /// when memory runs out.
    CodecNotResponding,
}

impl ReasonCode {
    pub const ALL: [Self; 38] = [
        Self::UnsupportedFormat,
        Self::InvalidContainer,
        Self::UnsupportedJpegVariant,
        Self::UnsupportedHdrVariant,
        Self::ContentCredentials,
        Self::UnsupportedMotionPhoto,
        Self::UnknownAuxiliaryData,
        Self::UnsupportedMetadataLayout,
        Self::UnsupportedOperation,
        Self::HdrValidationUnavailable,
        Self::QualityThresholdNotMet,
        Self::InsufficientSavings,
        Self::MetadataIntegrityFailed,
        Self::DecodeFailed,
        Self::EncodeFailed,
        Self::SourceChanged,
        Self::ResourceLimit,
        Self::OutputCollision,
        Self::ReadFailed,
        Self::WriteFailed,
        Self::PathNotAllowed,
        Self::LinkSkipped,
        Self::Cancelled,
        Self::AlreadyOptimized,
        Self::UnsupportedColorProfile,
        Self::IdenticalOutputExists,
        Self::OptimizedByOtherTool,
        Self::FormatDisabled,
        Self::CodecUnavailable,
        Self::ConversionSameFormat,
        Self::ConversionAlphaUnsupported,
        Self::SizeLimitNotMet,
        Self::FontUnavailable,
        Self::ExternalReference,
        Self::ActiveContent,
        Self::MultipleImagesUnsupported,
        Self::ImageTooSmall,
        Self::CodecNotResponding,
    ];

    /// Stable machine code, e.g. `UNSUPPORTED_HDR_VARIANT`.
    pub fn code(self) -> &'static str {
        match self {
            Self::UnsupportedFormat => "UNSUPPORTED_FORMAT",
            Self::InvalidContainer => "INVALID_CONTAINER",
            Self::UnsupportedJpegVariant => "UNSUPPORTED_JPEG_VARIANT",
            Self::UnsupportedHdrVariant => "UNSUPPORTED_HDR_VARIANT",
            Self::ContentCredentials => "CONTENT_CREDENTIALS",
            Self::UnsupportedMotionPhoto => "UNSUPPORTED_MOTION_PHOTO",
            Self::UnknownAuxiliaryData => "UNKNOWN_AUXILIARY_DATA",
            Self::UnsupportedMetadataLayout => "UNSUPPORTED_METADATA_LAYOUT",
            Self::UnsupportedOperation => "UNSUPPORTED_OPERATION",
            Self::HdrValidationUnavailable => "HDR_VALIDATION_UNAVAILABLE",
            Self::QualityThresholdNotMet => "QUALITY_THRESHOLD_NOT_MET",
            Self::InsufficientSavings => "INSUFFICIENT_SAVINGS",
            Self::MetadataIntegrityFailed => "METADATA_INTEGRITY_FAILED",
            Self::DecodeFailed => "DECODE_FAILED",
            Self::EncodeFailed => "ENCODE_FAILED",
            Self::SourceChanged => "SOURCE_CHANGED",
            Self::ResourceLimit => "RESOURCE_LIMIT",
            Self::OutputCollision => "OUTPUT_COLLISION",
            Self::ReadFailed => "READ_FAILED",
            Self::WriteFailed => "WRITE_FAILED",
            Self::PathNotAllowed => "PATH_NOT_ALLOWED",
            Self::LinkSkipped => "LINK_SKIPPED",
            Self::Cancelled => "CANCELLED",
            Self::AlreadyOptimized => "ALREADY_OPTIMIZED",
            Self::UnsupportedColorProfile => "UNSUPPORTED_COLOR_PROFILE",
            Self::IdenticalOutputExists => "IDENTICAL_OUTPUT_EXISTS",
            Self::OptimizedByOtherTool => "OPTIMIZED_BY_OTHER_TOOL",
            Self::FormatDisabled => "FORMAT_DISABLED",
            Self::CodecUnavailable => "CODEC_UNAVAILABLE",
            Self::ConversionSameFormat => "CONVERSION_SAME_FORMAT",
            Self::ConversionAlphaUnsupported => "CONVERSION_ALPHA_UNSUPPORTED",
            Self::SizeLimitNotMet => "SIZE_LIMIT_NOT_MET",
            Self::FontUnavailable => "FONT_UNAVAILABLE",
            Self::ExternalReference => "EXTERNAL_REFERENCE",
            Self::ActiveContent => "ACTIVE_CONTENT",
            Self::MultipleImagesUnsupported => "MULTIPLE_IMAGES_UNSUPPORTED",
            Self::ImageTooSmall => "IMAGE_TOO_SMALL",
            Self::CodecNotResponding => "CODEC_NOT_RESPONDING",
        }
    }

    /// Localization key, e.g. `reason-unsupported-hdr-variant`.
    pub fn l10n_key(self) -> String {
        format!(
            "reason-{}",
            self.code().to_ascii_lowercase().replace('_', "-")
        )
    }

    /// True when the outcome is an expected skip rather than a failure.
    pub fn is_expected_skip(self) -> bool {
        !matches!(
            self,
            Self::DecodeFailed
                | Self::EncodeFailed
                | Self::ReadFailed
                | Self::WriteFailed
                | Self::MetadataIntegrityFailed
                | Self::SourceChanged
                | Self::CodecNotResponding
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_matches_serde() {
        for r in ReasonCode::ALL {
            let json = serde_json::to_string(&r).expect("ser");
            assert_eq!(json, format!("\"{}\"", r.code()));
        }
    }
}
