//! Hiding the main window to the tray, bringing it back, and the requests
//! that arrive from outside it: later launches and the tray menu.
//!
//! Windows and macOS keep the window and hide it. Linux has no way to hide
//! one, so there the window is closed and opened again with the same view.

use super::*;
use crate::instance::Request;
use crate::tray::{Command, Event, Menu, closes_to_tray};
use gpui_kit::{AnyWindowHandle, AsyncApp};
use svelpix_runtime::settings::StartMode;

/// What the app is started with besides its settings.
pub(crate) struct External {
    pub launch: Launch,
    pub requests: async_channel::Receiver<Request>,
    pub tray: Tray,
}

/// State that belongs to one window, built again when Linux reopens it.
pub(super) struct WindowParts {
    pub language: settings::LanguagePicker,
    pub convert_background: Entity<gpui_kit::base::ColorPickerState>,
    pub queue_copies: copy_options::CopyOptions,
    pub convert_copies: copy_options::CopyOptions,
    pub search: Entity<InputState>,
    pub history_search: Entity<InputState>,
    pub exclude_input: Entity<InputState>,
    pub backup_retention_input: Entity<InputState>,
    pub subscriptions: Vec<Subscription>,
}

/// The app, while no window owns it.
#[cfg(target_os = "linux")]
struct Windowless {
    _app: Entity<SvelpixApp>,
}

#[cfg(target_os = "linux")]
impl gpui_kit::Global for Windowless {}

/// The tray menu before there is a window.
pub(crate) fn tray_menu(settings: &Settings) -> Menu {
    menu(
        &Localizer::new(
            resolve_language(&settings.language),
            &identity().display_name,
        ),
        None,
    )
}

fn menu(l10n: &Localizer, watching: Option<bool>) -> Menu {
    Menu {
        tooltip: identity().display_name.clone(),
        open: l10n.t("tray-open"),
        watch: l10n.t("tray-watch"),
        watching,
        updates: l10n.t("update-check-now"),
        settings: l10n.t("action-settings"),
        quit: l10n.t("tray-quit"),
    }
}

