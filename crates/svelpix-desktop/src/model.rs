//! GPUI-independent view model for the queue and batch summary.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use svelpix_core::optimize::CheckStatus;
use svelpix_core::{ImageFormat, ReasonCode};
use svelpix_runtime::{BatchEvent, BatchSummary, FileResult, FileStatus};

/// Display state of one queue row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Waiting,
    Optimizing,
    Done(FileStatus),
}

/// Sizes of the files that wait to start; `None` for folders, unreadable files
/// and files not measured yet.
pub type FileSizes = std::collections::HashMap<PathBuf, Option<u64>>;

/// One queue row. Keyed by `(batch, job_id)`, which is stable for the row's
/// lifetime and used as its element identity.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueRow {
    pub key: (u64, u64),
    pub path: PathBuf,
    pub name: String,
    pub state: RowState,
    pub original_bytes: u64,
    pub output_bytes: Option<u64>,
    pub saved_bytes: u64,
    pub reason: Option<ReasonCode>,
    pub hdr: bool,
    pub motion: bool,
    pub output_path: Option<PathBuf>,
    /// Pixel size of a resized copy.
    pub export_size: Option<(u16, u16)>,
    /// Why resize rules were not applied to an optimized file.
    pub not_resized: Option<ReasonCode>,
    /// How the kept output was compressed.
    pub compression: Option<Compression>,
    /// The output is SDR: the HDR gain map was discarded on request.
    pub hdr_to_sdr: bool,
    /// Source format: guessed from the extension until the file is
    /// inspected, then the detected format.
    pub format: Option<ImageFormat>,
    /// Format of a written export, when it differs from the source.
    pub output_format: Option<ImageFormat>,
}

/// The format a file name suggests, before its contents are inspected.
pub fn format_from_extension(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?.to_str()?;
    svelpix_runtime::discover::IMAGE_EXTENSION_GROUPS
        .iter()
        .find(|(_, extensions)| extensions.iter().any(|x| x.eq_ignore_ascii_case(ext)))
        .map(|(format, _)| *format)
}

/// The compression level of an optimized or exported file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Compression {
    /// Pixel-exact transcode (no quality loss).
    Lossless,
    /// Re-encoded at this encoder quality, with its SSIMULACRA2 score.
    Quality { quality: u8, score: Option<f64> },
}

impl Compression {
    fn of(r: &FileResult) -> Option<Self> {
        // A rounded SVG is rebuilt like a lossless copy but is not one.
        let rounded = r.validation.as_ref().is_some_and(|v| {
            v.checks
                .iter()
                .any(|c| c.id == svelpix_core::formats::SVG_NUMBERS_ROUNDED)
        });
        if rounded {
            return None;
        }
        if matches!(r.method, Some("lossless_transcode" | "lossless_reencode")) {
            return Some(Self::Lossless);
        }
        // A lossless conversion reports a nominal quality of 100; its
        // pixel-exact check is what marks it as lossless.
        let exact = r.validation.as_ref().is_some_and(|v| {
            v.checks
                .iter()
                .any(|c| c.id == "decoded_pixels_exact" && c.status == CheckStatus::Passed)
        });
        if exact {
            return Some(Self::Lossless);
        }
        r.quality.map(|quality| Self::Quality {
            quality,
            score: r.score,
        })
    }
}

impl QueueRow {
    pub fn savings_ratio(&self) -> f64 {
        if self.original_bytes == 0 {
            0.0
        } else {
            self.saved_bytes as f64 / self.original_bytes as f64
        }
    }
}

/// Queue and aggregate statistics across all batches in this session.
#[derive(Debug, Default)]
pub struct QueueModel {
    rows: Vec<QueueRow>,
    index: HashMap<(u64, u64), usize>,
    pub summary: BatchSummary,
}

/// Escape control characters for display; the underlying path is unchanged.
pub fn display_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
        .collect()
}

