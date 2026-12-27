//! Closing the window while work is in progress: ask first (an in-app
//! dialog in the app's theme), then stop the work and close once it has
//! stopped. A cancelled file is never committed, and the saved queue keeps
//! the unfinished batch so it is restored on the next launch.

use super::*;

impl SvelpixApp {
    /// A batch (optimize or convert) or an update download or install.
    pub(super) fn work_in_progress(&self) -> bool {
        self.running.is_some() || self.watched.running() || self.updates.in_progress()
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn with_initial_window_size(mut self, size: gpui_kit::Size<Pixels>) -> Self {
        self.last_windowed_size = size;
        self
    }

    pub(super) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    pub(super) fn save_window_size(&mut self, window: &Window) {
        if !self.settings.restore_window_size {
            return;
        }
        let bounds = window.window_bounds();
        let size = bounds.get_bounds().size;
        // X11 returns the current bounds even when maximized.
        #[cfg(target_os = "linux")]
        let size = if matches!(bounds, gpui_kit::WindowBounds::Windowed(_)) {
            size
        } else {
            self.last_windowed_size
        };
        self.settings.saved_window_size = Some((
            f32::from(size.width).round() as u32,
            f32::from(size.height).round() as u32,
            matches!(bounds, gpui_kit::WindowBounds::Maximized(_))
                && self.preview_window == PreviewWindow::Unchanged,
        ));
        if let Some(store) = &self.store
            && let Err(error) = store.save(&self.settings)
        {
            log::warn!("saving window size: {error}");
        }
    }

    /// Window close request. Returns whether the window may close now.
    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing {
            return false;
        }
        if !self.work_in_progress() {
            self.close_format_comparison(window, false, cx);
            self.watched.stop();
            self.save_window_size(window);
            return true;
        }
        if !self.close_dialog {
            self.close_dialog = true;
            window.activate_window();
            cx.notify();
        }
        false
    }

    /// Dismiss the close question (Esc or "Keep working").
    pub(super) fn dismiss_close_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.close_dialog {
            return false;
        }
        self.close_dialog = false;
        self.start_format_comparison(cx);
        self.resume_waiting_work(false, cx);
        cx.notify();
        true
    }

    fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog = false;
        self.close_format_comparison(window, false, cx);
        self.watched.stop();
        if !self.work_in_progress() {
            self.save_window_size(window);
            window.remove_window();
            return;
        }
        self.closing = true;
        if let Some(run) = &self.running {
            run.control.cancel.store(true, Ordering::Relaxed);
            run.control.pause.store(false, Ordering::Relaxed);
        }
        self.updates.stop_download();
        self.notice = Some(self.t("notice-closing"));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(UI_TICK).await;
                let closed = this.update_in(cx, |this, window, _| {
                    let idle = !this.work_in_progress();
                    if idle {
                        this.save_window_size(window);
                        window.remove_window();
                    }
                    idle
                });
                if closed.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn render_close_dialog(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        Self::render_alert(
            "close-dialog",
            self.t("close-busy-title"),
            self.t("close-busy-detail"),
            [
                Button::new("close-dialog-quit")
                    .small()
                    .danger()
                    .label(self.t("close-busy-close"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirm_close(window, cx);
                    })),
                Button::new("close-dialog-keep")
                    .small()
                    .primary()
                    .label(self.t("close-busy-keep"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_close_dialog(cx);
                    })),
            ],
            cx,
        )
    }

    /// An in-app question in the app's theme, over a dimmed window that
    /// takes no clicks.
    pub(super) fn render_alert<const N: usize>(
        id: &'static str,
        title: SharedString,
        detail: SharedString,
        buttons: [Button; N],
        cx: &Context<Self>,
    ) -> impl IntoElement + use<N> {
        let theme = cx.theme();
        gpui_kit::deferred(
            div()
                .id(SharedString::from(format!("{id}-overlay")))
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.35))
                .child(
                    v_flex()
                        .id(id)
                        .role(Role::AlertDialog)
                        .aria_label(title.clone())
                        .w(rems(30.))
                        .max_w_full()
                        .gap_3()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .shadow_lg()
                        .child(
                            h_flex()
                                .gap_2()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(Icon::new(IconName::TriangleAlert).text_color(theme.warning))
                                .child(title),
                        )
                        .child(div().text_sm().child(detail))
                        .child(h_flex().gap_2().justify_end().flex_wrap().children(buttons)),
                ),
        )
        .with_priority(3)
    }
}
