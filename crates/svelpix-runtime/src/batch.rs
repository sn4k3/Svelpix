//! Bounded batch runner shared by the CLI, desktop app and (later) MCP.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use serde::Serialize;
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ImageFormat, Inspection, OptimizationPolicy,
    OptimizeOutcome, Profile, ReasonCode, ValidationReport, estimate_job_memory, export,
    inspect::wait_for_system_codec, optimize::CopyOptimization, sniff_format,
};

use crate::discover::{DiscoveredFile, Discovery, DiscoveryFilter, discover};
use crate::history::{History, HistoryError};
use crate::naming::{self, CopyName, NameValues};
use crate::originals::{self, Candidate, KnownSources};
use crate::paths::resolve;
use crate::replace::{InPlace, replace_in_place};
use crate::writer::{CollisionPolicy, WriteFailure, Written, write_next_copy, write_output};

/// Per-file terminal status. Serialized names are a stable machine contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Optimized,
    /// Dry run: a valid smaller output was found but not written.
    WouldOptimize,
    Skipped,
    Failed,
    Cancelled,
    /// Explicit export written to the output folder.
    Exported,
    /// Dry-run export: a valid output was produced but not written.
    WouldExport,
}

/// Result for one source file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileResult {
    pub job_id: u64,
    pub source_path: PathBuf,
    pub output_path: Option<PathBuf>,
    pub status: FileStatus,
    pub reason: Option<ReasonCode>,
    pub detail: Option<String>,
    pub format: ImageFormat,
    pub original_bytes: u64,
    pub output_bytes: Option<u64>,
    pub saved_bytes: u64,
    pub hdr_detected: bool,
    pub motion_detected: bool,
    /// Optimization method identifier for optimized files.
    pub method: Option<&'static str>,
    /// SSIMULACRA2 score; absent for lossless transcodes (pixel-exact).
    pub score: Option<f64>,
    pub quality: Option<u8>,
    pub progressive: Option<bool>,
    pub candidates_evaluated: usize,
    pub validation: Option<ValidationReport>,
    pub duration_ms: u64,
    /// BLAKE3 of the source bytes as read (hex), when the file was read.
    pub source_hash: Option<String>,
    /// BLAKE3 of the output bytes (hex) for optimized or would-optimize files.
    pub output_hash: Option<String>,
    /// The recorded profile to keep when reprocessing left the compression
    /// unchanged; see [`Self::compression_record`].
    #[serde(skip)]
    pub recorded_profile: Option<String>,
    /// True when the original was replaced in place (`output_path` is then
    /// the source path).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replaced_original: bool,
    /// Verified copy of the replaced original, when backups are on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<PathBuf>,
    /// Journal entry of the replacement, so that the history entry can name it.
    #[serde(skip)]
    pub journal_id: Option<i64>,
    /// Pixel size of an exported output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_size: Option<(u16, u16)>,
    /// Format of a written or dry-run export.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_format: Option<ImageFormat>,
    /// Why resize rules were not applied to a file that was optimized
    /// instead (see `ExportOptions::optimize_fallback`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_resized: Option<ReasonCode>,
    /// The original this copy of a copy was compressed from, instead of from
    /// the copy at `source_path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compressed_from: Option<PathBuf>,
}

impl FileResult {
    /// The profile, with its custom settings, that made this output in a run
    /// with `profile`, as the history and optimization comments record it.
    pub fn compression_record(&self, profile: Profile) -> String {
        self.recorded_profile
            .clone()
            .unwrap_or_else(|| svelpix_core::optimize::recorded_profile(profile, self.format))
    }

    /// Record a commit. A name already holding exactly these bytes means an
    /// earlier run made this copy: nothing was written, so it is a skip.
    fn set_written(&mut self, w: Written, done: FileStatus) {
        self.output_path = Some(w.path);
        if w.existing {
            self.status = FileStatus::Skipped;
            self.reason = Some(ReasonCode::IdenticalOutputExists);
            self.detail = Some("an identical output already exists".into());
            self.output_bytes = None;
            self.saved_bytes = 0;
        } else {
            self.status = done;
        }
    }

    fn set_write_failure(&mut self, e: WriteFailure) {
        self.status = match e.reason {
            ReasonCode::Cancelled => FileStatus::Cancelled,
            // Only in-place refusals (read-only, hard links, network share,
            // not smaller) are skips; every writer error stays a failure.
            ReasonCode::UnsupportedOperation | ReasonCode::InsufficientSavings => {
                FileStatus::Skipped
            }
            _ => FileStatus::Failed,
        };
        self.reason = Some(e.reason);
        self.detail = Some(e.detail);
        self.output_bytes = None;
        self.output_hash = None;
        self.saved_bytes = 0;
        self.compressed_from = None;
    }
    fn bare(
        job_id: u64,
        path: &Path,
        status: FileStatus,
        reason: ReasonCode,
        detail: String,
    ) -> Self {
        Self {
            job_id,
            source_path: path.to_path_buf(),
            output_path: None,
            status,
            reason: Some(reason),
            detail: Some(detail),
            format: ImageFormat::Unknown,
            original_bytes: 0,
            output_bytes: None,
            saved_bytes: 0,
            hdr_detected: false,
            motion_detected: false,
            method: None,
            score: None,
            quality: None,
            progressive: None,
            candidates_evaluated: 0,
            validation: None,
            duration_ms: 0,
            source_hash: None,
            output_hash: None,
            recorded_profile: None,
            replaced_original: false,
            backup_path: None,
            journal_id: None,
            export_size: None,
            output_format: None,
            not_resized: None,
            compressed_from: None,
        }
    }
}

/// Aggregate statistics. `saved_bytes` counts optimized (or would-optimize)
/// files only; skipped/failed files never count as compressed.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BatchSummary {
    pub discovered: u64,
    pub processed: u64,
    pub optimized: u64,
    pub skipped: u64,
    pub failed: u64,
    pub cancelled: u64,
    /// Exported (or would-export) files; their sizes are in `exported_*`,
    /// never in the savings totals.
    #[serde(default)]
    pub exported: u64,
    #[serde(default)]
    pub exported_original_bytes: u64,
    #[serde(default)]
    pub exported_output_bytes: u64,
    pub hdr_detected: u64,
    pub motion_detected: u64,
    /// Original bytes of optimized files.
    pub original_bytes: u64,
    /// Output bytes of optimized files.
    pub output_bytes: u64,
    pub saved_bytes: u64,
    pub duration_ms: u64,
}