impl QueueModel {
    pub fn rows(&self) -> &[QueueRow] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn finished(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.state, RowState::Done(_)))
            .count()
    }

    /// Files still waiting for their turn, and the `roots` that hold any.
    pub fn waiting<'a>(&'a self, roots: &'a [PathBuf]) -> HashSet<&'a Path> {
        let roots: HashSet<&Path> = roots.iter().map(PathBuf::as_path).collect();
        let mut waiting = HashSet::new();
        for row in self.rows.iter().filter(|r| r.state == RowState::Waiting) {
            waiting.insert(row.path.as_path());
            waiting.extend(row.path.ancestors().filter(|dir| roots.contains(dir)));
        }
        waiting
    }

    /// Apply one batch event. Events from the runtime are monotonic per job.
    pub fn apply(&mut self, batch: u64, event: BatchEvent) {
        match event {
            BatchEvent::Discovered {
                job_id,
                path,
                bytes,
            } => {
                let key = (batch, job_id);
                if self.index.contains_key(&key) {
                    return;
                }
                self.summary.discovered += 1;
                self.index.insert(key, self.rows.len());
                self.rows.push(QueueRow {
                    key,
                    name: display_name(&path),
                    format: format_from_extension(&path),
                    output_format: None,
                    path,
                    state: RowState::Waiting,
                    original_bytes: bytes.unwrap_or_default(),
                    output_bytes: None,
                    saved_bytes: 0,
                    reason: None,
                    hdr: false,
                    motion: false,
                    output_path: None,
                    export_size: None,
                    not_resized: None,
                    compression: None,
                    hdr_to_sdr: false,
                });
            }
            BatchEvent::Started { job_id } => {
                if let Some(row) = self.row_mut(batch, job_id)
                    && row.state == RowState::Waiting
                {
                    row.state = RowState::Optimizing;
                }
            }
            BatchEvent::Finished(result) => self.finish(batch, *result),
        }
    }

    fn row_mut(&mut self, batch: u64, job_id: u64) -> Option<&mut QueueRow> {
        let i = *self.index.get(&(batch, job_id))?;
        self.rows.get_mut(i)
    }

    fn finish(&mut self, batch: u64, r: FileResult) {
        self.summary.record(&r);
        if self.row_mut(batch, r.job_id).is_none() {
            self.apply(
                batch,
                BatchEvent::Discovered {
                    job_id: r.job_id,
                    path: r.source_path.clone(),
                    bytes: None,
                },
            );
        }
        if let Some(row) = self.row_mut(batch, r.job_id) {
            row.state = RowState::Done(r.status);
            row.compression = r.output_bytes.and(Compression::of(&r));
            row.hdr_to_sdr = r.output_bytes.is_some()
                && r.validation.as_ref().is_some_and(|v| {
                    v.checks
                        .iter()
                        .any(|c| c.id == "hdr_discarded" && c.status == CheckStatus::Passed)
                });
            // A file that was not read keeps the size it was found with.
            if r.original_bytes > 0 {
                row.original_bytes = r.original_bytes;
            }
            row.output_bytes = r.output_bytes;
            row.saved_bytes = r.saved_bytes;
            row.reason = r.reason;
            row.hdr = r.hdr_detected;
            row.motion = r.motion_detected;
            row.output_path = r.output_path;
            row.export_size = r.export_size;
            row.not_resized = r.not_resized;
            if r.format != ImageFormat::Unknown {
                row.format = Some(r.format);
            }
            row.output_format = r.output_format.filter(|f| Some(*f) != row.format);
            // After a replacement only the verified backup contains the original.
            if r.replaced_original {
                if let Some(backup) = r.backup_path {
                    row.path = backup;
                } else {
                    row.output_path = None;
                }
            }
        }
    }

    /// The run of `batch` died. Take out the rows it did not finish and
    /// return which of its `roots` should wait again: all but the files it
    /// did finish.
    pub fn abandon(&mut self, batch: u64, roots: Vec<PathBuf>) -> Vec<PathBuf> {
        let before = self.rows.len();
        self.rows
            .retain(|row| row.key.0 != batch || matches!(row.state, RowState::Done(_)));
        let removed = (before - self.rows.len()) as u64;
        self.summary.discovered = self.summary.discovered.saturating_sub(removed);
        self.reindex();
        let finished: HashSet<&Path> = self
            .rows
            .iter()
            .filter(|row| row.key.0 == batch)
            .map(|row| row.path.as_path())
            .collect();
        roots
            .into_iter()
            .filter(|root| !finished.contains(root.as_path()))
            .collect()
    }

    /// Remove finished rows; aggregate statistics are kept.
    pub fn clear_finished(&mut self) {
        self.rows.retain(|r| !matches!(r.state, RowState::Done(_)));
        self.reindex();
    }

    /// Return skipped sources to pending and remove their previous results
    /// from the session totals.
    pub fn take_skipped(&mut self) -> Vec<PathBuf> {
        let keys = self
            .rows
            .iter()
            .filter(|row| row.state == RowState::Done(FileStatus::Skipped))
            .map(|row| row.key)
            .collect::<HashSet<_>>();
        self.take_retryable(&keys)
    }

    /// Remove the retryable rows (failed, cancelled or skipped) among `keys`,
    /// take their previous results out of the session totals and return
    /// their sources, so they can be added again.
    pub fn take_retryable(&mut self, keys: &HashSet<(u64, u64)>) -> Vec<PathBuf> {
        let keys = self
            .rows
            .iter()
            .filter(|row| keys.contains(&row.key) && row.retryable())
            .map(|row| row.key)
            .collect::<HashSet<_>>();
        let mut paths = Vec::with_capacity(keys.len());
        for row in self.remove(&keys) {
            let s = &mut self.summary;
            s.discovered = s.discovered.saturating_sub(1);
            s.processed = s.processed.saturating_sub(1);
            let count = match row.state {
                RowState::Done(FileStatus::Skipped) => &mut s.skipped,
                RowState::Done(FileStatus::Failed) => &mut s.failed,
                _ => &mut s.cancelled,
            };
            *count = count.saturating_sub(1);
            s.hdr_detected = s.hdr_detected.saturating_sub(u64::from(row.hdr));
            s.motion_detected = s.motion_detected.saturating_sub(u64::from(row.motion));
            paths.push(row.path);
        }
        paths
    }
}
/// Which rows the queue shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueueFilter {
    #[default]
    All,
    /// Waiting or optimizing.
    Active,
    /// Optimized, exported or would be (dry run).
    Optimized,
    Skipped,
    /// Failed or cancelled.
    Failed,
}

