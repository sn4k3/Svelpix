//! About: product identity, build details and the running system, with a
//! plain-text copy for support requests.
use super::*;
use gpui_kit::ClipboardItem;
use svelpix_codecs::{DECODER_ID, ENCODER_ID, METRIC_VERSION, TRANSCODER_ID};
use svelpix_core::RESULT_SCHEMA_VERSION;
use svelpix_core::identity::ENGINE_VERSION;

/// Target triple and GPUI kit version, recorded by build.rs.
const TARGET: &str = env!("SVELPIX_TARGET");
const GPUI_KIT_VERSION: &str = env!("SVELPIX_GPUI_KIT_VERSION");

/// A labelled fact. Values are versions, paths and identifiers, kept verbatim
/// so a pasted report reads the same in every language.
struct Fact {
    label: SharedString,
    value: String,
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

impl SvelpixApp {
    fn fact(&self, key: &str, value: impl Into<String>) -> Fact {
        Fact {
            label: self.t(key),
            value: value.into(),
        }
    }

    /// Folder holding settings, history and backups, when one is configured.
    pub(super) fn data_folder(&self) -> Option<&Path> {
        self.store.as_ref().and_then(|s| s.path().parent())
    }

    fn about_system(&self, window: &Window, cx: &App) -> Vec<Fact> {
        let build = self.t(if cfg!(debug_assertions) {
            "about-build-debug"
        } else {
            "about-build-release"
        });
        let tag = self.l10n.locale();
        let language = SHIPPED_LOCALES
            .iter()
            .find(|l| l.tag == tag)
            .map_or_else(|| tag.to_owned(), |l| format!("{} ({tag})", l.native_name));
        let folder = self.data_folder().map_or_else(
            || self.t("about-data-folder-none").to_string(),
            |p| p.display().to_string(),
        );
        vec![
            self.fact("about-version-label", format!("{ENGINE_VERSION} · {build}")),
            self.fact(
                "about-os",
                format!("{} · {}", os_name(), std::env::consts::ARCH),
            ),
            self.fact("about-target", TARGET),
            self.fact("about-displays", self.displays(window, cx)),
            self.fact("settings-language", language),
            self.fact("about-data-folder", folder),
        ]
    }

    /// One line per display in logical pixels; the window's display also
    /// shows its scale and physical resolution.
    fn displays(&self, window: &Window, cx: &App) -> String {
        let primary = cx.primary_display().map(|d| d.id());
        let current = window.display(cx).map(|d| d.id());
        let scale = window.scale_factor();
        let lines: Vec<String> = cx
            .displays()
            .iter()
            .enumerate()
            .map(|(i, display)| {
                let size = display.bounds().size;
                let (w, h) = (f32::from(size.width), f32::from(size.height));
                let mut line = format!("{}: {w:.0} × {h:.0}", i + 1);
                let mut tags = Vec::new();
                if Some(display.id()) == current {
                    line.push_str(&format!(
                        " ({:.0} × {:.0} @ {:.0}%)",
                        w * scale,
                        h * scale,
                        scale * 100.
                    ));
                    tags.push(self.t("about-display-current"));
                }
                if Some(display.id()) == primary {
                    tags.insert(0, self.t("about-display-primary"));
                }
                if !tags.is_empty() {
                    line.push_str(&format!(" · {}", tags.join(", ")));
                }
                line
            })
            .collect();
        if lines.is_empty() {
            self.t("summary-none").to_string()
        } else {
            lines.join("\n")
        }
    }

    fn about_components(&self) -> Vec<Fact> {
        vec![
            self.fact("about-ui", format!("gpui-kit {GPUI_KIT_VERSION}")),
            self.fact("about-decoder", DECODER_ID),
            self.fact("about-encoder", ENCODER_ID),
            self.fact("about-transcoder", TRANSCODER_ID),
            self.fact("about-metric", METRIC_VERSION),
            self.fact("about-schema", RESULT_SCHEMA_VERSION),
        ]
    }

    fn about_groups(&self, window: &Window, cx: &App) -> [(SharedString, Vec<Fact>); 2] {
        [
            (
                self.t("about-section-system"),
                self.about_system(window, cx),
            ),
            (self.t("about-section-components"), self.about_components()),
        ]
    }

    pub(super) fn copy_about(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut text = identity().version_line(ENGINE_VERSION);
        for (title, facts) in self.about_groups(window, cx) {
            text.push_str(&format!("\n\n[{title}]"));
            for fact in facts {
                let value = fact.value.replace('\n', "\n    ");
                text.push_str(&format!("\n{}: {value}", fact.label));
            }
        }
        text.push('\n');
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = Some(self.t("about-copied"));
        cx.notify();
    }

    pub(super) fn render_about(
        &self,
        compact: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let id = identity();
        let hero = h_flex()
            .gap_4()
            .items_start()
            .child(
                img(self.logo.clone())
                    .size_16()
                    .flex_shrink_0()
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(id.display_name.clone()),
                            )
                            .child(div().text_sm().text_color(muted).child(self.t_args(
                                "about-version",
                                &[("version", Arg::from(ENGINE_VERSION))],
                            ))),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.primary)
                            .child(self.t("app-tagline")),
                    )
                    .child(div().text_sm().child(self.t("about-description")))
                    .when_some(identity::links().publisher.clone(), |el, publisher| {
                        el.child(div().text_xs().text_color(muted).child(
                            self.t_args("about-copyright", &[("publisher", Arg::from(publisher))]),
                        ))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(self.t("about-license")),
                    )
                    .when(id.provisional, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(self.t("about-provisional")),
                        )
                    }),
            );
        let cards = h_flex().flex_wrap().items_start().gap_3().children(
            self.about_groups(window, cx)
                .into_iter()
                .map(|(title, facts)| {
                    v_flex()
                        .flex_1()
                        .min_w(rems(18.))
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child(title),
                        )
                        .children(facts.into_iter().map(|fact| {
                            v_flex()
                                .min_w_0()
                                .child(div().text_xs().text_color(muted).child(fact.label))
                                .child(v_flex().text_sm().children(fact.value.lines().map(
                                    |line| {
                                        div().min_w_0().child(SharedString::from(line.to_owned()))
                                    },
                                )))
                        }))
                }),
        );
        let folder = self
            .data_folder()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf);
        let actions = h_flex()
            .gap_2()
            .child(
                Button::new("about-copy")
                    .small()
                    .icon(Icon::new(Symbol::Copy))
                    .label(self.t("about-copy"))
                    .on_click(cx.listener(|this, _, window, cx| this.copy_about(window, cx))),
            )
            .when_some(folder, |el, dir| {
                el.child(
                    Button::new("about-open-data")
                        .small()
                        .icon(IconName::FolderOpen)
                        .label(self.t("about-open-data"))
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&dir))),
                )
            });
        self.section(self.t("about-title"), Icon::new(Symbol::Info), compact, cx)
            .child(hero)
            .child(cards)
            .child(actions)
    }
}