impl BatchSummary {
    pub fn record(&mut self, r: &FileResult) {
        self.processed += 1;
        self.hdr_detected += u64::from(r.hdr_detected);
        self.motion_detected += u64::from(r.motion_detected);
        match r.status {
            FileStatus::Optimized | FileStatus::WouldOptimize => {
                self.optimized += 1;
                self.original_bytes += r.original_bytes;
                self.output_bytes += r.output_bytes.unwrap_or(r.original_bytes);
                self.saved_bytes += r.saved_bytes;
            }
            FileStatus::Skipped => self.skipped += 1,
            FileStatus::Failed => self.failed += 1,
            FileStatus::Cancelled => self.cancelled += 1,
            FileStatus::Exported | FileStatus::WouldExport => {
                self.exported += 1;
                self.exported_original_bytes += r.original_bytes;
                self.exported_output_bytes += r.output_bytes.unwrap_or(0);
            }
        }
    }

    /// Finished copies of any kind: how many, their original bytes and the
    /// bytes they save. A batch that made files larger saves nothing.
    pub fn copies(&self) -> (u64, u64, u64) {
        let original = self.original_bytes + self.exported_original_bytes;
        let output = self.output_bytes + self.exported_output_bytes;
        (
            self.optimized + self.exported,
            original,
            original.saturating_sub(output),
        )
    }

    /// Weighted savings ratio over optimized files (0.0–1.0).
    pub fn savings_ratio(&self) -> f64 {
        if self.original_bytes == 0 {
            0.0
        } else {
            self.saved_bytes as f64 / self.original_bytes as f64
        }
    }
}

/// Events emitted while a batch runs. Bounded: at most one `Discovered`,
/// one `Started` and one `Finished` per file.
#[derive(Debug, Clone)]
pub enum BatchEvent {
    Discovered {
        job_id: u64,
        path: PathBuf,
        /// File size when found; `None` when it cannot be read.
        bytes: Option<u64>,
    },
    Started {
        job_id: u64,
    },
    Finished(Box<FileResult>),
}

/// What a batch does with each source.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Operation {
    /// Same-format optimization (the default, strict preservation).
    #[default]
    Optimize,
    /// Explicit export (resize/format conversion) into `output_dir`. Never
    /// in place; the minimum-savings rule does not apply.
    Export(ExportOptions),
}

/// Resource modes (spec §11). Serialized names are a machine contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceMode {
    /// Fewer workers so the computer stays responsive. The OS scheduling
    /// priority is not changed.
    Quiet,
    #[default]
    Balanced,
    /// All logical CPUs (at most 16), still bounded by the memory budget.
    Maximum,
}

impl ResourceMode {
    pub const ALL: [Self; 3] = [Self::Quiet, Self::Balanced, Self::Maximum];

    pub fn id(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Balanced => "balanced",
            Self::Maximum => "maximum",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Worker threads for this mode; `max_workers > 0` caps the result.
    pub fn workers(self, max_workers: usize) -> usize {
        let cpus = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
        let n = match self {
            Self::Quiet => (cpus / 4).clamp(1, 2),
            Self::Balanced => auto_workers(),
            Self::Maximum => cpus.clamp(1, 16),
        };
        if max_workers > 0 {
            n.min(max_workers)
        } else {
            n
        }
    }
}

/// A batch request.
#[derive(Debug, Clone, Default)]
pub struct BatchRequest {
    pub roots: Vec<PathBuf>,
    pub recursive: bool,
    /// Destination root. Required unless `dry_run` or `copy_suffix` is set.
    pub output_dir: Option<PathBuf>,
    /// Write each copy next to its source as `<stem><suffix>.<ext>` instead
    /// of under `output_dir`. Sources whose stem already ends with the suffix
    /// (or with it and a number) are earlier copies and are not discovered, unless
    /// `policy.reoptimize_copies` is set and they are named in `roots` or
    /// their source is gone. Such a source gets the next number instead of a
    /// second suffix. Ignored for in-place runs.
    /// An empty suffix is accepted only for conversions that change the extension.
    pub copy_suffix: Option<String>,
    /// Suffix or whole name of copies (see [`crate::naming`]), used instead
    /// of `copy_suffix`. Folders are kept. Ignored for
    /// in-place runs. Earlier copies are not recognized by such a name.
    pub name_pattern: Option<String>,
    /// Text for `{profile}` in `name_pattern`: the name of a custom profile or
    /// an export preset. `None` uses the id of `policy.profile`.
    pub profile_name: Option<String>,
    pub policy: OptimizationPolicy,
    pub dry_run: bool,
    pub collision: CollisionPolicy,
    /// Worker threads; `0` = automatic.
    pub workers: usize,
    /// BLAKE3 hashes (hex) of outputs written earlier (local history), with
    /// the strongest profile recorded for each. A source with one of these
    /// hashes is skipped as `ALREADY_OPTIMIZED`, unless
    /// `policy.reoptimize_copies` is set and there is something to gain.
    pub known_outputs: Arc<HashMap<String, String>>,
    /// Recorded sources of earlier outputs (local history). With
    /// `policy.reoptimize_copies`, compressing a copy further starts from its
    /// original when that is still there, unchanged.
    pub known_sources: Arc<KnownSources>,
    /// Folders an original may be read from, resolved. `None` allows any.
    pub original_roots: Option<Vec<PathBuf>>,
    /// Replace originals in place (explicit opt-in). `output_dir` is then
    /// ignored. Only enabled after explicit authorization.
    pub in_place: Option<Arc<InPlace>>,
    /// Files discovered elsewhere (watch folders), processed before `roots`.
    /// Their `relative` path decides the output layout.
    pub files: Vec<DiscoveredFile>,
    /// Optimize (default) or export.
    pub operation: Operation,
    /// Exclusion patterns and size limits applied during discovery.
    /// Excluded files are not reported.
    pub filter: DiscoveryFilter,
    /// Also omit a C2PA Content Credential when replacing originals
    /// (explicit opt-in). Without it, `policy.unsigned_copies` only applies
    /// to separate copies and signed originals are skipped in place.
    pub unsigned_in_place: bool,
}

impl BatchRequest {
    /// Load what the local history knows about earlier outputs.
    pub fn load_known(&mut self, history: &History) -> Result<(), HistoryError> {
        self.known_outputs = Arc::new(history.known_outputs()?);
        if self.policy.reoptimize_copies {
            self.known_sources = Arc::new(history.known_sources()?);
        }
        Ok(())
    }
}

/// The policy one file runs with: omitting Content Credentials needs
/// `policy.unsigned_copies`, and in place also `unsigned_in_place`.
fn file_policy(req: &BatchRequest) -> OptimizationPolicy {
    let mut policy = req.policy;
    policy.unsigned_copies &= req.in_place.is_none() || req.unsigned_in_place;
    policy
}

/// Shared control flags for a running batch.
#[derive(Debug, Default)]
pub struct BatchControl {
    pub cancel: AtomicBool,
    pub pause: AtomicBool,
}

/// Automatic worker count: half the logical CPUs, at least 1, at most 8.
/// Each worker holds one decoded image plus one candidate at a time.
pub fn auto_workers() -> usize {
    std::thread::available_parallelism()
        .map_or(2, |n| n.get() / 2)
        .clamp(1, 8)
}

const QUEUE_BOUND: usize = 256;

/// Working-memory budget shared by the workers of one batch. Each file
/// reserves its estimate before decoding and releases it when done, so large
/// images run with fewer files in parallel instead of exhausting memory.
#[derive(Debug)]
pub struct MemoryBudget {
    available: Mutex<u64>,
    freed: Condvar,
}

/// A reservation; returns its bytes to the budget when dropped.
#[derive(Debug)]
pub struct MemoryReservation<'a> {
    budget: &'a MemoryBudget,
    bytes: u64,
}

