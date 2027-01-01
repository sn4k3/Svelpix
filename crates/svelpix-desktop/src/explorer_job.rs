//! Clicks in the Explorer menu.
//!
//! "Open in" goes to the app. A profile runs right away in this
//! process, with the saved settings and a small progress window that closes
//! by itself when every file succeeded. Inspect opens its own window.

use std::fs::{File, TryLockError};
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TaskExt as _, TitlebarOptions, UniformListScrollHandle, Window,
    WindowBounds, WindowOptions, div, px, rems, size, uniform_list,
};
use svelpix_core::{Profile, identity};
use svelpix_i18n::{Arg, Localizer};
use svelpix_runtime::request::ProfileChoice;
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, FileStatus, JournalError, RequestError, Settings,
    SettingsStore,
};
use svelpix_shell::Request;

use crate::app::{SvelpixApp, format_choices, profile_label, request_error_key, resolve_language};
use crate::explorer_menu::Command;
use crate::instance::{Launch, Open};
use crate::job::{Job, Outcome};
use crate::model::{QueueModel, QueueRow, RowState};
use crate::taskbar::{Click, Controls, Job as TaskbarJob, Kind, Work};
use crate::window_controls::window_controls;

const TICK: Duration = Duration::from_millis(120);
/// How long the result of a fully successful run stays on screen.
const LINGER: Duration = Duration::from_millis(1500);
/// How often a waiting run looks whether it can start.
const RETRY: Duration = Duration::from_millis(250);

/// Handle a click. Returns what the app itself must open, with the settings
/// the menu was made from, or `None` when the work was done here.
pub fn handle(request: &Path) -> io::Result<Option<(Launch, Option<SettingsStore>)>> {
    let request = Request::take(request)?;
    let command: Command = serde_json::from_value(request.command)?;
    let store = request
        .settings
        .map(SettingsStore::at)
        .or_else(SettingsStore::default_location);
    let (settings, warning) = store
        .as_ref()
        .map_or((Settings::default(), None), SettingsStore::load);
    let l10n = Localizer::new(
        resolve_language(&settings.language),
        &identity().display_name,
    );
    // Anything that needs a decision first goes to the app, with the reason.
    let in_app = |open, notice: Option<&str>| {
        let launch = Launch {
            paths: request.paths.clone(),
            open,
            notice: notice.map(|key| l10n.t(key)),
            ..Launch::default()
        };
        Ok(Some((launch, store.clone())))
    };
    let (open, choice) = match &command {
        Command::OpenQueue => return in_app(Open::Queue, None),
        Command::OpenConvert => return in_app(Open::Convert, None),
        Command::Inspect => {
            inspect(settings, l10n, &request.paths);
            return Ok(None);
        }
        Command::Compress { profile } => (Open::Queue, profile),
        Command::Convert { profile, .. } => (Open::Convert, profile),
    };
    if warning.is_some() {
        return in_app(open, Some("notice-settings-recovered"));
    }
    let Some(profile) = settings.resolve_profile(choice) else {
        return in_app(open, Some("explorer-profile-missing"));
    };
    let roots = request.paths.iter().map(Into::into).collect();
    let mut batch = match prepare(&settings, &command, profile, roots) {
        Ok(batch) => batch,
        Err(error) => {
            let key = request_error_key(error, open == Open::Convert);
            return in_app(open, Some(key));
        }
    };
    // Several custom profiles can have the same values.
    if let ProfileChoice::Custom(name) = choice
        && batch.profile_name.is_some()
    {
        batch.profile_name = Some(name.clone());
    }
    let replacement = if open == Open::Queue && settings.replace_originals {
        if store.is_none() {
            return in_app(open, Some("replace-store-required"));
        }
        store.clone()
    } else {
        None
    };
    let title = title(&settings, &l10n, &command, choice);
    let job = Job::new(&settings, store.as_ref(), batch, replacement);
    run(settings, l10n, title, open == Open::Convert, job);
    Ok(None)
}

