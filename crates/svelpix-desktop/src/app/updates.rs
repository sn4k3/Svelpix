//! Update check, download and installation (see `svelpix-update`).
//!
//! An automatic check runs a few seconds after start and every 12 hours
//! while `[updates] check_automatically` is on; a newer release shows a badge
//! in the title bar. "Check for updates" (Help menu, Settings) always works
//! and opens the dialog with the result.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::text::TextView;
use svelpix_core::identity::{ENGINE_VERSION, links};
use svelpix_update::{
    Arch, Asset, Client, Downloaded, InstallKind, Release, Source, changelog, newer_releases,
    select_asset,
};

/// Time between automatic checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
/// Delay of the first automatic check, so it never competes with start-up.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(8);
/// Progress messages are sent at most this often (in bytes).
const PROGRESS_STEP: u64 = 256 * 1024;

/// A newer release and the file that updates this copy.
#[derive(Clone)]
pub(super) struct Found {
    latest: Release,
    changelog: SharedString,
    asset: Option<Asset>,
}

pub(super) enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Box<Found>),
    Downloading {
        found: Box<Found>,
        done: u64,
        total: u64,
    },
    Installing(Box<Found>),
    Failed {
        message: SharedString,
        found: Option<Box<Found>>,
    },
}

pub(super) struct Updates {
    pub(super) state: UpdateState,
    pub(super) dialog: bool,
    /// Release notes scroll position, shared with their scrollbar.
    notes_scroll: gpui_kit::ScrollHandle,
    kind: InstallKind,
    cancel: Arc<AtomicBool>,
    _task: Option<Task<()>>,
    _timer: Option<Task<()>>,
}

impl UpdateState {
    /// Downloading or installing a release (a check alone does not count).
    /// Watched folders start no batch meanwhile: the app quits at the end.
    pub(super) fn in_progress(&self) -> bool {
        matches!(self, Self::Downloading { .. } | Self::Installing(_))
    }
}

/// What to do with a downloaded release.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    Install,
    /// A batch is running: quitting would cut it off.
    Refuse,
    /// The download was cancelled, or the user is quitting.
    Drop,
}

pub(super) fn after_download(cancelled: bool, batch_busy: bool) -> Next {
    if cancelled {
        Next::Drop
    } else if batch_busy {
        Next::Refuse
    } else {
        Next::Install
    }
}

impl Updates {
    pub(super) fn new() -> Self {
        Self {
            state: UpdateState::Idle,
            dialog: false,
            notes_scroll: gpui_kit::ScrollHandle::new(),
            kind: InstallKind::detect(&identity().slug),
            cancel: Arc::new(AtomicBool::new(false)),
            _task: None,
            _timer: None,
        }
    }

    fn busy(&self) -> bool {
        matches!(
            self.state,
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Installing(_)
        )
    }

    /// Downloading or installing a release.
    pub(super) fn in_progress(&self) -> bool {
        self.state.in_progress()
    }

    /// The installer is at work: nothing new may start.
    pub(super) fn installing(&self) -> bool {
        matches!(self.state, UpdateState::Installing(_))
    }