impl MemoryBudget {
    pub fn new(total_bytes: u64) -> Self {
        Self {
            available: Mutex::new(total_bytes),
            freed: Condvar::new(),
        }
    }

    /// Wait until `bytes` are free and reserve them. `None` if cancelled
    /// while waiting. `bytes` must not exceed the total budget, or this
    /// waits until cancelled.
    pub fn reserve(&self, bytes: u64, cancel: &AtomicBool) -> Option<MemoryReservation<'_>> {
        let mut available = self
            .available
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if *available >= bytes {
                *available -= bytes;
                return Some(MemoryReservation {
                    budget: self,
                    bytes,
                });
            }
            available = self
                .freed
                .wait_timeout(available, Duration::from_millis(100))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for MemoryReservation<'_> {
    fn drop(&mut self) {
        let mut available = self
            .budget
            .available
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *available = available.saturating_add(self.bytes);
        self.budget.freed.notify_all();
    }
}

/// Run a batch to completion (or cancellation), calling `on_event` from
/// worker threads. Blocks the calling thread; run it off the UI thread.
pub fn run_batch(
    req: &BatchRequest,
    control: &BatchControl,
    on_event: &(dyn Fn(BatchEvent) + Send + Sync),
) -> BatchSummary {
    let started = Instant::now();
    let workers = if req.workers == 0 {
        auto_workers()
    } else {
        req.workers
    };
    let (tx, rx) = sync_channel::<(u64, DiscoveredFile)>(QUEUE_BOUND);
    let rx = Arc::new(Mutex::new(rx));
    let summary = Mutex::new(BatchSummary::default());
    let next_id = AtomicU64::new(1);
    let budget = MemoryBudget::new(req.policy.limits.memory_budget_bytes);
    // Compare like with like: discovery walks resolved roots, and the output
    // folder is excluded by its resolved path to prevent feedback loops. It
    // is created first so it resolves even when nested inside a source root.
    if let (false, Some(out)) = (req.dry_run, req.output_dir.as_deref()) {
        let _ = std::fs::create_dir_all(out); // failures surface per file as WRITE_FAILED
    }
    // In-place runs never resolve a root that is itself a link or junction:
    // discovery then reports it as skipped instead of replacing the files
    // it points to.
    let is_link =
        |p: &PathBuf| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    let mut roots: Vec<PathBuf> = req
        .roots
        .iter()
        .map(|p| {
            if req.in_place.is_some() && is_link(p) {
                p.clone()
            } else {
                resolve(p).unwrap_or_else(|_| p.clone())
            }
        })
        .collect();
    // The journal folder (backups, journal, settings) is never a source of
    // an in-place run, with or without backups for this run.
    let journal_dir = req
        .in_place
        .as_deref()
        .and_then(|i| i.journal.dir())
        .map(|p| resolve(p).unwrap_or_else(|_| p.to_path_buf()));
    // Explicit file roots bypass the directory walker's exclusion filter.
    if let Some(dir) = &journal_dir {
        roots.retain(|p| !p.starts_with(dir));
    }
    let exclude: Vec<PathBuf> = req
        .output_dir
        .iter()
        .map(|p| resolve(p).unwrap_or_else(|_| p.clone()))
        .chain(journal_dir)
        .collect();
    // Managed backup trees can be inside an input folder, including those
    // chosen in earlier sessions when the current run has backups off.
    let backup_name = crate::settings::backup_folder_name();
    tracing::info!(
        workers,
        dry_run = req.dry_run,
        in_place = req.in_place.is_some(),
        export = matches!(req.operation, Operation::Export(_)),
        roots = req.roots.len() + req.files.len(),
        "batch started"
    );
    let finish = |r: FileResult| {
        // Redacted by default: no paths or metadata above trace level.
        tracing::debug!(
            job_id = r.job_id,
            status = ?r.status,
            reason = r.reason.map(|c| c.code()),
            original_bytes = r.original_bytes,
            output_bytes = r.output_bytes,
            duration_ms = r.duration_ms,
            "file finished"
        );
        tracing::trace!(job_id = r.job_id, path = %r.source_path.display(), "file path");
        if let Ok(mut s) = summary.lock() {
            s.record(&r);
        }
        on_event(BatchEvent::Finished(Box::new(r)));
    };

    // Only the workers hold the receiver: should all of them die, sending
    // fails and discovery ends instead of waiting for room for good.
    let receivers: Vec<_> = (0..workers).map(|_| Arc::clone(&rx)).collect();
    drop(rx);

    std::thread::scope(|scope| {
        for rx in receivers {
            let (finish, budget) = (&finish, &budget);
            scope.spawn(move || worker(&rx, req, control, budget, on_event, finish));
        }
        // Discovery runs on this thread and applies backpressure via the
        // bounded channel.
        let mut series = CopySeries::default();
        let mut emit = |d: Discovery| {
            if control.cancel.load(Ordering::Relaxed) {
                return false;
            }
            if let Discovery::File(file) = &d
                && !req.filter.accepts(file)
            {
                return true;
            }
            if req.in_place.is_some()
                && let Discovery::File(file) = &d
                && file.path.ancestors().skip(1).any(|p| {
                    p.file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&backup_name))
                })
            {
                return true;
            }
            // Same-folder copies land next to their sources; never feed them
            // back unless asked to, and then from a folder only without a
            // better source. A numbered name alone does not prove a copy.
            if let (None, Some(suffix), Discovery::File(file)) =
                (&req.in_place, &req.copy_suffix, &d)
                && let Some(copy) = CopyName::parse(&file.path, suffix)
                && ((copy.number == 0 && !req.policy.reoptimize_copies)
                    || (!roots.contains(&file.path)
                        && series.has_better_source(&file.path, &copy, suffix)))
            {
                return true;
            }
            let job_id = next_id.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut s) = summary.lock() {
                s.discovered += 1;
            }
            match d {
                Discovery::File(f) => {
                    on_event(BatchEvent::Discovered {
                        job_id,
                        path: f.path.clone(),
                        bytes: std::fs::metadata(&f.path).ok().map(|meta| meta.len()),
                    });
                    tx.send((job_id, f)).is_ok()
                }
                Discovery::LinkSkipped(p) => {
                    on_event(BatchEvent::Discovered {
                        job_id,
                        path: p.clone(),
                        bytes: None,
                    });
                    finish(FileResult::bare(
                        job_id,
                        &p,
                        FileStatus::Skipped,
                        ReasonCode::LinkSkipped,
                        "symbolic links and junctions are not followed".into(),
                    ));
                    true
                }
                Discovery::Unreadable(p, e) => {
                    on_event(BatchEvent::Discovered {
                        job_id,
                        path: p.clone(),
                        bytes: None,
                    });
                    finish(FileResult::bare(
                        job_id,
                        &p,
                        FileStatus::Failed,
                        ReasonCode::ReadFailed,
                        e,
                    ));
                    true
                }
            }
        };
        for f in &req.files {
            if !emit(Discovery::File(f.clone())) {
                break;
            }
        }
        discover(&roots, req.recursive, &exclude, &mut emit);
        drop(tx);
    });

    let mut s = summary.into_inner().unwrap_or_default();
    s.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    tracing::info!(
        processed = s.processed,
        optimized = s.optimized,
        exported = s.exported,
        skipped = s.skipped,
        failed = s.failed,
        cancelled = s.cancelled,
        saved_bytes = s.saved_bytes,
        duration_ms = s.duration_ms,
        "batch finished"
    );
    s
}

