//! Shared batch and local history handling for watch consumers.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use svelpix_core::{OptimizationPolicy, ReasonCode, sniff_format};

use super::{WatchConfig, is_directory, path_under};
use crate::history::{HistoryError, unix_now};
use crate::{
    BatchControl, BatchEvent, BatchRequest, FileResult, FileStatus, History, Journal, JournalError,
    RunContext,
};

/// History known to a watch run. An interactive caller can reload this at
/// batch start to pick up work done since the preceding watch batch.
#[derive(Debug, Default)]
pub struct WatchSession {
    processed: HashSet<String>,
    outputs: Arc<HashMap<String, String>>,
    sources: Arc<crate::originals::KnownSources>,
    ignore_disabled: bool,
}

impl WatchSession {
    /// Treat a file of a switched-off format as if it had not arrived: no
    /// result, no history record and nothing remembered about it.
    #[must_use]
    pub fn ignoring_disabled_formats(mut self) -> Self {
        self.ignore_disabled = true;
        self
    }

    /// With `folder`, only sources handled in that folder count as processed:
    /// another folder can use other settings for the same image.
    pub fn from_history(
        history: Option<&History>,
        reoptimize_copies: bool,
        folder: Option<&Path>,
    ) -> Self {
        let folder = folder.map(|path| resolve_root(path).unwrap_or_else(|| path.to_path_buf()));
        let processed = history
            .and_then(|h| match &folder {
                Some(folder) => h.processed_sources_in(folder).ok(),
                None => h.processed_sources().ok(),
            })
            .unwrap_or_default();
        Self::with_processed(processed, history, reoptimize_copies)
    }

    /// For a folder whose originals are replaced. An image that was optimized
    /// before is taken again when it returns, because the new file is still
    /// the original. What the journal put in place is not, even without a
    /// history: each result arrives as a changed file, and taking it again
    /// would lose quality every time. Neither is an original the user restored.
    pub fn replacing(
        history: Option<&History>,
        journal: &Journal,
        reoptimize_copies: bool,
        folder: &Path,
    ) -> Result<Self, JournalError> {
        let folder = resolve_root(folder).unwrap_or_else(|| folder.to_path_buf());
        let skipped = history
            .and_then(|h| h.skipped_sources_in(&folder).ok())
            .unwrap_or_default();
        let mut session = Self::with_processed(skipped, history, reoptimize_copies);
        session.processed.extend(journal.settled_files()?);
        Ok(session)
    }

    fn with_processed(
        mut processed: HashSet<String>,
        history: Option<&History>,
        reoptimize_copies: bool,
    ) -> Self {
        let outputs = history
            .and_then(|h| h.known_outputs().ok())
            .unwrap_or_default();
        // Earlier copies can be reconsidered when the user explicitly opts in.
        if reoptimize_copies {
            processed.retain(|hash| !outputs.contains_key(hash));
        }
        let sources = history
            .filter(|_| reoptimize_copies)
            .and_then(|h| h.known_sources().ok())
            .unwrap_or_default();
        Self {
            processed,
            outputs: Arc::new(outputs),
            sources: Arc::new(sources),
            ignore_disabled: false,
        }
    }

    /// Run settled inputs through the regular batch and update session history.
    pub fn run(
        &mut self,
        mut request: BatchRequest,
        control: &BatchControl,
        on_result: &(dyn Fn(&FileResult) + Sync),
    ) -> Vec<FileResult> {
        let ignore_disabled = self.ignore_disabled;
        let policy = &request.policy;
        request.files.retain(|file| {
            if control.cancel.load(Ordering::Relaxed)
                || (ignore_disabled && oversized_and_disabled(&file.path, policy))
            {
                return false;
            }
            File::open(&file.path)
                .and_then(|file| {
                    blake3::Hasher::new()
                        .update_reader(file)
                        .map(|h| h.finalize())
                })
                .is_ok_and(|hash| !self.processed.contains(hash.to_hex().as_str()))
        });
        if request.files.is_empty() {
            return Vec::new();
        }
        request.known_outputs = Arc::clone(&self.outputs);
        request.known_sources = Arc::clone(&self.sources);
        let results = Mutex::new(Vec::new());
        crate::run_batch(&request, control, &|event| {
            // The batch detects the format from the bytes it would process.
            if let BatchEvent::Finished(result) = event
                && !(ignore_disabled && result.reason == Some(ReasonCode::FormatDisabled))
            {
                on_result(&result);
                if let Ok(mut results) = results.lock() {
                    results.push(*result);
                }
            }
        });
        let profile = request.policy.profile;
        let reoptimize = request.policy.reoptimize_copies;
        drop(request);
        let results = results.into_inner().unwrap_or_default();
        for result in &results {
            if let Some(hash) = &result.source_hash
                && matches!(result.status, FileStatus::Optimized | FileStatus::Skipped)
            {
                self.processed.insert(hash.clone());
            }
            if reoptimize
                && result.status == FileStatus::Optimized
                && let Some(hash) = &result.output_hash
            {
                let record = result.compression_record(profile);
                let previous = Arc::make_mut(&mut self.outputs)
                    .entry(hash.clone())
                    .or_insert_with(|| record.clone());
                if svelpix_core::optimize::is_stronger_record(&record, previous) {
                    *previous = record;
                }
            }
        }
        results
    }

