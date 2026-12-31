//! Session-scoped optimization jobs for the MCP server.
//!
//! A job is one call to the shared [`svelpix_runtime::run_batch`] on a
//! dedicated thread. Jobs live only as long as the server process (one stdio
//! connection); they are cancelled at shutdown and never resumed. Job IDs are
//! opaque and unguessable, and a process only ever sees its own jobs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;
use svelpix_core::{CheckStatus, FormatSet, OptimizationPolicy, Profile, ReasonCode};
use svelpix_runtime::history::unix_now;
use svelpix_runtime::paths::simplify;
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, BatchSummary, CollisionPolicy, FileResult, FileStatus,
    History, HistorySettings, Operation, RunContext, run_batch,
};

/// Maximum files discovered by one job before it is stopped.
pub const MAX_FILES_PER_JOB: u64 = 10_000;
/// Maximum jobs running at the same time in one server process.
pub const MAX_ACTIVE_JOBS: usize = 2;
/// Finished jobs kept for status/result queries (oldest evicted first).
pub const MAX_RETAINED_JOBS: usize = 32;
/// Upper bound of one results page.
pub const MAX_PAGE: usize = 200;

/// Lifecycle state. Serialized names are a stable contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Running,
    /// Cancellation requested; files in progress are finishing safely.
    Cancelling,
    Completed,
    Cancelled,
}

impl JobState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

/// Validated job parameters (after authorization).
#[derive(Debug, Clone)]
pub struct JobSpec {
    pub replacement_store: Option<svelpix_runtime::SettingsStore>,
    pub roots: Vec<PathBuf>,
    /// Folders the original of a copy may be read from; `None` allows any.
    pub original_roots: Option<Vec<PathBuf>>,
    pub recursive: bool,
    /// Leave out the "Optimized by" comment in JPEG, PNG and GIF copies.
    pub omit_comment: bool,
    pub strip_location: bool,
    pub strip_metadata: bool,
    /// Drop supported HDR gain maps instead of keeping or refusing them.
    pub discard_hdr: bool,
    pub reoptimize_copies: bool,
    /// Validated by the caller.
    pub name_pattern: Option<String>,
    pub output_dir: Option<PathBuf>,
    pub profile: Profile,
    /// Name of the saved custom profile behind `profile`, for `{profile}`.
    pub custom_profile: Option<String>,
    pub formats: FormatSet,
    pub codecs: svelpix_core::CodecOptions,
    pub dry_run: bool,
    /// Optimize (default) or an explicit export.
    pub operation: Operation,
}

#[derive(Debug)]
struct Inner {
    state: JobState,
    discovered: u64,
    results: Vec<FileResult>,
    summary: BatchSummary,
    stop_reason: Option<ReasonCode>,
    finished_at: Option<SystemTime>,
}

