//! Folder notifications and their batches belong to the primary desktop window.
//! Each folder has its own monitor and arrivals; their batches take turns.
//! Neither notifications nor results enter the user's worklists.

use super::*;
use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;

use svelpix_runtime::settings::WatchedFolder;
use svelpix_runtime::watch::{
    DestinationError, FolderScope, WatchOutput, WatchSession, retain_watch_inputs, watch_available,
};
use svelpix_runtime::{BackupMode, DiscoveredFile, FileResult, InPlace, JournalError, RunContext};

use crate::job::{apply_retention, recycle_backup};

// Small, so that the user's own work does not wait long.
const BATCH_SIZE: usize = 16;
const RECENT_LIMIT: usize = 40;
const RETRY_DELAY: Duration = Duration::from_secs(2);

/// Whether any batch runs: the user's, a watched one, a format comparison or
/// a restore from History, which writes too.
fn any_batch(manual: bool, watched: &Watched, comparing: bool, restoring: bool) -> bool {
    manual || watched.running() || comparing || restoring
}

/// Whether no watched batch may start now. An update holds them from the
/// download until the app quits, so arrivals stay queued.
fn watched_waits(leaving: bool, update: &updates::UpdateState, batch_busy: bool) -> bool {
    leaving || update.in_progress() || batch_busy
}

enum Event {
    Started(WatchOutput),
    Available(bool),
    Files(Vec<DiscoveredFile>),
    Problem(&'static str),
}

struct Monitor {
    stop: Arc<AtomicBool>,
    worker: std::thread::Thread,
    _events: Task<()>,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.unpark();
    }
}

struct CopyRun {
    folder: PathBuf,
    control: Arc<BatchControl>,
    files: Vec<DiscoveredFile>,
    done: usize,
    _completion: Task<()>,
}

/// What the user asked for while a watched batch was running. It goes before
/// the remaining arrivals.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Request {
    /// With the replacement choice shown when it was requested.
    Optimize {
        replace: bool,
    },
    Convert,
    Preview(Worklist),
}

impl Request {
    fn list(self) -> Worklist {
        match self {
            Self::Optimize { .. } => Worklist::Queue,
            Self::Convert => Worklist::Convert,
            Self::Preview(list) => list,
        }
    }
}

enum Report {
    ImageDone,
    Finished(Completed),
}

enum Completed {
    Results(Vec<FileResult>, Outcome),
    /// The batch died; these are the files it finished.
    Crashed(Vec<FileResult>, Outcome),
    Wait(&'static str),
}

/// One enabled folder.
struct FolderWatch {
    scope: FolderScope,
    monitor: Option<Monitor>,
    /// Set once the monitor runs.
    output: Option<WatchOutput>,
    available: Option<bool>,
    pending: BTreeMap<PathBuf, DiscoveredFile>,
    retry: Option<Task<()>>,
    problem: Option<&'static str>,
    wait: Option<&'static str>,
}

impl FolderWatch {
    fn new(scope: FolderScope) -> Self {
        Self {
            scope,
            monitor: None,
            output: None,
            available: None,
            pending: BTreeMap::new(),
            retry: None,
            problem: None,
            wait: None,
        }
    }

    /// Add arrivals without replacing later news about the same file.
    fn put_back(&mut self, files: Vec<DiscoveredFile>) {
        for file in files {
            self.pending.entry(file.path.clone()).or_insert(file);
        }
    }

    /// Why this folder needs attention, if it does.
    fn trouble(&self) -> Option<&'static str> {
        self.problem
            .or(self.wait.filter(|key| *key != "watch-waiting"))
            .or((self.available == Some(false)).then_some("watch-folder-unavailable"))
    }
}

#[derive(Default)]
pub(super) struct Watched {
    /// The settings in use.
    options: Vec<WatchedFolder>,
    folders: Vec<FolderWatch>,
    active: Option<CopyRun>,
    /// The folder of the last batch: the others go first.
    last: Option<PathBuf>,
    next: Option<Request>,
    paused: bool,
    completed: u64,
    recent: VecDeque<QueueRow>,
    /// The folder the open question is about.
    removing: Option<PathBuf>,
}

impl Watched {
    pub(super) fn running(&self) -> bool {
        self.active.is_some()
    }

    /// Whether folders are being watched or paused; `None` when none is on.
    pub(super) fn watching(&self) -> Option<bool> {
        (!self.folders.is_empty()).then_some(!self.paused)
    }

    pub(super) fn removing(&self) -> Option<&Path> {
        self.removing.as_deref()
    }

    pub(super) fn finish_current_batch(&self) {
        // Let this batch finish. Watching itself stays paused.
        if let Some(run) = &self.active {
            run.control.pause.store(false, Ordering::Relaxed);
        }
    }

    /// The batch in progress, with the numbers shown for it.
    #[cfg(windows)]
    pub(super) fn taskbar_work(&self) -> Option<crate::taskbar::Work> {
        let run = self.active.as_ref()?;
        Some(if run.control.cancel.load(Ordering::Relaxed) {
            crate::taskbar::Work::Stopped
        } else {
            crate::taskbar::Work::Running(crate::taskbar::Job {
                kind: crate::taskbar::Kind::Watched,
                // One id for batch after batch: a large folder runs in small
                // ones, and a question about stopping must not close with each.
                id: 0,
                done: run.done as u64,
                total: run.files.len() as u64,
                paused: Some(self.paused),
            })
        })
    }