fn worker(
    rx: &Mutex<Receiver<(u64, DiscoveredFile)>>,
    req: &BatchRequest,
    control: &BatchControl,
    budget: &MemoryBudget,
    on_event: &(dyn Fn(BatchEvent) + Send + Sync),
    finish: &(dyn Fn(FileResult) + Sync),
) {
    loop {
        let next = match rx.lock() {
            Ok(guard) => guard.recv(),
            Err(_) => return,
        };
        let Ok((job_id, file)) = next else { return };
        // Pause: do not start new work while paused (unless cancelled).
        while control.pause.load(Ordering::Relaxed) && !control.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if control.cancel.load(Ordering::Relaxed) {
            finish(FileResult::bare(
                job_id,
                &file.path,
                FileStatus::Cancelled,
                ReasonCode::Cancelled,
                "cancelled before start".into(),
            ));
            continue;
        }
        on_event(BatchEvent::Started { job_id });
        finish(guarded(job_id, &file.path, || {
            process_file(job_id, &file, req, budget, &control.cancel)
        }));
    }
}

/// A panic on one file (a bug, likely in a codec) fails that file only: the
/// batch goes on, and nothing stays "working" for a thread that is gone.
fn guarded(job_id: u64, path: &Path, process: impl FnOnce() -> FileResult) -> FileResult {
    // What the threads share is safe to use after an unwind: reservations
    // are returned by their guards and the locks ignore poisoning.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(process)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("no message");
        FileResult::bare(
            job_id,
            path,
            FileStatus::Failed,
            ReasonCode::EncodeFailed,
            format!("processing crashed: {message}"),
        )
    })
}

/// Snapshot of a source used to detect concurrent modification.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceSnapshot {
    len: u64,
    modified: Option<SystemTime>,
    hash: blake3::Hash,
}

fn snapshot(path: &Path, data: &[u8]) -> std::io::Result<SourceSnapshot> {
    let meta = std::fs::metadata(path)?;
    Ok(SourceSnapshot {
        len: meta.len(),
        modified: meta.modified().ok(),
        hash: blake3::hash(data),
    })
}

/// Optimize one file and (unless dry run) write it to the output folder.
pub fn process_file(
    job_id: u64,
    file: &DiscoveredFile,
    req: &BatchRequest,
    budget: &MemoryBudget,
    cancel: &AtomicBool,
) -> FileResult {
    let started = Instant::now();
    let mut result = process_inner(job_id, file, req, budget, cancel);
    result.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    result
}

