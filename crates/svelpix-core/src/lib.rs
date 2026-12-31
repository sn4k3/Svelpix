//! Svelpix engine: identity, policies, capability model, optimizer and
//! validation. Independent of any UI, CLI, MCP or OS integration.

pub mod details;
pub mod export;
pub mod formats;
pub mod identity;
pub mod inspect;
mod location;
pub mod optimize;
pub mod policy;
mod prepare;
pub mod reason;
pub mod regions;
mod search;
pub mod validate;

pub use export::{
    AspectRatio, ExportFormat, ExportGeometry, ExportOptions, ExportOutcome, ExportPreset,
    ExportResult, Exported, MIN_FITTED_SCORE, RESIZE_PRESETS, ResizeRules, export, parse_colour,
    plan_geometry, planned_geometry, resize_preset,
};
pub use identity::{Identity, identity};
pub use inspect::{Capability, ImageFormat, Inspection, JpegDescriptor, inspect, sniff_format};
pub use optimize::{
    Candidate, CandidateSummary, CheckStatus, EngineInfo, OptimizeOutcome, OptimizeResult,
    Optimized, Skipped, ValidationCheck, ValidationReport, optimize,
};
pub use policy::{
    CodecOptions, CustomProfile, FormatQualities, FormatQuality, FormatSet, MinSavings,
    OptimizationPolicy, Profile, ResourceLimits, Sampling, estimate_job_memory,
};
pub use reason::ReasonCode;
pub use validate::{SecondaryMetric, ValidationOutcome, validate};

/// Version of machine-readable result schemas (CLI JSON, MCP results).
pub const RESULT_SCHEMA_VERSION: &str = "1.0";
