//! The taskbar button of a window that is working, as while Explorer copies:
//! what it shows, decided from the numbers the window itself shows, and the
//! Pause and Stop buttons of its preview. The Windows calls are in
//! `svelpix_shell::taskbar`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::{AssetSource as _, Window};
use svelpix_i18n::Localizer;
use svelpix_shell::taskbar::{BUTTONS, Button, Progress, Taskbar, light_taskbar};

/// How often a working window looks at its numbers.
pub(crate) const TICK: Duration = Duration::from_millis(250);
/// Shorter work never shows on the button.
const DELAY: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Optimize or Convert in the main window.
    Batch,
    /// "Preview savings": nothing is written.
    Preview,
    /// A batch of a watched folder.
    Watched,
    /// The window of an Explorer menu command.
    Folder,
    UpdateDownload,
    UpdateInstall,
    /// "Compare formats".
    Compare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Job {
    pub kind: Kind,
    /// Tells a run from the next one of the same kind.
    pub id: usize,
    pub done: u64,
    pub total: u64,
    /// `None` when this work cannot pause.
    pub paused: Option<bool>,
}

impl Job {
    pub(crate) fn stoppable(&self) -> bool {
        !matches!(self.kind, Kind::UpdateInstall | Kind::Compare)
    }

    /// The same numbers as in the window. With nothing done yet (also one
    /// large file) there is no share to show, only that work goes on.
    fn progress(&self) -> Progress {
        let (done, total) = (self.done.min(self.total), self.total);
        if done == 0 {
            Progress::Busy
        } else if self.paused == Some(true) {
            Progress::Paused { done, total }
        } else {
            Progress::Normal { done, total }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    Idle,
    /// Cancelled, closing or crashed: there is nothing left to report.
    Stopped,
    Running(Job),
}

/// When the button shows what.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// When the current work began and the failures counted until then.
    started: Option<(Instant, u64)>,
    /// Files and downloads that failed since the window opened.
    failures: u64,
    shown: bool,
    /// Long work ended with failures while the user was elsewhere.
    error: bool,
}

impl State {
    pub(crate) fn failed(&mut self, count: u64) {
        self.failures += count;
    }

    /// Remember when work began, which is before the first tick.
    pub(crate) fn note(&mut self, now: Instant, work: Work) {
        if matches!(work, Work::Running(_)) && self.started.is_none() {
            self.started = Some((now, self.failures));
        }
    }

    /// The progress to show, and the job to offer buttons for. `seen` is
    /// whether the user is at the window, or it has no taskbar button.
    pub(crate) fn tick(&mut self, now: Instant, work: Work, seen: bool) -> (Progress, Option<Job>) {
        match work {
            Work::Running(job) => {
                self.note(now, work);
                self.error = false;
                if self
                    .started
                    .is_some_and(|(start, _)| now.duration_since(start) >= DELAY)
                {
                    self.shown = true;
                    return (job.progress(), Some(job));
                }
                return (Progress::None, None);
            }
            Work::Idle => {
                if let Some((_, before)) = self.started.take() {
                    self.error = self.shown && self.failures > before;
                }
            }
            Work::Stopped => {
                self.started = None;
                self.error = false;
            }
        }
        self.shown = false;
        if seen {
            self.error = false;
        }
        let progress = if self.error {
            Progress::Error
        } else {
            Progress::None
        };
        (progress, None)
    }

    /// Nothing left to follow: ticking can stop.
    pub(crate) fn idle(&self) -> bool {
        self.started.is_none() && !self.error
    }
}

/// Set when the thread that holds it ends in a panic.
pub(crate) struct OnPanic(pub Arc<AtomicBool>);

impl Drop for OnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

/// A click on a button of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Click {
    Pause,
    Stop,
}

/// The button of one window.
#[derive(Debug, Default)]
pub(crate) struct Controls {
    pub state: State,
    native: Option<Taskbar>,
    /// Pause, play and stop at one size, for one taskbar color.
    icons: Option<(u32, bool, [Vec<u8>; 3])>,
    /// Buttons were asked for, and Windows cannot remove them.
    buttons: bool,
}

impl Controls {
    pub(crate) fn attach(window: &Window, clicks: async_channel::Sender<Click>) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let raw = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw());
        let native = match raw {
            Ok(RawWindowHandle::Win32(raw)) => Taskbar::attach(raw.hwnd.get(), move |index| {
                let click = if index == 0 {
                    Click::Pause
                } else {
                    Click::Stop
                };
                let _ = clicks.try_send(click);
            }),
            _ => None,
        };
        Self {
            native,
            ..Self::default()
        }
    }

    /// Bring the button up to date.
    pub(crate) fn update(&mut self, work: Work, seen: bool, l10n: &Localizer) {
        let (progress, job) = self.state.tick(Instant::now(), work, seen);
        self.buttons |= job.is_some();
        let buttons = self.buttons.then(|| self.describe(job, l10n)).flatten();
        if let Some(native) = &mut self.native {
            native.show(progress, buttons);
        }
    }

    fn describe(&mut self, job: Option<Job>, l10n: &Localizer) -> Option<[Button; BUTTONS]> {
        let size = self.native.as_ref()?.icon_size();
        let light = light_taskbar();
        if !matches!(&self.icons, Some((s, l, _)) if (*s, *l) == (size, light)) {
            let color = if light { "#1a1a1a" } else { "#ffffff" };
            let icons = ["pause", "play", "square"].map(|name| {
                crate::assets::AppAssets
                    .load(&format!("icons/{name}.svg"))
                    .ok()
                    .flatten()
                    .and_then(|svg| render(&svg, color, size))
                    .unwrap_or_default()
            });
            self.icons = Some((size, light, icons));
        }
        let (_, _, [pause, play, stop]) = self.icons.as_ref()?;
        let paused = job.and_then(|job| job.paused);
        let (icon, key) = if paused == Some(true) {
            (play, "action-resume")
        } else {
            (pause, "action-pause")
        };
        Some([
            Button {
                icon: icon.clone(),
                size,
                tooltip: l10n.t(key),
                enabled: paused.is_some(),
                hidden: paused.is_none(),
            },
            Button {
                icon: stop.clone(),
                size,
                tooltip: l10n.t("action-stop"),
                enabled: job.is_some_and(|job| job.stoppable()),
                hidden: !job.is_some_and(|job| job.stoppable()),
            },
        ])
    }
}