fn process_inner(
    job_id: u64,
    file: &DiscoveredFile,
    req: &BatchRequest,
    budget: &MemoryBudget,
    cancel: &AtomicBool,
) -> FileResult {
    let path = &file.path;
    let fail =
        |status, reason, detail: String| FileResult::bare(job_id, path, status, reason, detail);
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return fail(FileStatus::Failed, ReasonCode::ReadFailed, e.to_string()),
    };
    if meta.file_type().is_symlink() {
        return fail(
            FileStatus::Skipped,
            ReasonCode::LinkSkipped,
            "link not followed".into(),
        );
    }
    if meta.len() > req.policy.limits.max_file_bytes {
        let mut r = fail(
            FileStatus::Skipped,
            ReasonCode::ResourceLimit,
            "file too large".into(),
        );
        r.original_bytes = meta.len();
        return r;
    }
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return fail(FileStatus::Failed, ReasonCode::ReadFailed, e.to_string()),
    };
    let before = match snapshot(path, &data) {
        Ok(s) => s,
        Err(e) => return fail(FileStatus::Failed, ReasonCode::ReadFailed, e.to_string()),
    };
    let format = sniff_format(&data);
    if !req.policy.formats.enabled(format) {
        let mut r = fail(
            FileStatus::Skipped,
            ReasonCode::FormatDisabled,
            format.name().into(),
        );
        r.format = format;
        r.original_bytes = data.len() as u64;
        return r;
    }
    let writes_heic =
        matches!(req.operation, Operation::Export(options) if options.format == ExportFormat::Heic);
    if (format == ImageFormat::Heif || writes_heic)
        && let Err((reason, detail)) = wait_for_system_codec(&|| cancel.load(Ordering::Relaxed))
    {
        let status = if reason == ReasonCode::Cancelled {
            FileStatus::Cancelled
        } else {
            FileStatus::Failed
        };
        let mut r = fail(status, reason, detail);
        r.format = format;
        r.original_bytes = data.len() as u64;
        return r;
    }
    let source_hash = before.hash.to_hex().to_string();
    // A size limit on optimized copies; every other export applies its own.
    let limit = match req.operation {
        Operation::Export(options) if options.optimize_fallback && !options.is_conversion() => {
            options.max_bytes
        }
        _ => None,
    };
    let over = |bytes: u64| limit.is_some_and(|limit| bytes > limit);
    let conversion = matches!(req.operation, Operation::Export(options) if options.is_conversion());
    let history_profile = req.known_outputs.get(&source_hash).filter(|_| !conversion);
    let duplicate = || {
        let mut r = fail(
            FileStatus::Skipped,
            ReasonCode::AlreadyOptimized,
            "identical to an output recorded in local history".into(),
        );
        r.original_bytes = data.len() as u64;
        r.source_hash = Some(source_hash.clone());
        r
    };
    // A PNG that still carries an earlier copy's outdated `iDOT` gets it removed.
    if history_profile.is_some()
        && !req.policy.reoptimize_copies
        && !over(data.len() as u64)
        && !svelpix_core::optimize::has_outdated_idot(&data)
    {
        return duplicate();
    }

    let mut policy = file_policy(req);
    policy.reoptimize_copies &= !conversion;
    let copy = CopyOptimization::new(&data, &policy, history_profile.map(String::as_str));
    let resize = policy.reoptimize_copies
        && matches!(req.operation, Operation::Export(options)
            if !options.is_conversion()
                && !options.keeps_geometry()
                && svelpix_core::planned_geometry(&data, &options, &policy)
                    .is_some_and(|(g, w, h)| !g.is_unchanged(w, h)));
    if history_profile.is_some() && copy.is_duplicate() && !resize && !over(data.len() as u64) {
        return duplicate();
    }

    // Reserve working memory from the header dimensions before decoding.
    let header = copy.inspect();
    let (width, height) = pixel_size(&header);
    let reserve_for = |header: &Inspection, data: &[u8], again| {
        header
            .tiff_document_memory(data)
            .unwrap_or_else(|| working_memory(header, data.len() as u64, req.policy.profile, again))
    };
    let need = reserve_for(&header, &data, resize);
    let need = match req.operation {
        Operation::Export(options) if options.is_conversion() => {
            conversion_memory(&data, &options, &policy, &header).max(need)
        }
        _ => need,
    };
    let total = req.policy.limits.memory_budget_bytes;
    if need > total {
        let mut r = fail(
            FileStatus::Skipped,
            ReasonCode::ResourceLimit,
            format!(
                "needs about {} MiB of working memory; the budget is {} MiB",
                need.div_ceil(1 << 20),
                total >> 20
            ),
        );
        r.original_bytes = data.len() as u64;
        r.source_hash = Some(source_hash);
        return r;
    }
    // Compressing a copy further loses less when it starts from the original.
    let mut candidates = Vec::new();
    if policy.reoptimize_copies && (resize || over(data.len() as u64) || copy.may_lose_quality()) {
        candidates = originals::candidates(path, &data, &source_hash, req);
    }
    let memory =
        |c: &Candidate| reserve_for(&c.inspection, &c.data, true).saturating_add(data.len() as u64);
    candidates.retain(|c| pixel_size(&c.inspection) == (width, height) && memory(c) <= total);
    let need = candidates.iter().map(memory).fold(need, u64::max);
    let Some(_reservation) = budget.reserve(need, cancel) else {
        let mut r = fail(
            FileStatus::Cancelled,
            ReasonCode::Cancelled,
            "cancelled while waiting for memory".into(),
        );
        r.original_bytes = data.len() as u64;
        return r;
    };

    let original = candidates.into_iter().find_map(|c| {
        let policy = copy.original_policy(&c.data, c.recorded, cancel)?;
        Some((c, policy))
    });
    let from_original = original.as_ref().and_then(|(c, policy)| {
        let recorded = req.known_outputs.get(&c.hash).map(String::as_str);
        let work = CopyOptimization::new(&c.data, policy, recorded);
        // An earlier copy itself, already as small as the profile makes it.
        (resize || over(data.len() as u64) || !work.is_duplicate()).then_some((c, policy, work))
    });
    let compressed_from = from_original.as_ref().map(|(c, ..)| c.path.clone());

    // With `optimize_fallback`, a photo the rules leave as it is, or one that
    // cannot be resized safely (HDR gain map, motion photo, camera
    // credentials, data after the image), is optimized as usual instead.
    let export_with = |options: &ExportOptions| {
        export_inner(ExportJob {
            job_id,
            file,
            req,
            data: &data,
            from_original: from_original
                .as_ref()
                .map(|(c, policy, _)| (c.path.as_path(), c.data.as_slice(), *policy)),
            before: &before,
            source_hash: source_hash.clone(),
            options,
            cancel,
        })
    };
    let mut not_resized = None;
    if let Operation::Export(options) = req.operation
        && !(options.optimize_fallback
            && !options.is_conversion()
            && (options.keeps_geometry()
                || svelpix_core::planned_geometry(&data, &options, &policy)
                    .is_some_and(|(g, w, h)| g.is_unchanged(w, h))))
    {
        let r = export_with(&options);
        if options.is_conversion()
            || !options.optimize_fallback
            || r.status != FileStatus::Skipped
            || r.reason == Some(ReasonCode::SizeLimitNotMet)
        {
            return r;
        }
        not_resized = Some((
            r.reason,
            format!("not resized: {}", r.detail.unwrap_or_default()),
        ));
    }
    if history_profile.is_some() && copy.is_duplicate() && !over(data.len() as u64) {
        return duplicate();
    }
    // A copy that is only being resized or made to fit is not optimized again.
    let work = match &from_original {
        Some((_, _, work)) if !copy.is_duplicate() => work,
        _ => &copy,
    };
    let compressed_from = compressed_from.filter(|_| !copy.is_duplicate());
    let res = work.optimize(cancel);
    // Still over the size limit: encode again at a lower quality, or leave
    // the file alone when the export already refused it.
    let too_big = match &res.outcome {
        OptimizeOutcome::Optimized(o) => over(o.output_bytes),
        OptimizeOutcome::Skipped(s) => {
            s.reason != ReasonCode::Cancelled
                && s.reason.is_expected_skip()
                && over(data.len() as u64)
        }
    };
    if too_big
        && not_resized.is_none()
        && let Operation::Export(options) = req.operation
    {
        // Same format, same size and always smaller than the source, so it
        // counts as optimized.
        let mut r = export_with(&options);
        r.status = match r.status {
            FileStatus::Exported => FileStatus::Optimized,
            FileStatus::WouldExport => FileStatus::WouldOptimize,
            status => status,
        };
        if r.method.is_some() {
            r.method = Some(match r.format {
                ImageFormat::Jpeg => "reencode",
                ImageFormat::Webp => "webp_reencode",
                ImageFormat::Avif => "avif_reencode",
                ImageFormat::Heif => "heif_reencode",
                ImageFormat::Jxl => "jxl_reencode",
                _ => "lossless_reencode",
            });
        }
        r.export_size = None;
        r.output_format = None;
        return r;
    }
    let mut r = FileResult {
        format: res.inspection.format,
        original_bytes: data.len() as u64,
        hdr_detected: res.inspection.hdr_detected,
        motion_detected: res.inspection.motion_detected,
        source_hash: Some(source_hash.clone()),
        ..fail(
            FileStatus::Skipped,
            ReasonCode::UnsupportedFormat,
            String::new(),
        )
    };
    match res.outcome {
        // The new copy has to be smaller than the copy it is made for, not
        // only smaller than the original.
        OptimizeOutcome::Optimized(o)
            if compressed_from.is_some()
                && !over(data.len() as u64)
                && !req
                    .policy
                    .min_savings
                    .is_met(data.len() as u64, o.output_bytes) =>
        {
            r.reason = Some(ReasonCode::InsufficientSavings);
            r.detail = Some(format!(
                "{} bytes from the original; this copy has {}",
                o.output_bytes,
                data.len()
            ));
            r.candidates_evaluated = o.evaluated.len();
            r
        }
        OptimizeOutcome::Skipped(s) => {
            r.status = match s.reason {
                ReasonCode::Cancelled => FileStatus::Cancelled,
                reason if reason.is_expected_skip() => FileStatus::Skipped,
                _ => FileStatus::Failed,
            };
            r.reason = Some(s.reason);
            r.detail = Some(s.detail);
            r.candidates_evaluated = s.evaluated.len();
            r
        }
        OptimizeOutcome::Optimized(o) if too_big => {
            r.reason = Some(ReasonCode::SizeLimitNotMet);
            r.detail = Some(format!(
                "the copy is {} bytes, over the limit; {}",
                o.output_bytes,
                not_resized.map(|(_, detail)| detail).unwrap_or_default()
            ));
            r.candidates_evaluated = o.evaluated.len();
            r
        }
        OptimizeOutcome::Optimized(o) => {
            r.reason = None;
            if let Some((reason, detail)) = not_resized {
                r.not_resized = reason;
                r.detail = Some(detail);
            }
            r.output_bytes = Some(o.output_bytes);
            r.saved_bytes = (data.len() as u64).saturating_sub(o.output_bytes);
            r.method = Some(o.selected.candidate.method_id());
            r.score = o.selected.score;
            r.quality = o.selected.candidate.quality();
            r.progressive =
                (r.format == ImageFormat::Jpeg).then(|| o.selected.candidate.progressive());
            r.candidates_evaluated = o.evaluated.len();
            r.validation = Some(o.validation);
            r.output_hash = Some(blake3::hash(&o.bytes).to_hex().to_string());
            r.recorded_profile = work.recorded_profile().map(str::to_owned);
            r.compressed_from = compressed_from;
            if req.dry_run {
                r.status = FileStatus::WouldOptimize;
                return r;
            }
            let precommit = || source_unchanged(path, &before, cancel);
            if let Some(inp) = req.in_place.as_deref() {
                match replace_in_place(inp, path, &data, &o.bytes, precommit) {
                    Ok(done) => {
                        r.status = FileStatus::Optimized;
                        r.output_path = Some(path.clone());
                        r.replaced_original = true;
                        r.backup_path = done.backup_path;
                        r.journal_id = Some(done.journal_id);
                    }
                    Err(e) => r.set_write_failure(e),
                }
                return r;
            }
            let copy = Copy {
                file,
                req,
                source: &data,
                source_hash: &source_hash,
                modified: before.modified,
                bytes: &o.bytes,
                quality: r.quality,
                score: r.score,
                converted: None,
            };
            match copy.write(precommit) {
                Ok(w) => r.set_written(w, FileStatus::Optimized),
                Err(e) => r.set_write_failure(e),
            }
            r
        }
    }
}