#[derive(Debug)]
pub struct Job {
    id: String,
    spec: JobSpec,
    created_at: SystemTime,
    created: Instant,
    control: BatchControl,
    inner: Mutex<Inner>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panicking batch thread must not make the job unreadable.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Job {
    fn on_event(&self, event: BatchEvent) {
        let mut inner = lock(&self.inner);
        match event {
            BatchEvent::Discovered { .. } => {
                inner.discovered += 1;
                if inner.discovered > MAX_FILES_PER_JOB && inner.stop_reason.is_none() {
                    inner.stop_reason = Some(ReasonCode::ResourceLimit);
                    self.control.cancel.store(true, Ordering::Relaxed);
                }
            }
            BatchEvent::Started { .. } => {}
            BatchEvent::Finished(r) => {
                inner.summary.record(&r);
                inner.results.push(*r);
            }
        }
    }

    fn finish(&self, summary: BatchSummary) {
        let mut inner = lock(&self.inner);
        inner.summary = summary;
        inner.state = if self.control.cancel.load(Ordering::Relaxed) {
            JobState::Cancelled
        } else {
            JobState::Completed
        };
        inner.finished_at = Some(SystemTime::now());
    }

    pub fn state(&self) -> JobState {
        lock(&self.inner).state
    }

    /// State and counts from one snapshot for progress notifications.
    pub fn progress(&self) -> (JobState, u64, u64) {
        let inner = lock(&self.inner);
        (
            inner.state,
            inner.summary.processed,
            inner.discovered.max(inner.summary.discovered),
        )
    }

    pub fn status(&self) -> JobStatus {
        let inner = lock(&self.inner);
        JobStatus {
            schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
            job_id: self.id.clone(),
            state: inner.state,
            dry_run: self.spec.dry_run,
            profile: self.spec.profile.id().into(),
            metric: svelpix_core::EngineInfo::current().metric.into(),
            metric_version: svelpix_core::EngineInfo::current().metric_version.into(),
            stop_reason: inner.stop_reason.map(|r| r.code().to_owned()),
            summary: JobSummary::from_summary(&inner.summary, inner.discovered),
            results_available: inner.results.len(),
            created_at: iso_utc(self.created_at),
            finished_at: inner.finished_at.map(iso_utc),
            elapsed_ms: u64::try_from(self.created.elapsed().as_millis()).unwrap_or(u64::MAX),
        }
    }

    /// One page of per-file results, in completion order.
    pub fn results_page(&self, cursor: Option<&str>, limit: usize) -> Result<ResultsPage, String> {
        let offset = match cursor {
            None => 0,
            Some(c) => decode_cursor(c).ok_or_else(|| "invalid cursor".to_owned())?,
        };
        let limit = limit.clamp(1, MAX_PAGE);
        let inner = lock(&self.inner);
        let end = (offset + limit).min(inner.results.len());
        let results = inner
            .results
            .get(offset..end)
            .unwrap_or_default()
            .iter()
            .map(McpFileResult::from)
            .collect();
        // While the job runs, always hand back a cursor so clients can resume.
        let next_cursor =
            (end < inner.results.len() || !inner.state.is_terminal()).then(|| encode_cursor(end));
        Ok(ResultsPage {
            schema_version: svelpix_core::RESULT_SCHEMA_VERSION.into(),
            job_id: self.id.clone(),
            state: inner.state,
            results,
            next_cursor,
        })
    }

    pub fn request_cancel(&self) -> JobState {
        let mut inner = lock(&self.inner);
        if !inner.state.is_terminal() {
            self.control.cancel.store(true, Ordering::Relaxed);
            inner.state = JobState::Cancelling;
        }
        inner.state
    }
}

fn encode_cursor(offset: usize) -> String {
    format!("o{offset:x}")
}

fn decode_cursor(c: &str) -> Option<usize> {
    usize::from_str_radix(c.strip_prefix('o')?, 16).ok()
}

/// Why a job could not be submitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitError {
    TooManyActiveJobs,
    IdempotencyConflict,
    Spawn(String),
}

/// All jobs of this server process.
#[derive(Debug, Default)]
pub struct JobManager {
    jobs: Mutex<Vec<Arc<Job>>>,
    idempotency: Mutex<HashMap<String, (String, String)>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    seq: AtomicU64,
    /// Local history (database path and preferences); `None` disables it.
    history: Option<(PathBuf, HistorySettings)>,
}

impl JobManager {
    /// A manager that reads and records the local history at `path`.
    pub fn with_history(path: PathBuf, settings: HistorySettings) -> Self {
        Self {
            history: Some((path, settings)),
            ..Self::default()
        }
    }

    fn new_id(&self) -> String {
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut h = blake3::Hasher::new();
        h.update(&n.to_le_bytes());
        h.update(&nanos.to_le_bytes());
        h.update(&std::process::id().to_le_bytes());
        let addr = std::ptr::from_ref(self) as usize;
        h.update(&addr.to_le_bytes());
        let hex = h.finalize().to_hex();
        format!("job_{}", &hex.as_str()[..20])
    }

    pub fn get(&self, id: &str) -> Option<Arc<Job>> {
        lock(&self.jobs).iter().find(|j| j.id == id).cloned()
    }