/// An icon of the app's set in one color, as straight RGBA pixels.
fn render(svg: &[u8], color: &str, size: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let svg = std::str::from_utf8(svg)
        .ok()?
        .replace("currentColor", color);
    let tree =
        usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATER: Duration = Duration::from_secs(2);

    fn job(done: u64, total: u64, paused: Option<bool>) -> Work {
        Work::Running(Job {
            kind: Kind::Batch,
            id: 1,
            done,
            total,
            paused,
        })
    }

    /// A state whose work has run long enough to be shown.
    fn shown(work: Work) -> (State, Instant) {
        let mut state = State::default();
        let start = Instant::now();
        state.note(start, work);
        state.tick(start + LATER, work, false);
        (state, start + LATER)
    }

    #[test]
    fn short_work_never_shows() {
        let mut state = State::default();
        let start = Instant::now();
        let work = job(0, 3, Some(false));
        state.note(start, work);
        let early = state.tick(start + Duration::from_millis(900), work, false);
        assert_eq!(early, (Progress::None, None));
        state.failed(1);
        let after = state.tick(start + LATER, Work::Idle, false);
        assert_eq!(after, (Progress::None, None));
        assert!(state.idle());
    }

    #[test]
    fn longer_work_shows_the_numbers_of_the_window() {
        let mut state = State::default();
        let start = Instant::now();
        state.note(start, job(0, 1, None));
        let (one_file, offered) = state.tick(start + LATER, job(0, 1, None), false);
        assert_eq!(one_file, Progress::Busy);
        assert!(offered.is_some());
        let (some, _) = state.tick(start + LATER, job(3, 8, Some(false)), false);
        assert_eq!(some, Progress::Normal { done: 3, total: 8 });
        let (paused, _) = state.tick(start + LATER, job(3, 8, Some(true)), false);
        assert_eq!(paused, Progress::Paused { done: 3, total: 8 });
        // Nothing done yet: the files in progress are still working.
        let (starting, _) = state.tick(start + LATER, job(0, 8, Some(true)), false);
        assert_eq!(starting, Progress::Busy);
    }

    #[test]
    fn failures_stay_red_until_the_user_returns() {
        let (mut state, now) = shown(job(1, 4, Some(false)));
        state.failed(1);
        assert_eq!(state.tick(now, Work::Idle, false).0, Progress::Error);
        assert!(!state.idle());
        assert_eq!(state.tick(now, Work::Idle, false).0, Progress::Error);
        assert_eq!(state.tick(now, Work::Idle, true).0, Progress::None);
        assert!(state.idle());
        assert_eq!(state.tick(now, Work::Idle, false).0, Progress::None);
    }

    #[test]
    fn nothing_stays_after_success_a_seen_failure_or_a_stop() {
        let (mut state, now) = shown(job(1, 4, Some(false)));
        assert_eq!(state.tick(now, Work::Idle, false).0, Progress::None);

        let (mut state, now) = shown(job(1, 4, Some(false)));
        state.failed(1);
        assert_eq!(state.tick(now, Work::Idle, true).0, Progress::None);

        // Cancelled, closing or a crashed job.
        let (mut state, now) = shown(job(1, 4, Some(false)));
        state.failed(1);
        assert_eq!(
            state.tick(now, Work::Stopped, false),
            (Progress::None, None)
        );
        assert!(state.idle());
    }

    #[test]
    fn new_work_replaces_the_red_and_earlier_failures_do_not_count() {
        let (mut state, now) = shown(job(1, 4, Some(false)));
        state.failed(1);
        state.tick(now, Work::Idle, false);
        let work = job(0, 2, Some(false));
        assert_eq!(state.tick(now, work, false).0, Progress::None);
        state.tick(now + LATER, work, false);
        assert_eq!(state.tick(now + LATER, Work::Idle, false).0, Progress::None);
    }

    #[test]
    fn a_panic_is_noticed() {
        let crashed = Arc::new(AtomicBool::new(false));
        let flag = crashed.clone();
        let _ = std::thread::spawn(move || {
            let _guard = OnPanic(flag);
        })
        .join();
        assert!(!crashed.load(Ordering::Relaxed));
        let flag = crashed.clone();
        let _ = std::thread::spawn(move || {
            let _guard = OnPanic(flag);
            std::panic::resume_unwind(Box::new(()));
        })
        .join();
        assert!(crashed.load(Ordering::Relaxed));
    }

    #[test]
    fn the_icons_of_the_buttons_render() {
        for name in ["pause", "play", "square"] {
            let svg = crate::assets::AppAssets
                .load(&format!("icons/{name}.svg"))
                .ok()
                .flatten()
                .unwrap_or_else(|| panic!("{name} is not embedded"));
            let pixels = render(&svg, "#ffffff", 16).unwrap_or_default();
            assert_eq!(pixels.len(), 16 * 16 * 4, "{name}");
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 128),
                "{name}"
            );
        }
    }
}
