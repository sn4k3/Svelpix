//! Settings and request construction for the Convert page.

use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::radio::{Radio, RadioGroup};
use svelpix_core::ExportFormat;
use svelpix_runtime::settings::ConvertSettings;

const COPY_SUFFIX: &str = "-converted";

fn lossless(settings: &ConvertSettings) -> bool {
    settings.format == ExportFormat::Png
        || (settings.format.supports_lossless() && settings.lossless)
}

fn quality_profile(profile: Profile) -> Profile {
    if profile == Profile::Lossless {
        Profile::MaximumQuality
    } else {
        profile
    }
}

impl SvelpixApp {
    pub(super) fn start_conversion(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() || self.pending_conversions.is_empty() {
            return;
        }
        let settings = &self.settings.convert;
        let output_dir = self.output_folder(Worklist::Convert).cloned();
        let same_folder = settings.copy_destination == CopyDestination::SameFolder;
        if !same_folder && output_dir.is_none() {
            self.notice = Some(self.t("convert-output-required"));
            cx.notify();
            return;
        }
        let mut options = ExportOptions::conversion(settings.format);
        options.lossless = lossless(settings);
        options.min_score = settings.profile.min_ssimulacra2().unwrap_or(95.);
        options.rules = self
            .settings
            .resize_rules(settings.active_resize.as_ref())
            .unwrap_or_default();
        let req = BatchRequest {
            output_dir,
            copy_suffix: same_folder.then(|| COPY_SUFFIX.into()),
            policy: OptimizationPolicy {
                codecs: self.settings.codecs,
                profile: if options.lossless {
                    Profile::Lossless
                } else {
                    quality_profile(settings.profile)
                },
                strip_metadata: settings.strip_metadata,
                omit_comment: !settings.optimization_comment,
                ..Default::default()
            },
            operation: Operation::Export(options),
            ..self.batch_request(Worklist::Convert)
        };
        self.run_request(Worklist::Convert, req, None, cx);
    }

    fn copy_from_queue(&mut self, cx: &mut Context<Self>) {
        let profile = self.settings.selected_profile();
        self.settings.convert = ConvertSettings {
            format: self.settings.convert.format,
            profile: quality_profile(profile),
            lossless: profile == Profile::Lossless,
            active_resize: self.settings.active_resize.clone(),
            strip_metadata: self.settings.strip_metadata,
            optimization_comment: self.settings.optimization_comment,
            copy_destination: self.settings.copy_destination,
            output_dir: self.settings.output_dir.clone(),
        };
        self.notice = None;
        self.save();
        cx.notify();
    }

    fn convert_picker<T: Copy + PartialEq + 'static>(
        &self,
        key: &'static str,
        selected: T,
        options: Vec<(T, SharedString)>,
        update: fn(&mut ConvertSettings, T),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T> {
        let label = self.t(key);
        let choice = options
            .iter()
            .find(|(value, _)| *value == selected)
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let app = cx.entity().downgrade();
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label.clone()),
            )
            .child(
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
                        for (value, name) in &options {
                            let app = app.clone();
                            let value = *value;
                            menu = menu.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(value == selected)
                                    .on_click(move |_, _, cx| {
                                        _ = app.update(cx, |this, cx| {
                                            update(&mut this.settings.convert, value);
                                            this.save();
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu
                    }),
            )
    }

    fn conversion_quality(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let selected = quality_profile(self.settings.convert.profile);
        let mut profiles = vec![
            (Profile::MaximumQuality, "profile-maximum-quality"),
            (Profile::Balanced, "profile-balanced"),
            (Profile::MaximumCompression, "profile-maximum-compression"),
        ];
        if matches!(selected, Profile::Custom(_)) {
            profiles.push((selected, "convert-custom-quality"));
        }
        let options = profiles
            .into_iter()
            .map(|(profile, name)| {
                let score = self
                    .l10n
                    .decimal(profile.min_ssimulacra2().unwrap_or(95.), 0);
                (profile, format!("{} · {score}", self.t(name)).into())
            })
            .collect();
        self.convert_picker(
            "profile-score",
            selected,
            options,
            |settings, value| settings.profile = value,
            cx,
        )
    }

    fn conversion_destination(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = [
            (CopyDestination::SameFolder, "copy-destination-same-folder"),
            (CopyDestination::Folder, "copy-destination-folder"),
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
        let needs_folder =
            settings.copy_destination == CopyDestination::Folder && settings.output_dir.is_none();
        let formats = ExportFormat::ALL
            .into_iter()
            .map(|format| (format, self.t(&format!("settings-format-{}", format.id()))))
            .collect();
        let output_example = format!("IMG_0001{COPY_SUFFIX}.{}", settings.format.extension());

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
                        Button::new("copy-from-queue")
                            .outline()
                            .w_full()
                            .label(self.t("convert-copy-from-queue"))
                            .on_click(cx.listener(|this, _, _, cx| this.copy_from_queue(cx))),
                    )
                    .child(self.convert_picker(
                        "convert-target-format",
                        settings.format,
                        formats,
                        |settings, value| settings.format = value,
                        cx,
                    ))
                    .when(settings.format == ExportFormat::Png, |panel| {
                        panel.child(hint(self.t("convert-png-lossless")))
                    })
                    .when(
                        settings.format != ExportFormat::Png && settings.format.supports_lossless(),
                        |panel| {
                            panel.child(switch_row(
                                self.t("profile-lossless"),
                                Switch::new("convert-lossless")
                                    .checked(settings.lossless)
                                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                        this.settings.convert.lossless = *checked;
                                        this.save();
                                        cx.notify();
                                    })),
                            ))
                        },
                    )
                    .when(!lossless(settings), |panel| {
                        panel.child(self.conversion_quality(cx))
                    })
                    .when(!settings.format.supports_alpha(), |panel| {
                        panel.child(hint(self.t("convert-alpha-hint")))
                    })
                    .child(divider())
                    .child(section("label-resize"))
                    .child(self.render_resize_picker(Worklist::Convert, cx))
                    .child(divider())
                    .child(switch_row(
                        self.t("settings-strip-metadata"),
                        Switch::new("convert-strip-metadata")
                            .checked(settings.strip_metadata)
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.convert.strip_metadata = *checked;
                                this.save();
                                cx.notify();
                            })),
                    ))
                    .child(switch_row(
                        self.t("settings-optimization-comment"),
                        Switch::new("convert-comment")
                            .checked(settings.optimization_comment)
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.convert.optimization_comment = *checked;
                                this.save();
                                cx.notify();
                            })),
                    ))
                    .child(divider())
                    .child(section("label-output"))
                    .child(self.conversion_destination(cx))
                    .when(
                        settings.copy_destination == CopyDestination::SameFolder,
                        |panel| {
                            panel.child(hint(self.t_args(
                                "copy-suffix-example",
                                &[("name", Arg::from(output_example))],
                            )))
                        },
                    )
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
                            .disabled(self.running.is_some() || self.pending_conversions.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.start_conversion(cx)))
                    }),
            )
    }
}
