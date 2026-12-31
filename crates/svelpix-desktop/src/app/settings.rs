//! Preferences and the retained single-selection language control.
use super::*;
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::{
    IndexPath,
    combobox::{Combobox, ComboboxEvent, ComboboxState},
    searchable_list::SearchableListItem,
};
use gpui_kit::{Anchor, AppContext as _, Entity};
use svelpix_runtime::settings::ScrollbarPref;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Appearance,
    Accessibility,
    Optimization,
    Formats,
    Processing,
    Watched,
    History,
    Integrations,
    Updates,
    Maintenance,
    About,
}

#[derive(Clone, Copy)]
pub(super) enum SettingsChange {
    Section(Group),
    Import,
    ResetAppearance,
    ResetAll,
}

impl Group {
    pub(super) const ALL: [Self; 11] = [
        Self::Appearance,
        Self::Accessibility,
        Self::Optimization,
        Self::Formats,
        Self::Processing,
        Self::Watched,
        Self::History,
        Self::Integrations,
        Self::Updates,
        Self::Maintenance,
        Self::About,
    ];

    fn presentation(self) -> (&'static str, IconName) {
        match self {
            Self::Appearance => ("settings-section-appearance", IconName::Palette),
            Self::Accessibility => ("settings-section-accessibility", IconName::ALargeSmall),
            Self::Optimization => ("settings-section-queue", IconName::Settings2),
            Self::Formats => ("settings-section-formats", IconName::File),
            Self::Processing => ("settings-section-processing", IconName::Cpu),
            Self::Watched => ("settings-section-watched", IconName::FolderOpen),
            Self::History => ("settings-section-history", IconName::Calendar),
            Self::Integrations => ("settings-section-integrations", IconName::SquareTerminal),
            Self::Updates => ("settings-section-updates", IconName::RefreshCw),
            Self::Maintenance => ("settings-section-maintenance", IconName::Undo2),
            Self::About => ("settings-section-about", IconName::Info),
        }
    }

    fn can_restore_defaults(self) -> bool {
        match self {
            Self::Appearance
            | Self::Accessibility
            | Self::Optimization
            | Self::Formats
            | Self::Processing
            | Self::History
            | Self::Updates => true,
            Self::Integrations => cfg!(windows),
            Self::Watched | Self::Maintenance | Self::About => false,
        }
    }
}

// Keep the button's comparison and its reset on the same field list.
macro_rules! section_preferences {
    ($group:expr, $settings:ident, $fields:ident) => {
        match $group {
            Group::Appearance => $fields!(
                language,
                theme,
                scrollbars,
                restore_window_size,
                tray_icon,
                close_to_tray,
                start_mode,
                profile_dropdown,
                preview_maximize
            ),
            Group::Accessibility => $fields!(ui_scale, high_contrast, reduced_motion),
            Group::Optimization => {
                let unsigned = if $settings.replace_originals {
                    $fields!(unsigned_in_place)
                } else {
                    $fields!(unsigned_copies)
                };
                let general = $fields!(
                    recursive,
                    skip_externally_optimized,
                    reoptimize_copies,
                    discard_hdr,
                    strip_debug_data,
                    optimization_comment,
                    strip_location,
                    strip_metadata,
                    backup_retention_days
                );
                unsigned || general
            }
            Group::Formats => $fields!(formats, codecs),
            Group::Processing => $fields!(
                resource_mode,
                max_workers,
                min_savings,
                exclude,
                restore_queue
            ),
            Group::History => $fields!(history),
            #[cfg(windows)]
            Group::Integrations => $fields!(explorer_menu),
            Group::Updates => $fields!(updates.check_automatically, updates.prereleases),
            #[cfg(not(windows))]
            Group::Integrations => false,
            Group::Watched | Group::Maintenance | Group::About => false,
        }
    };
}

fn section_has_changes(group: Group, settings: &Settings) -> bool {
    let defaults = Settings::default();
    macro_rules! fields {
        ($($($field:ident).+),+) => {
            $(settings.$($field).+ != defaults.$($field).+)||+
        };
    }
    section_preferences!(group, settings, fields)
}

fn restore_section_preferences(group: Group, settings: &mut Settings) {
    let defaults = Settings::default();
    macro_rules! fields {
        ($($($field:ident).+),+) => {{
            $(settings.$($field).+ = defaults.$($field).+;)+
            false
        }};
    }
    section_preferences!(group, settings, fields);
    if group == Group::Appearance && !settings.restore_window_size {
        settings.saved_window_size = None;
    }
}

