//! Options the worklists and watched folders share for the copies they write:
//! the largest file size and the name pattern, each with its own values.
use super::*;
use gpui_kit::component::input::{Input, InputEvent, NumberInput};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{Anchor, AnyElement, AppContext as _};
use svelpix_runtime::naming;
use svelpix_runtime::settings::{COPY_LIMITS, default_copy_suffix};

/// Bytes in the unit of the custom size field.
const MEGABYTE: f64 = 1e6;

/// Limit chosen with "Custom" when there was none before.
const FIRST_CUSTOM_LIMIT: u64 = 3_000_000;

/// Sizes the custom field takes, in megabytes with one decimal.
const CUSTOM_RANGE: (f64, f64) = (0.1, 1000.0);

/// Ready-made names as (label, pattern): suffixes first, then whole names.
const NAME_PRESETS: [&[(&str, &str)]; 2] = [
    &[
        ("copy-name-preset-default", ""),
        ("copy-name-preset-profile", "-{profile}"),
        ("copy-name-preset-profile-quality", "-{profile}-q{quality}"),
        ("copy-name-preset-profile-score", "-{profile}-s{score}"),
        ("copy-name-preset-size", "-{size}"),
    ],
    &[
        ("copy-name-preset-date", "{date}_{name}"),
        ("copy-name-preset-date-time", "{date}_{time}_{name}"),
        ("copy-name-preset-phone", "{phone_name}"),
        ("copy-name-preset-folder", "{folder}_{name}"),
        ("copy-name-preset-camera", "{camera}_{name}"),
    ],
];

/// Whose copies the options are for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CopiesOf {
    List(Worklist),
    /// The watched folder in the editor.
    Folder,
}

impl From<Worklist> for CopiesOf {
    fn from(list: Worklist) -> Self {
        Self::List(list)
    }
}

/// The fields of one list or folder.
pub(super) struct CopyOptions {
    limit: Entity<InputState>,
    name: Entity<InputState>,
    /// The size field is shown: chosen, or needed for the saved limit.
    custom: bool,
}

/// Whether the field takes `text`: digits and one decimal, after a point or a
/// comma. A size still being typed may be out of range.
fn is_limit_text(text: &str) -> bool {
    let (whole, decimal) = text.split_once(['.', ',']).unwrap_or((text, ""));
    let digits = |s: &str, max| s.len() <= max && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole, 4) && digits(decimal, 1)
}

/// The size in bytes the field stands for, when it is in range.
fn parse_limit(text: &str) -> Option<u64> {
    let size: f64 = text.replace(',', ".").parse().ok()?;
    let (low, high) = CUSTOM_RANGE;
    (is_limit_text(text) && (low..=high).contains(&size)).then(|| (size * MEGABYTE).round() as u64)
}

/// A limit as the field shows it. One from a file edited by hand can have more
/// decimals; it stays as it is until the field changes.
fn limit_text(limit: Option<u64>) -> String {
    let (low, high) = CUSTOM_RANGE;
    limit.map_or_else(String::new, |n| {
        let size = (n as f64 / MEGABYTE * 10.).round() / 10.;
        size.clamp(low, high).to_string()
    })
}

fn is_custom(limit: Option<u64>) -> bool {
    limit.is_some_and(|n| !COPY_LIMITS.contains(&n))
}

/// The name copies get while the field is empty, as a pattern.
fn usual_name(settings: &Settings, of: CopiesOf) -> String {
    if of == CopiesOf::List(Worklist::Queue)
        && settings.copy_destination == CopyDestination::SameFolder
    {
        default_copy_suffix()
    } else {
        "{name}".into()
    }
}

/// The limit and the name pattern of a list.
fn values(settings: &Settings, list: Worklist) -> (Option<u64>, &String) {
    match list {
        Worklist::Queue => (settings.max_copy_bytes, &settings.name_pattern),
        Worklist::Convert => (
            settings.convert.max_copy_bytes,
            &settings.convert.name_pattern,
        ),
    }
}