impl QueueFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Active,
        Self::Optimized,
        Self::Skipped,
        Self::Failed,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "queue-filter-all",
            Self::Active => "queue-filter-active",
            Self::Optimized => "queue-filter-optimized",
            Self::Skipped => "queue-filter-skipped",
            Self::Failed => "queue-filter-failed",
        }
    }

    pub fn accepts(self, state: RowState) -> bool {
        use FileStatus as S;
        matches!(
            (self, state),
            (Self::All, _)
                | (Self::Active, RowState::Waiting | RowState::Optimizing)
                | (
                    Self::Optimized,
                    RowState::Done(S::Optimized | S::WouldOptimize | S::Exported | S::WouldExport),
                )
                | (Self::Skipped, RowState::Done(S::Skipped))
                | (Self::Failed, RowState::Done(S::Failed | S::Cancelled))
        )
    }
}

/// Queue order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueueSort {
    #[default]
    Added,
    Name,
    /// Largest original first.
    Size,
    /// Largest savings ratio first.
    Savings,
    /// Grouped by source format name, then by file name; unknown last.
    Format,
}

impl QueueSort {
    pub const ALL: [Self; 5] = [
        Self::Added,
        Self::Name,
        Self::Format,
        Self::Size,
        Self::Savings,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Added => "queue-sort-added",
            Self::Name => "queue-sort-name",
            Self::Format => "queue-sort-format",
            Self::Size => "queue-sort-size",
            Self::Savings => "queue-sort-savings",
        }
    }
}

/// A list's order: a sort key and whether it runs against its natural
/// direction (A–Z for names and formats, largest first for sizes and
/// savings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortOrder {
    pub sort: QueueSort,
    pub reversed: bool,
}

impl SortOrder {
    pub fn new(sort: QueueSort) -> Self {
        Self {
            sort,
            reversed: false,
        }
    }

    /// The order after a click on the column that sorts by `sort`: a new
    /// column sorts in its natural direction, a second click reverses it
    /// and a third returns to the order files were added in.
    pub fn click(self, sort: QueueSort) -> Self {
        match (self.sort == sort, self.reversed) {
            (false, _) => Self::new(sort),
            (true, false) if sort != QueueSort::Added => Self {
                sort,
                reversed: true,
            },
            (true, _) => Self::default(),
        }
    }