fn pixel_size(header: &Inspection) -> (u32, u32) {
    header
        .jpeg
        .as_ref()
        .map(|j| (u32::from(j.width), u32::from(j.height)))
        .or(header.dimensions)
        .unwrap_or_default()
}

pub(crate) fn conversion_memory(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    header: &Inspection,
) -> u64 {
    let (width, height) = svelpix_core::planned_geometry(data, options, policy).map_or_else(
        || pixel_size(header),
        |(g, _, _)| (u32::from(g.width), u32::from(g.height)),
    );
    // Auto encodes every format in turn; budget for the largest.
    let encoded = options
        .format
        .outputs()
        .into_iter()
        .map(|format| {
            Inspection::raster_memory(format.image_format(), width, height, data.len() as u64)
        })
        .max()
        .unwrap_or_default();
    // A vector is drawn at the planned size, which may be past its own.
    if header.format == ImageFormat::Svg {
        return encoded.max(Inspection::raster_memory(
            header.format,
            width,
            height,
            data.len() as u64,
        ));
    }
    encoded
}

/// Working memory to reserve for a file of `bytes`. `again` also counts the
/// HDR rendition of an earlier copy that is processed anyway.
pub(crate) fn working_memory(
    header: &Inspection,
    bytes: u64,
    profile: Profile,
    again: bool,
) -> u64 {
    let (width, height) = pixel_size(header);
    if header.dimensions.is_some() {
        return Inspection::raster_memory(header.format, width, height, bytes);
    }
    let processed = header.capability.optimize_same_format
        || (again && header.capability.reason == Some(ReasonCode::AlreadyOptimized));
    estimate_job_memory(
        width,
        height,
        bytes,
        profile,
        header.hdr_detected && processed,
    )
}

/// Pre-commit check: not cancelled and the source is unchanged since it was
/// read (size, modification time and content hash).
fn source_unchanged(
    path: &Path,
    before: &SourceSnapshot,
    cancel: &AtomicBool,
) -> Result<(), WriteFailure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(WriteFailure {
            reason: ReasonCode::Cancelled,
            detail: "cancelled before commit".into(),
        });
    }
    let now = std::fs::read(path)
        .and_then(|d| snapshot(path, &d))
        .map_err(|e| WriteFailure {
            reason: ReasonCode::SourceChanged,
            detail: e.to_string(),
        })?;
    if now == *before {
        Ok(())
    } else {
        Err(WriteFailure {
            reason: ReasonCode::SourceChanged,
            detail: "source modified during processing".into(),
        })
    }
}

/// A finished copy and where its name comes from.
struct Copy<'a> {
    file: &'a DiscoveredFile,
    req: &'a BatchRequest,
    source: &'a [u8],
    source_hash: &'a str,
    modified: Option<SystemTime>,
    bytes: &'a [u8],
    /// `None` for lossless copies.
    quality: Option<u8>,
    score: Option<f64>,
    /// The format of a conversion, which decides the extension.
    converted: Option<ExportFormat>,
}