    pub(super) fn stop(&mut self) {
        self.folders.clear();
        self.cancel_batch();
    }

    pub(super) fn cancel_batch(&self) {
        if let Some(run) = &self.active {
            run.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn folder_mut(&mut self, path: &Path) -> Option<&mut FolderWatch> {
        self.folders.iter_mut().find(|f| f.scope.path() == path)
    }

    /// Use new settings. Folders whose images stay the same keep running and
    /// use other changes from their next batch on. The rest are returned to
    /// be started, with the arrivals they had.
    fn apply(&mut self, options: Vec<WatchedFolder>) -> Vec<FolderWatch> {
        let mut old = std::mem::take(&mut self.folders);
        let mut started = Vec::new();
        for folder in options.iter().filter(|folder| folder.enabled) {
            let Some(scope) = FolderScope::new(&options, &folder.path).map(FolderScope::related)
            else {
                continue;
            };
            let known = old.iter().position(|f| f.scope.path() == scope.path());
            match known.map(|at| old.swap_remove(at)) {
                Some(same) if same.scope == scope && same.monitor.is_some() => {
                    self.folders.push(same);
                }
                Some(changed) => started.push(FolderWatch {
                    pending: changed.pending,
                    ..FolderWatch::new(scope)
                }),
                None => started.push(FolderWatch::new(scope)),
            }
        }
        if let Some(run) = &self.active
            && self.folders.iter().all(|f| f.scope.path() != run.folder)
        {
            self.cancel_batch();
            if let Some(folder) = started.iter_mut().find(|f| f.scope.path() == run.folder) {
                folder.put_back(run.files.clone());
            }
        }
        if !options.iter().any(|folder| folder.enabled) {
            self.paused = false;
        }
        self.options = options;
        started
    }

    /// The next batch: the folder with its output, and the files.
    fn take_ready(&mut self, busy: bool) -> Option<(PathBuf, WatchOutput, Vec<DiscoveredFile>)> {
        if busy || self.paused {
            return None;
        }
        let after = self
            .last
            .as_ref()
            .and_then(|last| self.folders.iter().position(|f| f.scope.path() == last))
            .map_or(0, |at| at + 1);
        let count = self.folders.len();
        let at = (0..count).map(|i| (after + i) % count).find(|&i| {
            let folder = &self.folders[i];
            folder.output.is_some() && folder.retry.is_none() && !folder.pending.is_empty()
        })?;
        let folder = &mut self.folders[at];
        let output = folder.output.clone()?;
        let files = std::iter::from_fn(|| folder.pending.pop_first().map(|(_, file)| file))
            .take(BATCH_SIZE)
            .collect();
        let path = folder.scope.path().to_path_buf();
        self.last = Some(path.clone());
        Some((path, output, files))
    }

    fn trouble(&self) -> Option<&'static str> {
        self.folders.iter().find_map(FolderWatch::trouble)
    }

    fn status(&self) -> &'static str {
        if self.options.is_empty() {
            return "watch-folders-required";
        }
        if self.folders.is_empty() {
            return "watch-off";
        }
        if self.paused {
            return "watch-paused";
        }
        if self.running() {
            return "status-optimizing";
        }
        if let Some(trouble) = self.trouble() {
            return trouble;
        }
        if self.folders.iter().any(|f| !f.pending.is_empty()) {
            return "watch-waiting";
        }
        if self.folders.iter().any(|f| f.available.is_none()) {
            return "watch-starting";
        }
        "watch-active"
    }
}

/// The `files` of a batch that have no result.
fn unfinished(files: Vec<DiscoveredFile>, results: &[FileResult]) -> Vec<DiscoveredFile> {
    files
        .into_iter()
        .filter(|file| results.iter().all(|r| r.source_path != file.path))
        .collect()
}

fn destination_key(error: DestinationError) -> &'static str {
    match error {
        DestinationError::Missing => "watch-output-required",
        DestinationError::Unavailable => "watch-output-unavailable",
        DestinationError::ContainsSource => "watch-output-contains-source",
    }
}

fn monitor(scope: &FolderScope, stop: &AtomicBool, events: &async_channel::Sender<Event>) {
    let mut reported = false;
    let (output, config) = loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match scope.config() {
            Ok(config) => break config,
            Err(DestinationError::Unavailable) => {
                if !reported {
                    let _ = events.try_send(Event::Problem("watch-output-unavailable"));
                    reported = true;
                }
                std::thread::park_timeout(RETRY_DELAY);
            }
            Err(error) => {
                let _ = events.try_send(Event::Problem(destination_key(error)));
                return;
            }
        }
    };
    let _ = events.try_send(Event::Started(output));
    if let Err(error) = watch_available(
        &config,
        stop,
        |states| {
            let _ = events.try_send(Event::Available(!states.contains(&false)));
        },
        |files| {
            let _ = events.try_send(Event::Files(files));
        },
    ) {
        log::warn!("folder monitoring: {error}");
        let _ = events.try_send(Event::Problem("watch-start-failed"));
    }
}

