//! Settings and request construction for the Convert page.

use super::*;
use crate::model::format_from_extension;
use gpui_kit::base::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::Side;
use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::{AppContext as _, Rgba};
use svelpix_core::{ExportFormat, ImageFormat};
use svelpix_runtime::request::ProfileChoice;
use svelpix_runtime::settings::ConvertSettings;

/// The name of a profile: built-in ones are translated.
pub(crate) fn profile_label(l10n: &Localizer, choice: &ProfileChoice) -> String {
    match choice {
        ProfileChoice::Builtin(profile) => {
            l10n.t(&format!("profile-{}", profile.id().replace('_', "-")))
        }
        ProfileChoice::Custom(name) => name.clone(),
    }
}

pub(super) fn select_profile(settings: &mut ConvertSettings, choice: ProfileChoice) {
    match choice {
        ProfileChoice::Builtin(profile) => {
            settings.profile = profile;
            settings.active_custom = None;
        }
        ProfileChoice::Custom(name) => settings.active_custom = Some(name),
    }
}

/// The target formats with their names. Auto first: it is not a file format
/// but a choice among them. The formats follow in alphabetical order.
pub(crate) fn format_choices(l10n: &Localizer) -> Vec<(ExportFormat, String)> {
    let mut formats: Vec<_> = ExportFormat::ALL
        .into_iter()
        // Not offered before this build can write icons.
        .filter(|format| *format != ExportFormat::Ico || format.supported())
        .chain([ExportFormat::Auto])
        .map(|format| {
            let name = l10n.t(&format!("settings-format-{}", format.id()));
            (format, name)
        })
        .collect();
    formats
        .sort_by_cached_key(|(format, name)| (*format != ExportFormat::Auto, name.to_lowercase()));
    formats
}

impl SvelpixApp {
    pub(super) fn convert_profile_choice(&self) -> ProfileChoice {
        let convert = &self.settings.convert;
        match &convert.active_custom {
            Some(name) if self.settings.custom_profiles.contains_key(name) => {
                ProfileChoice::Custom(name.clone())
            }
            _ => ProfileChoice::Builtin(convert.profile),
        }
    }

    pub(super) fn start_conversion(&mut self, cx: &mut Context<Self>) {
        if self.closing
            || self.updates.installing()
            || self.batch_busy()
            || self.pending_conversions.is_empty()
        {
            return;
        }
        let profile = self.settings.convert_profile();
        let format = self.settings.convert.format;
        match self
            .settings
            .convert_request(self.pending_conversions.clone(), format, profile)
        {
            Ok(req) => self.run_request(Worklist::Convert, req, None, cx),
            Err(error) => {
                self.notice = Some(self.t(request_error_key(error, true)));
                cx.notify();
            }
        }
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
        self.choice_picker(
            key,
            selected,
            options,
            move |this, value, cx| {
                update(&mut this.settings.convert, value);
                this.save();
                cx.notify();
            },
            cx,
        )
    }

    /// A dropdown of values: what each is, its name and whether it is on offer.
    pub(super) fn choice_picker<T: Clone + PartialEq + 'static, F>(
        &self,
        key: &'static str,
        selected: T,
        options: Vec<(T, SharedString, bool)>,
        update: F,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T, F>
    where
        F: Fn(&mut Self, T, &mut Context<Self>) + Clone + 'static,
    {
        self.icon_picker(key, selected, options, |_| None, update, cx)
    }