impl SvelpixApp {
    pub(super) fn window_parts(
        settings: &Settings,
        l10n: &Localizer,
        settings_nav_focus: &[FocusHandle],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> WindowParts {
        let bounds_changed = cx.observe_window_bounds(window, |this, window, _| {
            #[cfg(target_os = "linux")]
            if let gpui_kit::WindowBounds::Windowed(bounds) = window.window_bounds() {
                this.last_windowed_size = bounds.size;
            }
            this.preview_window = match (this.preview_window, window.is_maximized()) {
                (PreviewWindow::Maximizing, true) => PreviewWindow::Maximized,
                (PreviewWindow::Maximized | PreviewWindow::Restoring, false) => {
                    PreviewWindow::Unchanged
                }
                (PreviewWindow::RestoreAfterMaximize, true) => {
                    title_bar::restore_window(window);
                    PreviewWindow::Restoring
                }
                (state, _) => state,
            };
        });
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_high_contrast = crate::theme::system_high_contrast();
            this.apply_theme(window, cx);
        });
        // OS language changes are picked up when the window regains focus
        // (no reliable cross-platform change notification; see docs).
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.settings.language == LanguagePref::System {
                this.refresh_language(window, cx);
            }
            if window.is_window_active() {
                #[cfg(target_os = "macos")]
                {
                    // Also shown again from the Dock or the app switcher.
                    this.hidden = false;
                }
                // The icon may have come back since the last look.
                if this.settings.tray_icon && this.tray.available() != this.tray.check() {
                    cx.notify();
                }
                let system = crate::theme::system_high_contrast();
                if system != this.system_high_contrast {
                    this.system_high_contrast = system;
                    this.apply_theme(window, cx);
                    cx.notify();
                }
            }
        });
        let (language, language_events) =
            Self::language_picker(&settings.language, l10n, window, cx);
        let (convert_background, convert_background_events) =
            Self::convert_background_picker(&settings.convert, window, cx);
        let (queue_copies, queue_copies_events) =
            Self::copy_options_inputs(settings, Worklist::Queue, window, cx);
        let (convert_copies, convert_copies_events) =
            Self::copy_options_inputs(settings, Worklist::Convert, window, cx);
        let (search, search_events) = Self::search_input(l10n, window, cx);
        let history_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(l10n.t("settings-history-search")));
        let history_search_events =
            cx.subscribe(&history_search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.load_history_page(0, HISTORY_SEARCH_DELAY, cx);
                }
            });
        let (exclude_input, exclude_events) = Self::exclude_input(settings, l10n, window, cx);
        let (backup_retention_input, backup_retention_events) =
            Self::backup_retention_input(settings, window, cx);
        let mut subscriptions = vec![
            appearance,
            bounds_changed,
            activation,
            language_events,
            convert_background_events,
            search_events,
            history_search_events,
            exclude_events,
            backup_retention_events,
        ];
        subscriptions.extend(queue_copies_events);
        subscriptions.extend(convert_copies_events);
        subscriptions.extend(settings_nav_focus.iter().enumerate().map(|(index, focus)| {
            cx.on_focus(focus, window, move |this, _, cx| {
                this.settings_nav_scroll.scroll_to_item(index);
                cx.notify();
            })
        }));
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| this.should_close(window, cx))
                .unwrap_or(true)
        });
        WindowParts {
            language,
            convert_background,
            queue_copies,
            convert_copies,
            search,
            history_search,
            exclude_input,
            backup_retention_input,
            subscriptions,
        }
    }

    /// Bring the icon and its menu in line with the settings, the language
    /// and the watched folders. Runs after every change, so it compares first.
    pub(super) fn sync_tray(&mut self) {
        if !self.settings.tray_icon {
            self.tray_state = None;
            self.tray.hide();
            return;
        }
        let state = (self.l10n.locale(), self.watched.watching());
        if self.tray_state != Some(state) {
            self.tray_state = Some(state);
            self.tray.show(menu(&self.l10n, state.1));
        }
    }

    /// Hide the window instead of closing it. Returns whether that was
    /// possible: the settings ask for it and the tray icon is really there.
    pub(super) fn hide_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shown = self.tray.check();
        if !closes_to_tray(&self.settings, shown) {
            return false;
        }
        #[cfg(windows)]
        if !title_bar::set_visible(window, false) {
            return false;
        }
        self.dismiss_close_dialog(cx);
        self.save_window_size(window);
        // Inspectors close with the main window.
        for other in cx.windows() {
            if other != self.window {
                let _ = other.update(cx, |_, window, _| window.remove_window());
            }
        }
        #[cfg(target_os = "macos")]
        cx.hide();
        #[cfg(target_os = "linux")]
        {
            self.reopen_size = Some(self.window_size(window));
            self.leave_window(window, cx);
        }
        self.hidden = true;
        true
    }

    /// Close the window but keep the app: jobs and watched folders go on.
    #[cfg(target_os = "linux")]
    pub(super) fn leave_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_format_comparison(window, true, cx);
        if self.preview.is_some() {
            self.close_preview(window, cx);
        }
        self.preview_window = PreviewWindow::Unchanged;
        self.editor = None;
        self.query.clear();
        cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
        let app = Windowless { _app: cx.entity() };
        cx.set_global(app);
        window.remove_window();
    }

    /// Continue in a new window.
    #[cfg(target_os = "linux")]
    fn enter_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parts = Self::window_parts(
            &self.settings,
            &self.l10n,
            &self.settings_nav_focus,
            window,
            cx,
        );
        self.language = parts.language;
        self.convert_background = parts.convert_background;
        self.queue_copies = parts.queue_copies;
        self.convert_copies = parts.convert_copies;
        self.search = parts.search;
        self.history_search = parts.history_search;
        self.exclude_input = parts.exclude_input;
        self.backup_retention_input = parts.backup_retention_input;
        self._window_subscriptions = parts.subscriptions;
        self.window = window.window_handle();
        self.apply_theme(window, cx);
        self.focus_handle.focus(window, cx);
        if self.page == Page::History {
            // The search box is empty again.
            self.load_history_page(0, Duration::ZERO, cx);
        }
    }

    /// Show the window, wherever it is, and return it.
    async fn reveal(app: &Entity<Self>, cx: &mut AsyncApp) -> gpui_kit::Result<AnyWindowHandle> {
        #[cfg(target_os = "linux")]
        if app.read_with(cx, |this, _| this.hidden) {
            let view = app.clone();
            cx.update(|cx| {
                let this = view.read(cx);
                let settings = &this.settings;
                let saved = settings
                    .saved_window_size
                    .filter(|_| settings.restore_window_size);
                let maximized = settings.start_maximized && this.reopen_size.is_none();
                let options = crate::window_options(this.reopen_size.or(saved), maximized, cx);
                gpui_kit::open_window(options, cx, move |window, cx| {
                    view.update(cx, |this, cx| this.enter_window(window, cx));
                    view
                })
            })
            .await?;
            cx.update(|cx| {
                cx.set_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
                cx.remove_global::<Windowless>();
            });
        }
        let window = app.read_with(cx, |this, _| this.window);
        window.update(cx, |_, window, cx| {
            app.update(cx, |this, _| {
                let hidden = std::mem::take(&mut this.hidden);
                // Activating the window shows it the first time.
                #[cfg(windows)]
                if hidden && !std::mem::take(&mut this.unshown) {
                    title_bar::set_visible(window, true);
                }
                #[cfg(not(windows))]
                let _ = hidden;
            });
            #[cfg(target_os = "macos")]
            cx.activate(true);
            window.activate_window();
        })?;
        Ok(window)
    }

    pub(super) async fn handle(
        app: &Entity<Self>,
        request: Request,
        cx: &mut AsyncApp,
    ) -> gpui_kit::Result<()> {
        match request {
            Request::Launch(launch) => {
                let window = Self::reveal(app, cx).await?;
                if !launch.paths.is_empty() {
                    window.update(cx, |_, window, cx| {
                        app.update(cx, |this, cx| {
                            if this.preview.is_some() {
                                this.close_preview(window, cx);
                            }
                            this.open_launch(launch, cx);
                        });
                    })?;
                }
            }
            Request::Tray(Event::Command(Command::Open)) => {
                Self::reveal(app, cx).await?;
            }
            Request::Tray(Event::Command(Command::ToggleWatching)) => {
                app.update(cx, |this, cx| this.toggle_watched_pause(cx));
            }
            Request::Tray(Event::Command(Command::CheckForUpdates)) => {
                Self::reveal(app, cx).await?;
                app.update(cx, |this, cx| this.check_for_updates(true, cx));
            }
            Request::Tray(Event::Command(Command::Settings)) => {
                Self::reveal(app, cx).await?;
                app.update(cx, |this, cx| this.navigate(Page::Settings, cx));
            }
            Request::Tray(Event::Command(Command::Quit)) => Self::quit(app, cx).await?,
            #[cfg(target_os = "linux")]
            Request::Tray(Event::HostChanged) => app.update(cx, |this, cx| {
                this.tray.check();
                if this.hidden && !this.tray.available() {
                    // Panels restart; wait before showing the window.
                    let report = this.tray.host_lost_reporter();
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(HOST_GRACE).await;
                        report();
                    })
                    .detach();
                }
                cx.notify();
            }),
            #[cfg(target_os = "linux")]
            Request::Tray(Event::HostLost) => {
                if app.update(cx, |this, _| this.hidden && !this.tray.check()) {
                    Self::reveal(app, cx).await?;
                }
            }
        }
        Ok(())
    }

    /// Quit from the tray: like closing the window, with the window shown
    /// when there is something to ask.
    async fn quit(app: &Entity<Self>, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
        let busy = app.read_with(cx, |this, _| this.closing || this.work_in_progress());
        #[cfg(target_os = "linux")]
        if !busy && app.read_with(cx, |this, _| this.hidden) {
            app.update(cx, |this, cx| {
                this.watched.stop();
                cx.quit();
            });
            return Ok(());
        }
        let window = if busy {
            Self::reveal(app, cx).await?
        } else {
            app.read_with(cx, |this, _| this.window)
        };
        window.update(cx, |_, window, cx| {
            app.update(cx, |this, cx| this.request_quit(window, cx));
        })
    }

    /// The tray icon and the two choices that need it.
    pub(super) fn tray_settings(&self, cx: &Context<Self>) -> [gpui_kit::Div; 3] {
        let available = self.settings.tray_icon && self.tray.available();
        let icon = v_flex()
            .gap_1()
            .child(
                self.info_switch_row(
                    "settings-tray-icon",
                    Switch::new("settings-tray-icon")
                        .checked(self.settings.tray_icon)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.tray_icon = *checked;
                            if !*checked && this.settings.start_mode == StartMode::Tray {
                                this.settings.start_mode = StartMode::Minimized;
                            }
                            this.save();
                            cx.notify();
                        })),
                ),
            )
            .when(self.settings.tray_icon && !available, |row| {
                row.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.t("settings-tray-unavailable")),
                )
            });
        let close = self.info_switch_row(
            "settings-close-to-tray",
            Switch::new("settings-close-to-tray")
                .checked(self.settings.close_to_tray)
                .disabled(!available)
                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                    this.settings.close_to_tray = *checked;
                    this.save();
                    cx.notify();
                })),
        );
        let start = h_flex()
            .gap_3()
            .text_sm()
            .flex_wrap()
            .child(self.info_label("settings-start-mode"))
            .child(
                h_flex().gap_1().flex_wrap().children(
                    [
                        (StartMode::Window, "start-mode-window"),
                        (StartMode::Minimized, "start-mode-minimized"),
                        (StartMode::Tray, "start-mode-tray"),
                    ]
                    .map(|(mode, key)| {
                        let selected = self.settings.start_mode == mode;
                        Button::new(key)
                            .small()
                            .label(self.t(key))
                            .selected(selected)
                            .toggled(selected)
                            .disabled(mode == StartMode::Tray && !available)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.start_mode = mode;
                                this.save();
                                cx.notify();
                            }))
                    }),
                ),
            );
        [icon, close, start]
    }
}

/// How long the desktop's tray may be gone before a hidden window returns.
#[cfg(target_os = "linux")]
const HOST_GRACE: Duration = Duration::from_secs(5);