/// Run on a worker. The Explorer lock is kept until the history transaction
/// finishes, so the next batch can see every completed result.
fn optimize(
    settings: &Settings,
    store: Option<SettingsStore>,
    folder: &Path,
    output: WatchOutput,
    files: Vec<DiscoveredFile>,
    control: &BatchControl,
    image_done: &(dyn Fn() + Sync),
) -> Completed {
    #[cfg(windows)]
    let _turn = {
        match crate::explorer_job::try_job_turn() {
            Ok(Some(file)) => file,
            Ok(None) => {
                return Completed::Wait("watch-waiting");
            }
            Err(error) => {
                log::warn!("waiting to optimize watched files: {error}");
                return Completed::Wait("watch-start-failed");
            }
        }
    };
    if control.cancel.load(Ordering::Relaxed) {
        return Completed::Results(Vec::new(), Outcome::default());
    }
    let folders = &settings.watched_folders;
    let (Some(options), Some(scope)) = (
        folders.iter().find(|options| options.path == folder),
        FolderScope::new(folders, folder),
    ) else {
        return Completed::Results(Vec::new(), Outcome::default());
    };
    if !settings.watched_has_formats(options) {
        return Completed::Results(Vec::new(), Outcome::default());
    }
    let (current, config) = match scope.config() {
        Ok(current) => current,
        Err(error) => return Completed::Wait(destination_key(error)),
    };
    // Keep using the exact directory the monitor excluded for this session.
    if current != output {
        return Completed::Wait("watch-output-changed");
    }
    let mut request = match settings.watched_request(options, output) {
        Ok(request) => request,
        Err(error) => return Completed::Wait(request_error_key(error, false)),
    };
    request.files = files;
    let mut in_place = None;
    if options.replace_originals {
        let Some(store) = &store else {
            return Completed::Wait("replace-store-required");
        };
        match InPlace::with_backups(store) {
            Ok(mut opened) => {
                opened.backup_dir = settings.watched_backup_directory(options, Some(store));
                let opened = Arc::new(opened);
                request.in_place = Some(Arc::clone(&opened));
                in_place = Some(opened);
            }
            // Another process is replacing originals right now.
            Err(JournalError::Busy) => return Completed::Wait("watch-waiting"),
            Err(error) => {
                log::warn!("replacing watched files: {error}");
                return Completed::Wait("watch-replace-unavailable");
            }
        }
    }
    retain_watch_inputs(&mut request, &config);
    let mut outcome = Outcome::default();
    let mut history = store
        .filter(|_| settings.history.enabled)
        .and_then(|store| match History::open(&store.history_path()) {
            Ok(history) => Some(history),
            Err(error) => {
                outcome.history_error = Some(error.to_string());
                None
            }
        });
    let context = RunContext {
        interface: "desktop",
        profile: request.policy.profile,
        privacy_mode: settings.history.privacy_mode,
    };
    let reoptimize = request.policy.reoptimize_copies;
    let mut session = match &in_place {
        Some(in_place) => {
            match WatchSession::replacing(history.as_ref(), &in_place.journal, reoptimize, folder) {
                Ok(session) => session,
                Err(error) => {
                    log::warn!("replacing watched files: {error}");
                    return Completed::Wait("watch-replace-unavailable");
                }
            }
        }
        None => WatchSession::from_history(history.as_ref(), reoptimize, Some(folder)),
    };
    // An unticked format is none of this folder's business.
    session = session.ignoring_disabled_formats();
    let (mut results, crashed) = run_session(&mut session, request, control, image_done);
    if let Some(in_place) = &in_place {
        if options.backup_mode == BackupMode::Trash {
            for result in &mut results {
                if let Some(path) = recycle_backup(in_place, result) {
                    outcome.recycle_failed = Some(path);
                }
            }
        }
        apply_retention(in_place, settings.backup_retention_days);
    }
    if let Some(history) = &mut history
        && let Err(error) = WatchSession::record(
            history,
            &context,
            &results,
            Some(settings.history.retention_days),
        )
    {
        outcome.history_error = Some(error.to_string());
    }
    if crashed {
        Completed::Crashed(results, outcome)
    } else {
        Completed::Results(results, outcome)
    }
}

/// Run a batch of arrivals. The flag says that it panicked; the results are
/// then the files finished until there, which still have to be recorded.
fn run_session(
    session: &mut WatchSession,
    request: BatchRequest,
    control: &BatchControl,
    image_done: &(dyn Fn() + Sync),
) -> (Vec<FileResult>, bool) {
    let finished = Mutex::new(Vec::new());
    let ran = catch_unwind(AssertUnwindSafe(|| {
        session.run(request, control, &|result| {
            if let Ok(mut finished) = finished.lock() {
                finished.push(result.clone());
            }
            image_done();
        })
    }));
    match ran {
        Ok(results) => (results, false),
        Err(_) => (finished.into_inner().unwrap_or_default(), true),
    }
}

impl SvelpixApp {
    pub(super) fn batch_busy(&self) -> bool {
        any_batch(
            self.running.is_some(),
            &self.watched,
            self.format_comparison.busy(),
            self.history_restore.writing(),
        )
    }

    /// Whether the start and preview buttons can be used: a watched batch
    /// only delays one request.
    pub(super) fn can_request(&self) -> bool {
        self.running.is_none() && self.watched.next.is_none()
    }

