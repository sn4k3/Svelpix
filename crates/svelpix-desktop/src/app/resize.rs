//! Resize profiles: built-in presets and named rules saved in settings.
//! They apply only to copies; replacing originals never resizes.
use super::profiles::Editor;
use super::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{AnyElement, AppContext as _, Entity};
use svelpix_core::{AspectRatio, RESIZE_PRESETS, ResizeRules};
use svelpix_runtime::{ResizeChoice, is_valid_profile_name};

/// Ratios offered as one-click choices in the editor.
const COMMON_RATIOS: [AspectRatio; 5] = [
    AspectRatio::new(1, 1),
    AspectRatio::new(4, 5),
    AspectRatio::new(3, 2),
    AspectRatio::new(4, 3),
    AspectRatio::new(16, 9),
];
/// Largest dimension a baseline JPEG can hold.
const MAX_SIDE: u32 = 65_535;
const MAX_MEGAPIXELS: f64 = 1_000.0;

#[derive(Clone, Copy, PartialEq)]
enum AspectMode {
    Original,
    Ratio(AspectRatio),
    Custom,
}

pub(super) struct ResizeEditor {
    original: Option<String>,
    name: Entity<InputState>,
    long_edge: Entity<InputState>,
    max_width: Entity<InputState>,
    max_height: Entity<InputState>,
    megapixels: Entity<InputState>,
    custom_ratio: Entity<InputState>,
    aspect: AspectMode,
    fixed_orientation: bool,
    error: Option<&'static str>,
    confirm_delete: bool,
}

fn number(value: u32) -> String {
    if value == 0 {
        String::new()
    } else {
        value.to_string()
    }
}

/// Empty means unlimited (0).
fn parse_side(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    text.parse().ok().filter(|&v| v <= MAX_SIDE)
}

fn parse_megapixels(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Some(0.0);
    }
    text.parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && (0.0..=MAX_MEGAPIXELS).contains(v))
}

fn preset_key(id: &str) -> String {
    format!("resize-preset-{}", id.replace('_', "-"))
}