    #[cfg(windows)]
    pub(super) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Cancel a download. An install already under way finishes.
    pub(super) fn stop_download(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum Progressed {
    Bytes(u64, u64),
    Downloaded(Result<Downloaded, svelpix_update::Error>),
    Done(Result<(), svelpix_update::Error>),
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl SvelpixApp {
    /// Start (or stop) the periodic check to match the setting.
    pub(super) fn schedule_update_checks(&mut self, cx: &mut Context<Self>) {
        if !self.settings.updates.check_automatically {
            self.updates._timer = None;
            return;
        }
        if self.updates._timer.is_some() {
            return;
        }
        let since = self
            .settings
            .updates
            .last_check
            .map_or(u64::MAX, |t| now_secs().saturating_sub(t));
        let first = Duration::from_secs(CHECK_INTERVAL.as_secs().saturating_sub(since))
            .max(FIRST_CHECK_DELAY);
        self.updates._timer = Some(cx.spawn(async move |this, cx| {
            let mut wait = first;
            loop {
                cx.background_executor().timer(wait).await;
                if this
                    .update(cx, |this, cx| this.check_for_updates(false, cx))
                    .is_err()
                {
                    break;
                }
                wait = CHECK_INTERVAL;
            }
        }));
    }

    /// Ask GitHub for a newer release. `manual` opens the dialog with the
    /// result; an automatic check only shows the title-bar badge.
    pub(super) fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if manual {
            self.updates.dialog = true;
        }
        if self.updates.busy() {
            cx.notify();
            return;
        }
        let Some(source) = Source::of_product() else {
            if manual {
                self.updates.state = UpdateState::Failed {
                    message: self.t("update-error-network"),
                    found: None,
                };
            }
            cx.notify();
            return;
        };
        self.updates.state = UpdateState::Checking;
        cx.notify();
        let prereleases = self.settings.updates.prereleases;
        let kind = self.updates.kind.clone();
        let slug = identity().slug.clone();
        self.updates._task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let releases = Client::new(source).releases()?;
                    let current = semver::Version::parse(ENGINE_VERSION)
                        .map_err(|e| svelpix_update::Error::Response(e.to_string()))?;
                    let newer = newer_releases(&releases, &current, prereleases);
                    Ok::<_, svelpix_update::Error>(newer.first().map(|latest| {
                        Found {
                            asset: Arch::current()
                                .and_then(|arch| select_asset(latest, &slug, &kind, arch))
                                .cloned(),
                            changelog: changelog(&newer).into(),
                            latest: latest.clone(),
                        }
                    }))
                })
                .await;
            let _ = this.update(cx, |this, cx| this.check_finished(result, manual, cx));
        }));
    }

    fn check_finished(
        &mut self,
        result: Result<Option<Found>, svelpix_update::Error>,
        manual: bool,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(found) => {
                self.settings.updates.last_check = Some(now_secs());
                self.save();
                self.updates.state = match found {
                    None => UpdateState::UpToDate,
                    Some(found) => {
                        self.updates.notes_scroll = gpui_kit::ScrollHandle::new();
                        if !manual && !self.update_skipped(&found) {
                            self.notice = Some(self.update_title(&found));
                        }
                        UpdateState::Available(Box::new(found))
                    }
                };
            }
            // A failed automatic check stays silent; the next one retries.
            Err(e) => {
                self.updates.state = if manual {
                    UpdateState::Failed {
                        message: self.update_error(&e),
                        found: None,
                    }
                } else {
                    UpdateState::Idle
                };
            }
        }
        cx.notify();
    }

    fn update_skipped(&self, found: &Found) -> bool {
        self.settings.updates.skipped_version.as_deref() == Some(&found.latest.version.to_string())
    }

    fn update_title(&self, found: &Found) -> SharedString {
        self.t_args(
            "update-available-title",
            &[
                ("app", Arg::from(identity().display_name.as_str())),
                ("version", Arg::from(found.latest.version.to_string())),
            ],
        )
    }

    fn update_error(&self, e: &svelpix_update::Error) -> SharedString {
        use svelpix_update::Error as E;
        match e {
            E::Network(_) | E::Response(_) => self.t("update-error-network"),
            E::NoAsset | E::Unsupported(_) => self.t("update-error-unsupported"),
            E::NoChecksum | E::ChecksumMismatch => self.t("update-error-checksum"),
            E::Cancelled => self.t("update-cancelled"),
            E::NotWritable(path) => self.t_args(
                "update-error-not-writable",
                &[("path", Arg::from(path.display().to_string()))],
            ),
            E::NoElevation => self.t("update-error-elevation"),
            E::InstallFailed(detail) => self.t_args(
                "update-error-install",
                &[("detail", Arg::from(detail.clone()))],
            ),
            E::Io(err) => self.t_args(
                "update-error-install",
                &[("detail", Arg::from(err.to_string()))],
            ),
        }
    }

    /// Download, verify and install the found release, then quit so the
    /// installer (or the restarted new version) takes over.
    fn install_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(found) = &self.updates.state else {
            return;
        };
        let Some(asset) = found.asset.clone() else {
            return;
        };
        if self.batch_busy() {
            self.notice = Some(self.t("update-wait-batch"));
            cx.notify();
            return;
        }
        let Some(source) = Source::of_product() else {
            return;
        };
        let found = found.clone();
        let release = found.latest.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.updates.cancel = cancel.clone();
        self.updates.state = UpdateState::Downloading {
            total: asset.size,
            done: 0,
            found,
        };
        cx.notify();
        let (tx, rx) = async_channel::unbounded::<Progressed>();
        cx.background_executor()
            .spawn(async move {
                let client = Client::new(source);
                let mut last = 0u64;
                let downloaded = client.download(
                    &release,
                    &asset,
                    &mut |done, total| {
                        if done == total || done >= last + PROGRESS_STEP {
                            last = done;
                            let _ = tx.send_blocking(Progressed::Bytes(done, total));
                        }
                    },
                    &cancel,
                );
                let _ = tx.send_blocking(Progressed::Downloaded(downloaded));
            })
            .detach();
        self.follow_update(rx, cx);
    }

    /// Install on a worker, once nothing would be cut off by quitting.
    fn run_install(&mut self, downloaded: Downloaded, cx: &mut Context<Self>) {
        let kind = self.updates.kind.clone();
        let (tx, rx) = async_channel::unbounded::<Progressed>();
        cx.background_executor()
            .spawn(async move {
                let exe = std::env::current_exe().ok();
                let installed = svelpix_update::install(&downloaded, &kind, exe.as_deref());
                if installed.is_err() {
                    downloaded.discard();
                }
                let _ = tx.send_blocking(Progressed::Done(installed.map(drop)));
            })
            .detach();
        self.follow_update(rx, cx);
    }

    fn follow_update(&mut self, rx: async_channel::Receiver<Progressed>, cx: &mut Context<Self>) {
        self.updates._task = Some(cx.spawn(async move |this, cx| {
            while let Ok(message) = rx.recv().await {
                // The download ends one task and may start the next.
                let finished = matches!(message, Progressed::Downloaded(_) | Progressed::Done(_));
                if this
                    .update(cx, |this, cx| this.update_progressed(message, cx))
                    .is_err()
                    || finished
                {
                    break;
                }
            }
        }));
    }

    fn update_progressed(&mut self, message: Progressed, cx: &mut Context<Self>) {
        let state = std::mem::replace(&mut self.updates.state, UpdateState::Idle);
        let found = match state {
            UpdateState::Downloading { found, .. } | UpdateState::Installing(found) => found,
            other => {
                self.updates.state = other;
                return;
            }
        };
        let mut install = None;
        self.updates.state = match message {
            Progressed::Bytes(done, total) => UpdateState::Downloading { found, done, total },
            Progressed::Downloaded(Ok(downloaded)) => {
                let cancelled = self.closing || self.updates.cancel.load(Ordering::Relaxed);
                match after_download(cancelled, self.batch_busy()) {
                    Next::Install => {
                        install = Some(downloaded);
                        UpdateState::Installing(found)
                    }
                    Next::Refuse => {
                        downloaded.discard();
                        self.notice = Some(self.t("update-wait-batch"));
                        self.updates.dialog = true;
                        UpdateState::Available(found)
                    }
                    Next::Drop => {
                        downloaded.discard();
                        UpdateState::Available(found)
                    }
                }
            }
            Progressed::Done(Ok(())) => {
                // The installer or the new version starts once we exit.
                self.quit_for_update(cx);
                UpdateState::Installing(found)
            }
            Progressed::Downloaded(Err(svelpix_update::Error::Cancelled))
            | Progressed::Done(Err(svelpix_update::Error::Cancelled)) => {
                UpdateState::Available(found)
            }
            Progressed::Downloaded(Err(e)) | Progressed::Done(Err(e)) => UpdateState::Failed {
                message: self.update_error(&e),
                found: Some(found),
            },
        };
        #[cfg(windows)]
        if matches!(self.updates.state, UpdateState::Failed { .. }) {
            self.taskbar.controls.state.failed(1);
        }
        if let Some(downloaded) = install {
            self.run_install(downloaded, cx);
        } else if !self.updates.in_progress() {
            // Failed or cancelled: take up what waited.
            self.start_format_comparison(cx);
            self.resume_waiting_work(true, cx);
        }
        cx.notify();
    }

    /// Quit, after any batch that is still running.
    fn quit_for_update(&mut self, cx: &mut Context<Self>) {
        if !self.batch_busy() {
            cx.quit();
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(UI_TICK).await;
                let done = this.update(cx, |this, cx| {
                    let idle = !this.batch_busy();
                    if idle {
                        cx.quit();
                    }
                    idle
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    fn skip_update(&mut self, cx: &mut Context<Self>) {
        if let UpdateState::Available(found) = &self.updates.state {
            self.settings.updates.skipped_version = Some(found.latest.version.to_string());
            self.save();
        }
        self.close_update_dialog(cx);
    }

    /// Close the dialog (Esc). A running download keeps going.
    pub(super) fn close_update_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.updates.dialog {
            return false;
        }
        self.updates.dialog = false;
        if matches!(
            self.updates.state,
            UpdateState::UpToDate | UpdateState::Failed { .. }
        ) {
            self.updates.state = UpdateState::Idle;
        }
        cx.notify();
        true
    }

    /// Title-bar badge while a newer release (not skipped) or an update in
    /// progress exists.
    pub(super) fn render_update_badge(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let label = match &self.updates.state {
            UpdateState::Available(found) if !self.update_skipped(found) => self.t("update-badge"),
            UpdateState::Downloading { .. } | UpdateState::Installing(_) => {
                self.t("update-badge-progress")
            }
            _ => return None,
        };
        Some(
            Button::new("update-badge")
                .small()
                .primary()
                .icon(Icon::new(Symbol::Download))
                .label(label.clone())
                .accessibility_label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.updates.dialog = true;
                    cx.notify();
                })),
        )
    }

    /// Settings card: automatic check, prereleases and "Check now".
    pub(super) fn render_updates_section(
        &self,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let status = match &self.updates.state {
            UpdateState::Checking => self.t("update-checking"),
            UpdateState::Available(found) => self.update_title(found),
            UpdateState::Downloading { .. } | UpdateState::Installing(_) => {
                self.t("update-badge-progress")
            }
            _ => self.t_args("update-current", &[("version", Arg::from(ENGINE_VERSION))]),
        };
        self.section(
            self.t("settings-section-updates"),
            Icon::new(Symbol::Download),
            compact,
            cx,
        )
        .child(
            self.info_switch_row(
                "settings-updates-auto",
                Switch::new("updates-auto")
                    .checked(self.settings.updates.check_automatically)
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.settings.updates.check_automatically = *checked;
                        this.save();
                        this.schedule_update_checks(cx);
                        cx.notify();
                    })),
            ),
        )
        .child(switch_row(
            self.t("settings-updates-prereleases"),
            Switch::new("updates-prereleases")
                .checked(self.settings.updates.prereleases)
                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                    this.settings.updates.prereleases = *checked;
                    this.save();
                    cx.notify();
                })),
        ))
        .child(
            h_flex()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("updates-check-now")
                        .small()
                        .icon(Icon::new(Symbol::RefreshCw))
                        .label(self.t("update-check-now"))
                        .disabled(self.updates.busy())
                        .on_click(cx.listener(|this, _, _, cx| this.check_for_updates(true, cx))),
                ),
        )
    }

    /// The update dialog, above every page.
    pub(super) fn render_update_dialog(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let app = Arg::from(identity().display_name.as_str());
        let release_page = links().repository_page("releases/latest");
        let mut buttons = h_flex().flex_none().gap_2().justify_end().flex_wrap();
        let mut body = v_flex().min_h_0().gap_3().text_sm();
        let mut title = self.t("update-check-now");
        match &self.updates.state {
            UpdateState::Idle | UpdateState::Checking => {
                title = self.t("update-checking");
                body = body.child(Progress::new("update-checking").loading(true));
            }
            UpdateState::UpToDate => {
                body = body.child(self.t_args(
                    "update-up-to-date",
                    &[("app", app.clone()), ("version", Arg::from(ENGINE_VERSION))],
                ));
            }
            UpdateState::Available(found) => {
                title = self.update_title(found);
                body = body
                    .child(div().text_color(muted).child(
                        self.t_args("update-current", &[("version", Arg::from(ENGINE_VERSION))]),
                    ))
                    .child(self.update_notes(found, cx));
                let can_install = found.asset.is_some();
                if !can_install {
                    body = body.child(div().text_color(muted).child(self.t_args(
                        "update-manual",
                        &[("version", Arg::from(found.latest.version.to_string()))],
                    )));
                } else if matches!(
                    self.updates.kind,
                    InstallKind::Deb | InstallKind::Rpm | InstallKind::Pacman
                ) {
                    body = body.child(div().text_color(muted).child(self.t("update-admin-prompt")));
                }
                let busy = self.batch_busy();
                if can_install && busy {
                    body = body.child(
                        div()
                            .text_color(theme.warning)
                            .child(self.t("update-wait-batch")),
                    );
                }
                buttons = buttons
                    .child(
                        Button::new("update-skip")
                            .small()
                            .ghost()
                            .label(self.t("update-skip"))
                            .on_click(cx.listener(|this, _, _, cx| this.skip_update(cx))),
                    )
                    .child(
                        Button::new("update-later")
                            .small()
                            .label(self.t("update-later"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_update_dialog(cx);
                            })),
                    )
                    .when(can_install, |el| {
                        el.child(
                            Button::new("update-install")
                                .small()
                                .primary()
                                .icon(Icon::new(Symbol::Download))
                                .label(self.t("update-install"))
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                        )
                    });
            }
            UpdateState::Downloading { found, done, total } => {
                title = self.update_title(found);
                let percent = if *total == 0 {
                    0.
                } else {
                    (*done as f32 / *total as f32 * 100.).clamp(0., 100.)
                };
                let text = self.t_args(
                    "update-downloading",
                    &[
                        ("done", Arg::from(self.l10n.bytes(*done))),
                        ("total", Arg::from(self.l10n.bytes(*total))),
                    ],
                );
                body = body
                    .child(
                        Progress::new("update-progress")
                            .value(percent)
                            .accessibility_label(text.clone()),
                    )
                    .child(div().text_color(muted).child(text));
                buttons = buttons.child(
                    Button::new("update-cancel")
                        .small()
                        .label(self.t("update-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.updates.cancel.store(true, Ordering::Relaxed);
                            cx.notify();
                        })),
                );
            }
            UpdateState::Installing(found) => {
                title = self.update_title(found);
                body = body
                    .child(Progress::new("update-installing").loading(true))
                    .child(self.t_args("update-installing", &[("app", app.clone())]));
            }
            UpdateState::Failed { message, found } => {
                body = body.child(message.clone());
                if found.is_some() {
                    buttons = buttons.child(
                        Button::new("update-retry")
                            .small()
                            .label(self.t("update-retry"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let state =
                                    std::mem::replace(&mut this.updates.state, UpdateState::Idle);
                                this.updates.state = match state {
                                    UpdateState::Failed {
                                        found: Some(found), ..
                                    } => UpdateState::Available(found),
                                    other => other,
                                };
                                cx.notify();
                            })),
                    );
                }
            }
        }
        let closable = !matches!(self.updates.state, UpdateState::Available(_));
        // Release notes need room to read; the other states are one line.
        let width = if closable { 34. } else { 48. };
        if let Some(url) = release_page.filter(|_| {
            !matches!(
                self.updates.state,
                UpdateState::Checking | UpdateState::Installing(_) | UpdateState::UpToDate
            )
        }) {
            buttons = buttons.child(
                Button::new("update-release-page")
                    .small()
                    .ghost()
                    .icon(Icon::new(Symbol::Github))
                    .label(self.t("update-release-page"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
        if closable && !matches!(self.updates.state, UpdateState::Installing(_)) {
            buttons = buttons.child(
                Button::new("update-close")
                    .small()
                    .label(self.t("update-close"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_update_dialog(cx);
                    })),
            );
        }
        gpui_kit::deferred(
            div()
                .id("update-dialog-overlay")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.35))
                .child(
                    v_flex()
                        .id("update-dialog")
                        .role(Role::Dialog)
                        .aria_label(title.clone())
                        .w(rems(width))
                        .max_w(relative(0.9))
                        .max_h(relative(0.9))
                        .gap_3()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .shadow_lg()
                        .child(
                            h_flex()
                                .flex_none()
                                .gap_2()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(Icon::new(Symbol::Download).text_color(theme.primary))
                                .child(title),
                        )
                        .child(body)
                        .child(buttons),
                ),
        )
        .with_priority(2)
    }

    fn update_notes(&self, found: &Found, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        // The notes take the height the dialog has left and scroll inside it.
        v_flex()
            .min_h_0()
            .gap_1()
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(self.t("update-whats-new")),
            )
            .child(
                // The scrollbar sits on a fixed parent: on the scrolled element
                // itself it would scroll away with the content.
                v_flex()
                    .relative()
                    .min_h_0()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.group_box)
                    .child(
                        div()
                            .id("update-notes")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.updates.notes_scroll)
                            .p_2()
                            // Keep the text clear of the scrollbar.
                            .pr_4()
                            .child(TextView::markdown(
                                "update-notes-text",
                                found.changelog.clone(),
                            )),
                    )
                    .child(div().absolute().inset_0().child(
                        Scrollbar::vertical(&self.updates.notes_scroll).viewport_from_layout(),
                    )),
            )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::app) fn found() -> Box<Found> {
        Box::new(Found {
            latest: Release {
                version: semver::Version::new(9, 0, 0),
                tag: "v9.0.0".into(),
                name: String::new(),
                notes: String::new(),
                url: String::new(),
                prerelease: false,
                published_at: None,
                assets: Vec::new(),
            },
            changelog: "".into(),
            asset: None,
        })
    }
}