    /// Start what the user asked for, after the current watched batch if one
    /// is running.
    pub(super) fn request(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.closing || self.close_dialog {
            return;
        }
        if self.updates.installing() {
            self.notice = Some(self.t_args(
                "update-installing",
                &[("app", Arg::from(identity().display_name.as_str()))],
            ));
            cx.notify();
            return;
        }
        if self.watched.running() || self.format_comparison.busy() || self.history_restore.writing()
        {
            if self.can_request() && !self.files(request.list()).1.is_empty() {
                self.watched.next = Some(request);
                self.watched.finish_current_batch();
                cx.notify();
            }
            return;
        }
        match request {
            Request::Optimize { replace } if replace == self.settings.replace_originals => {
                self.start_batch(cx);
            }
            // Never replace originals on a request made for copies.
            Request::Optimize { .. } => {}
            Request::Convert => self.start_conversion(cx),
            Request::Preview(list) => self.preview_savings(list, cx),
        }
    }

    /// The label of a start or preview button, or that it waits its turn.
    pub(super) fn request_label(&self, request: Request, label: SharedString) -> SharedString {
        match self.watched.next {
            Some(next)
                if next.list() == request.list()
                    && matches!(next, Request::Preview(_))
                        == matches!(request, Request::Preview(_)) =>
            {
                self.t("watch-waiting")
            }
            _ => label,
        }
    }

    pub(super) fn request_optimize(&mut self, cx: &mut Context<Self>) {
        let replace = self.settings.replace_originals;
        self.request(Request::Optimize { replace }, cx);
    }

    pub(super) fn sync_watched(&mut self, cx: &mut Context<Self>) {
        if self.settings.watched_folders != self.watched.options {
            self.restart_watched(cx);
        }
    }

