//! Accessibility, processing, integrations and maintenance preferences.
use super::settings::{Group, SettingsChange};
use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
use gpui_kit::component::input::{Input, InputEvent};
use svelpix_runtime::ResourceMode;
use svelpix_runtime::settings::{AccessibilityPref, export_settings, import_settings};

/// Interface sizes offered as buttons and stepped by Ctrl/Cmd +/-.
const SCALE_STEPS: [u16; 8] = [75, 90, 100, 110, 125, 150, 175, 200];

/// The next interface size up (`direction > 0`) or down from `current`.
fn next_scale(current: u16, direction: i8) -> u16 {
    let next = if direction > 0 {
        SCALE_STEPS.iter().copied().find(|&s| s > current)
    } else {
        SCALE_STEPS.iter().rev().copied().find(|&s| s < current)
    };
    next.unwrap_or(current)
        .clamp(UI_SCALE_RANGE.0, UI_SCALE_RANGE.1)
}

/// The format switches sorted by format name (names are the same in every
/// language).
pub(super) fn alphabetical_formats()
-> [svelpix_core::ImageFormat; svelpix_core::ImageFormat::SWITCHABLE.len()] {
    let mut formats = svelpix_core::ImageFormat::SWITCHABLE;
    formats.sort_by_key(|format| format.name());
    formats
}

