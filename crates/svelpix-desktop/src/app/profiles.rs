//! Draft settings are local to the editor until Save. Running batches retain
//! the policy they started with.
use super::*;
use gpui_kit::component::{
    hover_card::HoverCard,
    input::{Input, InputState},
    slider::{Slider, SliderEvent, SliderState, SliderValue},
};
use gpui_kit::{Anchor, AppContext as _, Entity, StyleRefinement};
use svelpix_core::{CustomProfile, Sampling, policy::QuantTables};
use svelpix_runtime::is_valid_profile_name;

const SAMPLING_OPTIONS: [(Sampling, &str); 4] = [
    (Sampling::Source, "profile-source"),
    (Sampling::Full, "profile-444"),
    (Sampling::HalfHorizontal, "profile-422"),
    (Sampling::HalfBoth, "profile-420"),
];
const TABLE_OPTIONS: [(QuantTables, &str); 3] = [
    (QuantTables::Robidoux, "profile-robidoux"),
    (QuantTables::AnnexK, "profile-annex"),
    (QuantTables::MsSsim, "profile-msssim"),
];

/// The modal editor shown in place of the main view.
pub(super) enum Editor {
    Profile(ProfileEditor),
    Resize(super::resize::ResizeEditor),
}

pub(super) struct ProfileEditor {
    original: Option<String>,
    name: Entity<InputState>,
    quality: Entity<SliderState>,
    score: Entity<SliderState>,
    params: CustomProfile,
    error: Option<&'static str>,
    confirm_delete: bool,
    _subscriptions: Vec<Subscription>,
}