    /// Indices of pending paths in this order, folders and files of unknown
    /// size last. Pending files have no results yet, so savings do not move
    /// them.
    pub fn sort_pending(self, paths: &[PathBuf], sizes: &FileSizes, indices: &mut [usize]) {
        match self.sort {
            QueueSort::Name => {
                indices.sort_by_cached_key(|&i| display_name(&paths[i]).to_lowercase())
            }
            QueueSort::Format => indices.sort_by_cached_key(|&i| {
                let format = format_from_extension(&paths[i]).map(ImageFormat::name);
                (
                    format.is_none(),
                    format,
                    display_name(&paths[i]).to_lowercase(),
                )
            }),
            QueueSort::Size => indices.sort_by_key(|&i| {
                let size = sizes.get(&paths[i]).copied().flatten();
                std::cmp::Reverse(size.unwrap_or_default())
            }),
            QueueSort::Added | QueueSort::Savings => return,
        }
        if self.reversed {
            indices.reverse();
        }
    }
}

impl QueueRow {
    /// Finished without a usable result; adding it again may succeed.
    pub fn retryable(&self) -> bool {
        matches!(
            self.state,
            RowState::Done(FileStatus::Failed | FileStatus::Cancelled | FileStatus::Skipped)
        )
    }
}

/// Case-insensitive substring match on the display name.
fn matches_query(name: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
}