    /// A [`Self::choice_picker`] of profiles, each with its icon.
    pub(super) fn profile_picker<F>(
        &self,
        key: &'static str,
        selected: ProfileChoice,
        options: Vec<(ProfileChoice, SharedString, bool)>,
        update: F,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<F>
    where
        F: Fn(&mut Self, ProfileChoice, &mut Context<Self>) + Clone + 'static,
    {
        let icon = |choice: &ProfileChoice| {
            Some(super::profiles::profile_icon(match choice {
                ProfileChoice::Builtin(profile) => *profile,
                ProfileChoice::Custom(_) => Profile::Custom(Default::default()),
            }))
        };
        self.icon_picker(key, selected, options, icon, update, cx)
    }

    fn icon_picker<T: Clone + PartialEq + 'static, F>(
        &self,
        key: &'static str,
        selected: T,
        options: Vec<(T, SharedString, bool)>,
        icon: fn(&T) -> Option<Icon>,
        update: F,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T, F>
    where
        F: Fn(&mut Self, T, &mut Context<Self>) + Clone + 'static,
    {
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
                    .children(icon(&selected).map(|icon| icon.small()))
                    .child(div().flex_1().min_w_0().truncate().child(choice))
                    .child(Icon::new(IconName::ChevronDown).small()),
            )
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.max_h(px(420.)).scrollable(true);
                // On the left the check would replace the selected item's icon.
                if options.iter().any(|(value, _, _)| icon(value).is_some()) {
                    menu = menu.check_side(Side::Right);
                }
                for (value, name, enabled) in &options {
                    let app = app.clone();
                    let checked = *value == selected;
                    let icon = icon(value);
                    let value = value.clone();
                    let update = update.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .when_some(icon, |item, icon| item.icon(icon))
                            .checked(checked)
                            .disabled(!*enabled)
                            .on_click(move |_, _, cx| {
                                _ = app.update(cx, |this, cx| update(this, value.clone(), cx));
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

    /// The queue's profiles, built-in and custom, with their minimum scores.
    pub(super) fn conversion_profiles(
        &self,
        lossless: bool,
    ) -> Vec<(ProfileChoice, SharedString, bool)> {
        self.settings
            .profile_choices()
            .into_iter()
            .map(|(choice, profile)| {
                let name = profile_label(&self.l10n, &choice);
                let label = match profile.min_ssimulacra2() {
                    Some(score) => format!("{name} · {}", self.l10n.decimal(score, 0)),
                    None => name,
                };
                let enabled = profile != Profile::Lossless || lossless;
                (choice, label.into(), enabled)
            })
            .collect()
    }

    /// The profile picker. Lossless is offered for formats that can be
    /// lossless.
    fn conversion_profile(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let convert = &self.settings.convert;
        let selected = self.convert_profile_choice();
        let options = self.conversion_profiles(convert.format.supports_lossless());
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
            .child(self.profile_picker(
                "convert-profile",
                selected,
                options,
                |this, choice, cx| {
                    select_profile(&mut this.settings.convert, choice);
                    this.save();
                    cx.notify();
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
                // The quality this target uses, without the other formats'.
                let used = p.for_format(format.image_format());
                let details = self.encoding_details(Profile::Custom(used));
                if format == ExportFormat::Jpeg {
                    return Some(details);
                }
                let quality = details.lines().next().unwrap_or_default();
                Some(match self.own_qualities(p) {
                    // Auto may write any of them.
                    Some(own) if format == ExportFormat::Auto => format!("{quality}\n{own}").into(),
                    _ => quality.to_owned().into(),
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
            (ConvertDestination::Folder, "convert-another-folder"),
        ];
        let selected = self.settings.convert.copy_destination;
        let group = RadioGroup::vertical("convert-destination")
            .disabled(self.running.is_some())
            .selected_index(options.iter().position(|(dest, _)| *dest == selected))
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
            }));
        // On its own the group would stretch and push the rest down.
        div().flex_shrink_0().child(group)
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
        let invalid = settings.has_invalid_name();
        let heic_available = ExportFormat::Heic.supported();
        let formats = format_choices(&self.l10n)
            .into_iter()
            .map(|(format, name)| {
                let enabled = format != ExportFormat::Heic || heic_available;
                (format, name.into(), enabled)
            })
            .collect();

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
                    .when(
                        cfg!(windows) && heic_available && settings.format == ExportFormat::Heic,
                        |panel| {
                            panel.child(
                                div()
                                    .text_sm()
                                    .text_color(theme.warning.blend(theme.foreground.opacity(0.45)))
                                    .child(self.t("compare-heic-colour-warning")),
                            )
                        },
                    )
                    .when(settings.format == ExportFormat::Png, |panel| {
                        panel.child(hint(self.t("convert-png-lossless")))
                    })
                    .when(settings.format == ExportFormat::Tiff, |panel| {
                        panel.child(hint(self.t("convert-tiff-lossless")))
                    })
                    .when(settings.format == ExportFormat::Bmp, |panel| {
                        panel.child(hint(self.t("convert-bmp-lossless")))
                    })
                    .when(settings.format == ExportFormat::Ico, |panel| {
                        panel.child(hint(self.t("convert-ico-hint")))
                    })
                    .when(settings.format == ExportFormat::Icns, |panel| {
                        panel.child(hint(self.t("convert-icns-hint")))
                    })
                    .when(
                        self.pending_conversions
                            .iter()
                            .any(|path| format_from_extension(path) == Some(ImageFormat::Svg)),
                        |panel| panel.child(hint(self.t("convert-svg-hint"))),
                    )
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
                            "convert-strip-location",
                            Switch::new("convert-strip-location")
                                // Removing all metadata includes the location.
                                .checked(settings.strip_location || settings.strip_metadata)
                                .disabled(settings.strip_metadata)
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.convert.strip_location = *checked;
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
                    .child({
                        let choice = settings.active_resize.as_ref();
                        let resizing = self.settings.resize_rules(choice).is_some();
                        self.option_title("label-resize", resizing, cx)
                    })
                    .child(self.render_resize_picker(Worklist::Convert, cx))
                    .child(self.render_copy_limit(Worklist::Convert, cx))
                    .child(divider())
                    .child(section("label-output"))
                    .child(self.conversion_destination(cx))
                    .child(self.render_name_pattern(
                        Worklist::Convert,
                        settings.format.extension(),
                        cx,
                    ))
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
                    .when(!needs_folder, |el| {
                        el.child(self.render_estimate(Worklist::Convert, cx))
                    })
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
                            .label(
                                self.request_label(
                                    watched::Request::Convert,
                                    self.t("nav-convert"),
                                ),
                            )
                            .tooltip_with_action(
                                self.t("nav-convert"),
                                &Optimize,
                                Some(KEY_CONTEXT),
                            )
                            .disabled(
                                !self.can_request()
                                    || self.pending_conversions.is_empty()
                                    || invalid
                                    || (settings.format == ExportFormat::Heic && !heic_available),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request(watched::Request::Convert, cx);
                            }))
                    }),
            )
    }
}
