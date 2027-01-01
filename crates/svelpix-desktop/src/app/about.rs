//! About: product identity, build details and the running system, with a
//! plain-text copy for support requests.
use super::queue_tools::ListMove;
use super::*;
use gpui_kit::{ClipboardItem, Pixels, ScrollHandle, px};
use svelpix_codecs::{
    DECODER_ID, ENCODER_ID, FORMAT_CODECS, METRIC_VERSION, SECONDARY_METRIC_VERSION, TRANSCODER_ID,
};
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

/// `text` with the home folder replaced by `~`.
fn redact_home(text: &str, home: &Path) -> String {
    let home = home.display().to_string();
    let home = home.trim_end_matches(['/', '\\']);
    if home.len() < 2 {
        return text.to_owned();
    }
    text.replace(home, "~")
}

/// Scroll offset of the component list after a key, from `offset` (zero at the
/// top, `-max` at the bottom) in a box `view` tall with lines `line` apart.
fn key_scroll(step: ListMove, offset: Pixels, max: Pixels, view: Pixels, line: Pixels) -> Pixels {
    // A page keeps one line of the last view on screen.
    let page = (view - line).max(line);
    let next = match step {
        ListMove::Up => offset + line,
        ListMove::Down => offset - line,
        ListMove::PageUp => offset + page,
        ListMove::PageDown => offset - page,
        ListMove::Home => px(0.),
        ListMove::End => -max,
    };
    next.clamp(-max, px(0.))
}

/// Whether the component list used the wheel step that left it at `offset`, so
/// the page around it must stay still. Past either end the page takes over.
fn list_keeps_wheel(offset: Pixels, max: Pixels) -> bool {
    offset <= px(0.) && offset >= -max
}

/// Current UTC year, for the copyright notice.
fn current_year() -> u16 {
    let now = svelpix_runtime::history::iso_utc(svelpix_runtime::history::unix_now());
    now.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0)
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// Operating system name, version and build, as precise as the platform
/// reports it, falling back to the plain name.
/// Read once: it does not change while the app runs, and the help menu asks
/// for it on every render.
pub(super) fn os_description() -> &'static str {
    static DESCRIPTION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DESCRIPTION.get_or_init(|| os_details().unwrap_or_else(|| os_name().to_owned()))
}

/// Windows from `ProductName`, `DisplayVersion`, `CurrentBuildNumber` and
/// `UBR`. `ProductName` still says "Windows 10" on Windows 11, so the build
/// number decides (Windows 11 starts at build 22000).
#[cfg_attr(not(windows), allow(dead_code))] // Tested on every platform.
fn windows_description(
    product: &str,
    display_version: Option<&str>,
    build: Option<&str>,
    revision: Option<u32>,
) -> String {
    let product = product.trim();
    let is_11 = build
        .and_then(|b| b.trim().parse::<u32>().ok())
        .is_some_and(|b| b >= 22_000);
    let mut text = match product.strip_prefix("Windows 10") {
        Some(rest) if is_11 => format!("Windows 11{rest}"),
        _ => product.to_owned(),
    };
    if let Some(v) = display_version.map(str::trim).filter(|v| !v.is_empty()) {
        text.push_str(&format!(" {v}"));
    }
    if let Some(b) = build.map(str::trim).filter(|b| !b.is_empty()) {
        match revision {
            Some(r) => text.push_str(&format!(" (build {b}.{r})")),
            None => text.push_str(&format!(" (build {b})")),
        }
    }
    text
}

#[cfg(windows)]
fn os_details() -> Option<String> {
    use winsafe::{HKEY, RegistryValue, co};
    const KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let read = |name: &str| {
        HKEY::LOCAL_MACHINE
            .RegGetValue(Some(KEY), Some(name), co::RRF::RT_ANY)
            .ok()
    };
    let text = |name: &str| match read(name) {
        Some(RegistryValue::Sz(s)) => Some(s),
        _ => None,
    };
    let revision = match read("UBR") {
        Some(RegistryValue::Dword(n)) => Some(n),
        _ => None,
    };
    let product = text("ProductName")?;
    Some(windows_description(
        &product,
        text("DisplayVersion").as_deref(),
        text("CurrentBuildNumber").as_deref(),
        revision,
    ))
}

