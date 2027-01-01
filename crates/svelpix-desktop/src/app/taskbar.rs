//! The main window's taskbar button: what the app is busy with, and the
//! Pause and Stop buttons of the preview, which do what the app's own do.
//! Stop asks first.

use std::sync::atomic::Ordering;
use std::time::Instant;

use super::updates::UpdateState;
use super::*;
use crate::taskbar::{Click, Controls, Job, Kind, TICK, Work};

pub(super) struct TaskbarState {
    pub(super) controls: Controls,
    ticker: Option<Task<()>>,
    /// The job the "stop the work?" question is about.
    question: Option<(Kind, usize)>,
    _clicks: Task<()>,
}

impl TaskbarState {
    pub(super) fn new(window: &Window, cx: &Context<SvelpixApp>) -> Self {
        let (sender, clicks) = async_channel::unbounded();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(click) = clicks.recv().await {
                let Some(app) = this.upgrade() else {
                    break;
                };
                let window = app.read_with(cx, |this, _| this.window);
                let _ = window.update(cx, |_, window, cx| {
                    app.update(cx, |this, cx| this.taskbar_clicked(click, window, cx));
                });
            }
        });
        Self {
            controls: Controls::attach(window, sender),
            ticker: None,
            question: None,
            _clicks: task,
        }
    }
}

impl SvelpixApp {
    /// What the app is busy with, with the numbers it shows.
    fn taskbar_work(&self) -> Work {
        if self.closing {
            return Work::Stopped;
        }
        if let Some(run) = &self.running {
            if run.control.cancel.load(Ordering::Relaxed) || run.crashed.load(Ordering::Relaxed) {
                return Work::Stopped;
            }
            let (kind, done, total) = if run.estimate {
                let (done, total) = self.estimate.as_ref().map_or((0, 0), |e| e.counted());
                (Kind::Preview, done, total)
            } else {
                let files = self.files(run.list).0;
                (Kind::Batch, files.finished() as u64, files.len() as u64)
            };
            return Work::Running(Job {
                kind,
                id: Arc::as_ptr(&run.control) as usize,
                done,
                total,
                paused: Some(run.paused),
            });
        }
        if let Some(work) = self.watched.taskbar_work() {
            return work;
        }
        let unknown = |kind| Job {
            kind,
            id: 0,
            done: 0,
            total: 0,
            paused: None,
        };
        match self.updates.state {
            UpdateState::Downloading { .. } if self.updates.cancelled() => return Work::Stopped,
            UpdateState::Downloading { done, total, .. } => {
                return Work::Running(Job {
                    done,
                    total,
                    ..unknown(Kind::UpdateDownload)
                });
            }
            UpdateState::Installing(_) => return Work::Running(unknown(Kind::UpdateInstall)),
            _ => {}
        }
        if self.format_comparison.working() {
            return Work::Running(unknown(Kind::Compare));
        }
        Work::Idle
    }

    /// Whether the job asked about still runs.
    fn asked_job(&self) -> Option<Job> {
        let asked = self.taskbar.question?;
        match self.taskbar_work() {
            Work::Running(job) if (job.kind, job.id) == asked => Some(job),
            _ => None,
        }
    }

    /// Called after every change of the app.
    pub(super) fn sync_taskbar(&mut self, cx: &mut Context<Self>) {
        if self.taskbar.question.is_some() && self.asked_job().is_none() {
            self.taskbar.question = None;
            cx.notify();
        }
        let work = self.taskbar_work();
        self.taskbar.controls.state.note(Instant::now(), work);
        if self.taskbar.ticker.is_some() || self.taskbar.controls.state.idle() {
            return;
        }
        self.taskbar.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let Some(app) = this.upgrade() else {
                    break;
                };
                let window = app.read_with(cx, |this, _| this.window);
                let idle = window.update(cx, |_, window, cx| {
                    app.update(cx, |this, _| this.taskbar_tick(window))
                });
                if matches!(idle, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// Returns whether nothing is left to follow.
    fn taskbar_tick(&mut self, window: &Window) -> bool {
        let seen = self.hidden || window.is_window_active();
        let work = self.taskbar_work();
        self.taskbar.controls.update(work, seen, &self.l10n);
        let idle = self.taskbar.controls.state.idle();
        if idle {
            self.taskbar.ticker = None;
        }
        idle
    }

    fn taskbar_clicked(&mut self, click: Click, window: &mut Window, cx: &mut Context<Self>) {
        let Work::Running(job) = self.taskbar_work() else {
            return;
        };
        match click {
            Click::Pause => match job.kind {
                Kind::Batch | Kind::Preview => {
                    if let Some(list) = self.running.as_ref().map(|run| run.list) {
                        self.toggle_pause(list, cx);
                    }
                }
                Kind::Watched => self.toggle_watched_pause(cx),
                _ => {}
            },
            Click::Stop if job.stoppable() => {
                // Also restores a minimized window.
                window.activate_window();
                // The question about closing already offers to stop.
                if !self.close_dialog {
                    self.taskbar.question = Some((job.kind, job.id));
                    self.focus_handle.focus(window, cx);
                }
                cx.notify();
            }
            Click::Stop => {}
        }
    }

    /// Esc or "Keep working". Returns whether the question was open.
    pub(super) fn dismiss_stop_question(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.taskbar.question.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn confirm_stop(&mut self, cx: &mut Context<Self>) {
        let job = self.asked_job();
        self.taskbar.question = None;
        match job.map(|job| job.kind) {
            Some(Kind::Batch | Kind::Preview) => {
                if let Some(list) = self.running.as_ref().map(|run| run.list) {
                    self.cancel(list, cx);
                }
            }
            Some(Kind::Watched) => self.watched.cancel_batch(),
            Some(Kind::UpdateDownload) => self.updates.stop_download(),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn render_stop_question(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let (kind, _) = self.taskbar.question?;
        let detail = match kind {
            Kind::Preview => "stop-detail-preview",
            Kind::Watched => "stop-detail-watched",
            Kind::UpdateDownload => "stop-detail-update",
            _ => "stop-detail-batch",
        };
        Some(Self::render_alert(
            "stop-dialog",
            self.t("stop-title"),
            self.t(detail),
            [
                Button::new("stop-dialog-stop")
                    .small()
                    .danger()
                    .label(self.t("action-stop"))
                    .on_click(cx.listener(|this, _, _, cx| this.confirm_stop(cx))),
                Button::new("stop-dialog-keep")
                    .small()
                    .primary()
                    .label(self.t("close-busy-keep"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_stop_question(cx);
                    })),
            ],
            cx,
        ))
    }
}