#[derive(Clone)]
pub(super) struct Language {
    pref: LanguagePref,
    label: SharedString,
}

impl SearchableListItem for Language {
    type Value = LanguagePref;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &LanguagePref {
        &self.pref
    }
}

pub(super) type LanguagePicker = Entity<ComboboxState<Vec<Language>>>;

fn languages(l10n: &Localizer) -> Vec<Language> {
    let system = resolve_language(&LanguagePref::System);
    let native = SHIPPED_LOCALES
        .iter()
        .find(|l| l.tag == system)
        .map_or(system, |l| l.native_name);
    let mut items = vec![Language {
        pref: LanguagePref::System,
        label: l10n
            .t_args(
                "settings-language-system",
                &[("resolved", Arg::from(native))],
            )
            .into(),
    }];
    items.extend(SHIPPED_LOCALES.iter().map(|l| Language {
        pref: LanguagePref::Explicit(l.tag.to_owned()),
        label: l.native_name.into(),
    }));
    items
}

impl SvelpixApp {
    /// A switch row whose explanation (`{key}-hint`) opens from an (i)
    /// button beside the label instead of taking space below it.
    /// The on/off options of the queue settings section; also shown by the quick
    /// toggles popup (Ctrl twice on the queue).
    pub(super) fn general_switches(&self, cx: &Context<Self>) -> [gpui_kit::Div; 9] {
        let listen = |set: fn(&mut Settings, bool)| {
            cx.listener(move |this: &mut Self, checked: &bool, _, cx| {
                set(&mut this.settings, *checked);
                this.save();
                cx.notify();
            })
        };
        let s = &self.settings;
        [
            switch_row(
                self.t("settings-recursive"),
                Switch::new("recursive")
                    .checked(s.recursive)
                    .on_change(listen(|s, v| s.recursive = v)),
            ),
            self.info_switch_row(
                "settings-skip-externally-optimized",
                Switch::new("skip-externally-optimized")
                    .checked(s.skip_externally_optimized)
                    .on_change(listen(|s, v| s.skip_externally_optimized = v)),
            ),
            self.info_switch_row(
                "settings-reoptimize-copies",
                Switch::new("reoptimize-copies")
                    .checked(s.reoptimize_copies)
                    .on_change(listen(|s, v| s.reoptimize_copies = v)),
            ),
            // Copies and replaced originals have separate opt-ins.
            if s.replace_originals {
                self.info_switch_row(
                    "settings-unsigned-in-place",
                    Switch::new("unsigned-in-place")
                        .checked(s.unsigned_in_place)
                        .on_change(listen(|s, v| s.unsigned_in_place = v)),
                )
            } else {
                self.info_switch_row(
                    "settings-unsigned-copies",
                    Switch::new("unsigned-copies")
                        .checked(s.unsigned_copies)
                        .on_change(listen(|s, v| s.unsigned_copies = v)),
                )
            },
            self.info_switch_row(
                "settings-discard-hdr",
                Switch::new("discard-hdr")
                    .checked(s.discard_hdr)
                    .on_change(listen(|s, v| s.discard_hdr = v)),
            ),
            self.info_switch_row(
                "settings-strip-debug-data",
                Switch::new("strip-debug-data")
                    .checked(s.strip_debug_data)
                    .on_change(listen(|s, v| s.strip_debug_data = v)),
            ),
            self.info_switch_row(
                "settings-optimization-comment",
                Switch::new("optimization-comment")
                    .checked(s.optimization_comment)
                    .on_change(listen(|s, v| s.optimization_comment = v)),
            ),
            self.info_switch_row(
                "settings-strip-location",
                Switch::new("strip-location")
                    // Removing all metadata includes the location.
                    .checked(s.strip_location || s.strip_metadata)
                    .disabled(s.strip_metadata)
                    .on_change(listen(|s, v| s.strip_location = v)),
            ),
            self.info_switch_row(
                "settings-strip-metadata",
                Switch::new("strip-metadata")
                    .checked(s.strip_metadata)
                    .on_change(listen(|s, v| s.strip_metadata = v)),
            ),
        ]
    }

    pub(super) fn jpeg_only_label(&self, key: &str) -> SharedString {
        self.t_args(
            "settings-jpeg-only-label",
            &[("label", Arg::from(self.l10n.t(key)))],
        )
    }

    /// A label with an (i) button beside it that opens `{key}-hint`.
    pub(super) fn info_label(&self, key: &str) -> gpui_kit::Div {
        let label = match key {
            "settings-skip-externally-optimized"
            | "settings-strip-debug-data"
            | "settings-unsigned-in-place" => self.jpeg_only_label(key),
            _ => self.t(key),
        };
        h_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(div().min_w_0().child(label.clone()))
            .child(self.info_hint(key, label))
    }