    fn restart_watched(&mut self, cx: &mut Context<Self>) {
        let options = self.settings.watched_folders.clone();
        for mut folder in self.watched.apply(options) {
            let stop = Arc::new(AtomicBool::new(false));
            let (sender, receiver) = async_channel::unbounded();
            let flag = Arc::clone(&stop);
            let scope = folder.scope.clone();
            let worker = std::thread::Builder::new()
                .name("svelpix-watch".into())
                .spawn(move || monitor(&scope, &flag, &sender));
            match worker {
                Ok(worker) => {
                    let path = folder.scope.path().to_path_buf();
                    let events = cx.spawn(async move |this, cx| {
                        while let Ok(event) = receiver.recv().await {
                            if this
                                .update(cx, |this, cx| this.watched_event(&path, event, cx))
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                    folder.monitor = Some(Monitor {
                        stop,
                        worker: worker.thread().clone(),
                        _events: events,
                    });
                }
                Err(error) => {
                    log::warn!("starting folder monitoring: {error}");
                    folder.problem = Some("watch-start-failed");
                }
            }
            self.watched.folders.push(folder);
        }
    }

    fn watched_event(&mut self, path: &Path, event: Event, cx: &mut Context<Self>) {
        let Some(folder) = self.watched.folder_mut(path) else {
            return;
        };
        match event {
            Event::Started(output) => {
                folder.output = Some(output);
                folder.problem = None;
            }
            Event::Available(available) => folder.available = Some(available),
            Event::Files(files) => folder
                .pending
                .extend(files.into_iter().map(|file| (file.path.clone(), file))),
            Event::Problem(key) => folder.problem = Some(key),
        }
        self.start_watched(cx);
        cx.notify();
    }

    pub(super) fn start_watched(&mut self, cx: &mut Context<Self>) {
        let leaving = self.closing || self.close_dialog;
        let busy = watched_waits(leaving, &self.updates.state, self.batch_busy());
        let Some((path, output, files)) = self.watched.take_ready(busy) else {
            return;
        };
        if let Some(folder) = self.watched.folder_mut(&path) {
            folder.wait = None;
        }
        let settings = self.settings.clone();
        let store = self.store.clone();
        let control = Arc::new(BatchControl::default());
        let worker_control = Arc::clone(&control);
        // Only one batch of arrivals is leased to the worker. Further arrivals
        // remain queued and can replace a pending path with its latest event.
        let worker_files = files.clone();
        let worker_path = path.clone();
        let (sender, receiver) = async_channel::unbounded();
        if let Err(error) = std::thread::Builder::new()
            .name("svelpix-watch-batch".into())
            .spawn(move || {
                let result = optimize(
                    &settings,
                    store,
                    &worker_path,
                    output,
                    worker_files,
                    &worker_control,
                    &|| {
                        let _ = sender.try_send(Report::ImageDone);
                    },
                );
                let _ = sender.try_send(Report::Finished(result));
            })
        {
            log::warn!("starting watched batch: {error}");
            self.defer_watched(path, files, "watch-start-failed", cx);
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            let result = loop {
                match receiver.recv().await {
                    Ok(Report::ImageDone) => {
                        let _ = this.update(cx, |this, cx| {
                            if let Some(run) = &mut this.watched.active {
                                run.done += 1;
                                cx.notify();
                            }
                        });
                    }
                    Ok(Report::Finished(result)) => break result,
                    // The thread is gone without an answer.
                    Err(_) => break Completed::Crashed(Vec::new(), Outcome::default()),
                }
            };
            let _ = this.update(cx, |this, cx| this.watched_finished(result, cx));
        });
        self.watched.active = Some(CopyRun {
            folder: path,
            control,
            files,
            done: 0,
            _completion: task,
        });
    }

    fn defer_watched(
        &mut self,
        path: PathBuf,
        files: Vec<DiscoveredFile>,
        key: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.watched.folder_mut(&path) else {
            return;
        };
        folder.put_back(files);
        folder.wait = Some(key);
        folder.retry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RETRY_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(folder) = this.watched.folder_mut(&path) {
                    folder.retry = None;
                }
                this.start_watched(cx);
                cx.notify();
            });
        }));
    }

    fn watched_finished(&mut self, completion: Completed, cx: &mut Context<Self>) {
        let Some(run) = self.watched.active.take() else {
            return;
        };
        let crashed = matches!(completion, Completed::Crashed(..));
        match completion {
            Completed::Results(results, outcome) | Completed::Crashed(results, outcome) => {
                // Unless it was being cancelled anyway, what a dead batch did
                // not finish waits again, and watching pauses so that the
                // same crash does not repeat on its own.
                if crashed && !run.control.cancel.load(Ordering::Relaxed) {
                    let unfinished = unfinished(run.files, &results);
                    if let Some(folder) = self.watched.folder_mut(&run.folder) {
                        folder.put_back(unfinished);
                    }
                    self.watched.paused = true;
                }
                self.batch_no += 1;
                let mut model = QueueModel::default();
                for result in results {
                    self.watched.completed += 1;
                    model.apply(self.batch_no, BatchEvent::Finished(Box::new(result)));
                }
                for row in model.rows() {
                    self.watched.recent.push_front(row.clone());
                }
                self.watched.recent.truncate(RECENT_LIMIT);
                #[cfg(windows)]
                if crashed {
                    self.taskbar.controls.forget();
                } else {
                    self.taskbar.controls.state.failed(model.summary.failed);
                }
                if !model.is_empty() && matches!(self.page, Page::History | Page::Statistics) {
                    self.refresh_history_stats(cx);
                }
                if let Some(error) = outcome.history_error {
                    self.notice = Some(
                        self.t_args("notice-history-unavailable", &[("error", Arg::from(error))]),
                    );
                }
                if let Some(path) = outcome.recycle_failed {
                    self.notice = Some(self.t_args(
                        "backup-trash-error",
                        &[("path", Arg::from(path.display().to_string()))],
                    ));
                }
                if crashed {
                    self.notice = Some(self.t("notice-watch-crashed"));
                }
            }
            Completed::Wait(key) if !run.control.cancel.load(Ordering::Relaxed) => {
                self.defer_watched(run.folder, run.files, key, cx);
            }
            Completed::Wait(_) => {}
        }
        self.start_format_comparison(cx);
        self.resume_waiting_work(true, cx);
        cx.notify();
    }

    pub(super) fn resume_waiting_work(&mut self, auto_optimize: bool, cx: &mut Context<Self>) {
        if self.closing || self.close_dialog || self.batch_busy() {
            return;
        }
        if let Some(request) = self.watched.next.take() {
            self.request(request, cx);
        }
        if auto_optimize && self.auto_optimize() && !self.hold_queue {
            self.start_batch(cx);
        }
        self.start_watched(cx);
    }

    pub(super) fn change_watched(&mut self, cx: &mut Context<Self>) {
        self.save();
        self.restart_watched(cx);
        self.start_watched(cx);
        cx.notify();
    }

    fn add_watch_folder(&mut self, window: &Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t("action-add-folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = rx.await;
            let _ = this.update_in(cx, |this, window, cx| match picked {
                Ok(Ok(Some(mut paths))) => {
                    // The user may have moved on while the dialog was open.
                    if this.page == Page::Settings
                        && this.editor.is_none()
                        && let Some(path) = paths.pop()
                    {
                        this.edit_folder(path, window, cx);
                    }
                }
                Ok(Err(_)) => {
                    this.notice = Some(this.t("notice-dialog-failed"));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    /// Enter while the question is open. Returns whether it was open.
    pub(super) fn confirm_remove_folder(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.watched.removing.take() else {
            return false;
        };
        let folders = &mut self.settings.watched_folders;
        folders.retain(|folder| folder.path != path);
        self.change_watched(cx);
        true
    }

    /// Esc or Cancel. Returns whether the question was open.
    pub(super) fn dismiss_remove_folder(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.watched.removing.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    pub(super) fn render_remove_folder(
        &self,
        path: &Path,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        Self::render_alert(
            "remove-folder",
            self.t("watch-remove-title"),
            self.t_args(
                "watch-remove-note",
                &[("path", Arg::from(path.display().to_string()))],
            ),
            [
                Button::new("remove-folder-remove")
                    .small()
                    .danger()
                    .label(self.t("action-remove"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_remove_folder(cx);
                    })),
                Button::new("remove-folder-cancel")
                    .small()
                    .label(self.t("action-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_remove_folder(cx);
                    })),
            ],
            cx,
        )
    }

    pub(super) fn toggle_watched_pause(&mut self, cx: &mut Context<Self>) {
        self.watched.paused = !self.watched.paused;
        // Resuming answers the message that a dead batch left.
        if !self.watched.paused && self.notice == Some(self.t("notice-watch-crashed")) {
            self.notice = None;
        }
        if let Some(run) = &self.watched.active {
            run.control
                .pause
                .store(self.watched.paused, Ordering::Relaxed);
        }
        self.start_watched(cx);
        cx.notify();
    }

    /// Title bar button while any folder is watched: the state is in its
    /// tooltip, and the warning color shows that a folder needs attention.
    pub(super) fn render_watch_indicator(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.watched.folders.is_empty() {
            return None;
        }
        let trouble = self.watched.trouble();
        let status = trouble.unwrap_or(self.watched.status());
        let label = self.t_args(
            "watch-indicator",
            &[
                ("state", Arg::from(self.t(status).to_string())),
                ("count", Arg::from(self.watched.completed)),
            ],
        );
        let icon = Icon::new(Symbol::FolderSync);
        Some(
            Button::new("watched-indicator")
                .ghost()
                .disabled(self.editor.is_some() || self.format_comparison.visible())
                .icon(if trouble.is_some() {
                    icon.text_color(cx.theme().warning)
                } else {
                    icon
                })
                .accessibility_label(label.clone())
                .tooltip(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_settings_group(settings::Group::Watched, cx);
                })),
        )
    }

    /// Opens a folder in the file manager, or says that it is unavailable.
    fn open_watched(&mut self, path: &Path, unavailable: &str, cx: &mut Context<Self>) {
        if path.is_dir() {
            cx.open_with_system(path);
        } else {
            self.notice = Some(format!("{}: {}", path.display(), self.t(unavailable)).into());
            cx.notify();
        }
    }

    /// One watched folder: what it does, then its switch and buttons to open
    /// it, open its output (unless it replaces originals), edit it and remove it.
    fn render_watched_folder(&self, folder: &WatchedFolder, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let label = folder.path.display().to_string();
        let named = |key| self.t_args(key, &[("path", Arg::from(label.clone()))]);
        let id = |action| SharedString::from(format!("watch-{action}-{label}"));
        let (toggled, edited, removed) = (
            folder.path.clone(),
            folder.path.clone(),
            folder.path.clone(),
        );
        let output = folder.output_dir.as_ref().map_or_else(
            || self.t("label-output-not-set").to_string(),
            |path| path.display().to_string(),
        );
        let replace = folder.replace_originals;
        let target = if replace {
            let backup = self.t(backups::label(folder.backup_mode));
            format!("{} · {backup}", self.t("replace-originals"))
        } else {
            output.clone()
        };
        let profile = convert::profile_label(&self.l10n, &folder.profile);
        let watch = self
            .watched
            .folders
            .iter()
            .find(|watch| watch.scope.path() == folder.path);
        let trouble = watch.and_then(FolderWatch::trouble);
        let (edit, remove) = (named("watch-edit-path"), named("watch-remove-path"));
        let open = named("watch-open-path");
        let open_output = self.t_args("watch-open-output", &[("path", Arg::from(output.clone()))]);
        let (source, copies) = (folder.path.clone(), folder.output_dir.clone());
        h_flex()
            .gap_2()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .child(
                        div()
                            .when(!folder.enabled, |text| {
                                text.text_color(theme.muted_foreground)
                            })
                            .child(label.clone()),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("{profile} → {target}")),
                    )
                    .when_some(trouble, |text, key| {
                        text.child(div().text_color(theme.warning).child(self.t(key)))
                    }),
            )
            .child(
                Switch::new(id("enable"))
                    .checked(folder.enabled)
                    .accessibility_label(named("watch-enable-path"))
                    .on_change(cx.listener(move |this, on: &bool, _, cx| {
                        for folder in &mut this.settings.watched_folders {
                            if folder.path == toggled {
                                folder.enabled = *on;
                            }
                        }
                        this.change_watched(cx);
                    })),
            )
            .child(
                Button::new(id("open"))
                    .small()
                    .ghost()
                    .icon(Icon::new(IconName::FolderOpen))
                    .accessibility_label(open.clone())
                    .tooltip(open)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_watched(&source, "watch-folder-unavailable", cx);
                    })),
            )
            .when(!replace, |row| {
                row.child(
                    Button::new(id("open-output"))
                        .small()
                        .ghost()
                        .icon(Icon::new(Symbol::FolderOutput))
                        .disabled(copies.is_none())
                        .accessibility_label(open_output.clone())
                        .tooltip(open_output)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(path) = &copies {
                                this.open_watched(path, "watch-output-unavailable", cx);
                            }
                        })),
                )
            })
            .child(
                Button::new(id("edit"))
                    .small()
                    .ghost()
                    .icon(Icon::new(Symbol::Pencil))
                    .accessibility_label(edit.clone())
                    .tooltip(edit)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_folder(edited.clone(), window, cx);
                    })),
            )
            .child(
                Button::new(id("remove"))
                    .small()
                    .ghost()
                    .icon(Icon::new(Symbol::Trash))
                    .accessibility_label(remove.clone())
                    .tooltip(remove)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.watched.removing = Some(removed.clone());
                        // Enter answers the question, not this button again.
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    })),
            )
    }

    /// What watching does now, with the progress of a batch and its controls.
    fn render_watch_status(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let watched = &self.watched;
        let paused = watched.paused;
        let (icon, color) = if watched.folders.is_empty() {
            (Icon::new(Symbol::FolderSync), theme.muted_foreground)
        } else if paused {
            (Icon::new(IconName::Pause), theme.warning)
        } else if watched.running() {
            (Icon::new(Symbol::RefreshCw), theme.primary)
        } else if watched.trouble().is_some() {
            (Icon::new(IconName::TriangleAlert), theme.warning)
        } else {
            (Icon::new(Symbol::FolderSync), theme.success)
        };
        let waiting: usize = watched.folders.iter().map(|f| f.pending.len()).sum();
        let details = watched
            .active
            .as_ref()
            .map(|run| {
                self.t_args(
                    "queue-progress",
                    &[
                        ("done", Arg::from(run.done)),
                        ("total", Arg::from(run.files.len())),
                    ],
                )
            })
            .into_iter()
            .chain(
                (waiting > 0)
                    .then(|| self.t_args("queue-pending", &[("count", Arg::from(waiting))])),
            )
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" · ");
        v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                h_flex()
                    .gap_3()
                    .flex_wrap()
                    .child(icon.text_color(color))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(rems(10.))
                            .child(
                                div()
                                    .id("watch-status")
                                    .role(Role::Status)
                                    .aria_label(self.t(watched.status()))
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.t(watched.status())),
                            )
                            .when(!details.is_empty(), |text| {
                                text.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(details),
                                )
                            }),
                    )
                    .when(!watched.folders.is_empty(), |row| {
                        row.child(
                            Button::new("watch-pause")
                                .small()
                                .map(|button| {
                                    if paused {
                                        button.primary().icon(IconName::Play)
                                    } else {
                                        button.outline().icon(IconName::Pause)
                                    }
                                })
                                .label(self.t(if paused {
                                    "action-resume"
                                } else {
                                    "action-pause"
                                }))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.toggle_watched_pause(cx)),
                                ),
                        )
                    })
                    .when_some(watched.active.as_ref(), |row, run| {
                        row.child(
                            Button::new("watch-cancel")
                                .small()
                                .outline()
                                .icon(IconName::Close)
                                .label(self.t("watch-cancel-batch"))
                                // Stopping the running images takes a moment.
                                .disabled(run.control.cancel.load(Ordering::Relaxed))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.watched.cancel_batch();
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when_some(watched.active.as_ref(), |panel, run| {
                let total = run.files.len().max(1);
                panel.child(track(
                    run.done as f32 / total as f32,
                    if paused { theme.warning } else { theme.chart_1 },
                    theme.muted,
                ))
            })
    }

    pub(super) fn render_watched_settings(
        &self,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let folders = &self.settings.watched_folders;
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .child(
                self.section(
                    self.t("settings-section-watched"),
                    Icon::new(IconName::FolderOpen),
                    compact,
                    cx,
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(self.t("watch-description")),
                )
                .child(self.render_watch_status(cx))
                .child(
                    h_flex()
                        .justify_between()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.t("watch-source-folders")),
                        )
                        .child(
                            Button::new("watch-add")
                                .small()
                                .outline()
                                .label(self.t("action-add-folder"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_watch_folder(window, cx);
                                })),
                        ),
                )
                .children(
                    folders
                        .iter()
                        .map(|folder| self.render_watched_folder(folder, cx)),
                ),
            )
            .child(
                self.section(
                    self.t("watch-recent"),
                    Icon::new(IconName::Calendar),
                    compact,
                    cx,
                )
                .when(self.watched.recent.is_empty(), |section| {
                    section.child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(self.t("watch-no-results")),
                    )
                })
                .children(self.watched.recent.iter().map(|row| {
                    let (status, color) = self.row_status(row, Worklist::Queue, cx);
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .text_sm()
                        .child(div().min_w_0().flex_1().child(row.name.clone()))
                        .child(div().text_color(color).child(status))
                })),
            )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::updates::{Next, UpdateState, after_download, tests::found};
    use super::*;

    fn file(path: &str, relative: &str) -> DiscoveredFile {
        DiscoveredFile {
            path: path.into(),
            relative: relative.into(),
        }
    }

    fn arrive(watched: &mut Watched, folder: &str, files: &[DiscoveredFile]) {
        let folder = watched.folder_mut(Path::new(folder)).expect("folder");
        folder.output = Some(WatchOutput::Folder("copies".into()));
        for file in files {
            folder.pending.insert(file.path.clone(), file.clone());
        }
    }

    fn names(batch: Option<(PathBuf, WatchOutput, Vec<DiscoveredFile>)>) -> (String, Vec<String>) {
        let (folder, _, files) = batch.expect("batch");
        let text = |path: &Path| path.to_string_lossy().into_owned();
        (
            text(&folder),
            files.iter().map(|file| text(&file.relative)).collect(),
        )
    }

    fn watching(folders: &[&str]) -> Watched {
        let settings = Settings::default();
        let mut watched = Watched::default();
        let options = folders
            .iter()
            .map(|path| settings.watched_folder((*path).into()));
        let started = watched.apply(options.collect());
        watched.folders = started;
        watched
    }

    #[test]
    fn a_watched_batch_that_panics_keeps_what_it_finished_and_the_next_one_runs() {
        let dir = tempfile::tempdir().expect("tmp");
        let source = dir.path().join("in");
        std::fs::create_dir_all(&source).expect("source folder");
        let files: Vec<_> = ["a.png", "b.png", "c.png"]
            .into_iter()
            .map(|name| {
                let image = image::RgbImage::from_pixel(64, 64, image::Rgb([9, 9, 9]));
                image.save(source.join(name)).expect("fixture");
                DiscoveredFile {
                    path: source.join(name),
                    relative: name.into(),
                }
            })
            .collect();
        let settings = Settings {
            output_dir: Some(dir.path().join("out")),
            max_workers: 1,
            ..Settings::default()
        };
        let request = || {
            let mut request = settings
                .optimize_request(Vec::new(), settings.selected_profile())
                .expect("request");
            request.files = files.clone();
            request
        };
        let mut session = WatchSession::from_history(None, false, None);

        // The first finished image takes the whole batch down.
        let (results, crashed) =
            run_session(&mut session, request(), &BatchControl::default(), &|| {
                std::panic::resume_unwind(Box::new("a job panics"));
            });
        assert!(crashed);
        assert_eq!(results.len(), 1);
        assert_eq!(unfinished(files.clone(), &results).len(), 2);

        let (results, crashed) =
            run_session(&mut session, request(), &BatchControl::default(), &|| {});
        assert!(!crashed);
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn arrivals_wait_during_a_busy_run_and_keep_the_latest_path() {
        let mut watched = watching(&["in"]);
        arrive(&mut watched, "in", &[file("a.jpg", "earlier/a.jpg")]);
        assert!(watched.take_ready(true).is_none());
        let later = [file("a.jpg", "new/a.jpg"), file("b.jpg", "new/b.jpg")];
        arrive(&mut watched, "in", &later);
        assert!(watched.take_ready(true).is_none());
        let (_, files) = names(watched.take_ready(false));
        assert_eq!(files, ["new/a.jpg", "new/b.jpg"]);
        assert!(watched.take_ready(false).is_none());
    }

    fn run_batch(watched: &mut Watched) {
        let (folder, _, files) = watched.take_ready(false).expect("batch");
        watched.active = Some(CopyRun {
            folder,
            control: Arc::default(),
            files,
            done: 0,
            _completion: Task::ready(()),
        });
    }

    /// Arrivals during a restore from History stay queued and run after it.
    #[test]
    fn watched_arrivals_wait_for_a_restore() {
        let mut watched = watching(&["in"]);
        arrive(&mut watched, "in", &[file("a.jpg", "a.jpg")]);
        let waits = |watched: &Watched, restoring| {
            let busy = any_batch(false, watched, false, restoring);
            watched_waits(false, &UpdateState::Idle, busy)
        };
        assert!(watched.take_ready(waits(&watched, true)).is_none());
        let (_, files) = names(watched.take_ready(waits(&watched, false)));
        assert_eq!(files, ["a.jpg"]);
    }

    #[test]
    fn an_update_is_not_installed_over_a_manual_or_watched_batch() {
        let mut watched = watching(&["in"]);
        assert!(!any_batch(false, &watched, false, false));
        assert!(any_batch(true, &watched, false, false));
        arrive(&mut watched, "in", &[file("a.jpg", "a.jpg")]);
        run_batch(&mut watched);
        assert!(any_batch(false, &watched, false, false));
        for busy in [
            any_batch(true, &Watched::default(), false, false),
            watched.running(),
        ] {
            assert_eq!(after_download(false, busy), Next::Refuse);
        }
        assert_eq!(after_download(false, false), Next::Install);
        assert_eq!(after_download(true, false), Next::Drop);
    }

    #[test]
    fn arrivals_are_held_during_an_update_and_resume_when_it_does_not_finish() {
        let mut watched = watching(&["in"]);
        arrive(&mut watched, "in", &[file("a.jpg", "a.jpg")]);
        for update in [
            UpdateState::Downloading {
                found: found(),
                done: 0,
                total: 1,
            },
            UpdateState::Installing(found()),
        ] {
            assert!(
                watched
                    .take_ready(watched_waits(false, &update, false))
                    .is_none()
            );
        }
        arrive(&mut watched, "in", &[file("b.jpg", "b.jpg")]);
        // A cancelled download is offered again; a failure says why.
        let cancelled = UpdateState::Available(found());
        let failed = UpdateState::Failed {
            message: "failed".into(),
            found: Some(found()),
        };
        assert!(!watched_waits(false, &cancelled, false));
        let (_, files) = names(watched.take_ready(watched_waits(false, &failed, false)));
        assert_eq!(files, ["a.jpg", "b.jpg"]);
    }

    #[test]
    fn folders_take_turns_and_one_with_a_problem_does_not_hold_the_others() {
        let mut watched = watching(&["one", "two"]);
        let many: Vec<_> = (0..BATCH_SIZE + 1)
            .map(|n| file(&format!("{n}.jpg"), "one"))
            .collect();
        arrive(&mut watched, "one", &many);
        arrive(&mut watched, "two", &[file("b.jpg", "two")]);
        assert_eq!(names(watched.take_ready(false)).1.len(), BATCH_SIZE);
        assert_eq!(names(watched.take_ready(false)).0, "two");
        arrive(&mut watched, "two", &[file("c.jpg", "two")]);
        watched.folder_mut(Path::new("one")).expect("one").output = None;
        assert_eq!(names(watched.take_ready(false)).0, "two");
        assert!(watched.take_ready(false).is_none());
    }

    #[test]
    fn changed_folders_keep_their_arrivals_and_disabled_ones_lose_them() {
        let mut watched = watching(&["one", "two"]);
        for folder in ["one", "two"] {
            arrive(&mut watched, folder, &[file("a.jpg", folder)]);
        }
        let mut options = watched.options.clone();
        options[0].recursive = false;
        options[1].enabled = false;
        let started = watched.apply(options);
        assert!(watched.folders.is_empty());
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].scope.path(), Path::new("one"));
        assert_eq!(started[0].pending.len(), 1);
    }
}