/// Linux: `PRETTY_NAME` from os-release and the kernel release.
#[cfg(target_os = "linux")]
fn os_details() -> Option<String> {
    let release = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok();
    let name = release.as_deref().and_then(|text| {
        text.lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME="))
            .map(|v| v.trim().trim_matches('"').to_owned())
            .filter(|v| !v.is_empty())
    });
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty());
    match (name, kernel) {
        (Some(n), Some(k)) => Some(format!("{n} (kernel {k})")),
        (Some(n), None) => Some(n),
        (None, Some(k)) => Some(format!("Linux (kernel {k})")),
        (None, None) => None,
    }
}

/// macOS: `ProductVersion` and `ProductBuildVersion` from SystemVersion.plist.
#[cfg(target_os = "macos")]
fn os_details() -> Option<String> {
    let plist = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?;
    let value = |key: &str| {
        let after = plist.split(&format!("<key>{key}</key>")).nth(1)?;
        let start = after.find("<string>")? + "<string>".len();
        let end = after[start..].find("</string>")? + start;
        Some(after[start..end].trim().to_owned())
    };
    let version = value("ProductVersion")?;
    Some(match value("ProductBuildVersion") {
        Some(build) => format!("macOS {version} (build {build})"),
        None => format!("macOS {version}"),
    })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn os_details() -> Option<String> {
    None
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
                format!("{} · {}", os_description(), std::env::consts::ARCH),
            ),
            self.fact("about-target", TARGET),
            self.fact("about-cpu", self.processor()),
            self.fact("about-memory", self.memory()),
            self.fact("about-graphics", self.graphics(window)),
            self.fact("about-displays", self.displays(window, cx)),
            self.fact("settings-language", language),
            self.fact("about-data-folder", folder),
        ]
    }

    fn unknown(&self) -> String {
        self.t("about-unknown").to_string()
    }

    /// Brand string and logical processor count.
    fn processor(&self) -> String {
        let threads = hardware::logical_cpus().map(|n| {
            self.t_args("about-cpu-threads", &[("count", Arg::from(n))])
                .to_string()
        });
        match (hardware::cpu_name(), threads) {
            (Some(name), Some(threads)) => format!("{name} · {threads}"),
            (Some(name), None) => name.to_owned(),
            (None, Some(threads)) => threads,
            (None, None) => self.unknown(),
        }
    }

    /// Physical memory in use out of the installed total.
    fn memory(&self) -> String {
        hardware::memory().map_or_else(
            || self.unknown(),
            |m| {
                format!(
                    "{} / {} ({})",
                    self.l10n.bytes(m.used),
                    self.l10n.bytes(m.total),
                    self.l10n.percent(m.used as f64 / m.total as f64)
                )
            },
        )
    }

    /// The GPU drawing this window and its driver, or the adapters the
    /// system lists where the renderer does not say (macOS).
    fn graphics(&self, window: &Window) -> String {
        if let Some(gpu) = window.gpu_specs()
            && !gpu.device_name.trim().is_empty()
        {
            let mut text = gpu.device_name.trim().to_owned();
            let driver = [gpu.driver_name.trim(), gpu.driver_info.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if !driver.is_empty() {
                text.push_str(&format!(" · {driver}"));
            }
            if gpu.is_software_emulated {
                text.push_str(&format!(" · {}", self.t("about-graphics-software")));
            }
            return text;
        }
        let names = hardware::system_graphics();
        if names.is_empty() {
            self.unknown()
        } else {
            names.join("\n")
        }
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
        ]
        .into_iter()
        // Format names are proper nouns, the same in every language.
        .chain(FORMAT_CODECS.iter().map(|&(format, codecs)| Fact {
            label: format.into(),
            value: codecs.into(),
        }))
        .chain([
            self.fact(
                "about-metric",
                format!("{METRIC_VERSION} · {SECONDARY_METRIC_VERSION}"),
            ),
            self.fact("about-schema", RESULT_SCHEMA_VERSION),
        ])
        .collect()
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

    /// The plain-text system report of **Copy information** and bug reports.
    /// The home folder is shown as `~`, so the user name stays out of it.
    pub(super) fn about_report(&self, window: &Window, cx: &App) -> String {
        let mut text = identity().version_line(ENGINE_VERSION);
        for (title, facts) in self.about_groups(window, cx) {
            text.push_str(&format!("\n\n[{title}]"));
            for fact in facts {
                let value = fact.value.replace('\n', "\n    ");
                text.push_str(&format!("\n{}: {value}", fact.label));
            }
        }
        text.push('\n');
        match directories::BaseDirs::new() {
            Some(dirs) => redact_home(&text, dirs.home_dir()),
            None => text,
        }
    }

    fn scroll_components(&mut self, step: ListMove, window: &Window, cx: &mut Context<Self>) {
        let scroll: &ScrollHandle = &self.about_components_scroll;
        let mut offset = scroll.offset();
        offset.y = key_scroll(
            step,
            offset.y,
            scroll.max_offset().y,
            scroll.bounds().size.height,
            window.rem_size() * 2.5,
        );
        scroll.set_offset(offset);
        cx.notify();
    }

    pub(super) fn copy_about(&mut self, window: &Window, cx: &mut Context<Self>) {
        let text = self.about_report(window, cx);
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
        let links = identity::links();
        let hero =
            h_flex()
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
                                .flex_wrap()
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
                        .when_some(
                            links
                                .publisher
                                .clone()
                                .zip(links.copyright_years(current_year())),
                            |el, (publisher, years)| {
                                el.child(div().text_xs().text_color(muted).child(self.t_args(
                                    "about-copyright",
                                    &[
                                        ("years", Arg::from(years)),
                                        ("publisher", Arg::from(publisher)),
                                    ],
                                )))
                            },
                        )
                        .when_some(links.author.clone(), |el, author| {
                            el.child(div().text_xs().text_color(muted).child(
                                self.t_args("about-author", &[("author", Arg::from(author))]),
                            ))
                        })
                        .child(match links.repository_page("blob/main/LICENSE") {
                            Some(url) => div()
                                .id("about-license")
                                .text_xs()
                                .text_color(theme.primary)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(self.t("about-license"))
                                .on_click(move |_, _, cx| cx.open_url(&url))
                                .into_any_element(),
                            None => div()
                                .text_xs()
                                .text_color(muted)
                                .child(self.t("about-license"))
                                .into_any_element(),
                        })
                        .when(id.provisional, |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.t("about-provisional")),
                            )
                        }),
                );
        let [system, components] = self.about_groups(window, cx);
        let card = |title: &SharedString| {
            v_flex()
                .flex_1()
                .min_w_0()
                .flex_basis(rems(18.))
                .max_w_full()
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
                        .child(title.clone()),
                )
        };
        let rows =
            |facts: Vec<Fact>| {
                facts.into_iter().map(move |fact| {
                    v_flex()
                        .min_w_0()
                        .flex_shrink_0()
                        .child(div().text_xs().text_color(muted).child(fact.label))
                        .child(v_flex().text_sm().children(fact.value.lines().map(|line| {
                            div().min_w_0().child(SharedString::from(line.to_owned()))
                        })))
                })
            };
        // The system card sets the height of the row. The component list is
        // taken out of the layout and scrolls in the room that leaves; stacked,
        // it gets the height below.
        let scroll = &self.about_components_scroll;
        let wheel = scroll.clone();
        let list = div()
            .relative()
            .flex_1()
            .min_h(rems(18.))
            .on_scroll(move |_, _, cx| {
                // The list has already moved: keep the page still unless the
                // wheel went past one of its ends.
                if list_keeps_wheel(wheel.offset().y, wheel.max_offset().y) {
                    cx.stop_propagation();
                }
            })
            .child(
                v_flex()
                    .id("about-components-list")
                    .absolute()
                    .inset_0()
                    .gap_2()
                    // Keep the text clear of the scrollbar.
                    .pr_4()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .children(rows(components.1)),
            )
            .vertical_scrollbar(scroll);
        let ring = theme.ring;
        let components_card = card(&components.0)
            .id("about-components")
            .track_focus(&self.about_components_focus)
            .role(Role::Group)
            .aria_label(components.0.clone())
            .focus_visible(move |style| style.border_color(ring))
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.scroll_components(ListMove::Up, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| {
                this.scroll_components(ListMove::Down, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, window, cx| {
                this.scroll_components(ListMove::PageUp, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, window, cx| {
                this.scroll_components(ListMove::PageDown, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, window, cx| {
                this.scroll_components(ListMove::Home, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectLast, window, cx| {
                this.scroll_components(ListMove::End, window, cx)
            }))
            .child(list);
        let cards = h_flex()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(card(&system.0).children(rows(system.1)))
            .child(components_card);
        let folder = self
            .data_folder()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf);
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_names_follow_the_build_number() {
        assert_eq!(
            windows_description("Windows 10 Pro", Some("24H2"), Some("26100"), Some(4061)),
            "Windows 11 Pro 24H2 (build 26100.4061)"
        );
        assert_eq!(
            windows_description("Windows 10 Home", Some("22H2"), Some("19045"), None),
            "Windows 10 Home 22H2 (build 19045)"
        );
        assert_eq!(
            windows_description(
                "Windows Server 2025 Datacenter",
                None,
                Some("26100"),
                Some(1)
            ),
            "Windows Server 2025 Datacenter (build 26100.1)"
        );
        assert_eq!(
            windows_description(" Windows 10 Pro ", Some(""), None, None),
            "Windows 10 Pro"
        );
    }

    #[test]
    fn keys_scroll_the_component_list_to_both_ends() {
        let (max, view, line) = (px(500.), px(200.), px(40.));
        let at = |step, offset| key_scroll(step, offset, max, view, line);
        assert_eq!(at(ListMove::Down, px(0.)), px(-40.));
        assert_eq!(at(ListMove::Up, px(0.)), px(0.));
        assert_eq!(at(ListMove::PageDown, px(0.)), px(-160.));
        assert_eq!(at(ListMove::PageDown, px(-480.)), -max);
        assert_eq!(at(ListMove::PageUp, px(-160.)), px(0.));
        assert_eq!(at(ListMove::End, px(0.)), -max);
        assert_eq!(at(ListMove::Home, -max), px(0.));
        // A list that fits does not move.
        assert_eq!(
            key_scroll(ListMove::End, px(0.), px(0.), view, line),
            px(0.)
        );
    }

    #[test]
    fn the_page_takes_the_wheel_past_the_ends_of_the_list() {
        assert!(list_keeps_wheel(px(-20.), px(100.)));
        assert!(list_keeps_wheel(px(-100.), px(100.)));
        assert!(!list_keeps_wheel(px(-120.), px(100.)));
        assert!(!list_keeps_wheel(px(20.), px(100.)));
        // A list that fits leaves every step to the page.
        assert!(!list_keeps_wheel(px(-20.), px(0.)));
    }

    #[test]
    fn reports_hide_the_home_folder() {
        let home = Path::new(r"C:\Users\someone");
        assert_eq!(
            redact_home(
                "Data folder: C:\\Users\\someone\\AppData\\Roaming\\svelpix",
                home
            ),
            "Data folder: ~\\AppData\\Roaming\\svelpix"
        );
        assert_eq!(redact_home("x /home/a/y", Path::new("/home/a/")), "x ~/y");
        // A root "home" would replace every separator; leave the text alone.
        assert_eq!(redact_home("/data", Path::new("/")), "/data");
    }
}
