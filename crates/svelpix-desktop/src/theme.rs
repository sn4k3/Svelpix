//! Shared surface, action and chart colors, applied after each GPUI mode change.
#[cfg(windows)]
use gpui_kit::Window;
use gpui_kit::{
    App, Hsla,
    component::{Theme, scroll::ScrollbarMode},
    rgb,
};
use svelpix_runtime::settings::ScrollbarPref;

/// The same surface tokens drive the window and the small appearance previews.
pub struct Surfaces {
    pub background: Hsla,
    pub panel: Hsla,
    pub muted: Hsla,
    pub primary: Hsla,
}

pub fn surfaces(dark: bool) -> Surfaces {
    let color = |light, night| rgb(if dark { night } else { light }).into();
    Surfaces {
        background: color(0xf3f6fa, 0x101418),
        panel: color(0xffffff, 0x1a2027),
        muted: color(0xe6edf4, 0x2b3541),
        primary: color(0x0866bf, 0x79bdff),
    }
}

/// Gold for the original-format marker, with contrast on light and dark surfaces.
pub fn original_format_gold(dark: bool) -> Hsla {
    rgb(if dark { 0xffcf4a } else { 0x8c5c00 }).into()
}

/// Theme and contrast from the settings, for a window outside the main app.
#[cfg(windows)]
pub fn apply_settings(settings: &svelpix_runtime::Settings, window: &mut Window, cx: &mut App) {
    use gpui_kit::component::ThemeMode;
    use svelpix_runtime::ThemePref;
    match settings.theme {
        ThemePref::System => Theme::sync_system_appearance(Some(window), cx),
        ThemePref::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemePref::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    apply(cx);
    apply_scrollbars(settings.scrollbars, cx);
    if settings.high_contrast.resolve(system_high_contrast()) {
        apply_high_contrast(cx);
    }
}

pub fn apply_scrollbars(pref: ScrollbarPref, cx: &mut App) {
    let mode = match pref {
        ScrollbarPref::System => match (
            cfg!(target_os = "windows"),
            cfg!(target_os = "macos"),
            cx.should_auto_hide_scrollbars(),
        ) {
            (true, _, false) | (_, true, false) => ScrollbarMode::Always,
            (_, true, true) => ScrollbarMode::Scrolling,
            // Windows reveals auto-hidden scrollbars on hover. Linux uses
            // that same convention because GPUI has no desktop-wide preference.
            _ => ScrollbarMode::Hover,
        },
        ScrollbarPref::Always => ScrollbarMode::Always,
        ScrollbarPref::WhileScrolling => ScrollbarMode::Scrolling,
    };
    if Theme::global(cx).scrollbar_mode != mode {
        Theme::set_scrollbar_mode(mode, cx);
    }
}

pub fn apply(cx: &mut App) {
    Theme::update(cx, |theme| {
        let dark = theme.is_dark();
        let color = |light, night| rgb(if dark { night } else { light }).into();
        let surfaces = surfaces(dark);
        theme.background = surfaces.background;
        theme.group_box = surfaces.panel;
        theme.foreground = color(0x182330, 0xedf3fa);
        theme.muted_foreground = color(0x556575, 0xa9b8c8);
        theme.muted = surfaces.muted;
        theme.border = color(0xdce4ec, 0x323e4a);
        theme.input = color(0xbecbd9, 0x526476);
        theme.primary = surfaces.primary;
        theme.primary_hover = color(0x0756a3, 0x98ceff);
        theme.primary_active = color(0x094982, 0x5aafff);
        theme.primary_foreground = color(0xffffff, 0x081d30);
        theme.ring = theme.primary;
        theme.accent = color(0xe2efff, 0x173650);
        theme.accent_foreground = theme.primary;
        theme.list_hover = theme.accent;
        theme.button = theme.group_box;
        theme.button_foreground = theme.foreground;
        theme.button_hover = color(0xeff6ff, 0x243342);
        theme.button_active = theme.accent;
        theme.button_primary = theme.primary;
        theme.button_primary_active = theme.primary_active;
        theme.button_primary_foreground = theme.primary_foreground;
        theme.button_primary_hover = theme.primary_hover;
        theme.switch = theme.input;
        theme.slider_bar = theme.primary;
        theme.slider_thumb = theme.group_box;
        theme.secondary_active = theme.accent;
        theme.chart_1 = color(0x3287df, 0x70b6ff);
        theme.chart_2 = color(0x10948c, 0x46d6bb);
        theme.success = color(0x04756a, 0x58dec2);
        theme.danger = color(0xbb304c, 0xff8ba3);
        theme.button_danger_foreground = theme.danger;
    });
}

/// Colors that tell kinds of things apart in charts, in a fixed order: each
/// kind keeps its color whatever else is shown. Checked for color vision
/// deficiencies on both panel colors.
pub fn categories(cx: &App) -> [Hsla; 8] {
    let hex: [u32; 8] = if Theme::global(cx).is_dark() {
        [
            0x338ced, 0xe76624, 0x00a888, 0xd28e05, 0xe24d8b, 0x0aac23, 0x9887ef, 0xeb6263,
        ]
    } else {
        [
            0x257de0, 0xf47230, 0x00b894, 0xf2a600, 0xee7fac, 0x008a17, 0x6a4ce2, 0xec4647,
        ]
    };
    hex.map(|color| rgb(color).into())
}

/// Stronger text, borders and focus rings for high-contrast mode. Surfaces
/// become pure white or black so every token keeps at least 7:1 contrast.
pub fn apply_high_contrast(cx: &mut App) {
    Theme::update(cx, |theme| {
        let dark = theme.is_dark();
        let color = |light, night| rgb(if dark { night } else { light }).into();
        theme.background = color(0xffffff, 0x000000);
        theme.group_box = theme.background;
        theme.button = theme.background;
        theme.foreground = color(0x000000, 0xffffff);
        theme.button_foreground = theme.foreground;
        theme.muted_foreground = color(0x1f2933, 0xe6e6e6);
        theme.muted = color(0xd9d9d9, 0x333333);
        theme.border = color(0x000000, 0xffffff);
        theme.input = theme.border;
        theme.primary = color(0x0040a0, 0x9fd3ff);
        theme.primary_foreground = color(0xffffff, 0x000000);
        theme.button_primary = theme.primary;
        theme.button_primary_foreground = theme.primary_foreground;
        theme.ring = color(0xb00060, 0xffd700);
        theme.accent = color(0xcfe3ff, 0x1c3a5c);
        theme.accent_foreground = theme.foreground;
        theme.list_hover = theme.accent;
        theme.success = color(0x005a32, 0x7dffcf);
        theme.danger = color(0x9b0020, 0xffa0b4);
        theme.button_danger_foreground = theme.danger;
    });
}

/// The operating system's high-contrast setting, where it is exposed.
#[cfg(windows)]
pub fn system_high_contrast() -> bool {
    use winsafe::{HKEY, RegistryValue, co};
    // HCF_HIGHCONTRASTON (0x1) in the "Flags" string of the accessibility key.
    const HCF_HIGHCONTRASTON: u32 = 0x1;
    match HKEY::CURRENT_USER.RegGetValue(
        Some("Control Panel\\Accessibility\\HighContrast"),
        Some("Flags"),
        co::RRF::RT_ANY,
    ) {
        Ok(RegistryValue::Sz(s)) => s
            .trim()
            .parse::<u32>()
            .is_ok_and(|flags| flags & HCF_HIGHCONTRASTON != 0),
        Ok(RegistryValue::Dword(flags)) => flags & HCF_HIGHCONTRASTON != 0,
        _ => false,
    }
}

/// Not exposed on this platform; the explicit setting still applies.
#[cfg(not(windows))]
pub fn system_high_contrast() -> bool {
    false
}