impl Copy<'_> {
    /// Write the copy next to its source or under the output folder.
    fn write(
        &self,
        precommit: impl FnOnce() -> Result<(), WriteFailure>,
    ) -> Result<Written, WriteFailure> {
        let path = &self.file.path;
        let failure = |reason, detail: &str| WriteFailure {
            reason,
            detail: detail.into(),
        };
        // A copy of a copy gets a number instead of a second suffix.
        if let (Some(suffix), None, None) = (
            &self.req.copy_suffix,
            &self.req.name_pattern,
            self.converted,
        ) && let Some(copy) = CopyName::parse(path, suffix)
            && let Some(folder) = path.parent()
        {
            return write_next_copy(folder, &copy, suffix, self.bytes, precommit);
        }
        let (dir, relative) = if self.req.copy_suffix.is_some() {
            (path.parent(), path.file_name().map(Path::new))
        } else {
            let Some(out) = self.req.output_dir.as_deref() else {
                return Err(failure(
                    ReasonCode::WriteFailed,
                    "no output folder configured",
                ));
            };
            (Some(out), Some(self.file.relative.as_path()))
        };
        let (Some(dir), Some(relative), Some(name)) = (dir, relative, self.name()) else {
            return Err(failure(ReasonCode::PathNotAllowed, "invalid copy name"));
        };
        write_output(
            dir,
            &relative.with_file_name(name),
            self.bytes,
            self.req.collision,
            precommit,
        )
    }

    fn name(&self) -> Option<OsString> {
        let path = &self.file.path;
        let stem = path.file_stem()?;
        let extension = match self.converted {
            Some(format) => Some(OsStr::new(format.extension())),
            None => path.extension(),
        };
        let mut name = if let Some(pattern) = &self.req.name_pattern {
            let lower = |extension: Option<&OsStr>| {
                extension
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            // A relative path may not name its folder.
            let full = std::path::absolute(path).ok();
            let folder = full.as_deref().and_then(Path::parent);
            let source = svelpix_core::details::facts(self.source);
            let profile =
                naming::profile_text(self.req.policy.profile, self.req.profile_name.as_deref());
            // A conversion is made from the copy itself, so it keeps the name.
            let original = match self.converted {
                Some(_) => None,
                None => originals::original_stem(path, self.source_hash, self.req),
            };
            let values = NameValues {
                stem: original.as_deref().unwrap_or(stem),
                folder: folder.and_then(Path::file_name).map(OsStr::to_string_lossy),
                taken: source.taken,
                shot: source.shot,
                modified: self.modified,
                size: svelpix_core::details::facts(self.bytes).size,
                profile: &profile,
                quality: self.quality,
                score: self.score,
                format: &lower(extension),
                original_format: &lower(path.extension()),
            };
            naming::render(pattern, &values)?
        } else {
            let mut name = stem.to_os_string();
            if let Some(suffix) = &self.req.copy_suffix {
                // Without a suffix only a new extension tells the copy apart.
                let renamed = self.converted.is_some_and(|format| {
                    path.extension()
                        .is_none_or(|ext| !ext.eq_ignore_ascii_case(format.extension()))
                });
                if !(suffix.is_empty() && renamed) {
                    if !naming::is_valid_pattern(suffix) {
                        return None;
                    }
                    name.push(suffix);
                }
            }
            name
        };
        if let Some(extension) = extension {
            name.push(".");
            name.push(extension);
        }
        Some(name)
    }
}

struct ExportJob<'a> {
    job_id: u64,
    file: &'a DiscoveredFile,
    req: &'a BatchRequest,
    data: &'a [u8],
    /// Where the pixels come from when it is not `data`: the original of this
    /// copy, its bytes and the policy to use with it.
    from_original: Option<(&'a Path, &'a [u8], &'a OptimizationPolicy)>,
    before: &'a SourceSnapshot,
    source_hash: String,
    options: &'a ExportOptions,
    cancel: &'a AtomicBool,
}

/// Export one file into the output folder (explicit export operation).
fn export_inner(j: ExportJob<'_>) -> FileResult {
    let path = &j.file.path;
    let (pixels, policy) = j
        .from_original
        .map_or((j.data, &j.req.policy), |(_, data, policy)| (data, policy));
    let res = export(pixels, j.options, policy, j.cancel);
    let mut r = FileResult {
        format: res.inspection.format,
        original_bytes: j.data.len() as u64,
        hdr_detected: res.inspection.hdr_detected,
        motion_detected: res.inspection.motion_detected,
        source_hash: Some(j.source_hash.clone()),
        ..FileResult::bare(
            j.job_id,
            path,
            FileStatus::Skipped,
            ReasonCode::UnsupportedFormat,
            String::new(),
        )
    };
    let e = match res.outcome {
        ExportOutcome::Skipped(s) => {
            r.status = match s.reason {
                ReasonCode::Cancelled => FileStatus::Cancelled,
                reason if reason.is_expected_skip() => FileStatus::Skipped,
                _ => FileStatus::Failed,
            };
            r.reason = Some(s.reason);
            r.detail = Some(s.detail);
            return r;
        }
        ExportOutcome::Exported(e) => e,
    };
    r.reason = None;
    r.detail = None;
    r.output_bytes = Some(e.output_bytes);
    r.saved_bytes = (j.data.len() as u64).saturating_sub(e.output_bytes);
    r.compressed_from = j.from_original.map(|(path, ..)| path.to_path_buf());
    r.method = Some("export");
    r.score = Some(e.score);
    r.quality = Some(e.quality);
    let conversion = j.options.is_conversion();
    // The format actually written: Auto chooses it per file.
    let target = e.format.unwrap_or(j.options.format);
    let output_format = if conversion {
        target.image_format()
    } else {
        r.format
    };
    r.progressive = e.progressive();
    r.candidates_evaluated = e.candidates_evaluated;
    r.validation = Some(e.validation);
    r.output_hash = Some(blake3::hash(&e.bytes).to_hex().to_string());
    r.export_size = Some((e.width, e.height));
    if j.req.dry_run {
        r.status = FileStatus::WouldExport;
        r.output_format = Some(output_format);
        return r;
    }
    // Exports are never written over an original: a same-folder copy or the
    // output folder.
    if j.req.in_place.is_some() || (j.req.copy_suffix.is_none() && j.req.output_dir.is_none()) {
        r.status = FileStatus::Failed;
        r.reason = Some(ReasonCode::UnsupportedOperation);
        r.detail = Some("exports need a separate output folder or same-folder copies".into());
        r.output_bytes = None;
        r.saved_bytes = 0;
        return r;
    }
    let copy = Copy {
        file: j.file,
        req: j.req,
        source: j.data,
        source_hash: &j.source_hash,
        modified: j.before.modified,
        bytes: &e.bytes,
        // Lossless copies report the top quality and a perfect score.
        quality: (e.quality < 100 || e.score < 100.0).then_some(e.quality),
        score: Some(e.score),
        converted: conversion.then_some(target),
    };
    match copy.write(|| source_unchanged(path, j.before, j.cancel)) {
        Ok(w) => r.set_written(w, FileStatus::Exported),
        Err(e) => r.set_write_failure(e),
    }
    if r.status == FileStatus::Exported {
        r.output_format = Some(output_format);
    }
    r
}

/// The lowest copy number of every series in the folder read last, by lower
/// case source name.
#[derive(Default)]
struct CopySeries {
    folder: PathBuf,
    lowest: HashMap<String, u64>,
}

impl CopySeries {
    /// Whether the source of `copy`, or a lower-numbered copy of it, is still
    /// in the folder. Either gives a better result than `copy`.
    fn has_better_source(&mut self, path: &Path, copy: &CopyName<'_>, suffix: &str) -> bool {
        if path.with_file_name(copy.source()).exists() {
            return true;
        }
        let Some(folder) = path.parent().filter(|_| copy.number > 0) else {
            return false;
        };
        if self.folder != folder {
            self.folder = folder.to_path_buf();
            self.lowest.clear();
            // An unreadable folder was reported by discovery already.
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if let Some(found) = CopyName::parse(&entry.path(), suffix) {
                    let lowest = self
                        .lowest
                        .entry(found.source().to_lowercase())
                        .or_insert(found.number);
                    *lowest = found.number.min(*lowest);
                }
            }
        }
        self.lowest
            .get(&copy.source().to_lowercase())
            .is_some_and(|&lowest| lowest < copy.number)
    }
}

