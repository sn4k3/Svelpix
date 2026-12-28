//! Minimize, maximize/restore and close buttons with names from our catalogs.
//! GPUI Kit's own buttons lack several shipped languages. Windows handles the
//! clicks and snap layouts through each button's control area.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Role, SharedString, Window, WindowControlArea, div, px};
use svelpix_i18n::Localizer;

/// For a title bar built with `window_controls(false)`, as its last child.
pub fn window_controls(l10n: &Localizer, window: &Window, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let button =
        |id: &'static str, label: &str, icon: IconName, area: WindowControlArea, danger: bool| {
            let hover_bg = if danger {
                theme.danger
            } else {
                theme.secondary_hover
            };
            let active_bg = if danger {
                theme.danger_active
            } else {
                theme.secondary_active
            };
            let hover_fg = if danger {
                theme.danger_foreground
            } else {
                theme.secondary_foreground
            };
            div()
                .id(id)
                .occlude()
                .role(Role::Button)
                .aria_label(SharedString::from(l10n.t(label)))
                .flex()
                .w(px(34.))
                .h_full()
                .flex_shrink_0()
                .justify_center()
                .items_center()
                .window_control_area(area)
                .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                .active(move |style| style.bg(active_bg).text_color(hover_fg))
                .child(Icon::new(icon).small())
        };
    let (max_id, max_label, max_icon) = if window.is_maximized() {
        ("window-restore", "window-restore", IconName::WindowRestore)
    } else {
        (
            "window-maximize",
            "window-maximize",
            IconName::WindowMaximize,
        )
    };
    h_flex()
        .id("window-controls")
        .h_full()
        .flex_shrink_0()
        .items_center()
        .child(button(
            "window-minimize",
            "window-minimize",
            IconName::WindowMinimize,
            WindowControlArea::Min,
            false,
        ))
        .child(button(
            max_id,
            max_label,
            max_icon,
            WindowControlArea::Max,
            false,
        ))
        .child(button(
            "window-close",
            "action-close",
            IconName::WindowClose,
            WindowControlArea::Close,
            true,
        ))
}