impl SvelpixApp {
    pub(super) fn edit_resize(
        &mut self,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = &self.settings.resize_profiles;
        let rules = original
            .as_ref()
            .and_then(|name| saved.get(name))
            .copied()
            .unwrap_or(ResizeRules {
                long_edge: 2560,
                ..ResizeRules::default()
            });
        let name = original.clone().unwrap_or_else(|| {
            (1..=saved.len() + 1)
                .map(|n| {
                    self.t_args("resize-default-name", &[("count", Arg::from(n))])
                        .to_string()
                })
                .find(|name| !saved.contains_key(name))
                .unwrap_or_default()
        });
        let aspect = match rules.aspect {
            None => AspectMode::Original,
            Some(r) if COMMON_RATIOS.contains(&r) => AspectMode::Ratio(r),
            Some(_) => AspectMode::Custom,
        };
        let custom = rules.aspect.map(|r| r.to_string()).unwrap_or_default();
        let mut input = |value: String, placeholder: SharedString| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let unlimited = self.t("resize-unlimited");
        let mp = if rules.max_megapixels > 0.0 {
            rules.max_megapixels.to_string()
        } else {
            String::new()
        };
        let editor = ResizeEditor {
            original,
            name: input(name, SharedString::default()),
            long_edge: input(number(rules.long_edge), unlimited.clone()),
            max_width: input(number(rules.max_width), unlimited.clone()),
            max_height: input(number(rules.max_height), unlimited.clone()),
            megapixels: input(mp, unlimited),
            custom_ratio: input(custom, "3:4".into()),
            aspect,
            fixed_orientation: rules.fixed_orientation,
            error: None,
            confirm_delete: false,
        };
        self.editor = Some(Editor::Resize(editor));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn save_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editor::Resize(editor)) = self.editor.as_mut() else {
            return;
        };
        let value = |state: &Entity<InputState>| state.read(cx).value().to_string();
        let name = value(&editor.name).trim().to_owned();
        let sides = [&editor.long_edge, &editor.max_width, &editor.max_height]
            .map(|state| parse_side(&value(state)));
        let megapixels = parse_megapixels(&value(&editor.megapixels));
        let aspect = match editor.aspect {
            AspectMode::Original => Ok(None),
            AspectMode::Ratio(r) => Ok(Some(r)),
            AspectMode::Custom => AspectRatio::parse(&value(&editor.custom_ratio))
                .map(Some)
                .ok_or("resize-invalid-aspect"),
        };
        let result = (|| {
            if !is_valid_profile_name(&name) {
                return Err("profile-invalid-name");
            }
            if editor.original.as_ref() != Some(&name)
                && self.settings.resize_profiles.contains_key(&name)
            {
                return Err("profile-duplicate");
            }
            let [Some(long_edge), Some(max_width), Some(max_height)] = sides else {
                return Err("resize-invalid-number");
            };
            let max_megapixels = megapixels.ok_or("resize-invalid-number")?;
            let rules = ResizeRules {
                max_width,
                max_height,
                long_edge,
                max_megapixels,
                aspect: aspect?,
                fixed_orientation: editor.fixed_orientation,
            };
            if rules.is_empty() {
                return Err("resize-empty");
            }
            Ok(rules)
        })();
        let rules = match result {
            Ok(rules) => rules,
            Err(key) => {
                editor.error = Some(key);
                cx.notify();
                return;
            }
        };
        if let Some(old) = &editor.original {
            self.settings.resize_profiles.remove(old);
            self.settings.replace_watched_resize(old, Some(&name));
            if self.settings.convert.active_resize == Some(ResizeChoice::Custom(old.clone())) {
                self.settings.convert.active_resize = Some(ResizeChoice::Custom(name.clone()));
            }
        }
        self.settings.resize_profiles.insert(name.clone(), rules);
        self.settings.active_resize = Some(ResizeChoice::Custom(name));
        self.save();
        self.close_editor(window, cx);
    }

    fn remove_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editor::Resize(editor)) = self.editor.as_mut() else {
            return;
        };
        let Some(name) = editor.original.clone() else {
            return;
        };
        if !editor.confirm_delete {
            editor.confirm_delete = true;
            cx.notify();
            return;
        }
        self.settings.resize_profiles.remove(&name);
        self.settings.replace_watched_resize(&name, None);
        let removed = Some(ResizeChoice::Custom(name));
        if self.settings.active_resize == removed {
            self.settings.active_resize = None;
        }
        if self.settings.convert.active_resize == removed {
            self.settings.convert.active_resize = None;
        }
        self.save();
        self.close_editor(window, cx);
    }

    fn set_resize(&mut self, list: Worklist, choice: Option<ResizeChoice>, cx: &mut Context<Self>) {
        match list {
            Worklist::Queue => self.settings.active_resize = choice,
            Worklist::Convert => self.settings.convert.active_resize = choice,
        }
        self.save();
        cx.notify();
    }

    fn resize_label(&self, choice: Option<&ResizeChoice>, original: &str) -> SharedString {
        match choice {
            None => self.t(original),
            Some(ResizeChoice::Preset(id)) => self.t(&preset_key(id)),
            Some(ResizeChoice::Custom(name)) => name.clone().into(),
        }
    }

    /// One line describing the rules, such as "Long edge ≤ 2560 px · 4:5".
    pub(super) fn resize_summary(&self, rules: &ResizeRules) -> SharedString {
        let px = |key, v: u32| self.t_args(key, &[("px", Arg::from(u64::from(v)))]);
        let mut parts = Vec::new();
        if rules.long_edge > 0 {
            parts.push(px("resize-rule-long-edge", rules.long_edge));
        }
        match (rules.max_width, rules.max_height) {
            (0, 0) => {}
            (w, 0) => parts.push(px("resize-rule-width", w)),
            (0, h) => parts.push(px("resize-rule-height", h)),
            (w, h) => parts.push(self.t_args(
                "resize-rule-box",
                &[
                    ("width", Arg::from(u64::from(w))),
                    ("height", Arg::from(u64::from(h))),
                ],
            )),
        }
        if rules.max_megapixels > 0.0 {
            parts.push(self.t_args(
                "resize-rule-megapixels",
                &[("mp", Arg::Num(rules.max_megapixels))],
            ));
        }
        if let Some(ratio) = rules.aspect {
            parts.push(self.t_args(
                "resize-rule-aspect",
                &[("ratio", Arg::from(ratio.to_string()))],
            ));
        }
        if rules.fixed_orientation {
            parts.push(self.t("resize-fixed-orientation"));
        }
        parts
            .iter()
            .map(SharedString::as_ref)
            .collect::<Vec<_>>()
            .join(" · ")
            .into()
    }

    /// No resize, the presets, then the saved profiles.
    pub(super) fn resize_options(
        &self,
        original: &str,
    ) -> Vec<(SharedString, Option<ResizeChoice>)> {
        let mut options = vec![(self.t(original), None)];
        options.extend(RESIZE_PRESETS.iter().map(|(id, _)| {
            (
                self.t(&preset_key(id)),
                Some(ResizeChoice::Preset((*id).to_owned())),
            )
        }));
        options.extend(self.settings.resize_profiles.keys().map(|name| {
            (
                name.clone().into(),
                Some(ResizeChoice::Custom(name.clone())),
            )
        }));
        options
    }

    pub(super) fn render_resize_picker(
        &self,
        list: Worklist,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (active, original) = match list {
            Worklist::Queue => (&self.settings.active_resize, "resize-none"),
            Worklist::Convert => (&self.settings.convert.active_resize, "summary-original"),
        };
        let label = self.resize_label(active.as_ref(), original);
        let options = self.resize_options(original);
        let presets = 1 + RESIZE_PRESETS.len();
        let app = cx.entity().downgrade();
        let picker_active = active.clone();
        Button::new("resize-choice")
            .outline()
            .w_full()
            .disabled(list == Worklist::Queue && self.settings.replace_originals)
            .accessibility_label(format!("{}: {label}", self.t("label-resize")))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(Icon::new(Symbol::Scaling).small())
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(Icon::new(IconName::ChevronDown).small()),
            )
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.min_w(px(240.)).max_h(px(420.)).scrollable(true);
                for (i, (label, choice)) in options.iter().enumerate() {
                    if i == 1 || (i == presets && presets < options.len()) {
                        menu = menu.separator();
                    }
                    let app = app.clone();
                    let pick = choice.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(*choice == picker_active)
                            .on_click(move |_, _, cx| {
                                _ = app
                                    .update(cx, |this, cx| this.set_resize(list, pick.clone(), cx));
                            }),
                    );
                }
                menu
            })
    }

    /// Right-panel section: choose the resize rules for copies.
    pub(super) fn render_resize_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let replacing = self.settings.replace_originals;
        let picker = self.render_resize_picker(Worklist::Queue, cx);
        let rules = self.settings.selected_resize();
        let editable = match &self.settings.active_resize {
            Some(ResizeChoice::Custom(name)) => Some(name.clone()),
            _ => None,
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .child(self.option_title("label-resize", rules.is_some() && !replacing, cx))
                    .child(
                        Button::new("new-resize")
                            .small()
                            .ghost()
                            .icon(IconName::Plus)
                            .label(self.t("profile-new"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.edit_resize(None, window, cx)
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(picker))
                    .when_some(editable, |row, name| {
                        row.child(
                            Button::new("edit-resize")
                                .small()
                                .label(self.t("profile-edit"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.edit_resize(Some(name.clone()), window, cx)
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(if replacing {
                        self.t("resize-needs-copies")
                    } else {
                        rules.map_or_else(
                            || self.t("resize-none-desc"),
                            |rules| self.resize_summary(&rules),
                        )
                    }),
            )
    }

    pub(super) fn render_resize_editor(
        &self,
        editor: &ResizeEditor,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let field = |key| self.editor_field(key);
        let text = |state: &Entity<InputState>, key: &'static str| {
            div()
                .w(rems(9.))
                .child(Input::new(state).aria_label(self.t(key)))
        };
        let unit = |key: &'static str| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(self.t(key))
        };
        let aspect_button = |id: SharedString, label: SharedString, mode: AspectMode| {
            Button::new(ElementId::from(id))
                .label(label)
                .selected(editor.aspect == mode)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(Editor::Resize(e)) = &mut this.editor {
                        e.aspect = mode;
                        cx.notify();
                    }
                }))
        };
        let mut ratios = vec![aspect_button(
            "aspect-original".into(),
            self.t("resize-aspect-original"),
            AspectMode::Original,
        )];
        ratios.extend(COMMON_RATIOS.into_iter().map(|r| {
            aspect_button(
                format!("aspect-{}-{}", r.width, r.height).into(),
                r.to_string().into(),
                AspectMode::Ratio(r),
            )
        }));
        ratios.push(aspect_button(
            "aspect-custom".into(),
            self.t("resize-aspect-custom"),
            AspectMode::Custom,
        ));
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
                    .child(self.t("resize-editor")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.t("resize-help")),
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
                field("resize-long-edge")
                    .child(text(&editor.long_edge, "resize-long-edge"))
                    .child(unit("resize-unit-px")),
            )
            .child(
                field("resize-box")
                    .child(text(&editor.max_width, "resize-box-width"))
                    .child(div().text_sm().child("×"))
                    .child(text(&editor.max_height, "resize-box-height"))
                    .child(unit("resize-unit-px")),
            )
            .child(
                field("resize-megapixels")
                    .child(text(&editor.megapixels, "resize-megapixels"))
                    .child(unit("resize-unit-mp")),
            )
            .child(
                field("resize-aspect").child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(ratios)
                        .when(editor.aspect == AspectMode::Custom, |row| {
                            row.child(text(&editor.custom_ratio, "resize-aspect-custom"))
                        }),
                ),
            )
            .child(
                field("resize-orientation").child(
                    Switch::new("fixed-orientation")
                        .label(self.t("resize-fixed-orientation"))
                        .checked(editor.fixed_orientation)
                        .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                            if let Some(Editor::Resize(e)) = &mut this.editor {
                                e.fixed_orientation = *enabled;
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
                            Button::new("remove-resize")
                                .when(editor.confirm_delete, |b| b.danger())
                                .label(self.t(if editor.confirm_delete {
                                    "profile-confirm-delete"
                                } else {
                                    "profile-delete"
                                }))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.remove_resize(window, cx)
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("cancel-resize")
                            .label(self.t("action-cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_editor(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("save-resize")
                            .primary()
                            .label(self.t("profile-save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_resize(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_fields_mean_unlimited_and_bad_numbers_are_rejected() {
        assert_eq!(parse_side(" "), Some(0));
        assert_eq!(parse_side("1920"), Some(1920));
        assert_eq!(parse_side("70000"), None);
        assert_eq!(parse_side("-5"), None);
        assert_eq!(parse_megapixels("12,5"), Some(12.5));
        assert_eq!(parse_megapixels(""), Some(0.0));
        assert_eq!(parse_megapixels("NaN"), None);
        assert_eq!(parse_megapixels("-1"), None);
    }

    #[test]
    fn every_preset_has_a_name() {
        // Other locales are checked against English by the i18n tests.
        let l10n = Localizer::new("en", "App");
        for (id, _) in RESIZE_PRESETS {
            let key = preset_key(id);
            assert_ne!(l10n.t(&key), key);
        }
    }
}