#[cfg(test)]
mod copy_name_tests {
    use super::*;

    #[test]
    fn names_and_recognizes_same_folder_copies() {
        let name = |path: &str, suffix: &str, pattern: Option<&str>, converted| {
            Copy {
                file: &DiscoveredFile {
                    path: path.into(),
                    relative: "x".into(),
                },
                req: &BatchRequest {
                    copy_suffix: Some(suffix.into()),
                    name_pattern: pattern.map(Into::into),
                    ..Default::default()
                },
                source: &[],
                source_hash: "",
                modified: None,
                bytes: &[],
                quality: Some(80),
                score: None,
                converted,
            }
            .name()
            .map(|n| n.into_string().expect("text"))
        };
        let same = |path, suffix| name(path, suffix, None, None);
        let webp = Some(ExportFormat::Webp);
        assert_eq!(
            same("C:/a/IMG 1.JPG", "-svelpix").as_deref(),
            Some("IMG 1-svelpix.JPG")
        );
        assert_eq!(same("noext", "-svelpix").as_deref(), Some("noext-svelpix"));
        assert_eq!(same("a.jpg", "a/b"), None);
        // Without a suffix only a new extension keeps the names apart.
        assert_eq!(same("a.jpg", ""), None);
        assert_eq!(name("a.webp", "", None, webp), None);
        assert_eq!(name("a.b.jpg", "", None, webp).as_deref(), Some("a.b.webp"));
        assert_eq!(
            name(
                "C:/My album/x.HEIC",
                "",
                Some("{folder} {name} {original_format}"),
                webp
            )
            .as_deref(),
            Some("My album x heic.webp")
        );
        // A pattern replaces the suffix and keeps or changes the extension.
        let pattern = Some("{format}-{name}.v2-q{quality}");
        assert_eq!(
            name("C:/a/x.y.JPG", "-svelpix", pattern, None).as_deref(),
            Some("jpg-x.y.v2-q80.JPG")
        );
        assert_eq!(
            name("C:/a/x.JPG", "", pattern, webp).as_deref(),
            Some("webp-x.v2-q80.webp")
        );
        assert_eq!(name("a.jpg", "-x", Some("{name}/b"), None), None);
        assert_eq!(
            name("a.jpg", "-svelpix", Some("-q{quality}"), None).as_deref(),
            Some("a-q80.jpg")
        );
        let parse = |path: &str, suffix| {
            CopyName::parse(Path::new(path), suffix)
                .map(|copy| (copy.source(), copy.number, copy.numbered(7, copy.digits)))
        };
        let copy = |source: &str, number, next: &str| Some((source.into(), number, next.into()));
        for (path, suffix, expected) in [
            (
                "x/IMG-Svelpix.jpg",
                "-svelpix",
                copy("IMG.jpg", 0, "IMG-Svelpix007.jpg"),
            ),
            (
                "x/IMG-svelpix (12).JPG",
                "-svelpix",
                copy("IMG.JPG", 0, "IMG-svelpix007.JPG"),
            ),
            (
                "x/IMG-svelpix100.jpg",
                "-svelpix",
                copy("IMG.jpg", 100, "IMG-svelpix007.jpg"),
            ),
            (
                "x/IMG-svelpix3 (1).jpg",
                "-svelpix",
                copy("IMG.jpg", 3, "IMG-svelpix007.jpg"),
            ),
            (
                "x/IMG-svelpix0002.jpg",
                "-svelpix",
                copy("IMG.jpg", 2, "IMG-svelpix0007.jpg"),
            ),
            ("x/Olá-É2.jpg", "-é", copy("Olá.jpg", 2, "Olá-É007.jpg")),
            (
                "x/IMG-svelpix",
                "-svelpix",
                copy("IMG", 0, "IMG-svelpix007"),
            ),
            ("x/IMG.jpg", "-svelpix", None),
            ("x/IMG (2).jpg", "-svelpix", None),
            ("x/IMG.jpg", "", None),
            // Camera numbers and too long ones are not copy numbers.
            ("x/IMG_1234.jpg", "_", None),
            ("x/IMG-svelpix99999999999999999999.jpg", "-svelpix", None),
        ] {
            assert_eq!(parse(path, suffix), expected, "{path}");
        }
    }
}

#[cfg(test)]
mod credential_policy_tests {
    use super::*;

    /// Omitting Content Credentials from a replaced original takes both
    /// opt-ins; copies only need the policy flag.
    #[test]
    fn in_place_omission_needs_its_own_opt_in() {
        let in_place = Arc::new(InPlace {
            journal: crate::replace::Journal::open_in_memory().expect("journal"),
            backup_dir: None,
        });
        let effective = |unsigned_copies, unsigned_in_place, in_place: Option<Arc<InPlace>>| {
            file_policy(&BatchRequest {
                policy: OptimizationPolicy {
                    unsigned_copies,
                    ..Default::default()
                },
                unsigned_in_place,
                in_place,
                ..Default::default()
            })
            .unsigned_copies
        };
        assert!(effective(true, false, None));
        assert!(!effective(false, true, None));
        assert!(!effective(true, false, Some(in_place.clone())));
        assert!(!effective(false, true, Some(in_place.clone())));
        assert!(effective(true, true, Some(in_place)));
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    #[test]
    fn reservations_wait_release_and_cancel() {
        let budget = MemoryBudget::new(100);
        let cancel = AtomicBool::new(false);
        let a = budget.reserve(60, &cancel).expect("fits");
        let b = budget.reserve(40, &cancel).expect("fits exactly");
        std::thread::scope(|s| {
            let waiter = s.spawn(|| budget.reserve(50, &cancel).map(|r| r.bytes));
            std::thread::sleep(Duration::from_millis(150));
            assert!(!waiter.is_finished(), "must wait while the budget is full");
            drop(a);
            assert_eq!(waiter.join().expect("join"), Some(50));
        });
        drop(b);
        cancel.store(true, Ordering::Relaxed);
        assert!(budget.reserve(1, &cancel).is_none());
        cancel.store(false, Ordering::Relaxed);
        assert!(budget.reserve(100, &cancel).is_some(), "all bytes returned");
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    #[test]
    fn a_panic_on_one_file_fails_only_that_file() {
        let result = guarded(7, Path::new("odd.png"), || {
            std::panic::resume_unwind(Box::new("codec bug"))
        });
        assert_eq!(result.job_id, 7);
        assert_eq!(result.status, FileStatus::Failed);
        assert_eq!(result.reason, Some(ReasonCode::EncodeFailed));
        assert_eq!(
            result.detail.as_deref(),
            Some("processing crashed: codec bug")
        );
    }
}