    /// Start a job, or return the existing one for a repeated idempotency key.
    pub fn submit(
        &self,
        spec: JobSpec,
        idempotency: Option<(String, String)>,
    ) -> Result<Arc<Job>, SubmitError> {
        let mut keys = lock(&self.idempotency);
        if let Some((key, fingerprint)) = &idempotency
            && let Some((existing_fp, job_id)) = keys.get(key)
        {
            if existing_fp != fingerprint {
                return Err(SubmitError::IdempotencyConflict);
            }
            if let Some(job) = self.get(job_id) {
                return Ok(job);
            }
        }
        let mut jobs = lock(&self.jobs);
        if jobs.iter().filter(|j| !j.state().is_terminal()).count() >= MAX_ACTIVE_JOBS {
            return Err(SubmitError::TooManyActiveJobs);
        }
        // Evict the oldest finished jobs beyond the retention bound.
        while jobs.len() >= MAX_RETAINED_JOBS {
            let Some(pos) = jobs.iter().position(|j| j.state().is_terminal()) else {
                break;
            };
            let gone = jobs.remove(pos);
            keys.retain(|_, (_, id)| *id != gone.id);
        }
        let in_place = spec
            .replacement_store
            .as_ref()
            .map(svelpix_runtime::InPlace::scoped_with_backups)
            .transpose()
            .map_err(|e| SubmitError::Spawn(e.to_string()))?
            .map(Arc::new);
        let job = Arc::new(Job {
            id: self.new_id(),
            spec: spec.clone(),
            created_at: SystemTime::now(),
            created: Instant::now(),
            control: BatchControl::default(),
            inner: Mutex::new(Inner {
                state: JobState::Running,
                discovered: 0,
                results: Vec::new(),
                summary: BatchSummary::default(),
                stop_reason: None,
                finished_at: None,
            }),
        });
        let mut request = BatchRequest {
            roots: spec.roots,
            recursive: spec.recursive,
            output_dir: spec.output_dir,
            copy_suffix: None,
            policy: OptimizationPolicy {
                profile: spec.profile,
                formats: spec.formats,
                codecs: spec.codecs,
                omit_comment: spec.omit_comment,
                strip_location: spec.strip_location,
                strip_metadata: spec.strip_metadata,
                discard_hdr: spec.discard_hdr,
                reoptimize_copies: spec.reoptimize_copies,
                ..Default::default()
            },
            name_pattern: spec.name_pattern,
            // Exports have a preset instead of a profile.
            profile_name: match &spec.operation {
                Operation::Export(options) if !options.optimize_fallback => {
                    Some(options.preset.id().replace('_', "-"))
                }
                _ => spec.custom_profile,
            },
            dry_run: spec.dry_run,
            // Never overwrite: an existing output name gets " (n)".
            collision: CollisionPolicy::Rename,
            workers: 0,
            original_roots: spec.original_roots,
            in_place,
            operation: spec.operation,
            ..Default::default()
        };
        let worker = Arc::clone(&job);
        let history = self.history.clone();
        let handle = std::thread::Builder::new()
            .name("svelpix-mcp-job".into())
            .spawn(move || {
                // History is advisory: failures never affect the job.
                let mut opened = history.and_then(|(path, hs)| {
                    let h = History::open(&path).ok()?;
                    let _ = request.load_known(&h);
                    Some((h, hs))
                });
                let summary = run_batch(&request, &worker.control, &|e| worker.on_event(e));
                if let Some((h, hs)) = opened.as_mut()
                    && !request.dry_run
                {
                    let results = lock(&worker.inner).results.clone();
                    let now = unix_now();
                    let ctx = RunContext {
                        interface: "mcp",
                        profile: request.policy.profile,
                        privacy_mode: hs.privacy_mode,
                    };
                    let _ = h
                        .record(&ctx, &results, now)
                        .and_then(|_| h.prune(hs.retention_days, now));
                }
                worker.finish(summary);
            })
            .map_err(|e| SubmitError::Spawn(e.to_string()))?;
        jobs.push(Arc::clone(&job));
        lock(&self.threads).push(handle);
        if let Some((key, fingerprint)) = idempotency {
            keys.insert(key, (fingerprint, job.id.clone()));
        }
        Ok(job)
    }

    /// Wait until the job is terminal or `timeout` elapses.
    pub async fn wait(job: &Job, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while !job.state().is_terminal() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Cancel every job and wait for their threads (server shutdown).
    pub fn shutdown(&self) {
        for job in lock(&self.jobs).iter() {
            job.request_cancel();
        }
        let handles: Vec<_> = lock(&self.threads).drain(..).collect();
        for h in handles {
            // A panicked job thread has nothing left to clean up.
            let _ = h.join();
        }
    }
}

/// Totals of a job. Byte counts are exact integers.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct JobSummary {
    pub discovered: u64,
    pub processed: u64,
    pub optimized: u64,
    pub skipped: u64,
    pub failed: u64,
    pub cancelled: u64,
    /// Exported (or would-export) files; never counted as savings.
    pub exported: u64,
    pub exported_output_bytes: u64,
    pub hdr_detected: u64,
    pub motion_detected: u64,
    pub original_bytes: u64,
    pub output_bytes: u64,
    pub saved_bytes: u64,
    /// `saved_bytes / original_bytes` over processed files (0 when none).
    pub savings_ratio: f64,
}

impl JobSummary {
    fn from_summary(s: &BatchSummary, discovered: u64) -> Self {
        Self {
            discovered: discovered.max(s.discovered),
            processed: s.processed,
            optimized: s.optimized,
            skipped: s.skipped,
            failed: s.failed,
            cancelled: s.cancelled,
            exported: s.exported,
            exported_output_bytes: s.exported_output_bytes,
            hdr_detected: s.hdr_detected,
            motion_detected: s.motion_detected,
            original_bytes: s.original_bytes,
            output_bytes: s.output_bytes,
            saved_bytes: s.saved_bytes,
            savings_ratio: s.savings_ratio(),
        }
    }
}

