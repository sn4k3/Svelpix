//! Svelpix runtime: discovery, bounded batch scheduling, the single
//! transactional output writer and persistent settings. Shared by the CLI,
//! desktop app and MCP server so every surface enforces the same policies.

pub mod batch;
pub mod compare_formats;
pub mod discover;
pub mod history;
pub mod naming;
pub mod originals;
pub mod paths;
pub mod queue;
pub mod replace;
pub mod report;
pub mod request;
pub mod settings;
pub mod watch;
pub mod writer;

pub use batch::{
    BatchControl, BatchEvent, BatchRequest, BatchSummary, FileResult, FileStatus, MemoryBudget,
    MemoryReservation, Operation, ResourceMode, auto_workers, process_file, run_batch,
};
pub use discover::{DiscoveredFile, Discovery, DiscoveryFilter, discover};
pub use history::{
    History, HistoryError, HistoryFilter, HistoryInsights, HistorySettings, HistoryStats,
    MonthSavings, ReasonCount, RunContext,
};
pub use replace::{InPlace, Journal, JournalEntry, JournalError, OpState, PruneReport, Replaced};
pub use request::RequestError;
pub use settings::{
    AccessibilityPref, BackupMode, CopyDestination, LanguagePref, ResizeChoice, Settings,
    SettingsStore, SettingsWarning, ThemePref, UI_SCALE_RANGE, UpdateSettings, export_settings,
    import_settings, is_valid_profile_name,
};
pub use writer::{CollisionPolicy, WriteFailure, write_output};