/// Patterns typed one per line or separated by commas.
fn parse_patterns(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

impl SvelpixApp {
    pub(super) fn high_contrast(&self) -> bool {
        self.settings
            .high_contrast
            .resolve(self.system_high_contrast)
    }

    pub(super) fn apply_motion(&self, cx: &mut App) {
        set_reduce_motion_preference(
            match self.settings.reduced_motion {
                AccessibilityPref::System => ReduceMotionPreference::System,
                AccessibilityPref::On => ReduceMotionPreference::Reduce,
                AccessibilityPref::Off => ReduceMotionPreference::Allow,
            },
            cx,
        );
    }

    pub(super) fn set_scale(&mut self, scale: u16, cx: &mut Context<Self>) {
        let scale = scale.clamp(UI_SCALE_RANGE.0, UI_SCALE_RANGE.1);
        if scale != self.settings.ui_scale {
            self.settings.ui_scale = scale;
            self.save();
            cx.notify();
        }
    }

    pub(super) fn step_scale(&mut self, direction: i8, cx: &mut Context<Self>) {
        self.set_scale(next_scale(self.settings.ui_scale, direction), cx);
    }

    pub(super) fn exclude_input(
        settings: &Settings,
        l10n: &Localizer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let value = settings.exclude.join(", ");
        let placeholder = l10n.t("settings-exclude-placeholder");
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(value)
        });
        let events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let patterns = parse_patterns(&state.read(cx).value());
                let filter = svelpix_runtime::DiscoveryFilter {
                    exclude: patterns.clone(),
                    ..Default::default()
                };
                if filter.is_valid() && patterns != this.settings.exclude {
                    this.settings.exclude = patterns;
                    this.save();
                    cx.notify();
                }
            }
        });
        (state, events)
    }

    /// Apply settings that replaced the current ones (reset or import).
    fn settings_replaced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.sanitize();
        self.save();
        self.sync_watched(cx);
        self.apply_theme(window, cx);
        self.apply_motion(cx);
        self.schedule_update_checks(cx);
        self.refresh_language(window, cx);
        self.sync_language_picker(window, cx);
        self.sync_copy_options(window, cx);
        let exclude = self.settings.exclude.join(", ");
        self.exclude_input
            .update(cx, |s, cx| s.set_value(exclude, window, cx));
        let retention = self.settings.backup_retention_days.to_string();
        self.backup_retention_input
            .update(cx, |s, cx| s.set_value(retention, window, cx));
        self.persist_queue();
        #[cfg(windows)]
        self.ensure_sign_in_startup_reachable();
        cx.notify();
    }

    pub(super) fn reset_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.reset_appearance();
        self.notice = Some(self.t("notice-appearance-reset"));
        self.settings_replaced(window, cx);
        // Last, so that a failure here is what the notice says.
        #[cfg(windows)]
        self.reset_start_at_logon();
    }

    pub(super) fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        self.settings.reset_all();
        self.notice = Some(self.t("notice-settings-reset"));
        self.settings_replaced(window, cx);
        // Last, so that a failure here is what the notice says.
        #[cfg(windows)]
        self.reset_start_at_logon();
    }

    fn export_settings_file(&mut self, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter("TOML", &["toml"])
            .set_file_name(format!("{}-settings.toml", identity().slug))
            .save_file();
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let Some(file) = dialog.await else {
                return;
            };
            let path = file.path().to_path_buf();
            let result = export_settings(&settings, &path);
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(match result {
                    Ok(()) => this.t_args(
                        "notice-settings-exported",
                        &[("path", Arg::from(path.display().to_string()))],
                    ),
                    Err(e) => this.t_args(
                        "notice-settings-export-failed",
                        &[("error", Arg::from(e.to_string()))],
                    ),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn import_settings_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter("TOML", &["toml"])
            .pick_file();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = dialog.await else {
                return;
            };
            let result = import_settings(file.path());
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(imported) => {
                    // The first-run and Explorer choices are this
                    // computer's, not the file's.
                    let onboarding = this.settings.onboarding_complete;
                    let explorer_menu = this.settings.explorer_menu;
                    this.settings = Settings {
                        onboarding_complete: onboarding,
                        explorer_menu,
                        ..imported
                    };
                    this.notice = Some(this.t("notice-settings-imported"));
                    this.settings_replaced(window, cx);
                }
                Err(e) => {
                    this.notice = Some(
                        this.t_args("notice-settings-import-failed", &[("error", Arg::from(e))]),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Three-way System / On / Off buttons for an accessibility preference.
    fn accessibility_choices(
        &self,
        id: &'static str,
        current: AccessibilityPref,
        set: fn(&mut Settings, AccessibilityPref),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        h_flex().gap_1().flex_wrap().children(
            [
                (AccessibilityPref::System, "settings-follow-system"),
                (AccessibilityPref::On, "settings-on"),
                (AccessibilityPref::Off, "settings-off"),
            ]
            .into_iter()
            .enumerate()
            .map(move |(i, (pref, key))| {
                Button::new((id, i))
                    .small()
                    .label(self.t(key))
                    .selected(current == pref)
                    .toggled(current == pref)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        set(&mut this.settings, pref);
                        this.save();
                        this.apply_theme(window, cx);
                        this.apply_motion(cx);
                        cx.notify();
                    }))
            }),
        )
    }

    pub(super) fn render_preference_group(
        &self,
        group: Group,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        let section = |key, icon| self.section(self.t(key), Icon::new(icon), compact, cx);
        let row = |key: &str| {
            h_flex()
                .gap_3()
                .text_sm()
                .flex_wrap()
                .child(div().min_w(rems(10.)).flex_1().child(self.t(key)))
        };
        let note = |text: SharedString| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };

        match group {
            Group::Accessibility => {
                let scale = h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(SCALE_STEPS.into_iter().map(|s| {
                        Button::new(("ui-scale", usize::from(s)))
                            .small()
                            .label(self.l10n.percent(f64::from(s) / 100.))
                            .selected(self.settings.ui_scale == s)
                            .toggled(self.settings.ui_scale == s)
                            .on_click(cx.listener(move |this, _, _, cx| this.set_scale(s, cx)))
                    }));
                section("settings-section-accessibility", IconName::ALargeSmall)
                    .child(self.info_row("settings-ui-scale").child(scale))
                    .child(
                        row("settings-high-contrast").child(self.accessibility_choices(
                            "high-contrast",
                            self.settings.high_contrast,
                            |s, p| s.high_contrast = p,
                            cx,
                        )),
                    )
                    .child(
                        row("settings-reduced-motion").child(self.accessibility_choices(
                            "reduced-motion",
                            self.settings.reduced_motion,
                            |s, p| s.reduced_motion = p,
                            cx,
                        )),
                    )
            }
            Group::Processing => {
                let modes =
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .children(ResourceMode::ALL.into_iter().map(|m| {
                            let key = format!("resource-mode-{}", m.id());
                            Button::new(ElementId::from(key.clone()))
                                .small()
                                .label(self.t(&key))
                                .selected(self.settings.resource_mode == m)
                                .toggled(self.settings.resource_mode == m)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings.resource_mode = m;
                                    this.save();
                                    cx.notify();
                                }))
                        }));
                let maximum = ResourceMode::Maximum.workers(0);
                let selected = self.settings.max_workers;
                let mut choices = vec![0, 1, 2, 4, 8, 12, 16];
                if !choices.contains(&selected) {
                    choices.push(selected);
                    choices.sort_unstable();
                }
                let workers = h_flex().gap_1().flex_wrap().children(
                    choices
                        .into_iter()
                        .filter(|&n| n <= maximum || n == selected)
                        .map(|n| {
                            let label = if n == 0 {
                                self.t("settings-workers-auto")
                            } else {
                                SharedString::from(n.to_string())
                            };
                            Button::new(("max-workers", n))
                                .small()
                                .label(label)
                                .selected(self.settings.max_workers == n)
                                .toggled(self.settings.max_workers == n)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings.max_workers = n;
                                    this.save();
                                    cx.notify();
                                }))
                        }),
                );
                let percents =
                    h_flex()
                        .gap_1()
                        .children(
                            [0.5f64, 1., 2., 5.]
                                .into_iter()
                                .enumerate()
                                .map(|(i, pct)| {
                                    let current = (self.settings.min_savings.percent - pct).abs()
                                        < f64::EPSILON;
                                    Button::new(("min-savings-percent", i))
                                        .small()
                                        .label(self.l10n.percent(pct / 100.))
                                        .selected(current)
                                        .toggled(current)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.settings.min_savings.percent = pct;
                                            this.save();
                                            cx.notify();
                                        }))
                                }),
                        );
                let kib = h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children([0u64, 4, 16, 64].into_iter().map(|k| {
                        let bytes = k * 1024;
                        let current = self.settings.min_savings.bytes == bytes;
                        Button::new(("min-savings-bytes", k as usize))
                            .small()
                            .label(if k == 0 {
                                self.t("settings-min-savings-none")
                            } else {
                                self.l10n.bytes(bytes).into()
                            })
                            .selected(current)
                            .toggled(current)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.min_savings.bytes = bytes;
                                this.save();
                                cx.notify();
                            }))
                    }));
                section("settings-section-processing", IconName::Cpu)
                    .child(self.info_row("settings-resource-mode").child(modes))
                    .child(self.info_row("settings-max-workers").child(workers))
                    .child(
                        self.info_row("settings-min-savings-percent")
                            .child(percents),
                    )
                    .child(row("settings-min-savings-size").child(kib))
                    .child(
                        v_flex()
                            .gap_1()
                            .text_sm()
                            .child(self.t("settings-exclude"))
                            .child(
                                Input::new(&self.exclude_input)
                                    .small()
                                    .aria_label(self.t("settings-exclude")),
                            )
                            .child(note(self.t("settings-exclude-hint"))),
                    )
                    .child(switch_row(
                        self.t("settings-restore-queue"),
                        Switch::new("restore-queue")
                            .checked(self.settings.restore_queue)
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.restore_queue = *checked;
                                this.save();
                                this.persist_queue();
                                cx.notify();
                            })),
                    ))
            }
            Group::Formats => self
                .section(
                    self.info_label("settings-section-formats"),
                    Icon::new(IconName::File),
                    compact,
                    cx,
                )
                .children(alphabetical_formats().map(|format| {
                    let enabled = self.settings.formats.enabled(format);
                    let toggle = self.info_switch_row(
                        &format!("settings-format-{}", format.id()),
                        Switch::new(ElementId::from(format!("format-{}", format.id())))
                            .checked(enabled)
                            .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                                this.settings.formats.set(format, *checked);
                                this.save();
                                cx.notify();
                            })),
                    );
                    use svelpix_core::ImageFormat::{Avif, Jxl, Png};
                    let (key, selected, presets) = match format {
                        Png => (
                            "settings-png-level",
                            Some(self.settings.codecs.png_level),
                            [Some(0), Some(2), Some(6)],
                        ),
                        Avif => (
                            "settings-avif-speed",
                            Some(self.settings.codecs.avif_speed),
                            [Some(10), Some(8), Some(6)],
                        ),
                        Jxl => (
                            "settings-jxl-effort",
                            self.settings.codecs.jxl_effort,
                            [Some(5), None, Some(10)],
                        ),
                        _ => return v_flex().child(toggle),
                    };
                    let choices = [
                        ("settings-codec-faster", presets[0]),
                        ("settings-codec-default", presets[1]),
                        ("settings-codec-higher", presets[2]),
                    ];
                    v_flex().gap_1().child(toggle).child(
                        self.info_row(key).pl_4().child(
                            h_flex()
                                .gap_1()
                                .flex_wrap()
                                .when(!presets.contains(&selected), |row| {
                                    row.child(selected.unwrap_or_default().to_string())
                                })
                                .children(choices.map(|(label, value)| {
                                    Button::new(ElementId::from(format!("{key}-{label}")))
                                        .small()
                                        .label(self.t(label))
                                        .disabled(!enabled)
                                        .selected(value == selected)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            match format {
                                                Png => {
                                                    this.settings.codecs.png_level =
                                                        value.unwrap_or(2)
                                                }
                                                Avif => {
                                                    this.settings.codecs.avif_speed =
                                                        value.unwrap_or(8)
                                                }
                                                Jxl => this.settings.codecs.jxl_effort = value,
                                                _ => return,
                                            }
                                            this.save();
                                            cx.notify();
                                        }))
                                })),
                        ),
                    )
                })),
            Group::Maintenance => section("settings-section-maintenance", IconName::Undo2)
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            Button::new("settings-import")
                                .small()
                                .danger()
                                .icon(IconName::ArrowDown)
                                .label(self.t("action-import-settings"))
                                .track_focus(self.settings_change_focus(SettingsChange::Import))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_settings_change(
                                        SettingsChange::Import,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("settings-export")
                                .small()
                                .icon(IconName::ArrowUp)
                                .label(self.t("action-export-settings"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.export_settings_file(cx)),
                                ),
                        )
                        .child(
                            Button::new("settings-reset-appearance")
                                .small()
                                .danger()
                                .icon(IconName::Palette)
                                .label(self.t("action-reset-appearance"))
                                .track_focus(
                                    self.settings_change_focus(SettingsChange::ResetAppearance),
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_settings_change(
                                        SettingsChange::ResetAppearance,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("settings-reset-all")
                                .small()
                                .danger()
                                .icon(IconName::Undo2)
                                .label(self.t("action-reset-all"))
                                .track_focus(self.settings_change_focus(SettingsChange::ResetAll))
                                .disabled(self.running.is_some())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_settings_change(
                                        SettingsChange::ResetAll,
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
                .child(note(self.t("settings-import-hint"))),
            _ => unreachable!("not a preference group"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These keys are built from format ids, so nothing else notices a missing
    /// one. Parity tests cover the other locales.
    #[test]
    fn every_format_has_a_label_and_hint() {
        let l10n = Localizer::new("en", "App");
        for format in alphabetical_formats() {
            let key = format!("settings-format-{}", format.id());
            assert!(l10n.has_message(&key), "{key}");
            assert!(l10n.has_message(&format!("{key}-hint")), "{key}-hint");
        }
        for format in svelpix_core::ExportFormat::ALL {
            let key = format!("settings-format-{}", format.id());
            assert!(l10n.has_message(&key), "{key}");
        }
    }

    #[test]
    fn scale_steps_and_pattern_parsing() {
        assert_eq!(next_scale(100, 1), 110);
        assert_eq!(next_scale(100, -1), 90);
        assert_eq!(next_scale(200, 1), 200);
        assert_eq!(next_scale(75, -1), 75);
        // A hand-edited value between steps moves to the neighbouring step.
        assert_eq!(next_scale(105, 1), 110);
        assert_eq!(
            parse_patterns(" *.tmp, raw/**\n\n,thumb?.jpg "),
            ["*.tmp", "raw/**", "thumb?.jpg"]
        );
    }
}