fn prepare(
    settings: &Settings,
    command: &Command,
    profile: Profile,
    roots: Vec<std::path::PathBuf>,
) -> Result<BatchRequest, RequestError> {
    match command {
        Command::Convert { format, .. } => settings.convert_request(roots, *format, profile),
        _ => settings.optimize_request(roots, profile),
    }
}

/// The menu path of the click, such as "Convert · WebP · Balanced".
fn title(
    settings: &Settings,
    l10n: &Localizer,
    command: &Command,
    profile: &ProfileChoice,
) -> String {
    let mut parts = Vec::new();
    if let Command::Convert { format, .. } = command {
        parts.push(l10n.t("nav-convert"));
        parts.extend(
            format_choices(l10n)
                .into_iter()
                .find(|(f, _)| f == format)
                .map(|(_, name)| name),
        );
    } else {
        parts.push(l10n.t(if settings.replace_originals {
            "action-replace"
        } else {
            "nav-queue"
        }));
    }
    parts.push(profile_label(l10n, profile));
    parts.join(" · ")
}

/// What the batch thread shares with the window.
#[derive(Default)]
struct Shared {
    control: BatchControl,
    events: Mutex<Vec<BatchEvent>>,
    /// Another run has to finish first.
    waiting: AtomicBool,
}

impl Shared {
    fn cancelled(&self) -> bool {
        self.control.cancel.load(Ordering::Relaxed)
    }

    fn wait(&self) {
        self.waiting.store(true, Ordering::Relaxed);
        std::thread::sleep(RETRY);
    }
}

/// One run at a time, so several clicks do not compete for the processor.
/// Returns `None` when cancelled first. The lock ends with the file handle.
fn open_lock(lock: &Path) -> io::Result<File> {
    if let Some(folder) = lock.parent() {
        std::fs::create_dir_all(folder)?;
    }
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)
}

