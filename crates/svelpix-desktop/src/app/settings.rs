//! Preferences and the retained single-selection language control.
use super::*;
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::{
    IndexPath,
    combobox::{Combobox, ComboboxEvent, ComboboxState},
    searchable_list::SearchableListItem,
};
use gpui_kit::{Anchor, AppContext as _, Entity};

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

    #[cfg(windows)]
    fn logon_startup_row(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let key = "settings-start-at-logon";
        v_flex()
            .gap_1()
            .child(
                self.info_switch_row(
                    key,
                    Switch::new(key)
                        .checked(matches!(self.start_at_logon, Ok(true)))
                        .disabled(self.start_at_logon.is_err())
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            match crate::logon_startup::set_enabled(*checked) {
                                Ok(()) => this.start_at_logon = Ok(*checked),
                                Err(error) => {
                                    log::warn!(
                                        "could not change Windows startup registration: {error}"
                                    );
                                    this.notice = Some(this.t("settings-start-at-logon-error"));
                                }
                            }
                            cx.notify();
                        })),
                ),
            )
            .when(self.start_at_logon.is_err(), |row| {
                row.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.t("settings-start-at-logon-unavailable")),
                )
            })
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
        self.settings_group = group;
        if self.page != Page::Settings {
            self.navigate(Page::Settings, cx);
        } else {
            self.settings_scroll = gpui_kit::ScrollHandle::new();
            self.settings_nav_scroll.scroll_to_item(group as usize);
            if changed {
                self.confirm_reset = false;
            }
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
        match self.settings_group {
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
                    #[cfg(windows)]
                    let startup = Some(self.logon_startup_row(cx));
                    #[cfg(not(windows))]
                    let startup = None::<gpui_kit::Div>;
                    startup
                })
                .child(
                    self.info_switch_row(
                        "settings-start-maximized",
                        Switch::new("settings-start-maximized")
                            .checked(self.settings.start_maximized)
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.start_maximized = *checked;
                                this.save();
                                cx.notify();
                            })),
                    ),
                )
                .children(
                    [
                        (
                            "settings-restore-window-size",
                            self.settings.restore_window_size,
                            (|s: &mut Settings, value: bool| {
                                s.restore_window_size = value;
                                if !value {
                                    s.saved_window_size = None;
                                }
                            }) as fn(&mut Settings, bool),
                        ),
                        (
                            "settings-profile-dropdown",
                            self.settings.profile_dropdown,
                            |s, value| s.profile_dropdown = value,
                        ),
                        (
                            "settings-preview-maximize",
                            self.settings.preview_maximize,
                            |s, value| s.preview_maximize = value,
                        ),
                    ]
                    .into_iter()
                    .map(|(key, checked, set)| {
                        toggle(
                            key,
                            Switch::new(key).checked(checked).on_change(cx.listener(
                                move |this, checked: &bool, _, cx| {
                                    set(&mut this.settings, *checked);
                                    this.save();
                                    cx.notify();
                                },
                            )),
                        )
                    }),
                )
                .into_any_element(),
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
                .child(self.backup_retention_control())
                .into_any_element(),
            Group::Watched => self.render_watched_settings(compact, cx).into_any_element(),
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
                .child(row("settings-history-retention").child(retention_buttons))
                .into_any_element(),
            Group::Updates => self.render_updates_section(compact, cx).into_any_element(),
            Group::About => self.render_about(compact, window, cx).into_any_element(),
            Group::Integrations => self.render_integrations(compact, cx).into_any_element(),
            group => self
                .render_preference_group(group, compact, cx)
                .into_any_element(),
        }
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
