//! Draft settings are local to the editor until Save. Running batches retain
//! the policy they started with.
use super::*;
use gpui_kit::component::{
    hover_card::HoverCard,
    input::{Input, InputState},
    slider::{Slider, SliderEvent, SliderState, SliderValue},
};
use gpui_kit::{Anchor, AppContext as _, Entity, StyleRefinement};
use svelpix_core::{
    CustomProfile, FormatQualities, FormatQuality, ImageFormat, Sampling, policy::QuantTables,
};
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

/// The icon a profile has in the profile list and every profile dropdown.
pub(super) fn profile_icon(profile: Profile) -> Icon {
    match profile {
        Profile::Lossless => Icon::new(IconName::Frame),
        Profile::MaximumQuality => Icon::new(IconName::Star),
        Profile::Balanced | Profile::Custom(_) => Icon::new(IconName::Settings2),
        Profile::HighCompression => Icon::new(Symbol::FoldVertical),
        Profile::MaximumCompression => Icon::new(IconName::Minimize),
        Profile::WebSharing => Icon::new(Symbol::Share2),
    }
}

/// The modal editor shown in place of the main view.
pub(super) enum Editor {
    Profile(ProfileEditor),
    Resize(super::resize::ResizeEditor),
    Folder(super::folder_editor::FolderEditor),
}

