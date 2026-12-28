//! Application navigation shares the draggable title bar with the platform controls.
use super::*;
use gpui_kit::component::{
    TitleBar,
    tab::{Tab, TabBar},
};

impl SvelpixApp {
    pub(super) fn render_header(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let pages = [
            (Page::Queue, "nav-queue", Symbol::Images),
            (Page::Convert, "nav-convert", Symbol::ArrowRightLeft),
            (Page::Statistics, "nav-statistics", Symbol::ChartColumn),
            (Page::History, "settings-section-history", Symbol::Calendar),
        ];
        // Settings lives beside the window controls, so no tab is selected there.
        let selected = pages.iter().position(|(page, ..)| *page == self.page);
        let compact = window.viewport_size().width < window.rem_size() * 62.;
        let narrow = window.viewport_size().width < window.rem_size() * 48.;
        let tabs = TabBar::new("workspace-tabs")
            .underline()
            .large()
            .when_some(selected, |bar, ix| bar.selected_index(ix))
            .children(pages.iter().map(|(_, key, icon)| {
                Tab::new()
                    .aria_label(self.t(key))
                    .when(!narrow, |tab| tab.label(self.t(key)))
                    .prefix(Icon::new(*icon).small())
                    .disabled(self.editor.is_some() || self.format_comparison.visible())
            }))
            .on_click(cx.listener(move |this, index: &usize, _, cx| {
                if let Some((page, ..)) = pages.get(*index) {
                    this.navigate(*page, cx);
                }
            }));
        let id = identity();
        let bar = TitleBar::new()
            .h(rems(2.75))
            .bg(theme.group_box)
            .border_color(theme.border)
            .when(cfg!(windows), |bar| bar.window_controls(false))
            .child(
                h_flex()
                    .gap_2()
                    .when(!narrow, |brand| brand.min_w(rems(12.)))
                    .flex_shrink_0()
                    .child(
                        img(self.logo.clone())
                            .size_8()
                            .object_fit(ObjectFit::Contain),
                    )
                    .when(!narrow, |brand| {
                        brand
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(id.display_name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(svelpix_core::identity::ENGINE_VERSION),
                            )
                    })
                    .when(id.provisional && !compact, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(self.t("app-provisional-name")),
                        )
                    }),
            )
            .child(div().flex_1().min_w_0())
            // Only the tabs themselves leave the caption drag hitbox: the
            // container fits its content, so empty bar space stays draggable.
            .child(div().occlude().flex_none().child(tabs))
            .child(div().flex_1().min_w_0());
        let settings_label = self.t("action-settings");
        let controls = h_flex()
            .occlude()
            .pr_2()
            .gap_2()
            .children(self.render_update_badge(cx))
            .children(self.render_watch_indicator(cx))
            .child(self.render_help_menu(cx))
            .child(
                Button::new("open-settings")
                    .ghost()
                    .selected(self.page == Page::Settings)
                    .toggled(self.page == Page::Settings)
                    .disabled(self.editor.is_some() || self.format_comparison.visible())
                    .icon(Icon::new(Symbol::Settings))
                    .accessibility_label(settings_label.clone())
                    .tooltip_with_action(settings_label, &ToggleSettings, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(cx))),
            );
        #[cfg(windows)]
        let controls = {
            let label = self.t(if self.pinned {
                "window-unpin"
            } else {
                "window-pin"
            });
            controls
                // Pin acts on the window, so it groups with the window buttons.
                .child(div().w(px(1.)).h_5().bg(theme.border))
                .child(
                    Button::new("pin-window")
                        .ghost()
                        .selected(self.pinned)
                        .toggled(self.pinned)
                        .icon(Icon::new(if self.pinned {
                            Symbol::PinOff
                        } else {
                            Symbol::Pin
                        }))
                        .accessibility_label(label.clone())
                        .tooltip(label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if set_topmost(window, !this.pinned) {
                                this.pinned = !this.pinned;
                            } else {
                                this.notice = Some(this.t("window-pin-failed"));
                            }
                            cx.notify();
                        })),
                )
        };
        let bar = bar
            .on_close_window(cx.listener(|this, _, window, cx| this.request_close(window, cx)))
            .child(controls);
        #[cfg(windows)]
        let bar = bar.child(crate::window_controls::window_controls(
            &self.l10n, window, cx,
        ));
        bar
    }
}

// Resolve the GPUI handle among this thread's windows without assuming focus
// or constructing a WinSafe handle from an unchecked pointer.
#[cfg(windows)]
fn own_hwnd(window: &Window) -> Option<winsafe::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winsafe::{EnumThreadWindows, GetCurrentThreadId};

    let Ok(RawWindowHandle::Win32(raw)) =
        HasWindowHandle::window_handle(window).map(|w| w.as_raw())
    else {
        return None;
    };
    let mut target = None;
    EnumThreadWindows(GetCurrentThreadId(), |hwnd| {
        if hwnd.ptr() as isize == raw.hwnd.get() {
            target = Some(hwnd);
        }
        true
    })
    .ok()?;
    target
}

#[cfg(windows)]
fn set_topmost(window: &Window, pinned: bool) -> bool {
    use winsafe::{HwndPlace, POINT, SIZE, co};

    let Some(hwnd) = own_hwnd(window) else {
        return false;
    };
    let place = if pinned {
        co::HWND_PLACE::TOPMOST
    } else {
        co::HWND_PLACE::NOTOPMOST
    };
    hwnd.SetWindowPos(
        HwndPlace::Place(place),
        POINT::default(),
        SIZE::default(),
        co::SWP::NOMOVE | co::SWP::NOSIZE | co::SWP::NOACTIVATE,
    )
    .is_ok()
}

/// Hide the window and its taskbar button, or show it again. Returns whether
/// that was requested.
#[cfg(windows)]
pub(super) fn set_visible(window: &Window, visible: bool) -> bool {
    let command = if visible {
        winsafe::co::SW::SHOW
    } else {
        winsafe::co::SW::HIDE
    };
    let Some(hwnd) = own_hwnd(window) else {
        return false;
    };
    // Posted, like GPUI's own changes, so it is handled outside this update.
    let _ = hwnd.ShowWindowAsync(command);
    true
}

/// Maximize the window for a comparison. True when it was not maximized
/// before, so [`restore_window`] should undo it afterwards.
pub(super) fn maximize_window(window: &Window) -> bool {
    if window.is_maximized() || window.is_fullscreen() {
        return false;
    }
    // GPUI's own maximize posts the change (ShowWindowAsync on Windows); a
    // synchronous resize from inside an event leaves the window unpainted.
    window.zoom_window();
    true
}

/// Undo [`maximize_window`] unless the user already restored the window.
pub(super) fn restore_window(window: &Window) {
    #[cfg(windows)]
    if let Some(hwnd) = own_hwnd(window).filter(|h| h.IsZoomed()) {
        // Posted, like GPUI's maximize, so GPUI handles the resize normally.
        let _ = hwnd.ShowWindowAsync(winsafe::co::SW::RESTORE);
    }
    #[cfg(not(windows))]
    if window.is_maximized() {
        // Zoom toggles back where the platform supports it.
        window.zoom_window();
    }
}