impl SvelpixApp {
    pub(super) fn edit_profile(
        &mut self,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = &self.settings.custom_profiles;
        let params = original
            .as_ref()
            .and_then(|name| saved.get(name))
            .copied()
            .unwrap_or_default();
        let name = original.clone().unwrap_or_else(|| {
            (1..=saved.len() + 1)
                .map(|n| {
                    self.t_args("profile-default-name", &[("count", Arg::from(n))])
                        .to_string()
                })
                .find(|name| !saved.contains_key(name))
                .unwrap_or_default()
        });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        // Adaptive profiles edit a range (floor and ceiling), fixed ones a value.
        let quality = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(100.)
                .step(1.)
                .default_value(quality_value(params))
        });
        let score = cx.new(|_| {
            SliderState::new()
                .min(50.)
                .max(100.)
                .step(1.)
                .default_value(f32::from(params.min_score))
        });
        let subscriptions = [&quality, &score]
            .into_iter()
            .map(|state| cx.subscribe(state, |_, _, _: &SliderEvent, cx| cx.notify()))
            .collect();
        self.editor = Some(Editor::Profile(ProfileEditor {
            original,
            name,
            quality,
            score,
            params,
            error: None,
            confirm_delete: false,
            _subscriptions: subscriptions,
        }));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Ctrl+Enter: save whichever editor is open.
    pub(super) fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.editor {
            Some(Editor::Profile(_)) => self.save_profile(window, cx),
            Some(Editor::Resize(_)) => self.save_resize(window, cx),
            None => {}
        }
    }

    pub(super) fn render_any_editor(
        &self,
        editor: &Editor,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        match editor {
            Editor::Profile(e) => self.render_editor(e, cx).into_any_element(),
            Editor::Resize(e) => self.render_resize_editor(e, cx).into_any_element(),
        }
    }

    fn save_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editor::Profile(editor)) = self.editor.as_mut() else {
            return;
        };
        let name = editor.name.read(cx).value().trim().to_owned();
        editor.error = if !is_valid_profile_name(&name) {
            Some("profile-invalid-name")
        } else if editor.original.as_ref() != Some(&name)
            && self.settings.custom_profiles.contains_key(&name)
        {
            Some("profile-duplicate")
        } else {
            None
        };
        if editor.error.is_some() {
            cx.notify();
            return;
        }
        let quality = editor.quality.read(cx).value();
        let params = CustomProfile {
            quality: quality.end().round() as u8,
            min_quality: if quality.is_range() {
                quality.start().round() as u8
            } else {
                editor.params.min_quality
            },
            min_score: editor.score.read(cx).value().end().round() as u8,
            ..editor.params
        };
        if let Some(old) = &editor.original {
            self.settings.custom_profiles.remove(old);
            // Convert keeps a renamed profile selected.
            if self.settings.convert.active_custom.as_ref() == Some(old) {
                self.settings.convert.active_custom = Some(name.clone());
            }
        }
        self.settings.custom_profiles.insert(name.clone(), params);
        self.settings.active_custom = Some(name);
        self.save();
        self.close_editor(window, cx);
    }

    fn remove_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editor::Profile(editor)) = self.editor.as_mut() else {
            return;
        };
        let Some(name) = &editor.original else { return };
        if !editor.confirm_delete {
            editor.confirm_delete = true;
            cx.notify();
            return;
        }
        self.settings.custom_profiles.remove(name);
        if self.settings.active_custom.as_ref() == Some(name) {
            self.settings.active_custom = None;
        }
        if self.settings.convert.active_custom.as_ref() == Some(name) {
            self.settings.convert.active_custom = None;
        }
        self.save();
        self.close_editor(window, cx);
    }

    pub(super) fn custom_description(&self, p: CustomProfile) -> SharedString {
        self.t_args(
            if p.adaptive {
                "profile-summary-adaptive"
            } else {
                "profile-summary"
            },
            &[
                ("quality", Arg::from(u64::from(p.quality))),
                ("min", Arg::from(u64::from(p.min_quality.min(p.quality)))),
                ("score", Arg::from(u64::from(p.min_score))),
            ],
        )
    }

    pub(super) fn encoding_details(&self, profile: Profile) -> SharedString {
        match profile {
            Profile::Lossless => self.t("profile-tip-lossless"),
            Profile::Custom(p) => {
                let sampling = SAMPLING_OPTIONS.into_iter().find(|(s, _)| *s == p.sampling);
                let tables = TABLE_OPTIONS.into_iter().find(|(t, _)| *t == p.tables);
                self.t_args(
                    if p.adaptive {
                        "profile-tip-custom-adaptive"
                    } else {
                        "profile-tip-custom"
                    },
                    &[
                        ("quality", Arg::from(u64::from(p.quality))),
                        ("min", Arg::from(u64::from(p.min_quality.min(p.quality)))),
                        (
                            "sampling",
                            Arg::from(self.l10n.t(sampling.map_or("profile-source", |v| v.1))),
                        ),
                        (
                            "tables",
                            Arg::from(self.l10n.t(tables.map_or("profile-robidoux", |v| v.1))),
                        ),
                        (
                            "coding",
                            Arg::from(self.l10n.t(if p.progressive {
                                "profile-progressive"
                            } else {
                                "profile-sequential"
                            })),
                        ),
                    ],
                )
            }
            _ => {
                let (low, high) = svelpix_core::optimize::ADAPTIVE_QUALITY_RANGE;
                self.t_args(
                    "profile-tip-adaptive",
                    &[
                        ("low", Arg::from(u64::from(low))),
                        ("high", Arg::from(u64::from(high))),
                        ("count", Arg::from(profile.candidate_budget())),
                    ],
                )
            }
        }
    }

    pub(super) fn profile_tooltip(
        &self,
        profile: Profile,
        name: SharedString,
        button: Button,
    ) -> HoverCard {
        let (id, description, style) = match profile {
            Profile::Custom(_) => (
                format!("custom-tip-{name}"),
                self.t("profile-tip-custom-desc"),
                StyleRefinement::default().flex_1().min_w_0(),
            ),
            _ => (
                format!("profile-tip-{}", profile.id()),
                self.t(&format!("profile-{}-desc", profile.id().replace('_', "-"))),
                StyleRefinement::default().w_full(),
            ),
        };
        let encoding = self.encoding_details(profile);
        let formats = self.t("profile-formats");
        let savings = self.settings.min_savings;
        let score = profile.min_ssimulacra2().map(|score| {
            self.t_args(
                "profile-tip-score",
                &[
                    ("score", Arg::from(score.to_string())),
                    (
                        "region",
                        Arg::from((score - svelpix_core::regions::REGION_MARGIN).to_string()),
                    ),
                ],
            )
        });
        let minimum = self.t_args(
            if savings.bytes == 0 {
                "profile-tip-savings-percent"
            } else {
                "profile-tip-savings"
            },
            &[
                ("percent", Arg::from(savings.percent.to_string())),
                ("kib", Arg::from(savings.bytes / 1024)),
            ],
        );
        let accessible = [
            Some(&description),
            Some(&formats),
            score.as_ref(),
            Some(&minimum),
            Some(&encoding),
        ]
        .into_iter()
        .flatten()
        .map(SharedString::as_ref)
        .collect::<Vec<_>>()
        .join("\n");

        HoverCard::new(ElementId::from(id))
            .anchor(Anchor::RightCenter)
            .open_delay(Duration::from_millis(350))
            .close_delay(Duration::from_millis(80))
            .trigger_style(style)
            .trigger(
                div()
                    .id("profile-details")
                    .role(Role::Group)
                    .aria_description(accessible)
                    .w_full()
                    .child(button),
            )
            .w(rems(22.))
            // Leave room for the inspector inset and the integrated title bar.
            .left(-rems(1.5))
            .when(
                matches!(profile, Profile::Lossless | Profile::MaximumQuality),
                |card| card.mt_12(),
            )
            .content(move |_, _, cx| {
                let theme = cx.theme();
                let limit = |icon: Symbol, text: SharedString| {
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(Icon::new(icon).small().text_color(theme.primary))
                        .child(div().flex_1().min_w_0().child(text))
                };
                v_flex()
                    .gap_2()
                    .w_full()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .child(div().text_sm().child(description.clone()))
                    .child(div().text_sm().child(formats.clone()))
                    .child(
                        v_flex()
                            .gap_1()
                            .when_some(score.clone(), |el, score| {
                                el.child(limit(Symbol::Eye, score))
                            })
                            .child(limit(Symbol::HardDrive, minimum.clone())),
                    )
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(theme.border)
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(encoding.clone()),
                    )
            })
    }

    pub(super) fn custom_buttons(&self, cx: &Context<Self>) -> Vec<gpui_kit::Div> {
        self.settings
            .custom_profiles
            .iter()
            .map(|(name, &params)| {
                let selected = self.settings.active_custom.as_ref() == Some(name);
                let edit = name.clone();
                let select = name.clone();
                h_flex()
                    .gap_1()
                    .child(
                        self.profile_tooltip(
                            Profile::Custom(params),
                            name.clone().into(),
                            Button::new(ElementId::from(format!("custom-{name}")))
                                .ghost()
                                .w_full()
                                .min_w_0()
                                .selected(selected)
                                .toggled(selected)
                                .accessibility_label(name.clone())
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .when(selected, |row| row.text_color(cx.theme().primary))
                                        .child(Icon::new(IconName::Settings2).small())
                                        .child(
                                            div().flex_1().min_w_0().truncate().child(name.clone()),
                                        )
                                        .when(selected, |row| {
                                            row.child(Icon::new(IconName::Check).small())
                                        }),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings.active_custom = Some(select.clone());
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        Button::new(ElementId::from(format!("edit-{name}")))
                            .small()
                            .label(self.t("profile-edit"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit_profile(Some(edit.clone()), window, cx)
                            })),
                    )
            })
            .collect()
    }

    /// A labelled editor row with a help card; callers append the control.
    pub(super) fn editor_field(&self, key: &'static str) -> gpui_kit::Div {
        let label = match key {
            "profile-sampling" | "profile-tables" | "profile-coding" => self.jpeg_only_label(key),
            _ => self.t(key),
        };
        let description = self.t(&format!("{key}-help"));
        let title = label.clone();
        let help = HoverCard::new(key)
            .anchor(Anchor::LeftCenter)
            .open_delay(Duration::from_millis(200))
            .close_delay(Duration::from_millis(80))
            .trigger(
                Button::new("field-info")
                    .ghost()
                    .small()
                    .icon(Icon::new(Symbol::Info).small())
                    .accessibility_label(format!("{label}. {description}")),
            )
            .w(rems(21.))
            .content(move |_, _, _| {
                v_flex()
                    .w_full()
                    .gap_1()
                    .text_sm()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                    .child(description.clone())
            });
        h_flex().gap_4().child(
            h_flex()
                .w(rems(14.))
                .flex_shrink_0()
                .gap_1()
                .text_sm()
                .child(help)
                .child(div().min_w_0().child(label)),
        )
    }

    fn render_editor(&self, editor: &ProfileEditor, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let field = |key| self.editor_field(key);
        let slider = |key, state: &Entity<SliderState>| {
            field(key)
                .child(
                    div()
                        .flex_1()
                        .child(Slider::new(state).accessibility_label(self.t(key))),
                )
                .child(
                    div()
                        .w_12()
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.primary)
                        .child(match state.read(cx).value() {
                            v if v.is_range() => format!("{:.0}–{:.0}", v.start(), v.end()),
                            v => format!("{:.0}", v.end()),
                        }),
                )
        };
        let sampling = SAMPLING_OPTIONS.into_iter().map(|(value, key)| {
            Button::new(key)
                .label(self.t(key))
                .selected(editor.params.sampling == value)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(Editor::Profile(e)) = &mut this.editor {
                        e.params.sampling = value;
                        cx.notify();
                    }
                }))
        });
        let tables = TABLE_OPTIONS.into_iter().map(|(value, key)| {
            Button::new(key)
                .label(self.t(key))
                .selected(editor.params.tables == value)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(Editor::Profile(e)) = &mut this.editor {
                        e.params.tables = value;
                        cx.notify();
                    }
                }))
        });
        v_flex()
            .gap_4()
            .p_6()
            .flex_shrink_0()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.t("profile-editor")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.t("profile-help"))
                    .child(self.t("profile-formats")),
            )
            .child(
                field("profile-name").child(
                    div()
                        .flex_1()
                        .child(Input::new(&editor.name).aria_label(self.t("profile-name"))),
                ),
            )
            .when_some(editor.error, |panel, key| {
                panel.child(div().text_sm().text_color(theme.danger).child(self.t(key)))
            })
            .child(
                field("profile-mode").child(
                    Switch::new("adaptive")
                        .label(self.t("profile-adaptive"))
                        .checked(editor.params.adaptive)
                        .on_change(cx.listener(|this, enabled: &bool, window, cx| {
                            if let Some(Editor::Profile(e)) = &mut this.editor {
                                // Keep the edited ceiling; the floor comes back as it was.
                                let ceiling = e.quality.read(cx).value().end().round() as u8;
                                e.params.adaptive = *enabled;
                                let value = quality_value(CustomProfile {
                                    quality: ceiling,
                                    ..e.params
                                });
                                e.quality
                                    .update(cx, |state, cx| state.set_value(value, window, cx));
                                cx.notify();
                            }
                        })),
                ),
            )
            .child(slider(
                if editor.params.adaptive {
                    "profile-quality-range"
                } else {
                    "profile-quality"
                },
                &editor.quality,
            ))
            .child(slider("profile-score", &editor.score))
            .child(field("profile-sampling").child(h_flex().gap_1().children(sampling)))
            .child(field("profile-tables").child(h_flex().gap_1().children(tables)))
            .child(
                field("profile-coding").child(
                    Switch::new("progressive")
                        .label(self.t("profile-progressive"))
                        .checked(editor.params.progressive)
                        .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                            if let Some(Editor::Profile(e)) = &mut this.editor {
                                e.params.progressive = *enabled;
                                cx.notify();
                            }
                        })),
                ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .pt_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .when(editor.original.is_some(), |row| {
                        row.child(
                            Button::new("remove-profile")
                                .when(editor.confirm_delete, |b| b.danger())
                                .label(self.t(if editor.confirm_delete {
                                    "profile-confirm-delete"
                                } else {
                                    "profile-delete"
                                }))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.remove_profile(window, cx)
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("cancel-profile")
                            .label(self.t("action-cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_editor(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("save-profile")
                            .primary()
                            .label(self.t("profile-save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_profile(window, cx)),
                            ),
                    ),
            )
    }
}

/// The quality slider's value: a floor-to-ceiling range when adaptive.
fn quality_value(p: CustomProfile) -> SliderValue {
    if p.adaptive {
        SliderValue::Range(
            f32::from(p.min_quality.min(p.quality)),
            f32::from(p.quality),
        )
    } else {
        SliderValue::Single(f32::from(p.quality))
    }
}