pub(super) struct ProfileEditor {
    original: Option<String>,
    name: Entity<InputState>,
    quality: Entity<SliderState>,
    /// One slider per format, used while `params` gives it its own quality.
    format_qualities: Vec<(ImageFormat, Entity<SliderState>)>,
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
        let quality_slider = |params, cx: &mut Context<Self>| {
            cx.new(|_| {
                SliderState::new()
                    .min(1.)
                    .max(100.)
                    .step(1.)
                    .default_value(quality_value(params))
            })
        };
        let quality = quality_slider(params, cx);
        let format_qualities: Vec<_> = FormatQualities::FORMATS
            .into_iter()
            .map(|format| (format, quality_slider(params.for_format(format), cx)))
            .collect();
        let score = cx.new(|_| {
            SliderState::new()
                .min(50.)
                .max(100.)
                .step(1.)
                .default_value(f32::from(params.min_score))
        });
        let subscriptions = [&quality, &score]
            .into_iter()
            .chain(format_qualities.iter().map(|(_, slider)| slider))
            .map(|state| cx.subscribe(state, |_, _, _: &SliderEvent, cx| cx.notify()))
            .collect();
        self.editor = Some(Editor::Profile(ProfileEditor {
            original,
            name,
            quality,
            format_qualities,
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
            Some(Editor::Folder(_)) => self.save_folder(window, cx),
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
            Editor::Folder(e) => self.render_folder_editor(e, cx).into_any_element(),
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
        let params = editor.current(cx);
        if let Some(old) = &editor.original {
            self.settings.custom_profiles.remove(old);
            self.settings.replace_watched_profile(old, Some(&name));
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
        self.settings.replace_watched_profile(name, None);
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

    /// The formats with their own quality, such as `AVIF 40–60 · WebP 85`.
    pub(super) fn own_qualities(&self, p: CustomProfile) -> Option<String> {
        let own: Vec<String> = FormatQualities::FORMATS
            .into_iter()
            .filter_map(|format| {
                let own = p.format_qualities.get(format)?;
                let name = self.quality_format_name(format);
                Some(if p.adaptive {
                    let floor = own.min_quality.min(own.quality);
                    format!("{name} {floor}–{}", own.quality)
                } else {
                    format!("{name} {}", own.quality)
                })
            })
            .collect();
        (!own.is_empty()).then(|| own.join(" · "))
    }

    fn quality_format_name(&self, format: ImageFormat) -> SharedString {
        match format {
            ImageFormat::Heif => self.t("settings-format-heic"),
            _ => format.name().into(),
        }
    }

    pub(super) fn encoding_details(&self, profile: Profile) -> SharedString {
        match profile {
            Profile::Lossless => self.t("profile-tip-lossless"),
            Profile::Custom(p) => {
                let sampling = SAMPLING_OPTIONS.into_iter().find(|(s, _)| *s == p.sampling);
                let tables = TABLE_OPTIONS.into_iter().find(|(t, _)| *t == p.tables);
                let details = self.t_args(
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
                );
                match self.own_qualities(p) {
                    Some(own) => format!("{details}\n{own}").into(),
                    None => details,
                }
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
        trigger: impl IntoElement,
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
                    .child(trigger),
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

    /// Switches the profiles between a list and a dropdown. The icon and the
    /// label say what the button changes to.
    pub(super) fn profile_view_button(&self, cx: &Context<Self>) -> Button {
        let (icon, key) = if self.settings.profile_dropdown {
            (Symbol::List, "profile-show-list")
        } else {
            (Symbol::SquareChevronDown, "settings-profile-dropdown")
        };
        let label = self.t(key);
        Button::new("profile-view")
            .xsmall()
            .ghost()
            .icon(Icon::new(icon).small())
            .accessibility_label(label.clone())
            .tooltip(label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.profile_dropdown = !this.settings.profile_dropdown;
                this.save();
                cx.notify();
            }))
    }

    pub(super) fn profile_dropdown(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::{
            Side,
            menu::{DropdownMenu as _, PopupMenuItem},
        };
        use svelpix_runtime::request::ProfileChoice;

        let selected = self.settings.active_custom.as_ref().map_or_else(
            || ProfileChoice::Builtin(self.settings.profile),
            |name| ProfileChoice::Custom(name.clone()),
        );
        let options: Vec<_> = self
            .settings
            .profile_choices()
            .into_iter()
            .map(|(choice, profile)| {
                let name = match &choice {
                    ProfileChoice::Builtin(profile) => {
                        self.t(&format!("profile-{}", profile.id().replace('_', "-")))
                    }
                    ProfileChoice::Custom(name) => name.clone().into(),
                };
                (choice, profile, name)
            })
            .collect();
        let (icon, label) = options
            .iter()
            .find(|(choice, _, _)| *choice == selected)
            .map(|(_, profile, name)| (profile_icon(*profile), name.clone()))
            .unzip();
        let label = label.unwrap_or_default();
        let view = cx.weak_entity();
        Button::new("optimize-profile-dropdown")
            .outline()
            .w_full()
            .accessibility_label(format!("{}: {label}", self.t("label-profile")))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .children(icon.map(|icon| icon.small()))
                    .child(div().min_w_0().flex_1().truncate().child(label))
                    .child(Icon::new(IconName::ChevronDown).small()),
            )
            .dropdown_menu(move |mut menu, _, _| {
                // The check goes on the right: on the left it replaces the icon.
                menu = menu
                    .scrollable(true)
                    .max_h(px(420.))
                    .check_side(Side::Right);
                for (choice, profile, name) in &options {
                    let checked = *choice == selected;
                    let select = choice.clone();
                    let view = view.clone();
                    let tooltip_view = view.clone();
                    let name = name.clone();
                    let profile = *profile;
                    menu = menu.item(
                        PopupMenuItem::element({
                            let name = name.clone();
                            move |_, cx| {
                                let label = div().min_w_0().child(name.clone());
                                if let Some(app) = tooltip_view.upgrade() {
                                    app.read(cx)
                                        .profile_tooltip(profile, name.clone(), label)
                                        .into_any_element()
                                } else {
                                    label.into_any_element()
                                }
                            }
                        })
                        .icon(profile_icon(profile))
                        .accessibility_label(name)
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| match &select {
                                ProfileChoice::Builtin(profile) => this.set_profile(*profile, cx),
                                ProfileChoice::Custom(name) => {
                                    this.settings.active_custom = Some(name.clone());
                                    this.save();
                                    cx.notify();
                                }
                            });
                        }),
                    );
                }
                menu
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
                    .when(self.settings.profile_dropdown, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .child(name.clone()),
                        )
                    })
                    .when(!self.settings.profile_dropdown, |row| {
                        row.child(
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
                                            .when(selected, |row| {
                                                row.text_color(cx.theme().primary)
                                            })
                                            .child(Icon::new(IconName::Settings2).small())
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(name.clone()),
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
                    })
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
        let label = self.t(key);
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
        let with_slider = |row: gpui_kit::Div, label: SharedString, state: &Entity<SliderState>| {
            row.child(
                div()
                    .flex_1()
                    .child(Slider::new(state).accessibility_label(label)),
            )
            .child(
                div()
                    // Fits `100–100` on one line.
                    .w(rems(4.5))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_right()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.primary)
                    .child(match state.read(cx).value() {
                        v if v.is_range() => format!("{:.0}–{:.0}", v.start(), v.end()),
                        v => format!("{:.0}", v.end()),
                    }),
            )
        };
        let slider = |key, state| with_slider(field(key), self.t(key), state);
        let group = |label: SharedString| {
            div()
                .pt_3()
                .border_t_1()
                .border_color(theme.border)
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        };
        let format_rows: Vec<_> = editor
            .format_qualities
            .iter()
            .map(|(format, state)| {
                let format = *format;
                let name = self.quality_format_name(format);
                let own = editor.params.format_qualities.get(format).is_some();
                let row = h_flex().gap_4().child(
                    div().w(rems(14.)).flex_shrink_0().text_sm().child(
                        Switch::new(ElementId::from(format!("own-quality-{}", format.id())))
                            .label(name.clone())
                            .checked(own)
                            .on_change(cx.listener(move |this, own: &bool, window, cx| {
                                if let Some(Editor::Profile(e)) = &mut this.editor {
                                    e.set_own_quality(format, *own, window, cx);
                                    cx.notify();
                                }
                            })),
                    ),
                );
                if own {
                    let label = format!("{name}: {}", self.t("profile-quality"));
                    with_slider(row, label.into(), state)
                } else {
                    row.child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(self.t("profile-format-shared")),
                    )
                }
            })
            .collect();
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
            .child(group(self.t("profile-group-all")))
            .child(
                field("profile-mode").child(
                    Switch::new("adaptive")
                        .label(self.t("profile-adaptive"))
                        .checked(editor.params.adaptive)
                        .on_change(cx.listener(|this, enabled: &bool, window, cx| {
                            if let Some(Editor::Profile(e)) = &mut this.editor {
                                e.set_adaptive(*enabled, window, cx);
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
            .child(group(self.t("profile-group-formats")))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.t("profile-group-formats-help")),
            )
            .children(format_rows)
            .child(group(self.t("settings-jpeg-only")))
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

impl ProfileEditor {
    /// The profile as edited so far. A fixed quality keeps the saved floor.
    fn current(&self, cx: &App) -> CustomProfile {
        let read = |slider: &Entity<SliderState>, min_quality| {
            let value = slider.read(cx).value();
            FormatQuality {
                quality: value.end().round() as u8,
                min_quality: if value.is_range() {
                    value.start().round() as u8
                } else {
                    min_quality
                },
            }
        };
        let shared = read(&self.quality, self.params.min_quality);
        let mut format_qualities = self.params.format_qualities;
        for (format, slider) in &self.format_qualities {
            if let Some(Some(own)) = format_qualities.slot(*format) {
                *own = read(slider, own.min_quality);
            }
        }
        CustomProfile {
            quality: shared.quality,
            min_quality: shared.min_quality,
            min_score: self.score.read(cx).value().end().round() as u8,
            format_qualities,
            ..self.params
        }
    }

    /// Switch between one quality and a range. Edited ceilings are kept, and
    /// floors come back as they were.
    fn set_adaptive(&mut self, adaptive: bool, window: &mut Window, cx: &mut App) {
        self.params = CustomProfile {
            adaptive,
            ..self.current(cx)
        };
        let value = quality_value(self.params);
        self.quality
            .update(cx, |state, cx| state.set_value(value, window, cx));
        for (format, slider) in &self.format_qualities {
            let value = quality_value(self.params.for_format(*format));
            slider.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }

    /// Give `format` its own quality, starting from the shared one, or
    /// return it to the shared one.
    fn set_own_quality(
        &mut self,
        format: ImageFormat,
        own: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.params = self.current(cx);
        let shared = FormatQuality {
            quality: self.params.quality,
            min_quality: self.params.min_quality,
        };
        if let Some(slot) = self.params.format_qualities.slot(format) {
            *slot = own.then_some(shared);
        }
        if let Some((_, slider)) = self.format_qualities.iter().find(|(f, _)| *f == format) {
            let value = quality_value(self.params.for_format(format));
            slider.update(cx, |state, cx| state.set_value(value, window, cx));
        }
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