pub(crate) fn try_job_turn() -> io::Result<Option<File>> {
    let file = open_lock(&svelpix_shell::folder()?.join("job.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn take_turn(lock: &Path, shared: &Shared) -> io::Result<Option<File>> {
    let file = open_lock(lock)?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if shared.cancelled() => return Ok(None),
            Err(TryLockError::WouldBlock) => shared.wait(),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn work(mut job: Job, shared: &Shared) -> Outcome {
    let turn = svelpix_shell::folder().and_then(|f| take_turn(&f.join("job.lock"), shared));
    let _turn = match turn {
        Ok(Some(turn)) => Some(turn),
        Ok(None) => return Outcome::default(),
        // Taking turns is a courtesy; without it the run still works.
        Err(error) => {
            log::warn!("could not wait for other runs: {error}");
            None
        }
    };
    loop {
        shared.waiting.store(false, Ordering::Relaxed);
        let outcome = job.run(&shared.control, &|event| {
            shared
                .events
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(event);
        });
        // The app is replacing originals right now.
        if matches!(outcome.unavailable, Some(JournalError::Busy)) {
            if shared.cancelled() {
                return Outcome::default();
            }
            shared.wait();
            continue;
        }
        return outcome;
    }
}

/// Show the Inspect window for the selection, folders included.
fn inspect(settings: Settings, l10n: Localizer, paths: &[std::ffi::OsString]) {
    let roots: Vec<_> = paths.iter().map(Into::into).collect();
    let application = gpui_kit::application()
        .with_assets(crate::assets::AppAssets)
        .with_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
    application.run(move |cx| {
        gpui_kit::init(cx);
        crate::inspector::open(
            crate::inspector::Options {
                roots,
                locale: l10n.locale(),
                ui_scale: settings.ui_scale,
                settings: Some(settings),
            },
            None,
            cx,
        );
    });
}

fn run(settings: Settings, l10n: Localizer, title: String, converting: bool, job: Job) {
    let application = gpui_kit::application()
        .with_assets(crate::assets::AppAssets)
        .with_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
    application.run(move |cx| {
        gpui_kit::init(cx);
        let scale = f32::from(settings.ui_scale) / 100.;
        let options = WindowOptions {
            app_id: Some(identity::app_id().to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(500. * scale), px(300. * scale)),
                cx,
            ))),
            window_min_size: Some(size(px(360.), px(240.))),
            titlebar: Some(TitlebarOptions {
                title: Some(format!("{title} - {}", identity().display_name).into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| JobWindow::new(settings, l10n, title, converting, job, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

struct JobWindow {
    l10n: Localizer,
    title: SharedString,
    converting: bool,
    files: QueueModel,
    shared: Arc<Shared>,
    /// Set when the run has ended: messages the file list does not carry.
    finished: Option<Vec<SharedString>>,
    /// Cancel was requested, so the window closes when the work has stopped.
    closing: bool,
    rem: Pixels,
    scroll: UniformListScrollHandle,
    taskbar: Controls,
    /// The "stop the work?" question is open.
    asking: bool,
    /// The batch thread died.
    crashed: bool,
    _clicks: Task<()>,
    _activation: Subscription,
    _task: Task<()>,
}

impl JobWindow {
    fn new(
        settings: Settings,
        l10n: Localizer,
        title: String,
        converting: bool,
        job: Job,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::theme::apply_settings(&settings, window, cx);
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            view.update(cx, |this, cx| {
                this.cancel(cx);
                this.finished.is_some()
            })
            .unwrap_or(true)
        });
        let shared = Arc::<Shared>::default();
        let (sender, clicks) = async_channel::unbounded();
        let mut taskbar = Controls::attach(window, sender);
        let clicks = cx.spawn_in(window, async move |this, cx| {
            // Only Stop is offered here.
            while clicks.recv().await == Ok(Click::Stop) {
                let _ = this.update_in(cx, |this, window, cx| this.ask_to_stop(window, cx));
            }
        });
        // Red for failures goes once the user is back.
        let activation = cx.observe_window_activation(window, Self::update_taskbar);
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("svelpix-batch".into())
                .spawn(move || work(job, &shared))
        };
        // The wait for the first tick counts as work.
        taskbar.state.note(
            Instant::now(),
            Work::Running(TaskbarJob {
                kind: Kind::Folder,
                id: 0,
                done: 0,
                total: 0,
                paused: None,
            }),
        );
        let (finished, task) = match worker {
            Ok(worker) => (None, Self::follow(worker, window, cx)),
            Err(error) => (Some(vec![error.to_string().into()]), Task::ready(())),
        };
        Self {
            l10n,
            title: title.into(),
            converting,
            files: QueueModel::default(),
            shared,
            finished,
            closing: false,
            rem: window.rem_size() * (f32::from(settings.ui_scale) / 100.),
            scroll: UniformListScrollHandle::new(),
            taskbar,
            asking: false,
            crashed: false,
            _clicks: clicks,
            _activation: activation,
            _task: task,
        }
    }

    /// The work as the window shows it.
    fn taskbar_work(&self) -> Work {
        if self.closing || self.crashed {
            return Work::Stopped;
        }
        if self.finished.is_some() {
            return Work::Idle;
        }
        // Nothing is counted while another run has its turn.
        let (done, total) = if self.shared.waiting.load(Ordering::Relaxed) {
            (0, 0)
        } else {
            (self.files.finished() as u64, self.files.len() as u64)
        };
        Work::Running(TaskbarJob {
            kind: Kind::Folder,
            id: 0,
            done,
            total,
            paused: None,
        })
    }

    fn update_taskbar(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let work = self.taskbar_work();
        self.taskbar
            .update(work, window.is_window_active(), &self.l10n);
    }

    fn ask_to_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finished.is_none() && !self.closing {
            // Also restores a minimized window.
            window.activate_window();
            self.asking = true;
            cx.notify();
        }
    }

    fn render_question(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        SvelpixApp::render_alert(
            "stop-dialog",
            self.t("stop-title"),
            self.t("stop-detail-batch"),
            [
                Button::new("stop-dialog-stop")
                    .small()
                    .danger()
                    .label(self.t("action-stop"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.asking = false;
                        this.cancel(cx);
                    })),
                Button::new("stop-dialog-keep")
                    .small()
                    .primary()
                    .label(self.t("close-busy-keep"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.asking = false;
                        cx.notify();
                    })),
            ],
            cx,
        )
    }

    /// Show the run's events until it ends, then close or stay.
    fn follow(worker: JoinHandle<Outcome>, window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                // Read before draining, so no event is left behind.
                let ended = worker.is_finished();
                let alive = this.update_in(cx, |this, window, cx| {
                    let events = std::mem::take(
                        &mut *this
                            .shared
                            .events
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                    for event in events {
                        if let BatchEvent::Finished(result) = &event
                            && result.status == FileStatus::Failed
                        {
                            this.taskbar.state.failed(1);
                        }
                        this.files.apply(0, event);
                    }
                    this.update_taskbar(window, cx);
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
                if ended {
                    break;
                }
            }
            let outcome = worker.join();
            let close = this.update_in(cx, |this, window, cx| {
                this.crashed = outcome.is_err();
                this.asking = false;
                let messages = this.messages(outcome.ok());
                let clean = messages.is_empty() && this.problems().next().is_none();
                this.finished = Some(messages);
                this.update_taskbar(window, cx);
                cx.notify();
                if this.closing {
                    Some(Duration::ZERO)
                } else {
                    clean.then_some(LINGER)
                }
            });
            if let Ok(Some(delay)) = close {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |_, window, _| window.remove_window());
            }
        })
    }

    fn t(&self, key: &str) -> SharedString {
        self.l10n.t(key).into()
    }

    /// Messages for problems the file list does not show. `None` means that
    /// the batch thread died.
    fn messages(&self, outcome: Option<Outcome>) -> Vec<SharedString> {
        let mut messages = Vec::new();
        let Some(outcome) = outcome else {
            return vec![self.t("explorer-stopped")];
        };
        let mut add = |key: &str, name: &str, value: String| {
            messages.push(self.l10n.t_args(key, &[(name, Arg::from(value))]).into());
        };
        if let Some(error) = outcome.unavailable {
            add("cli-replace-unavailable", "error", error.to_string());
        } else if self.files.is_empty() && !self.shared.cancelled() {
            messages.push(self.t("explorer-no-files"));
            return messages;
        }
        if let Some(path) = outcome.recycle_failed {
            add("backup-trash-error", "path", path.display().to_string());
        }
        if let Some(error) = outcome.history_error {
            add("notice-history-unavailable", "error", error);
        }
        messages
    }

    /// Files that were not written, in list order.
    fn problems(&self) -> impl Iterator<Item = &QueueRow> {
        self.files.rows().iter().filter(|row| {
            matches!(
                row.state,
                RowState::Done(FileStatus::Skipped | FileStatus::Failed | FileStatus::Cancelled)
            )
        })
    }

    /// Stop the work and close once it has stopped.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.finished.is_none() {
            self.closing = true;
            self.asking = false;
            self.shared.control.cancel.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    fn status(&self) -> SharedString {
        if self.finished.is_some() {
            let s = &self.files.summary;
            if self.converting {
                let counts = [
                    ("convert-status-done", s.exported),
                    ("status-skipped", s.skipped),
                    ("status-cancelled", s.cancelled),
                    ("status-failed", s.failed),
                ];
                let counts = counts.map(|(key, count)| format!("{} {count}", self.l10n.t(key)));
                return counts.join(" · ").into();
            }
            return self
                .l10n
                .t_args(
                    "session-counts",
                    &[
                        ("optimized", Arg::from(s.optimized + s.exported)),
                        ("skipped", Arg::from(s.skipped)),
                        ("cancelled", Arg::from(s.cancelled)),
                        ("failed", Arg::from(s.failed)),
                    ],
                )
                .into();
        }
        if self.closing {
            return self.t("notice-closing");
        }
        if self.shared.waiting.load(Ordering::Relaxed) {
            return self.t("explorer-waiting");
        }
        self.files
            .rows()
            .iter()
            .find(|row| row.state == RowState::Optimizing)
            .map_or_else(
                || self.t("queue-discovering"),
                |row| row.name.clone().into(),
            )
    }

    fn render_problem(
        &self,
        row: &QueueRow,
        index: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (state, color) = match row.state {
            RowState::Done(FileStatus::Failed) => ("status-failed", theme.danger),
            RowState::Done(FileStatus::Cancelled) => ("status-cancelled", theme.muted_foreground),
            _ => ("status-skipped", theme.muted_foreground),
        };
        let reason = row
            .reason
            .map_or_else(|| self.t(state), |reason| self.t(&reason.l10n_key()));
        let text: SharedString = format!("{} - {reason}", row.name).into();
        div()
            .id(("problem", index))
            .w_full()
            .px_2()
            .py_0p5()
            .truncate()
            .text_color(color)
            .aria_label(text.clone())
            .tooltip({
                let text = text.clone();
                move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
                }
            })
            .child(text)
    }
}

