//! One batch on its own thread: opens the replacement journal and the
//! history, runs the batch and records it. Used by the main window and the
//! Explorer background window.

use std::path::PathBuf;
use std::sync::Mutex;

use svelpix_runtime::history::unix_now;
use svelpix_runtime::{
    BackupMode, BatchControl, BatchEvent, BatchRequest, FileResult, History, HistorySettings,
    InPlace, JournalError, RunContext, Settings, SettingsStore, run_batch,
};

pub struct Job {
    request: BatchRequest,
    /// Set to replace originals: the store that holds the journal.
    replacement: Option<SettingsStore>,
    backup_dir: Option<PathBuf>,
    backup_mode: BackupMode,
    backup_retention_days: u32,
    history: Option<(PathBuf, HistorySettings)>,
}

/// Move the backup of a finished replacement to the trash. Returns the path
/// when that failed: the backup is then still there.
pub fn recycle_backup(in_place: &InPlace, result: &mut FileResult) -> Option<PathBuf> {
    let path = result.backup_path.take()?;
    match in_place.recycle_backup(&path, |p| trash::delete(p).map_err(std::io::Error::other)) {
        Ok(()) => None,
        Err(error) => {
            eprintln!("recycle backup: {error}");
            result.backup_path = Some(path.clone());
            Some(path)
        }
    }
}

/// Remove backups older than the user's choice. A problem never stops a run.
pub fn apply_retention(in_place: &InPlace, days: u32) {
    if let Err(error) =
        svelpix_runtime::replace::apply_backup_retention(&in_place.journal, days, unix_now())
    {
        log::warn!("automatic backup retention after batch failed: {error}");
    }
}

/// Problems the batch events do not carry.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Replacement could not start; nothing was processed.
    pub unavailable: Option<JournalError>,
    /// A backup that could not be moved to the trash.
    pub recycle_failed: Option<PathBuf>,
    /// History is advisory: a problem becomes a notice, never a stop.
    pub history_error: Option<String>,
}

impl Job {
    pub fn new(
        settings: &Settings,
        store: Option<&SettingsStore>,
        request: BatchRequest,
        replacement: Option<SettingsStore>,
    ) -> Self {
        Self {
            backup_dir: replacement
                .as_ref()
                .and_then(|_| settings.backup_directory(store)),
            backup_mode: settings.backup_mode,
            backup_retention_days: settings.backup_retention_days,
            history: store
                .filter(|_| settings.history.enabled)
                .map(|store| (store.history_path(), settings.history.clone())),
            request,
            replacement,
        }
    }

    /// Run to the end (or until cancelled) on the calling thread.
    pub fn run(&mut self, control: &BatchControl, emit: &(dyn Fn(BatchEvent) + Sync)) -> Outcome {
        let mut outcome = Outcome::default();
        let req = &mut self.request;
        if let Some(store) = &self.replacement {
            match InPlace::with_backups(store) {
                Ok(mut replacement) => {
                    replacement.backup_dir = self.backup_dir.clone();
                    req.in_place = Some(std::sync::Arc::new(replacement));
                }
                Err(e) => {
                    outcome.unavailable = Some(e);
                    return outcome;
                }
            }
        }
        let mut opened = self.history.as_ref().and_then(|(path, settings)| {
            match History::open(path).and_then(|h| {
                req.load_known(&h)?;
                Ok(h)
            }) {
                Ok(h) => Some((h, settings)),
                Err(e) => {
                    outcome.history_error = Some(e.to_string());
                    None
                }
            }
        });
        let results = Mutex::new(Vec::new());
        let recycle_failed = Mutex::new(None);
        // A dry run changes nothing, so there is nothing to record.
        if req.dry_run {
            opened = None;
        }
        let record = opened.is_some();
        run_batch(req, control, &|mut event| {
            if self.backup_mode == BackupMode::Trash
                && let Some(inp) = &req.in_place
                && let BatchEvent::Finished(result) = &mut event
                && let Some(path) = recycle_backup(inp, result)
                && let Ok(mut failed) = recycle_failed.lock()
            {
                *failed = Some(path);
            }
            if record
                && let BatchEvent::Finished(r) = &event
                && let Ok(mut v) = results.lock()
            {
                v.push((**r).clone());
            }
            emit(event);
        });
        outcome.recycle_failed = recycle_failed.into_inner().unwrap_or_default();
        if let Some(inp) = &req.in_place {
            apply_retention(inp, self.backup_retention_days);
        }
        if let Some((h, hs)) = opened.as_mut() {
            let now = unix_now();
            let ctx = RunContext {
                interface: "desktop",
                profile: req.policy.profile,
                privacy_mode: hs.privacy_mode,
            };
            let results = results.into_inner().unwrap_or_default();
            if let Err(e) = h
                .record(&ctx, &results, now)
                .and_then(|_| h.prune(hs.retention_days, now))
            {
                outcome.history_error = Some(e.to_string());
            }
        }
        // Release the journal lock with the batch, not with the job.
        req.in_place = None;
        outcome
    }

    /// The sources, to queue again when nothing was processed.
    pub fn into_roots(self) -> Vec<PathBuf> {
        self.request.roots
    }
}
