//! Settings and request construction for the Convert page.

use super::*;
use gpui_kit::base::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::{AppContext as _, Rgba};
use svelpix_core::ExportFormat;
use svelpix_runtime::settings::ConvertSettings;

fn invalid_suffix(settings: &ConvertSettings) -> bool {
    settings.copy_destination == ConvertDestination::SameFolderSuffix
        && !is_valid_copy_suffix(&settings.copy_suffix)
}

/// Whether copies are lossless: always for lossless-only formats, and with
/// the Lossless profile for formats that can be either.
fn lossless(format: ExportFormat, profile: Profile) -> bool {
    format.always_lossless() || (format.supports_lossless() && profile == Profile::Lossless)
}

/// The scored profile for formats without lossless coding: Lossless falls
/// back to Maximum Quality.
fn quality_profile(profile: Profile) -> Profile {
    if profile == Profile::Lossless {
        Profile::MaximumQuality
    } else {
        profile
    }
}

/// A Convert profile choice: a built-in profile or a saved custom one.
#[derive(Clone, PartialEq)]
enum ProfileChoice {
    Builtin(Profile),
    Custom(String),
}

impl SvelpixApp {
    pub(super) fn convert_suffix_input(
        settings: &ConvertSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let suffix = settings.copy_suffix.clone();
        let state = cx.new(|cx| InputState::new(window, cx).default_value(suffix));
        let events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let value = state.read(cx).value().to_string();
                if value != this.settings.convert.copy_suffix {
                    this.settings.convert.copy_suffix = value;
                    this.notice = None;
                    this.save();
                    cx.notify();
                }
            }
        });
        (state, events)
    }

    pub(super) fn start_conversion(&mut self, cx: &mut Context<Self>) {
        if self.closing || self.running.is_some() || self.pending_conversions.is_empty() {
            return;
        }
        let profile = self.settings.convert_profile();
        let settings = &self.settings.convert;
        let output_dir = self.output_folder(Worklist::Convert).cloned();
        if invalid_suffix(settings) || !settings.format.supported() {
            return;
        }
        let copy_suffix = match settings.copy_destination {
            ConvertDestination::SameFolder => Some(String::new()),
            ConvertDestination::SameFolderSuffix => Some(settings.copy_suffix.clone()),
            ConvertDestination::Folder => None,
        };
        if copy_suffix.is_none() && output_dir.is_none() {
            self.notice = Some(self.t("convert-output-required"));
            cx.notify();
            return;
        }
        let mut options = ExportOptions::conversion(settings.format);
        options.lossless = lossless(settings.format, profile);
        options.background = settings.replace_transparency.then_some(settings.background);
        options.drop_unknown_metadata = settings.drop_unknown_metadata;
        // Either every file is converted, or only smaller copies that meet the score.
        options.always_convert = !settings.only_smaller;
        options.require_smaller = settings.only_smaller;
        let scored = quality_profile(profile);
        options.min_score = scored.min_ssimulacra2().unwrap_or(95.);
        // A custom profile also sets the quality and the JPEG encoder options.
        options.custom = match scored {
            Profile::Custom(custom) => Some(custom),
            _ => None,
        };
        options.rules = self
            .settings
            .resize_rules(settings.active_resize.as_ref())
            .unwrap_or_default();
        let req = BatchRequest {
            output_dir,
            copy_suffix,
            policy: OptimizationPolicy {
                codecs: self.settings.codecs,
                profile: if options.lossless {
                    Profile::Lossless
                } else {
                    scored
                },
                strip_metadata: settings.strip_metadata,
                discard_hdr: settings.discard_hdr,
                omit_comment: !settings.optimization_comment,
                ..Default::default()
            },
            operation: Operation::Export(options),
            ..self.batch_request(Worklist::Convert)
        };
        self.run_request(Worklist::Convert, req, None, cx);
    }

    pub(super) fn copy_queue_files(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let mut seen: HashSet<_> = self
            .pending_conversions
            .iter()
            .chain(self.conversions.rows().iter().map(|row| &row.path))
            .collect();
        let paths = self
            .pending
            .iter()
            .chain(self.queue.rows().iter().map(|row| &row.path))
            .filter(|path| seen.insert(*path))
            .cloned()
            .collect();
        self.add_to_list(Worklist::Convert, paths, cx);
    }

    /// Select the queue's profile, built-in or custom, for conversions.
    fn copy_queue_quality(&mut self, cx: &mut Context<Self>) {
        let settings = &mut self.settings.convert;
        settings.profile = self.settings.profile;
        settings.active_custom = self.settings.active_custom.clone();
        self.notice = None;
        self.save();
        cx.notify();
    }

    pub(super) fn retry_skipped_conversions(&mut self, cx: &mut Context<Self>) {
        if self.running.is_none() {
            let paths = self.conversions.take_skipped();
            self.add_to_list(Worklist::Convert, paths, cx);
        }
    }

    pub(super) fn convert_background_picker(
        settings: &ConvertSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<ColorPickerState>, Subscription) {
        let [red, green, blue] = settings.background;
        let color = rgb(u32::from_be_bytes([0, red, green, blue]));
        let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
        let events = cx.subscribe_in(
            &picker,
            window,
            |this, picker, event: &ColorPickerEvent, window, cx| {
                if let ColorPickerEvent::Change(Some(mut color)) = *event {
                    if color.a != 1.0 {
                        color.a = 1.0;
                        picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
                    }
                    let Rgba { r, g, b, .. } = Rgba::from(color);
                    let background = [r, g, b].map(|channel| (channel * 255.0).round() as u8);
                    if background != this.settings.convert.background {
                        this.settings.convert.background = background;
                        this.save();
                        cx.notify();
                    }
                }
            },
        );
        (picker, events)
    }

    fn convert_picker<T: Clone + PartialEq + 'static>(
        &self,
        key: &'static str,
        selected: T,
        options: Vec<(T, SharedString, bool)>,
        update: fn(&mut ConvertSettings, T),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T> {
        let label = self.t(key);
        let choice = options
            .iter()
            .find(|(value, _, _)| *value == selected)
            .map(|(_, name, _)| name.clone())
            .unwrap_or_default();
        let app = cx.entity().downgrade();
        Button::new(key)
            .outline()
            .w_full()
            .accessibility_label(format!("{label}: {choice}"))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().child(choice))
                    .child(Icon::new(IconName::ChevronDown).small()),
            )
            .dropdown_menu(move |mut menu, _, _| {
                for (value, name, enabled) in &options {
                    let app = app.clone();
                    let checked = *value == selected;
                    let value = value.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(checked)
                            .disabled(!*enabled)
                            .on_click(move |_, _, cx| {
                                _ = app.update(cx, |this, cx| {
                                    update(&mut this.settings.convert, value.clone());
                                    this.save();
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
    }

    /// A panel heading with an (i) hint beside it.
    fn heading_with_hint(&self, key: &str) -> gpui_kit::Div {
        let label = self.t(key);
        h_flex()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label.clone()),
            )
            .child(self.info_hint(key, label))
    }

    /// The queue's profiles, built-in and custom, with their minimum
    /// scores. Lossless is offered for formats that can be lossless.
    fn conversion_profile(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let convert = &self.settings.convert;
        let selected = match &convert.active_custom {
            Some(name) if self.settings.custom_profiles.contains_key(name) => {
                ProfileChoice::Custom(name.clone())
            }
            _ => ProfileChoice::Builtin(convert.profile),
        };
        let with_score = |name: SharedString, profile: Profile| -> SharedString {
            match profile.min_ssimulacra2() {
                Some(score) => format!("{name} · {}", self.l10n.decimal(score, 0)).into(),
                None => name,
            }
        };
        let mut options: Vec<(ProfileChoice, SharedString, bool)> = [
            Profile::Lossless,
            Profile::MaximumQuality,
            Profile::Balanced,
            Profile::HighCompression,
            Profile::MaximumCompression,
        ]
        .into_iter()
        .map(|profile| {
            let name = self.t(&format!("profile-{}", profile.id().replace('_', "-")));
            let enabled = profile != Profile::Lossless || convert.format.supports_lossless();
            (
                ProfileChoice::Builtin(profile),
                with_score(name, profile),
                enabled,
            )
        })
        .collect();
        options.extend(self.settings.custom_profiles.iter().map(|(name, custom)| {
            (
                ProfileChoice::Custom(name.clone()),
                with_score(name.clone().into(), Profile::Custom(*custom)),
                true,
            )
        }));
        let copy = self.t("convert-use-queue-quality");
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(self.heading_with_hint("convert-profile"))
                    .child(
                        Button::new("use-queue-quality")
                            .small()
                            .ghost()
                            .icon(IconName::Copy)
                            .tooltip(copy.clone())
                            .accessibility_label(copy)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_queue_quality(cx))),
                    ),
            )
            .child(self.convert_picker(
                "convert-profile",
                selected,
                options,
                |settings, choice| match choice {
                    ProfileChoice::Builtin(profile) => {
                        settings.profile = profile;
                        settings.active_custom = None;
                    }
                    ProfileChoice::Custom(name) => settings.active_custom = Some(name),
                },
                cx,
            ))
            .when_some(self.conversion_details(), |el, details| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(details),
                )
            })
    }

    /// What the selected profile does for this target: identical pixels,
    /// the quality range searched, or a custom profile's quality and (for
    /// JPEG copies) its encoder options.
    fn conversion_details(&self) -> Option<SharedString> {
        let format = self.settings.convert.format;
        // GIF has no quality setting: one palette encoding.
        if format == ExportFormat::Gif {
            return None;
        }
        match self.settings.convert_profile() {
            Profile::Lossless => self
                .t("profile-tip-lossless")
                .lines()
                .next()
                .map(|line| line.to_owned().into()),
            Profile::Custom(p) => {
                let details = self.encoding_details(Profile::Custom(p));
                Some(if format == ExportFormat::Jpeg {
                    details
                } else {
                    details.lines().next().unwrap_or_default().to_owned().into()
                })
            }
            // Auto searches each candidate format in its own range.
            _ if format == ExportFormat::Auto => None,
            _ => {
                let (low, high) = format.quality_range();
                Some(self.t_args(
                    "convert-quality-range",
                    &[
                        ("low", Arg::from(u64::from(low))),
                        ("high", Arg::from(u64::from(high))),
                    ],
                ))
            }
        }
    }

    fn conversion_destination(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = [
            (ConvertDestination::SameFolder, "convert-same-folder"),
            (
                ConvertDestination::SameFolderSuffix,
                "convert-same-folder-suffix",
            ),
            (ConvertDestination::Folder, "convert-another-folder"),
        ];
        RadioGroup::vertical("convert-destination")
            .disabled(self.running.is_some())
            .selected_index(
                options
                    .iter()
                    .position(|(dest, _)| *dest == self.settings.convert.copy_destination),
            )
            .children(
                options
                    .iter()
                    .map(|(_, key)| Radio::new(*key).label(self.t(key))),
            )
            .on_change(cx.listener(move |this, index: &usize, _, cx| {
                if let Some((dest, _)) = options.get(*index) {
                    this.settings.convert.copy_destination = *dest;
                    this.notice = None;
                    this.save();
                    cx.notify();
                }
            }))
    }

    pub(super) fn render_convert_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let settings = &self.settings.convert;
        let theme = cx.theme();
        let section = |key| {
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.t(key))
        };
        let hint = |label| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(label)
        };
        let divider = || div().h(px(1.)).bg(theme.border).flex_shrink_0();
        let needs_folder = settings.copy_destination == ConvertDestination::Folder
            && settings.output_dir.is_none();
        let use_suffix = settings.copy_destination == ConvertDestination::SameFolderSuffix;
        let invalid = invalid_suffix(settings);
        let heic_available = ExportFormat::Heic.supported();
        let label = |format: ExportFormat| {
            if format == ExportFormat::Bmp {
                self.t("convert-format-bmp")
            } else {
                self.t(&format!("settings-format-{}", format.id()))
            }
        };
        // Auto first: it is not a file format but a choice among them. The
        // formats follow in alphabetical order of their names.
        let mut named: Vec<_> = ExportFormat::ALL
            .into_iter()
            .map(|format| (format, label(format)))
            .collect();
        named.sort_by_cached_key(|(_, name)| name.to_lowercase());
        let formats = std::iter::once((ExportFormat::Auto, label(ExportFormat::Auto)))
            .chain(named)
            .map(|(format, name)| (format, name, format != ExportFormat::Heic || heic_available))
            .collect();
        let suffix = if use_suffix {
            &settings.copy_suffix
        } else {
            ""
        };
        let output_example = format!("IMG_0001{suffix}.{}", settings.format.extension());

        v_flex()
            .w(rems(20.))
            .flex_shrink_0()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_2()
                            .child(self.heading_with_hint("convert-target-format"))
                            .child(self.convert_picker(
                                "convert-target-format",
                                settings.format,
                                formats,
                                |settings, value| {
                                    settings.format = value;
                                    // Lossless is offered only where the
                                    // target can be lossless.
                                    if settings.profile == Profile::Lossless
                                        && !value.supports_lossless()
                                    {
                                        settings.profile = Profile::MaximumQuality;
                                    }
                                },
                                cx,
                            )),
                    )
                    .when(!heic_available, |panel| {
                        panel.child(hint(self.t("convert-heic-unavailable")))
                    })
                    .when(settings.format == ExportFormat::Png, |panel| {
                        panel.child(hint(self.t("convert-png-lossless")))
                    })
                    .when(settings.format == ExportFormat::Tiff, |panel| {
                        panel.child(hint(self.t("convert-tiff-lossless")))
                    })
                    .when(settings.format == ExportFormat::Bmp, |panel| {
                        panel.child(hint(self.t("convert-bmp-lossless")))
                    })
                    .when(settings.format == ExportFormat::Auto, |panel| {
                        panel.child(hint(self.t("convert-auto-hint")))
                    })
                    .when(settings.format == ExportFormat::Gif, |panel| {
                        panel.child(hint(self.t("convert-gif-hint")))
                    })
                    // Lossless-only formats have no profile to choose.
                    .when(!settings.format.always_lossless(), |panel| {
                        panel.child(self.conversion_profile(cx))
                    })
                    .child(
                        self.info_switch_row(
                            "convert-only-smaller",
                            Switch::new("convert-only-smaller")
                                .checked(settings.only_smaller)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.only_smaller = *checked;
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        self.info_switch_row(
                            "convert-discard-hdr",
                            Switch::new("convert-discard-hdr")
                                .checked(settings.discard_hdr)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.discard_hdr = *checked;
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        self.info_switch_row(
                            "convert-replace-transparency",
                            Switch::new("convert-replace-transparency")
                                .checked(settings.replace_transparency)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.replace_transparency = *checked;
                                    if !checked {
                                        this.convert_background
                                            .update(cx, |picker, cx| picker.set_open(false, cx));
                                    }
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .when(settings.replace_transparency, |panel| {
                        panel.child(
                            ColorPicker::new(&self.convert_background)
                                .small()
                                .label(self.t("convert-background-colour")),
                        )
                    })
                    .when(
                        !settings.replace_transparency && !settings.format.supports_alpha(),
                        |panel| panel.child(hint(self.t("convert-alpha-hint"))),
                    )
                    .child(
                        self.info_switch_row(
                            "convert-drop-unknown-metadata",
                            Switch::new("convert-drop-unknown-metadata")
                                .checked(settings.drop_unknown_metadata)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.drop_unknown_metadata = *checked;
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        self.info_switch_row(
                            "convert-comment",
                            Switch::new("convert-comment")
                                .checked(settings.optimization_comment)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.optimization_comment = *checked;
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        self.info_switch_row(
                            "convert-strip-metadata",
                            Switch::new("convert-strip-metadata")
                                .checked(settings.strip_metadata)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.strip_metadata = *checked;
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(divider())
                    .child(section("label-resize"))
                    .child(self.render_resize_picker(Worklist::Convert, cx))
                    .child(divider())
                    .child(section("label-output"))
                    .child(self.conversion_destination(cx))
                    .when(use_suffix, |panel| {
                        panel.child(
                            h_flex()
                                .gap_2()
                                .text_sm()
                                .child(self.t("copy-suffix"))
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.convert_suffix)
                                            .small()
                                            .disabled(self.running.is_some())
                                            .aria_label(self.t("copy-suffix")),
                                    ),
                                ),
                        )
                    })
                    .child(if invalid {
                        div()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(self.t("copy-suffix-invalid"))
                    } else {
                        hint(self.t_args(
                            "copy-suffix-example",
                            &[("name", Arg::from(output_example))],
                        ))
                    })
                    .children(
                        self.output_folder_controls(Worklist::Convert, cx)
                            .into_iter()
                            .flatten(),
                    )
                    .overflow_y_scrollbar(),
            )
            .child(
                div()
                    .p_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(if needs_folder {
                        Button::new("choose-output")
                            .primary()
                            .w_full()
                            .large()
                            .icon(IconName::Folder)
                            .label(self.t("action-choose-output"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_list_output(Worklist::Convert, cx);
                            }))
                    } else {
                        Button::new("start-conversion")
                            .primary()
                            .w_full()
                            .large()
                            .icon(IconName::Play)
                            .label(self.t("nav-convert"))
                            .tooltip_with_action(
                                self.t("nav-convert"),
                                &Optimize,
                                Some(KEY_CONTEXT),
                            )
                            .disabled(
                                self.running.is_some()
                                    || self.pending_conversions.is_empty()
                                    || invalid
                                    || (settings.format == ExportFormat::Heic && !heic_available),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.start_conversion(cx)))
                    }),
            )
    }
}