    /// The (i) button beside a label; hovering it shows the `{key}-hint`
    /// message under the label as its title.
    pub(super) fn info_hint(&self, key: &str, label: SharedString) -> HoverCard {
        let hint = self.t(&format!("{key}-hint"));
        let (title, body) = (label.clone(), hint.clone());
        HoverCard::new(ElementId::from(format!("{key}-info")))
            .anchor(Anchor::TopLeft)
            .open_delay(Duration::from_millis(200))
            .close_delay(Duration::from_millis(80))
            .trigger(
                Button::new(ElementId::from(format!("{key}-info-button")))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(Symbol::Info).small())
                    .accessibility_label(format!("{label}. {hint}")),
            )
            .w(rems(24.))
            .content(move |_, _, _| {
                v_flex()
                    .w_full()
                    .gap_1()
                    .text_sm()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                    .child(body.clone())
            })
    }

    /// A section title that stands out, with an icon, while its setting is
    /// `changed` from the default.
    pub(super) fn option_title(
        &self,
        key: &'static str,
        changed: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        h_flex()
            .gap_1()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .when(changed, |row| {
                let tip = self.t("option-changed");
                row.text_color(theme.primary).child(
                    div()
                        .id(ElementId::from(format!("{key}-changed")))
                        .child(Icon::new(Symbol::SlidersHorizontal).small())
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                .build(window, cx)
                        }),
                )
            })
            .child(self.t(key))
    }

    pub(super) fn info_switch_row(&self, key: &str, switch: Switch) -> gpui_kit::Div {
        let label = self.t(key);
        h_flex()
            .gap_3()
            .text_sm()
            .child(self.info_label(key))
            .child(switch.accessibility_label(label))
    }

    /// A label with its (i) button and, on the same line, room for the
    /// choices. They move below the label when the line is too narrow.
    pub(super) fn info_row(&self, key: &str) -> gpui_kit::Div {
        h_flex()
            .gap_3()
            .text_sm()
            .flex_wrap()
            .child(self.info_label(key).min_w(rems(10.)))
    }

    fn logon_startup_row(&self, cx: &Context<Self>) -> gpui_kit::Div {
        use crate::logon_startup::LogonStart;

        let available = self.settings.tray_icon && self.tray.available();
        let current = self.start_at_logon.as_ref().ok().copied();
        let (title, unavailable) = if cfg!(windows) {
            (
                "settings-start-at-logon",
                "settings-start-at-logon-unavailable",
            )
        } else {
            (
                "settings-start-at-login",
                "settings-start-at-login-unavailable",
            )
        };
        let choices = [
            (LogonStart::Off, "settings-off"),
            (LogonStart::Minimized, "start-mode-minimized"),
            (LogonStart::Tray, "start-mode-tray"),
        ];
        v_flex()
            .gap_1()
            .child(
                self.info_row(title)
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .children(choices.map(|(mode, label)| {
                                let selected = current == Some(mode);
                                let disabled = self.start_at_logon.is_err()
                                    || (mode == LogonStart::Tray && !available);
                                Button::new(("start-at-logon", mode as usize))
                                    .small()
                                    .label(self.t(label))
                                    .selected(selected)
                                    .toggled(selected)
                                    .disabled(disabled)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_start_at_logon(mode);
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            .when(self.start_at_logon.is_err(), |row| {
                row.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.t(unavailable)),
                )
            })
    }

    pub(super) fn set_start_at_logon(&mut self, mode: crate::logon_startup::LogonStart) {
        match crate::logon_startup::set_mode(mode) {
            Ok(()) => self.start_at_logon = Ok(mode),
            Err(error) => {
                log::warn!("could not change the startup registration: {error}");
                self.notice = Some(self.logon_startup_error(&error));
            }
        }
    }

    fn logon_startup_error(&self, error: &std::io::Error) -> SharedString {
        use crate::logon_startup::Refused;

        match error
            .get_ref()
            .and_then(|error| error.downcast_ref::<Refused>())
        {
            Some(Refused::Foreign(path)) => self.t_args(
                "settings-start-at-login-foreign",
                &[("path", Arg::from(path.display().to_string()))],
            ),
            Some(Refused::Temporary) => self.t("settings-start-at-login-temporary"),
            None if cfg!(windows) => self.t("settings-start-at-logon-error"),
            None => self.t("settings-start-at-login-error"),
        }
    }

    pub(super) fn ensure_sign_in_startup_reachable(&mut self) {
        if self.settings.tray_icon {
            return;
        }
        if let Ok(current) = self.start_at_logon {
            let next = crate::logon_startup::when_tray_disabled(current);
            if next != current {
                self.set_start_at_logon(next);
            }
        }
    }

    fn restore_defaults_button(&self, cx: &Context<Self>) -> Option<gpui_kit::Div> {
        let group = self.settings_group;
        if !group.can_restore_defaults() {
            return None;
        }
        let label = self.t("action-restore-section-defaults");
        let changed = section_has_changes(group, &self.settings);
        let changed = changed || (group == Group::Appearance && self.start_at_logon_needs_reset());
        #[cfg(windows)]
        let changed = changed || (group == Group::Integrations && self.cli_path_needs_reset());
        #[cfg(windows)]
        let changed = changed && (group != Group::Integrations || !self.integrations_path_busy());
        Some(
            h_flex().pt_2().justify_end().child(
                Button::new("settings-restore-section-defaults")
                    .small()
                    .danger()
                    .icon(IconName::Undo2)
                    .label(label.clone())
                    .accessibility_label(label)
                    .track_focus(&self.settings_restore_focus)
                    .disabled(!changed)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_settings_change(SettingsChange::Section(group), window, cx);
                    })),
            ),
        )
    }

    pub(super) fn settings_change_focus(&self, change: SettingsChange) -> &FocusHandle {
        match change {
            SettingsChange::Section(_) => &self.settings_restore_focus,
            SettingsChange::Import => &self.maintenance_action_focus[0],
            SettingsChange::ResetAppearance => &self.maintenance_action_focus[1],
            SettingsChange::ResetAll => &self.maintenance_action_focus[2],
        }
    }

    pub(super) fn confirm_settings_change(
        &mut self,
        change: SettingsChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_restore_pending = Some(change);
        self.settings_restore_cancel_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_restore_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(change) = self.settings_restore_pending.take() else {
            return false;
        };
        self.settings_change_focus(change).focus(window, cx);
        cx.notify();
        true
    }

    pub(super) fn render_restore_section_dialog(
        &self,
        change: SettingsChange,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (title, detail, action) = match change {
            SettingsChange::Section(group) => (
                self.t_args(
                    "settings-restore-section-title",
                    &[("section", Arg::from(self.l10n.t(group.presentation().0)))],
                ),
                "settings-restore-section-detail",
                "action-confirm-restore-section",
            ),
            SettingsChange::Import => (
                self.t("settings-import-confirm-title"),
                "settings-import-confirm-detail",
                "action-import-settings",
            ),
            SettingsChange::ResetAppearance => (
                self.t("action-reset-appearance"),
                "settings-reset-appearance-detail",
                "action-reset-appearance",
            ),
            SettingsChange::ResetAll => (
                self.t("action-reset-all"),
                "settings-reset-all-detail",
                "action-reset-all",
            ),
        };
        let dismiss = || {
            cx.listener(|this, _, window, cx| {
                this.dismiss_restore_section(window, cx);
            })
        };
        let detail = self.t(detail);
        let startup = if cfg!(windows) {
            "settings-reset-all-startup"
        } else {
            "settings-reset-all-login"
        };
        let detail = if matches!(
            change,
            SettingsChange::ResetAll
                | SettingsChange::ResetAppearance
                | SettingsChange::Section(Group::Appearance)
        ) {
            format!("{detail} {}", self.t(startup)).into()
        } else {
            detail
        };
        Self::render_alert_with_close(
            "settings-restore-section-dialog",
            title,
            detail,
            [
                Button::new("settings-restore-cancel")
                    .small()
                    .outline()
                    .label(self.t("action-cancel"))
                    .track_focus(&self.settings_restore_cancel_focus)
                    .on_click(dismiss()),
                Button::new("settings-restore-confirm")
                    .small()
                    .danger()
                    .label(self.t(action))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(change) = this.settings_restore_pending.take() {
                            this.settings_change_focus(change).focus(window, cx);
                            match change {
                                SettingsChange::Section(group) => {
                                    this.restore_section(group, window, cx);
                                    this.settings_nav_focus[group as usize].focus(window, cx);
                                }
                                SettingsChange::Import => this.import_settings_file(window, cx),
                                SettingsChange::ResetAppearance => {
                                    this.reset_appearance(window, cx)
                                }
                                SettingsChange::ResetAll => this.reset_all(window, cx),
                            }
                            cx.notify();
                        }
                    })),
            ],
            Some((
                &self.settings_restore_dialog_focus,
                Button::new("settings-restore-close")
                    .small()
                    .ghost()
                    .icon(IconName::Close)
                    .accessibility_label(self.t("action-close"))
                    .on_click(dismiss()),
            )),
            cx,
        )
    }

    fn start_at_logon_needs_reset(&self) -> bool {
        matches!(&self.start_at_logon, Ok(mode) if *mode != crate::logon_startup::LogonStart::DEFAULT)
    }

    pub(super) fn reset_start_at_logon(&mut self) {
        if self.start_at_logon_needs_reset() {
            self.set_start_at_logon(crate::logon_startup::LogonStart::DEFAULT);
        }
    }

    fn restore_section(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        let restore_queue = self.settings.restore_queue;
        restore_section_preferences(group, &mut self.settings);
        self.save();
        match group {
            Group::Appearance => {
                self.apply_theme(window, cx);
                self.refresh_language(window, cx);
                self.sync_language_picker(window, cx);
                self.reset_start_at_logon();
            }
            Group::Accessibility => {
                self.apply_theme(window, cx);
                self.apply_motion(cx);
            }
            Group::Optimization => {
                let days = self.settings.backup_retention_days.to_string();
                self.backup_retention_input
                    .update(cx, |input, cx| input.set_value(days, window, cx));
            }
            Group::Processing => {
                let patterns = self.settings.exclude.join(", ");
                self.exclude_input
                    .update(cx, |input, cx| input.set_value(patterns, window, cx));
                if restore_queue != self.settings.restore_queue {
                    self.persist_queue();
                }
            }
            #[cfg(windows)]
            Group::Integrations => self.restore_cli_path(cx),
            Group::Updates => self.schedule_update_checks(cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn language_picker(
        pref: &LanguagePref,
        l10n: &Localizer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (LanguagePicker, Subscription) {
        let items = languages(l10n);
        let selected = match pref {
            LanguagePref::System => 0,
            LanguagePref::Explicit(_) => {
                let resolved = LanguagePref::Explicit(l10n.locale().to_owned());
                items
                    .iter()
                    .position(|item| item.pref == resolved)
                    .unwrap_or_default()
            }
        };
        let picker =
            cx.new(|cx| ComboboxState::new(items, vec![IndexPath::new(selected)], window, cx));
        let events = cx.subscribe_in(
            &picker,
            window,
            |this, _, event: &ComboboxEvent<Vec<Language>>, window, cx| {
                if let ComboboxEvent::Change(values) = event
                    && let Some(pref) = values.first()
                {
                    this.settings.language = pref.clone();
                    this.save();
                    this.refresh_language(window, cx);
                    cx.notify();
                }
            },
        );
        (picker, events)
    }

    pub(super) fn sync_language_picker(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.language.update(cx, |picker, cx| {
            picker.set_items(languages(&self.l10n), window, cx);
            picker.set_selected_values(std::slice::from_ref(&self.settings.language), window, cx);
        });
    }

    fn theme_choices(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex().gap_2().flex_wrap().children(
            [
                (ThemePref::System, "theme-system"),
                (ThemePref::Light, "theme-light"),
                (ThemePref::Dark, "theme-dark"),
            ]
            .into_iter()
            .map(|(pref, key)| {
                let selected = self.settings.theme == pref;
                let label = self.t(key);
                Button::new(key)
                    .outline()
                    .size(rems(6.))
                    .p_1()
                    .selected(selected)
                    .toggled(selected)
                    .accessibility_label(label.clone())
                    .child(
                        v_flex()
                            .gap_2()
                            .items_center()
                            .child(theme_preview(pref))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_xs()
                                    .when(selected, |row| {
                                        row.text_color(theme.primary)
                                            .child(Icon::new(IconName::Check).xsmall())
                                    })
                                    .child(label),
                            ),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.set_theme(pref, window, cx)),
                    )
            }),
        )
    }

    fn scrollbar_choices(&self, cx: &Context<Self>) -> impl IntoElement {
        h_flex().gap_1().flex_wrap().children(
            [
                (ScrollbarPref::System, "settings-scrollbars-system"),
                (ScrollbarPref::Always, "settings-scrollbars-always"),
                (
                    ScrollbarPref::WhileScrolling,
                    "settings-scrollbars-while-scrolling",
                ),
            ]
            .into_iter()
            .map(|(pref, key)| {
                let selected = self.settings.scrollbars == pref;
                Button::new(key)
                    .small()
                    .label(self.t(key))
                    .selected(selected)
                    .toggled(selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.scrollbars = pref;
                        this.save();
                        crate::theme::apply_scrollbars(pref, cx);
                        cx.notify();
                    }))
            }),
        )
    }

    /// A titled settings card; the title is a localized key or a ready label.
    pub(super) fn section(
        &self,
        title: impl IntoElement,
        icon: Icon,
        compact: bool,
        cx: &App,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        v_flex()
            .p_4()
            .gap_3()
            .when(compact, |section| section.p_3().gap_2())
            .flex_shrink_0()
            .rounded_lg()
            .bg(theme.group_box)
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon.text_color(theme.primary))
                    .child(title),
            )
    }

    pub(super) fn open_settings_group(&mut self, group: Group, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            return;
        }
        let changed = self.settings_group != group;
        if changed {
            self.settings_restore_pending = None;
        }
        self.settings_group = group;
        if self.page != Page::Settings {
            self.navigate(Page::Settings, cx);
        } else {
            self.settings_scroll = gpui_kit::ScrollHandle::new();
            self.settings_nav_scroll.scroll_to_item(group as usize);
            if changed && group == Group::Integrations {
                self.open_integrations(cx);
            }
            cx.notify();
        }
    }

    pub(super) fn render_settings_page(
        &self,
        compact: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let navigation = v_flex()
            .id("settings-navigation")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.settings_nav_scroll)
            .p_2()
            .gap_1()
            .children(Group::ALL.into_iter().map(|group| {
                let (key, icon) = group.presentation();
                let label = self.t(key);
                let selected = self.settings_group == group;
                Button::new(key)
                    .ghost()
                    .w_full()
                    .h_auto()
                    .flex_shrink_0()
                    .track_focus(&self.settings_nav_focus[group as usize])
                    .py_2()
                    .selected(selected)
                    .toggled(selected)
                    .accessibility_label(label.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(div().flex_shrink_0().child(Icon::new(icon).small()))
                            .child(div().min_w_0().flex_1().whitespace_normal().child(label)),
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_settings_group(group, cx)),
                    )
            }));
        h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .relative()
                    .w((window.viewport_size().width * 0.36).min(window.rem_size() * 14.))
                    .flex_shrink_0()
                    .min_h_0()
                    .border_r_1()
                    .border_color(theme.border)
                    .bg(theme.group_box)
                    .child(navigation)
                    .vertical_scrollbar(&self.settings_nav_scroll),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(
                        v_flex()
                            .id("settings-scroll")
                            .size_full()
                            .p_4()
                            .when(compact, |panel| panel.p_2())
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll)
                            .child(
                                div()
                                    .w_full()
                                    .max_w(rems(58.))
                                    .mx_auto()
                                    .flex_shrink_0()
                                    .child(self.render_settings_group(compact, window, cx)),
                            ),
                    )
                    .vertical_scrollbar(&self.settings_scroll),
            )
    }

    fn render_settings_group(
        &self,
        compact: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let retention_buttons =
            h_flex()
                .gap_1()
                .flex_wrap()
                .children([30u32, 90, 365, 0].into_iter().map(|days| {
                    let label = if days == 0 {
                        self.t("settings-history-forever")
                    } else {
                        self.t_args(
                            "settings-history-days",
                            &[("days", Arg::from(u64::from(days)))],
                        )
                    };
                    Button::new(("retention", days as usize))
                        .small()
                        .label(label)
                        .selected(self.settings.history.retention_days == days)
                        .toggled(self.settings.history.retention_days == days)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.history.retention_days = days;
                            this.save();
                            cx.notify();
                        }))
                }));

        let section = |key, icon| self.section(self.t(key), Icon::new(icon), compact, cx);
        let row = |key| {
            h_flex()
                .gap_3()
                .flex_wrap()
                .text_sm()
                .child(div().min_w(rems(10.)).flex_1().child(self.t(key)))
        };
        let toggle = |key, switch| switch_row(self.t(key), switch);
        let output = self.settings.output_dir.as_ref().map_or_else(
            || self.t("label-output-not-set"),
            |p| p.display().to_string().into(),
        );
        let card = match self.settings_group {
            Group::Appearance => section("settings-section-appearance", IconName::Palette)
                .child(
                    h_flex()
                        .items_start()
                        .gap_4()
                        .flex_wrap()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(rems(12.))
                                .gap_2()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .text_sm()
                                        .child(Icon::new(IconName::Globe).small())
                                        .child(self.t("settings-language")),
                                )
                                .child(
                                    Combobox::new(&self.language).w_full().menu_max_h(rems(20.)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_2()
                                .min_w_0()
                                .max_w_full()
                                .child(div().text_sm().child(self.t("settings-theme")))
                                .child(self.theme_choices(cx)),
                        ),
                )
                .children({
                    let [icon, close, start] = self.tray_settings(cx);
                    [icon, close, self.logon_startup_row(cx), start]
                })
                .child(toggle(
                    "settings-restore-window-size",
                    Switch::new("settings-restore-window-size")
                        .checked(self.settings.restore_window_size)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.restore_window_size = *checked;
                            if !*checked {
                                this.settings.saved_window_size = None;
                            }
                            this.save();
                            cx.notify();
                        })),
                ))
                .child(
                    self.info_row("settings-scrollbars")
                        .child(self.scrollbar_choices(cx)),
                )
                .child(
                    self.info_switch_row(
                        "settings-profile-dropdown",
                        Switch::new("settings-profile-dropdown")
                            .checked(self.settings.profile_dropdown)
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.profile_dropdown = *checked;
                                this.save();
                                cx.notify();
                            })),
                    ),
                )
                .child(toggle(
                    "settings-preview-maximize",
                    Switch::new("settings-preview-maximize")
                        .checked(self.settings.preview_maximize)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.preview_maximize = *checked;
                            this.save();
                            cx.notify();
                        })),
                )),
            Group::Optimization => section("settings-section-queue", IconName::Settings2)
                .child(
                    h_flex()
                        .gap_3()
                        .text_sm()
                        .child(div().min_w_0().child(self.t("settings-output")))
                        .child(
                            div()
                                .id("settings-destination")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_right()
                                .text_color(theme.muted_foreground)
                                .child(output.clone())
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(output.clone())
                                        .build(window, cx)
                                }),
                        )
                        .child(
                            Button::new("settings-choose-output")
                                .small()
                                .icon(IconName::FolderOpen)
                                .label(self.t(if self.settings.output_dir.is_some() {
                                    "action-change-output"
                                } else {
                                    "action-choose-output"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.choose_output(cx))),
                        ),
                )
                .children(self.general_switches(cx))
                .child(self.backup_retention_control()),
            Group::Watched => self.render_watched_settings(compact, cx),
            Group::History => section("settings-section-history", IconName::Calendar)
                .child(toggle(
                    "settings-history-enabled",
                    Switch::new("history-enabled")
                        .checked(self.settings.history.enabled)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.history.enabled = *checked;
                            this.save();
                            cx.notify();
                        })),
                ))
                .child(toggle(
                    "settings-history-privacy",
                    Switch::new("history-privacy")
                        .checked(self.settings.history.privacy_mode)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.history.privacy_mode = *checked;
                            this.save();
                            cx.notify();
                        })),
                ))
                .child(row("settings-history-retention").child(retention_buttons)),
            Group::Updates => self.render_updates_section(compact, cx),
            Group::About => return self.render_about(compact, window, cx).into_any_element(),
            Group::Integrations => self.render_integrations(compact, cx),
            group => self.render_preference_group(group, compact, cx),
        };
        card.children(self.restore_defaults_button(cx))
            .into_any_element()
    }
}