    pub fn record(
        history: &mut History,
        context: &RunContext,
        results: &[FileResult],
        retention_days: Option<u32>,
    ) -> Result<(), HistoryError> {
        if !results.is_empty() {
            let now = unix_now();
            history.record(context, results, now)?;
            if let Some(days) = retention_days {
                history.prune(days, now)?;
            }
        }
        Ok(())
    }
}

/// The batch skips a file over the size limit without reading it. Its start
/// still shows most formats, so a switched-off one is not reported for its size.
fn oversized_and_disabled(path: &Path, policy: &OptimizationPolicy) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    if !file
        .metadata()
        .is_ok_and(|meta| meta.len() > policy.limits.max_file_bytes)
    {
        return false;
    }
    let mut head = Vec::new();
    file.take(64 * 1024).read_to_end(&mut head).is_ok()
        && !policy.formats.enabled(sniff_format(&head))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DestinationError {
    #[error("choose an output folder")]
    Missing,
    #[error("the output folder is unavailable")]
    Unavailable,
    #[error("the output folder contains a watched folder")]
    ContainsSource,
}

/// Validate the dedicated destination against configured roots, including
/// roots that are temporarily offline, and resolve it for exclusion.
pub fn copy_destination(
    output: Option<&Path>,
    roots: &[PathBuf],
) -> Result<PathBuf, DestinationError> {
    let output = output.ok_or(DestinationError::Missing)?;
    let output = crate::paths::resolve(output)
        .ok()
        .filter(|p| is_directory(p))
        .ok_or(DestinationError::Unavailable)?;
    if roots
        .iter()
        .any(|root| resolve_root(root).is_some_and(|root| path_under(&root, &output).is_some()))
    {
        return Err(DestinationError::ContainsSource);
    }
    Ok(output)
}

/// Recheck the resolved exclusion just before handing inputs to the writer.
/// A watched path that has moved, or now resolves into the output, is ignored,
/// and so are backups of replaced originals, wherever they were chosen to be.
pub fn retain_watch_inputs(request: &mut BatchRequest, cfg: &WatchConfig) {
    let roots: Vec<_> = cfg
        .roots
        .iter()
        .filter_map(|root| crate::paths::resolve(root).ok())
        .collect();
    let journal = request
        .in_place
        .as_ref()
        .and_then(|in_place| in_place.journal.dir())
        .map(|dir| crate::paths::resolve(dir).unwrap_or_else(|_| dir.to_path_buf()));
    let backups = crate::settings::backup_folder_name();
    request.files.retain(|file| {
        let Ok(resolved) = crate::paths::resolve(&file.path) else {
            return false;
        };
        !resolved
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case(&backups))
            && cfg
                .exclude
                .iter()
                .chain(&journal)
                .all(|dir| path_under(&resolved, dir).is_none())
            && super::watch_root(&roots, &resolved, super::max_depth(cfg)).is_some()
            && path_under(&resolved, &file.path).is_some_and(|path| path.as_os_str().is_empty())
    });
}

// Resolve existing ancestors even when the last components are offline.
pub(super) fn resolve_root(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    for ancestor in absolute.ancestors() {
        if let Ok(mut resolved) = crate::paths::resolve(ancestor) {
            let remainder = absolute.strip_prefix(ancestor).ok()?;
            for part in remainder.components() {
                match part {
                    Component::Normal(name) => resolved.push(name),
                    Component::ParentDir => {
                        resolved.pop();
                    }
                    _ => {}
                }
            }
            return Some(resolved);
        }
    }
    Some(absolute)
}