impl SvelpixApp {
    pub(super) fn copy_options_inputs(
        settings: &Settings,
        list: Worklist,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (CopyOptions, [Subscription; 2]) {
        let (bytes, pattern) = values(settings, list);
        let usual = usual_name(settings, list.into());
        Self::copy_inputs(list.into(), bytes, pattern.clone(), usual, window, cx)
    }

    /// The fields with their starting values.
    pub(super) fn copy_inputs(
        of: CopiesOf,
        bytes: Option<u64>,
        pattern: String,
        usual: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (CopyOptions, [Subscription; 2]) {
        let limit = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| is_limit_text(text))
                .step(0.1)
                .min(CUSTOM_RANGE.0)
                .max(CUSTOM_RANGE.1)
                .default_value(limit_text(bytes))
        });
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(usual)
                .default_value(pattern)
        });
        let events = [
            cx.subscribe_in(&limit, window, move |this, state, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    // The step buttons only read a decimal point.
                    let text = state.read(cx).value();
                    if text.contains(',') {
                        let text = text.replace(',', ".");
                        state.update(cx, |s, cx| s.set_value(text, window, cx));
                    }
                    // Text that is no size keeps the last limit; the panel
                    // says so.
                    if this.copy_options(of).is_some_and(|options| options.custom)
                        && let Some(bytes) = parse_limit(&state.read(cx).value())
                    {
                        this.set_copy_limit(of, Some(bytes));
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(&name, move |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    this.set_name_pattern(of, value, cx);
                }
            }),
        ];
        let options = CopyOptions {
            limit,
            name,
            custom: is_custom(bytes),
        };
        (options, events)
    }

    /// `None` only for a folder while no folder is being edited.
    fn copy_options(&self, of: CopiesOf) -> Option<&CopyOptions> {
        match of {
            CopiesOf::List(Worklist::Queue) => Some(&self.queue_copies),
            CopiesOf::List(Worklist::Convert) => Some(&self.convert_copies),
            CopiesOf::Folder => self.folder_editor().map(|editor| &editor.copies),
        }
    }

    fn copy_options_mut(&mut self, of: CopiesOf) -> Option<&mut CopyOptions> {
        match of {
            CopiesOf::List(Worklist::Queue) => Some(&mut self.queue_copies),
            CopiesOf::List(Worklist::Convert) => Some(&mut self.convert_copies),
            CopiesOf::Folder => self.folder_editor_mut().map(|editor| &mut editor.copies),
        }
    }

    fn copy_values(&self, of: CopiesOf) -> (Option<u64>, &str) {
        match of {
            CopiesOf::List(list) => {
                let (limit, name) = values(&self.settings, list);
                (limit, name)
            }
            CopiesOf::Folder => self.folder_editor().map_or((None, ""), |editor| {
                (editor.draft.max_copy_bytes, &editor.draft.name_pattern)
            }),
        }
    }

    /// Show the current settings after they were replaced.
    pub(super) fn sync_copy_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for list in [Worklist::Queue, Worklist::Convert] {
            let (bytes, pattern) = values(&self.settings, list);
            let pattern = pattern.clone();
            let options = match list {
                Worklist::Queue => &mut self.queue_copies,
                Worklist::Convert => &mut self.convert_copies,
            };
            options.custom = is_custom(bytes);
            options
                .limit
                .update(cx, |s, cx| s.set_value(limit_text(bytes), window, cx));
            options
                .name
                .update(cx, |s, cx| s.set_value(pattern, window, cx));
        }
        self.show_usual_name(window, cx);
    }

    /// Show what an empty name field stands for with the chosen destination.
    pub(super) fn show_usual_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let usual = usual_name(&self.settings, Worklist::Queue.into());
        self.queue_copies
            .name
            .update(cx, |s, cx| s.set_placeholder(usual, window, cx));
    }

    fn set_name_pattern(&mut self, of: CopiesOf, value: String, cx: &mut Context<Self>) {
        let pattern = match of {
            CopiesOf::List(Worklist::Queue) => &mut self.settings.name_pattern,
            CopiesOf::List(Worklist::Convert) => &mut self.settings.convert.name_pattern,
            CopiesOf::Folder => {
                // A draft: saved with the editor.
                if let Some(editor) = self.folder_editor_mut() {
                    editor.draft.name_pattern = value;
                    cx.notify();
                }
                return;
            }
        };
        if *pattern != value {
            *pattern = value;
            self.notice = None;
            self.save();
            cx.notify();
        }
    }

    fn set_copy_limit(&mut self, of: CopiesOf, limit: Option<u64>) {
        let saved = match of {
            CopiesOf::List(Worklist::Queue) => &mut self.settings.max_copy_bytes,
            CopiesOf::List(Worklist::Convert) => &mut self.settings.convert.max_copy_bytes,
            CopiesOf::Folder => {
                if let Some(editor) = self.folder_editor_mut() {
                    editor.draft.max_copy_bytes = limit;
                }
                return;
            }
        };
        if *saved != limit {
            *saved = limit;
            self.save();
        }
    }

    /// Switch to the size field, starting from the current limit.
    fn use_custom_limit(&mut self, of: CopiesOf, window: &mut Window, cx: &mut Context<Self>) {
        let limit = self.copy_values(of).0.unwrap_or(FIRST_CUSTOM_LIMIT);
        self.set_copy_limit(of, Some(limit));
        let Some(options) = self.copy_options_mut(of) else {
            return;
        };
        options.custom = true;
        options
            .limit
            .update(cx, |s, cx| s.set_value(limit_text(Some(limit)), window, cx));
        cx.notify();
    }

    /// "500 KB" or "2.5 MB". Decimal units: this is a limit to stay under,
    /// not a measured file size.
    fn limit_label(&self, bytes: u64) -> SharedString {
        let (key, size) = if bytes < 1_000_000 {
            ("copy-limit-kb", bytes as f64 / 1e3)
        } else {
            ("copy-limit-mb", bytes as f64 / MEGABYTE)
        };
        let decimals = (0..3)
            .find(|d| {
                let scale = 10f64.powi(*d);
                ((size * scale).round() / scale - size).abs() < 1e-9
            })
            .unwrap_or(3);
        let size = self.l10n.decimal(size, decimals as usize);
        self.t_args(key, &[("size", Arg::from(size))])
    }

    /// The largest size of a copy: none, a preset or a custom one.
    pub(super) fn render_copy_limit(
        &self,
        of: impl Into<CopiesOf>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let of = of.into();
        let Some(options) = self.copy_options(of) else {
            return gpui_kit::Empty.into_any_element();
        };
        let selected = self.copy_values(of).0;
        let custom = options.custom;
        let replacing = of == CopiesOf::List(Worklist::Queue) && self.settings.replace_originals;
        let title = self.t("copy-limit");
        let current = match selected {
            None => self.t("copy-limit-none"),
            Some(bytes) => self.limit_label(bytes),
        };
        let choices: Vec<(SharedString, Option<u64>)> =
            std::iter::once((self.t("copy-limit-none"), None))
                .chain(
                    COPY_LIMITS
                        .into_iter()
                        .map(|bytes| (self.limit_label(bytes), Some(bytes))),
                )
                .collect();
        let custom_label = self.t("copy-limit-custom");
        let app = cx.entity().downgrade();
        let invalid = custom && parse_limit(&options.limit.read(cx).value()).is_none();
        let theme = cx.theme();
        v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(
                h_flex()
                    .gap_1()
                    .child(self.option_title("copy-limit", selected.is_some() && !replacing, cx))
                    .child(self.info_hint("copy-limit", title.clone())),
            )
            .child(
                Button::new("copy-limit-choice")
                    .outline()
                    .w_full()
                    .disabled(replacing)
                    .accessibility_label(format!("{title}: {current}"))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(div().flex_1().min_w_0().truncate().child(current))
                            .child(Icon::new(IconName::ChevronDown).small()),
                    )
                    .dropdown_menu(move |mut menu, _, _| {
                        for (label, limit) in &choices {
                            let app = app.clone();
                            let limit = *limit;
                            menu = menu.item(
                                PopupMenuItem::new(label.clone())
                                    .checked(!custom && limit == selected)
                                    .on_click(move |_, _, cx| {
                                        _ = app.update(cx, |this, cx| {
                                            this.set_copy_limit(of, limit);
                                            if let Some(options) = this.copy_options_mut(of) {
                                                options.custom = false;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        let app = app.clone();
                        menu.separator().item(
                            PopupMenuItem::new(custom_label.clone())
                                .checked(custom)
                                .on_click(move |_, window, cx| {
                                    _ = app.update(cx, |this, cx| {
                                        this.use_custom_limit(of, window, cx);
                                    });
                                }),
                        )
                    }),
            )
            .when(custom && !replacing, |el| {
                let label = self.t("copy-limit-field");
                el.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(div().flex_1().min_w_0().child(label.clone()))
                        .child(
                            div().w(rems(7.)).child(
                                NumberInput::new(&options.limit)
                                    .small()
                                    .accessibility_label(label),
                            ),
                        ),
                )
            })
            .when(invalid && !replacing, |el| {
                let (low, high) = CUSTOM_RANGE;
                el.child(div().text_sm().text_color(theme.danger).child(self.t_args(
                    "copy-limit-invalid",
                    &[
                        ("low", Arg::from(self.l10n.decimal(low, 1))),
                        ("high", Arg::from(self.l10n.decimal(high, 0))),
                    ],
                )))
            })
            .when(replacing, |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(self.t("copy-limit-needs-copies")),
                )
            })
            .into_any_element()
    }

    /// The arrow in the name field, with ready-made names and what each gives.
    fn name_presets(
        &self,
        of: CopiesOf,
        extension: &str,
        profile: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.copy_values(of).1.trim();
        let groups = NAME_PRESETS.map(|group| {
            group
                .iter()
                .map(|&(key, pattern)| {
                    let shown = if pattern.is_empty() {
                        usual_name(&self.settings, of)
                    } else {
                        pattern.into()
                    };
                    let example = naming::example(&shown, extension, profile).unwrap_or_default();
                    (
                        self.t(key),
                        SharedString::from(example),
                        pattern,
                        pattern == current,
                    )
                })
                .collect::<Vec<_>>()
        });
        let label = self.t("copy-name-presets");
        let app = cx.entity().downgrade();
        Button::new("copy-name-presets")
            .ghost()
            .xsmall()
            .icon(IconName::ChevronDown)
            .disabled(self.names_locked(of))
            .accessibility_label(label.clone())
            .tooltip(label)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.max_w(px(560.));
                for (at, group) in groups.iter().enumerate() {
                    if at > 0 {
                        menu = menu.separator();
                    }
                    for (label, example, pattern, checked) in group {
                        let app = app.clone();
                        let pattern = *pattern;
                        let spoken = format!("{label}: {example}");
                        let (label, example) = (label.clone(), example.clone());
                        menu = menu.item(
                            PopupMenuItem::element(move |_, cx| {
                                h_flex()
                                    .w_full()
                                    .gap_6()
                                    .justify_between()
                                    .child(div().flex_shrink_0().child(label.clone()))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(example.clone()),
                                    )
                            })
                            .accessibility_label(spoken)
                            .checked(*checked)
                            .on_click(move |_, window, cx| {
                                _ = app.update(cx, |this, cx| {
                                    this.set_name_pattern(of, pattern.into(), cx);
                                    let name = this.copy_options(of).map(|o| o.name.clone());
                                    if let Some(name) = name {
                                        name.update(cx, |s, cx| s.set_value(pattern, window, cx));
                                    }
                                });
                            }),
                        );
                    }
                }
                menu
            })
    }

    /// A running batch of the list keeps its names.
    fn names_locked(&self, of: CopiesOf) -> bool {
        of != CopiesOf::Folder && self.running.is_some()
    }

    /// The name or suffix field and the name it gives.
    pub(super) fn render_name_pattern(
        &self,
        of: impl Into<CopiesOf>,
        extension: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let of = of.into();
        let Some(options) = self.copy_options(of) else {
            return gpui_kit::Empty.into_any_element();
        };
        let (pattern, profile) = match of {
            CopiesOf::Folder => {
                let pattern = self.copy_values(of).1.trim();
                (
                    (!pattern.is_empty()).then(|| pattern.to_owned()),
                    self.folder_profile_text(),
                )
            }
            CopiesOf::List(Worklist::Queue) => (
                self.settings.copy_name_pattern(),
                self.settings.copy_profile_text(),
            ),
            CopiesOf::List(Worklist::Convert) => (
                self.settings.convert.copy_name_pattern(),
                self.settings.convert_profile_text(),
            ),
        };
        let pattern = pattern.unwrap_or_else(|| usual_name(&self.settings, of));
        let title = self.t("copy-name");
        let theme = cx.theme();
        let (text, color) = match naming::example(&pattern, extension, &profile) {
            Some(name) => (
                self.t_args("copy-name-example", &[("name", Arg::from(name))]),
                theme.muted_foreground,
            ),
            None => (self.t("copy-name-invalid"), theme.danger),
        };
        v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(title.clone())
                            .child(self.info_hint("copy-name", title.clone())),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&options.name)
                                .small()
                                .disabled(self.names_locked(of))
                                .suffix(self.name_presets(of, extension, &profile, cx))
                                .aria_label(title),
                        ),
                    ),
            )
            .child(div().text_sm().text_color(color).child(text))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_made_names_are_valid() {
        let [suffixes, names] = NAME_PRESETS;
        for (key, pattern) in suffixes.iter().chain(names) {
            let valid = pattern.is_empty() || naming::is_valid_pattern(pattern);
            assert!(valid, "{key}: {pattern}");
        }
        assert!(suffixes.iter().all(|(_, p)| !p.contains("name}")));
        assert!(names.iter().all(|(_, p)| p.contains("name}")));
    }

    #[test]
    fn custom_sizes_are_megabytes_with_one_decimal() {
        assert_eq!(parse_limit("2"), Some(2_000_000));
        assert_eq!(parse_limit("1,5"), Some(1_500_000));
        assert_eq!(parse_limit("0.1"), Some(100_000));
        assert_eq!(parse_limit("1000"), Some(1_000_000_000));
        // Taken while typing, but not a size yet.
        for partial in ["", "0", "0.", ".", "1001"] {
            assert!(is_limit_text(partial), "{partial:?}");
            assert_eq!(parse_limit(partial), None, "{partial:?}");
        }
        for refused in ["-1", "two", "NaN", "inf", "0.35", "1.2.3", "1e3", "12345"] {
            assert!(!is_limit_text(refused), "{refused:?}");
            assert_eq!(parse_limit(refused), None, "{refused:?}");
        }
        for bytes in [100_000, 2_500_000, 1_000_000_000] {
            assert_eq!(parse_limit(&limit_text(Some(bytes))), Some(bytes));
        }
        assert_eq!(limit_text(Some(1_000)), "0.1");
        assert_eq!(limit_text(Some(1_234_567)), "1.2");
        assert!(is_custom(Some(3_000_000)) && !is_custom(None));
        assert!(!is_custom(Some(COPY_LIMITS[0])));
    }
}