/// A miniature of the workspace and its right-hand inspector. System shows both palettes.
fn theme_preview(pref: ThemePref) -> impl IntoElement {
    let left = crate::theme::surfaces(pref == ThemePref::Dark);
    let right = crate::theme::surfaces(pref != ThemePref::Light);
    h_flex()
        .w(rems(4.75))
        .h_12()
        .items_stretch()
        .child(
            v_flex()
                .flex_1()
                .bg(left.background)
                .rounded_l_md()
                .p_1()
                .gap_1()
                .child(div().rounded_sm().h_2().bg(left.panel))
                .child(
                    h_flex()
                        .flex_1()
                        .rounded_sm()
                        .justify_center()
                        .bg(left.panel)
                        .child(
                            Icon::new(IconName::GalleryVerticalEnd)
                                .small()
                                .text_color(left.primary),
                        ),
                ),
        )
        .child(
            v_flex()
                .w_7()
                .rounded_r_md()
                .bg(right.panel)
                .gap_1()
                .p_1()
                .child(div().h_1().rounded_sm().bg(right.muted))
                .child(div().h_1().rounded_sm().bg(right.primary))
                .child(div().h_1().rounded_sm().bg(right.muted))
                .child(div().flex_1())
                .child(div().h_2().rounded_sm().bg(right.primary)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_runtime::ResourceMode;
    use svelpix_runtime::settings::{AccessibilityPref, StartMode, WatchedFolder};

    #[test]
    fn section_resets_leave_other_preferences_and_user_data_intact() {
        let defaults = Settings::default();
        let mut edited = Settings {
            language: LanguagePref::Explicit("fr".into()),
            theme: ThemePref::Dark,
            scrollbars: ScrollbarPref::Always,
            tray_icon: false,
            close_to_tray: true,
            start_mode: StartMode::Minimized,
            restore_window_size: true,
            saved_window_size: Some((1200, 900, false)),
            profile_dropdown: true,
            preview_maximize: false,
            ui_scale: 125,
            high_contrast: AccessibilityPref::On,
            reduced_motion: AccessibilityPref::On,
            output_dir: Some("user/output".into()),
            backup_folder: Some("user/backups".into()),
            watched_folders: vec![WatchedFolder {
                path: "user/watched".into(),
                ..WatchedFolder::default()
            }],
            active_custom: Some("My profile".into()),
            custom_profiles: [("My profile".into(), Default::default())].into(),
            unsigned_copies: true,
            unsigned_in_place: true,
            strip_metadata: true,
            backup_retention_days: 90,
            resource_mode: ResourceMode::Quiet,
            max_workers: 2,
            exclude: vec!["*.tmp".into()],
            restore_queue: false,
            explorer_menu: Some(true),
            ..defaults.clone()
        };
        edited.history.retention_days = 90;
        edited.history.privacy_mode = true;
        edited.formats.png = !defaults.formats.png;
        edited.codecs.jxl_effort = Some(5);
        edited.min_savings.bytes = 1024;
        edited.updates.check_automatically = false;
        edited.updates.prereleases = true;
        edited.updates.skipped_version = Some("1.2.3".into());
        edited.updates.last_check = Some(123);

        for group in Group::ALL {
            let mut expected = edited.clone();
            match group {
                Group::Appearance => {
                    expected.language = defaults.language.clone();
                    expected.theme = defaults.theme;
                    expected.scrollbars = defaults.scrollbars;
                    expected.tray_icon = defaults.tray_icon;
                    expected.close_to_tray = defaults.close_to_tray;
                    expected.start_mode = defaults.start_mode;
                    expected.restore_window_size = defaults.restore_window_size;
                    expected.saved_window_size = defaults.saved_window_size;
                    expected.profile_dropdown = defaults.profile_dropdown;
                    expected.preview_maximize = defaults.preview_maximize;
                }
                Group::Accessibility => {
                    expected.ui_scale = defaults.ui_scale;
                    expected.high_contrast = defaults.high_contrast;
                    expected.reduced_motion = defaults.reduced_motion;
                }
                Group::Optimization => {
                    expected.unsigned_copies = defaults.unsigned_copies;
                    expected.strip_metadata = defaults.strip_metadata;
                    expected.backup_retention_days = defaults.backup_retention_days;
                }
                Group::Formats => {
                    expected.formats = defaults.formats;
                    expected.codecs = defaults.codecs;
                }
                Group::Processing => {
                    expected.resource_mode = defaults.resource_mode;
                    expected.max_workers = defaults.max_workers;
                    expected.min_savings = defaults.min_savings;
                    expected.exclude.clone_from(&defaults.exclude);
                    expected.restore_queue = defaults.restore_queue;
                }
                Group::History => expected.history.clone_from(&defaults.history),
                #[cfg(windows)]
                Group::Integrations => expected.explorer_menu = defaults.explorer_menu,
                Group::Updates => {
                    expected.updates.check_automatically = defaults.updates.check_automatically;
                    expected.updates.prereleases = defaults.updates.prereleases;
                }
                _ => {}
            }

            assert_eq!(
                section_has_changes(group, &edited),
                group.can_restore_defaults()
            );
            let mut actual = edited.clone();
            restore_section_preferences(group, &mut actual);
            assert_eq!(actual, expected, "{}", group.presentation().0);
            assert!(!section_has_changes(group, &actual));
        }
    }

    #[test]
    fn optimization_resets_the_visible_unsigned_option_in_replacement_mode() {
        let mut settings = Settings {
            replace_originals: true,
            unsigned_in_place: true,
            unsigned_copies: true,
            ..Settings::default()
        };
        assert!(section_has_changes(Group::Optimization, &settings));
        restore_section_preferences(Group::Optimization, &mut settings);
        assert!(!section_has_changes(Group::Optimization, &settings));
        assert!(settings.replace_originals);
        assert!(settings.unsigned_copies);
    }
}
