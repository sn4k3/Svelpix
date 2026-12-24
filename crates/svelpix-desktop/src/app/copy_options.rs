//! Options both worklists share for the copies they write: the largest file
//! size and the name pattern, each list with its own values.
use super::*;
use gpui_kit::component::input::{Input, InputEvent, NumberInput};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::{AnyElement, AppContext as _};
use svelpix_runtime::naming;
use svelpix_runtime::settings::{COPY_LIMITS, default_copy_suffix};

/// Bytes in the unit of the custom size field.
const MEGABYTE: f64 = 1e6;

/// Limit chosen with "Custom" when there was none before.
const FIRST_CUSTOM_LIMIT: u64 = 3_000_000;

/// Sizes the custom field takes, in megabytes with one decimal.
const CUSTOM_RANGE: (f64, f64) = (0.1, 1000.0);

/// The fields of one list.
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

/// The name copies of `list` get while the field is empty, as a pattern.
fn usual_name(settings: &Settings, list: Worklist) -> String {
    if list == Worklist::Queue && settings.copy_destination == CopyDestination::SameFolder {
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
        let pattern = pattern.clone();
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
                .placeholder(usual_name(settings, list))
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
                    if this.copy_options(list).custom
                        && let Some(bytes) = parse_limit(&state.read(cx).value())
                    {
                        this.set_copy_limit(list, Some(bytes));
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(&name, move |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    let pattern = match list {
                        Worklist::Queue => &mut this.settings.name_pattern,
                        Worklist::Convert => &mut this.settings.convert.name_pattern,
                    };
                    if *pattern != value {
                        *pattern = value;
                        this.notice = None;
                        this.save();
                        cx.notify();
                    }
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

    fn copy_options(&self, list: Worklist) -> &CopyOptions {
        match list {
            Worklist::Queue => &self.queue_copies,
            Worklist::Convert => &self.convert_copies,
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
        let usual = usual_name(&self.settings, Worklist::Queue);
        self.queue_copies
            .name
            .update(cx, |s, cx| s.set_placeholder(usual, window, cx));
    }

    fn set_copy_limit(&mut self, list: Worklist, limit: Option<u64>) {
        let saved = match list {
            Worklist::Queue => &mut self.settings.max_copy_bytes,
            Worklist::Convert => &mut self.settings.convert.max_copy_bytes,
        };
        if *saved != limit {
            *saved = limit;
            self.save();
        }
    }

    /// Switch to the size field, starting from the current limit.
    fn use_custom_limit(&mut self, list: Worklist, window: &mut Window, cx: &mut Context<Self>) {
        let limit = values(&self.settings, list).0.unwrap_or(FIRST_CUSTOM_LIMIT);
        self.set_copy_limit(list, Some(limit));
        let options = match list {
            Worklist::Queue => &mut self.queue_copies,
            Worklist::Convert => &mut self.convert_copies,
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
    pub(super) fn render_copy_limit(&self, list: Worklist, cx: &Context<Self>) -> AnyElement {
        let options = self.copy_options(list);
        let selected = values(&self.settings, list).0;
        let custom = options.custom;
        let replacing = list == Worklist::Queue && self.settings.replace_originals;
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
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.clone()),
                    )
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
                                            this.set_copy_limit(list, limit);
                                            match list {
                                                Worklist::Queue => &mut this.queue_copies,
                                                Worklist::Convert => &mut this.convert_copies,
                                            }
                                            .custom = false;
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
                                        this.use_custom_limit(list, window, cx);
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

    /// The name or suffix field and the name it gives.
    pub(super) fn render_name_pattern(
        &self,
        list: Worklist,
        extension: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let pattern = match list {
            Worklist::Queue => self.settings.copy_name_pattern(),
            Worklist::Convert => self.settings.convert.copy_name_pattern(),
        }
        .unwrap_or_else(|| usual_name(&self.settings, list));
        let title = self.t("copy-name");
        let theme = cx.theme();
        let (text, color) = match naming::example(&pattern, extension) {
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
                            Input::new(&self.copy_options(list).name)
                                .small()
                                .disabled(self.running.is_some())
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