impl QueueModel {
    /// Indices into [`Self::rows`] for the current filter, search and order.
    /// `query` must already be lower-case and trimmed.
    pub fn view(&self, filter: QueueFilter, order: SortOrder, query: &str) -> Vec<usize> {
        let mut v: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| filter.accepts(r.state) && matches_query(&r.name, query))
            .map(|(i, _)| i)
            .collect();
        let rows = &self.rows;
        match order.sort {
            QueueSort::Added => return v,
            QueueSort::Name => v.sort_by_cached_key(|&i| rows[i].name.to_lowercase()),
            QueueSort::Size => v.sort_by_key(|&i| std::cmp::Reverse(rows[i].original_bytes)),
            QueueSort::Savings => {
                v.sort_by(|&a, &b| rows[b].savings_ratio().total_cmp(&rows[a].savings_ratio()))
            }
            QueueSort::Format => v.sort_by_cached_key(|&i| {
                let format = rows[i].format.map(ImageFormat::name);
                (format.is_none(), format, rows[i].name.to_lowercase())
            }),
        }
        if order.reversed {
            v.reverse();
        }
        v
    }

    /// Remove finished rows with the given keys and return them. Rows still
    /// waiting or optimizing belong to the running batch and are kept.
    pub fn remove(&mut self, keys: &HashSet<(u64, u64)>) -> Vec<QueueRow> {
        let (removed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.rows)
            .into_iter()
            .partition(|r| keys.contains(&r.key) && matches!(r.state, RowState::Done(_)));
        self.rows = kept;
        self.reindex();
        removed
    }

    fn reindex(&mut self) {
        self.index = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.key, i))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_core::ImageFormat;

    fn result(job_id: u64, status: FileStatus, original: u64, output: Option<u64>) -> FileResult {
        FileResult {
            job_id,
            source_path: PathBuf::from(format!("/p/{job_id}.jpg")),
            output_path: None,
            status,
            reason: None,
            detail: None,
            format: ImageFormat::Jpeg,
            original_bytes: original,
            output_bytes: output,
            saved_bytes: output.map_or(0, |o| original - o),
            hdr_detected: false,
            motion_detected: false,
            method: None,
            source_hash: None,
            output_hash: None,
            recorded_profile: None,
            replaced_original: false,
            backup_path: None,
            journal_id: None,
            score: None,
            quality: None,
            progressive: None,
            candidates_evaluated: 0,
            validation: None,
            export_size: None,
            output_format: None,
            not_resized: None,
            compressed_from: None,
            duration_ms: 0,
        }
    }

    #[test]
    fn a_dead_run_gives_back_what_it_did_not_finish() {
        let mut model = QueueModel::default();
        for (job_id, path) in [(1, "/p/1.jpg"), (2, "/p/2.jpg")] {
            model.apply(
                1,
                BatchEvent::Discovered {
                    job_id,
                    path: path.into(),
                    bytes: None,
                },
            );
        }
        model.apply(
            1,
            BatchEvent::Finished(Box::new(result(1, FileStatus::Optimized, 10, Some(5)))),
        );
        model.apply(1, BatchEvent::Started { job_id: 2 });
        let finished = model.rows()[0].path.clone();
        let roots = vec![finished, PathBuf::from("/p/2.jpg"), PathBuf::from("/q")];
        let again = model.abandon(1, roots);
        assert_eq!(again, ["/p/2.jpg", "/q"].map(PathBuf::from));
        assert_eq!(model.len(), 1);
        assert_eq!(model.finished(), 1);
        assert_eq!(model.summary.discovered, 1);
    }

    #[test]
    fn waiting_lists_unstarted_files_and_their_roots() {
        let mut model = QueueModel::default();
        for (job_id, path) in [(1, "/p/1.jpg"), (2, "/p/2.jpg"), (3, "/q/sub/3.jpg")] {
            model.apply(
                1,
                BatchEvent::Discovered {
                    job_id,
                    path: path.into(),
                    bytes: None,
                },
            );
        }
        let roots = ["/p", "/q"].map(PathBuf::from);
        model.apply(1, BatchEvent::Started { job_id: 1 });
        model.apply(
            1,
            BatchEvent::Finished(Box::new(result(2, FileStatus::Optimized, 100, Some(60)))),
        );
        // Everything in /p has started, so /p can be added again.
        assert_eq!(
            model.waiting(&roots),
            ["/q/sub/3.jpg", "/q"].map(Path::new).into()
        );
    }

    #[test]
    fn retry_moves_only_skipped_rows_and_updates_totals() {
        let mut model = QueueModel::default();
        let mut skipped = result(1, FileStatus::Skipped, 100, None);
        skipped.hdr_detected = true;
        skipped.motion_detected = true;
        for result in [
            skipped,
            result(2, FileStatus::Failed, 100, None),
            result(3, FileStatus::Cancelled, 100, None),
            result(4, FileStatus::Exported, 100, Some(90)),
        ] {
            model.apply(1, BatchEvent::Finished(Box::new(result)));
        }
        assert_eq!(model.take_skipped(), [PathBuf::from("/p/1.jpg")]);
        assert!(model.take_skipped().is_empty());
        assert_eq!(model.finished(), 3);
        assert_eq!(model.summary.discovered, 3);
        assert_eq!(model.summary.processed, 3);
        assert_eq!(model.summary.skipped, 0);
        assert_eq!(model.summary.hdr_detected, 0);
        assert_eq!(model.summary.motion_detected, 0);
        assert_eq!(model.summary.failed, 1);
        assert_eq!(model.summary.cancelled, 1);
        assert_eq!(model.summary.exported, 1);
    }

    #[test]
    fn retrying_selected_rows_takes_them_out_of_the_totals() {
        let mut model = QueueModel::default();
        let mut failed = result(2, FileStatus::Failed, 100, None);
        failed.hdr_detected = true;
        for result in [
            result(1, FileStatus::Skipped, 100, None),
            failed,
            result(3, FileStatus::Cancelled, 100, None),
            result(4, FileStatus::Optimized, 100, Some(60)),
        ] {
            model.apply(1, BatchEvent::Finished(Box::new(result)));
        }
        // An optimized row is never retried, even when selected.
        let keys: HashSet<_> = [(1, 2), (1, 3), (1, 4)].into();
        assert_eq!(
            model.take_retryable(&keys),
            [PathBuf::from("/p/2.jpg"), PathBuf::from("/p/3.jpg")]
        );
        assert_eq!(model.len(), 2);
        let s = &model.summary;
        assert_eq!((s.discovered, s.processed), (2, 2));
        assert_eq!(
            (s.skipped, s.failed, s.cancelled, s.optimized),
            (1, 0, 0, 1)
        );
        assert_eq!(s.hdr_detected, 0);
        assert_eq!(s.saved_bytes, 40);
    }

    #[test]
    fn column_clicks_cycle_natural_reversed_and_added() {
        let order = SortOrder::default().click(QueueSort::Name);
        assert_eq!(order, SortOrder::new(QueueSort::Name));
        let order = order.click(QueueSort::Name);
        assert!(order.reversed);
        assert_eq!(order.click(QueueSort::Name), SortOrder::default());
        // Another column starts in its natural direction.
        assert_eq!(
            order.click(QueueSort::Size),
            SortOrder::new(QueueSort::Size)
        );
    }

    #[test]
    fn reversed_view_and_pending_order() {
        let mut m = QueueModel::default();
        for (id, original) in [(1, 10), (2, 30), (3, 20)] {
            m.apply(
                1,
                BatchEvent::Finished(Box::new(result(id, FileStatus::Skipped, original, None))),
            );
        }
        let size = SortOrder::new(QueueSort::Size);
        assert_eq!(m.view(QueueFilter::All, size, ""), [1, 2, 0]);
        let smallest_first = size.click(QueueSort::Size);
        assert_eq!(m.view(QueueFilter::All, smallest_first, ""), [0, 2, 1]);

        let paths: Vec<PathBuf> = ["/p/b.png", "/p/folder", "/p/C.jpg", "/p/a.png"]
            .map(PathBuf::from)
            .into();
        let sizes: FileSizes = paths
            .iter()
            .cloned()
            .zip([Some(5), None, Some(9), Some(7)])
            .collect();
        let sorted = |order: SortOrder| {
            let mut indices: Vec<usize> = (0..paths.len()).collect();
            order.sort_pending(&paths, &sizes, &mut indices);
            indices
        };
        assert_eq!(sorted(SortOrder::new(QueueSort::Name)), [3, 0, 2, 1]);
        assert_eq!(sorted(SortOrder::new(QueueSort::Format)), [2, 3, 0, 1]);
        assert_eq!(
            sorted(SortOrder::new(QueueSort::Name).click(QueueSort::Name)),
            [1, 2, 0, 3]
        );
        assert_eq!(sorted(size), [2, 3, 0, 1]);
        // Without results they keep the order they were added in.
        assert_eq!(sorted(SortOrder::new(QueueSort::Savings)), [0, 1, 2, 3]);
    }

    #[test]
    fn lifecycle_and_summary() {
        let mut m = QueueModel::default();
        m.apply(
            1,
            BatchEvent::Discovered {
                job_id: 1,
                path: "/p/1.jpg".into(),
                bytes: None,
            },
        );
        m.apply(
            1,
            BatchEvent::Discovered {
                job_id: 2,
                path: "/p/2.jpg".into(),
                bytes: None,
            },
        );
        m.apply(1, BatchEvent::Started { job_id: 1 });
        assert_eq!(m.rows()[0].state, RowState::Optimizing);
        m.apply(
            1,
            BatchEvent::Finished(Box::new(result(1, FileStatus::Optimized, 1000, Some(600)))),
        );
        m.apply(
            1,
            BatchEvent::Finished(Box::new(result(2, FileStatus::Skipped, 500, None))),
        );
        assert_eq!(m.finished(), 2);
        assert_eq!(m.summary.saved_bytes, 400);
        assert_eq!(m.summary.optimized, 1);
        assert_eq!(m.summary.skipped, 1);
        // A late Started never regresses a finished row.
        m.apply(1, BatchEvent::Started { job_id: 1 });
        assert_eq!(m.rows()[0].state, RowState::Done(FileStatus::Optimized));
    }

    #[test]
    fn batches_do_not_collide_and_clear_keeps_stats() {
        let mut m = QueueModel::default();
        m.apply(
            1,
            BatchEvent::Discovered {
                job_id: 1,
                path: "/a.jpg".into(),
                bytes: None,
            },
        );
        m.apply(
            2,
            BatchEvent::Discovered {
                job_id: 1,
                path: "/b.jpg".into(),
                bytes: None,
            },
        );
        assert_eq!(m.len(), 2);
        m.apply(
            1,
            BatchEvent::Finished(Box::new(result(1, FileStatus::Optimized, 10, Some(5)))),
        );
        m.clear_finished();
        assert_eq!(m.len(), 1);
        assert_eq!(m.rows()[0].key, (2, 1));
        assert_eq!(m.summary.saved_bytes, 5);
        m.apply(2, BatchEvent::Started { job_id: 1 });
        assert_eq!(m.rows()[0].state, RowState::Optimizing);
    }

    #[test]
    fn rows_record_compression_and_hdr_to_sdr() {
        use svelpix_core::optimize::{ValidationCheck, ValidationReport};
        let mut m = QueueModel::default();
        let mut sdr = result(1, FileStatus::Optimized, 100, Some(60));
        sdr.hdr_detected = true;
        sdr.quality = Some(88);
        sdr.validation = Some(ValidationReport {
            checks: vec![ValidationCheck {
                id: "hdr_discarded",
                status: CheckStatus::Passed,
                detail: None,
            }],
        });
        let mut kept = result(2, FileStatus::Optimized, 100, Some(70));
        kept.hdr_detected = true;
        kept.method = Some("lossless_transcode");
        let skipped = result(3, FileStatus::Skipped, 100, None);
        let mut converted = result(4, FileStatus::Exported, 100, Some(30));
        converted.method = Some("export");
        converted.quality = Some(100);
        converted.validation = Some(ValidationReport {
            checks: vec![ValidationCheck {
                id: "decoded_pixels_exact",
                status: CheckStatus::Passed,
                detail: None,
            }],
        });
        let mut rounded = result(5, FileStatus::Optimized, 100, Some(70));
        rounded.method = Some("lossless_reencode");
        rounded.validation = Some(ValidationReport {
            checks: vec![ValidationCheck {
                id: svelpix_core::formats::SVG_NUMBERS_ROUNDED,
                status: CheckStatus::Passed,
                detail: None,
            }],
        });
        for r in [sdr, kept, skipped, converted, rounded] {
            m.apply(1, BatchEvent::Finished(Box::new(r)));
        }
        let rows = m.rows();
        assert!(rows[0].hdr_to_sdr);
        assert_eq!(
            rows[0].compression,
            Some(Compression::Quality {
                quality: 88,
                score: None
            })
        );
        assert!(!rows[1].hdr_to_sdr && rows[1].hdr);
        assert_eq!(rows[1].compression, Some(Compression::Lossless));
        assert!(!rows[2].hdr_to_sdr && rows[2].compression.is_none());
        assert_eq!(rows[3].compression, Some(Compression::Lossless));
        assert_eq!(rows[4].compression, None);
    }

    #[test]
    fn display_name_escapes_controls() {
        assert_eq!(
            display_name(std::path::Path::new("/x/a\u{7}b.jpg")),
            "a\u{FFFD}b.jpg"
        );
    }
    #[test]
    fn format_sort_groups_by_format_then_name_with_unknown_last() {
        let mut m = QueueModel::default();
        for (id, name) in [(1, "z.png"), (2, "b.jpg"), (3, "noext"), (4, "a.png")] {
            m.apply(
                1,
                BatchEvent::Discovered {
                    job_id: id,
                    path: format!("/p/{name}").into(),
                    bytes: None,
                },
            );
        }
        // Inspection overrides the extension guess: "b.jpg" is really a PNG.
        let mut png = result(2, FileStatus::Exported, 1000, Some(400));
        png.format = ImageFormat::Png;
        png.output_format = Some(ImageFormat::Webp);
        m.apply(1, BatchEvent::Finished(Box::new(png)));
        assert_eq!(m.rows()[1].format, Some(ImageFormat::Png));
        assert_eq!(m.rows()[1].output_format, Some(ImageFormat::Webp));
        assert_eq!(m.rows()[2].format, None);
        assert_eq!(
            m.view(QueueFilter::All, SortOrder::new(QueueSort::Format), ""),
            [3, 1, 0, 2]
        );
    }

    #[test]
    fn view_filters_searches_sorts_and_remove_keeps_active_rows() {
        let mut m = QueueModel::default();
        for (id, name) in [(1, "b.jpg"), (2, "A.jpg"), (3, "c.jpg")] {
            m.apply(
                1,
                BatchEvent::Discovered {
                    job_id: id,
                    path: format!("/p/{name}").into(),
                    bytes: None,
                },
            );
        }
        m.apply(
            1,
            BatchEvent::Finished(Box::new(result(1, FileStatus::Optimized, 1000, Some(500)))),
        );
        m.apply(
            1,
            BatchEvent::Finished(Box::new(result(2, FileStatus::Failed, 3000, None))),
        );
        assert_eq!(
            m.view(QueueFilter::All, SortOrder::new(QueueSort::Name), ""),
            [1, 0, 2]
        );
        assert_eq!(
            m.view(QueueFilter::All, SortOrder::new(QueueSort::Size), ""),
            [1, 0, 2]
        );
        assert_eq!(
            m.view(QueueFilter::Optimized, SortOrder::new(QueueSort::Added), ""),
            [0]
        );
        assert_eq!(
            m.view(QueueFilter::Active, SortOrder::new(QueueSort::Added), ""),
            [2]
        );
        assert_eq!(
            m.view(QueueFilter::All, SortOrder::new(QueueSort::Added), "a.j"),
            [1]
        );
        assert!(m.rows()[1].retryable());
        let all: HashSet<_> = m.rows().iter().map(|r| r.key).collect();
        let removed = m.remove(&all);
        assert_eq!(removed.len(), 2);
        assert_eq!(m.len(), 1);
        // The index still points at the right row after removal.
        m.apply(1, BatchEvent::Started { job_id: 3 });
        assert_eq!(m.rows()[0].state, RowState::Optimizing);
    }
}