impl Render for JobWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.rem_size() != self.rem {
            window.set_rem_size(self.rem);
        }
        let theme = cx.theme();
        let (done, total) = (self.files.finished(), self.files.len());
        let status = self.status();
        let bar = Progress::new("job-progress")
            .color(theme.primary)
            .accessibility_label(status.clone());
        let bar = if self.finished.is_some() {
            bar.value(100.)
        } else if total == 0 || self.closing {
            bar.loading(true)
        } else {
            bar.value(done as f32 / total as f32 * 100.)
        };
        let problems = self
            .finished
            .as_ref()
            .map_or(0, |_| self.problems().count());
        let border = theme.border;
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .when(self.asking, |el| el.child(self.render_question(cx)))
            .text_color(theme.foreground)
            .text_sm()
            .child(
                TitleBar::new()
                    .bg(theme.group_box)
                    .border_color(border)
                    .window_controls(false)
                    .child(identity().display_name.clone())
                    .child(window_controls(&self.l10n, window, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.title.clone()),
                            )
                            .when(total > 0, |el| {
                                el.child(div().flex_shrink_0().child(format!("{done} / {total}")))
                            }),
                    )
                    .child(bar)
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(status),
                    )
                    .children(
                        self.finished
                            .iter()
                            .flatten()
                            .map(|message| div().text_color(theme.danger).child(message.clone())),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .when(problems > 0, |el| {
                                el.border_1()
                                    .border_color(border)
                                    .rounded_md()
                                    .child(
                                        uniform_list(
                                            "problems",
                                            problems,
                                            cx.processor(|this, range: Range<usize>, _, cx| {
                                                this.problems()
                                                    .enumerate()
                                                    .skip(range.start)
                                                    .take(range.len())
                                                    .map(|(i, row)| this.render_problem(row, i, cx))
                                                    .collect::<Vec<_>>()
                                            }),
                                        )
                                        .track_scroll(&self.scroll)
                                        .size_full(),
                                    )
                                    .vertical_scrollbar(&self.scroll)
                            }),
                    )
                    .child(div().flex().justify_end().flex_shrink_0().child(
                        if self.finished.is_some() {
                            Button::new("job-close")
                                .label(self.t("action-close"))
                                .on_click(|_, window, _| window.remove_window())
                        } else {
                            Button::new("job-cancel")
                                .label(self.t("action-cancel"))
                                .disabled(self.closing)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                        },
                    )),
            )
            .min_w(rems(1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_take_turns_and_a_waiting_one_can_be_cancelled() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let lock = dir.path().join("new folder").join("job.lock");
        let shared = Shared::default();
        let first = take_turn(&lock, &shared)?.expect("free");
        assert!(!shared.waiting.load(Ordering::Relaxed));
        std::thread::scope(|scope| {
            let second = scope.spawn(|| take_turn(&lock, &shared));
            while !shared.waiting.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }
            shared.control.cancel.store(true, Ordering::Relaxed);
            assert!(second.join().expect("no panic")?.is_none());
            io::Result::Ok(())
        })?;
        drop(first);
        assert!(take_turn(&lock, &shared)?.is_some());
        Ok(())
    }
}