/// `get_job_status` result (also returned by submissions).
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct JobStatus {
    pub schema_version: String,
    pub job_id: String,
    pub state: JobState,
    pub dry_run: bool,
    pub profile: String,
    pub metric: String,
    pub metric_version: String,
    /// Set when the server stopped the job itself (e.g. `RESOURCE_LIMIT`).
    pub stop_reason: Option<String>,
    pub summary: JobSummary,
    pub results_available: usize,
    /// ISO 8601 UTC.
    pub created_at: String,
    pub finished_at: Option<String>,
    pub elapsed_ms: u64,
}

/// One validation check of an optimized file.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct McpCheck {
    pub id: String,
    /// `passed`, `failed`, `not_applicable` or `not_evaluated`.
    pub status: String,
    pub detail: Option<String>,
}

impl From<&svelpix_core::ValidationCheck> for McpCheck {
    fn from(c: &svelpix_core::ValidationCheck) -> Self {
        Self {
            id: c.id.to_owned(),
            status: enum_str::<CheckStatus>(&c.status),
            detail: c.detail.clone(),
        }
    }
}

/// Per-file outcome.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct McpFileResult {
    pub replaced_original: bool,
    pub source_path: String,
    /// Only for files actually written (never for dry runs).
    pub output_path: Option<String>,
    /// `optimized`, `would_optimize`, `exported`, `would_export`, `skipped`,
    /// `failed` or `cancelled`.
    pub status: String,
    /// Stable reason code for skipped/failed/cancelled files.
    pub reason: Option<String>,
    pub detail: Option<String>,
    pub original_bytes: u64,
    pub output_bytes: Option<u64>,
    pub saved_bytes: u64,
    pub hdr_detected: bool,
    pub motion_detected: bool,
    /// `lossless_transcode`, `reencode` or `export`.
    pub method: Option<String>,
    /// `[width, height]` of an exported image.
    pub export_size: Option<[u16; 2]>,
    /// SSIMULACRA2 score (re-encodes only).
    pub score: Option<f64>,
    pub quality: Option<u8>,
    pub progressive: Option<bool>,
    pub candidates_evaluated: usize,
    /// `passed` when every required check passed; absent when not optimized.
    pub validation: Option<String>,
    pub checks: Vec<McpCheck>,
    pub duration_ms: u64,
    /// The original an earlier copy was compressed from again, when it was
    /// still there. `original_bytes` is the size of the copy.
    pub compressed_from: Option<String>,
}

fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

impl From<&FileResult> for McpFileResult {
    fn from(r: &FileResult) -> Self {
        let (validation, checks) = match &r.validation {
            Some(v) => (
                Some(
                    if v.all_required_passed() {
                        "passed"
                    } else {
                        "failed"
                    }
                    .to_owned(),
                ),
                v.checks.iter().map(McpCheck::from).collect(),
            ),
            None => (None, Vec::new()),
        };
        Self {
            source_path: simplify(&r.source_path).display().to_string(),
            replaced_original: r.replaced_original,
            output_path: r
                .output_path
                .as_deref()
                .map(|p| simplify(p).display().to_string()),
            status: enum_str::<FileStatus>(&r.status),
            reason: r.reason.map(|c| c.code().to_owned()),
            detail: r.detail.clone(),
            original_bytes: r.original_bytes,
            output_bytes: r.output_bytes,
            saved_bytes: r.saved_bytes,
            hdr_detected: r.hdr_detected,
            motion_detected: r.motion_detected,
            method: r.method.map(str::to_owned),
            export_size: r.export_size.map(|(w, h)| [w, h]),
            score: r.score,
            quality: r.quality,
            progressive: r.progressive,
            candidates_evaluated: r.candidates_evaluated,
            validation,
            checks,
            duration_ms: r.duration_ms,
            compressed_from: r
                .compressed_from
                .as_deref()
                .map(|p| simplify(p).display().to_string()),
        }
    }
}

/// `get_job_results` result.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ResultsPage {
    pub schema_version: String,
    pub job_id: String,
    pub state: JobState,
    pub results: Vec<McpFileResult>,
    /// Pass back to get the next page; absent when everything was returned.
    pub next_cursor: Option<String>,
}

/// ISO 8601 UTC timestamp (seconds precision) without a date library.
pub fn iso_utc(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    svelpix_runtime::history::iso_utc(i64::try_from(secs).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_timestamps() {
        assert_eq!(iso_utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let t = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(iso_utc(t), "2023-11-14T22:13:20Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400); // 2000-02-29
        assert_eq!(iso_utc(leap), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn cursors_round_trip_and_reject_garbage() {
        assert_eq!(decode_cursor(&encode_cursor(0)), Some(0));
        assert_eq!(decode_cursor(&encode_cursor(4096)), Some(4096));
        assert_eq!(decode_cursor("4096"), None);
        assert_eq!(decode_cursor("ozz"), None);
    }
}
