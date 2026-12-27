//! Help menu beside Settings: About, documentation, support and donation
//! links, and the settings folder. Every link derives from `branding.toml`
//! ([`identity::links`]); an entry whose link is unset is shown disabled.
use super::*;
use gpui_kit::Anchor;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use svelpix_core::identity::{ENGINE_VERSION, Links, links};

/// Repository pages, relative to `repository_url`.
const USER_GUIDE: &str = "blob/main/docs/USER_GUIDE.md";
const CHANGELOG: &str = "blob/main/CHANGELOG.md";
const BUG_REPORT: &str = "issues/new?template=bug_report.yml";
const FEATURE_REQUEST: &str = "issues/new?template=feature_request.yml";
const COMPATIBILITY_REPORT: &str = "issues/new?template=hdr_compatibility.yml";
const QUESTION: &str = "discussions/new?category=q-a";
const SECURITY_REPORT: &str = "security/advisories/new";
/// Longest system report put into a prefilled form, so the link stays well
/// below URL length limits.
const REPORT_LIMIT: usize = 6000;

/// Percent-encode a query value (RFC 3986 unreserved characters kept).
fn query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `form` (an issue-form URL) with text fields filled through GitHub's
/// issue-form query parameters (`field id = value`).
fn prefilled(form: &str, fields: &[(&str, &str)]) -> String {
    let mut url = form.to_owned();
    for (id, value) in fields {
        url.push('&');
        url.push_str(id);
        url.push('=');
        url.push_str(&query_value(value));
    }
    url
}

/// Operating system, version, build and architecture.
fn platform_field() -> String {
    format!(
        "{} {}",
        super::about::os_description(),
        std::env::consts::ARCH
    )
}

/// The version as the forms ask for it.
fn version_field() -> String {
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    format!("{ENGINE_VERSION} ({build})")
}

/// The menu's targets, resolved once per render.
#[derive(Clone)]
struct HelpTargets {
    labels: HelpLabels,
    website: Option<String>,
    guide: Option<String>,
    changelog: Option<String>,
    bug: Option<String>,
    question: Option<String>,
    feature: Option<String>,
    compatibility: Option<String>,
    security: Option<String>,
    sponsor_github: Option<String>,
    sponsor_kofi: Option<String>,
    sponsor_paypal: Option<String>,
    data_folder: Option<PathBuf>,
}

#[derive(Clone)]
struct HelpLabels {
    about: SharedString,
    guide: SharedString,
    whats_new: SharedString,
    updates: SharedString,
    bug: SharedString,
    question: SharedString,
    feature: SharedString,
    compatibility: SharedString,
    security: SharedString,
    copy_info: SharedString,
    data_folder: SharedString,
    website: SharedString,
    donate: SharedString,
    sponsor_github: SharedString,
    sponsor_kofi: SharedString,
    sponsor_paypal: SharedString,
}

impl HelpTargets {
    fn new(links: &Links, labels: HelpLabels, data_folder: Option<PathBuf>) -> Self {
        let page = |path| links.repository_page(path);
        Self {
            labels,
            website: links.repository.clone(),
            guide: page(USER_GUIDE),
            changelog: page(CHANGELOG),
            bug: page(BUG_REPORT),
            question: page(QUESTION),
            feature: page(FEATURE_REQUEST),
            compatibility: page(COMPATIBILITY_REPORT).map(|form| {
                prefilled(
                    &form,
                    &[
                        ("version", &version_field()),
                        ("platform", &platform_field()),
                    ],
                )
            }),
            security: page(SECURITY_REPORT),
            sponsor_github: links.sponsor_github.clone(),
            sponsor_kofi: links.sponsor_kofi.clone(),
            sponsor_paypal: links.sponsor_paypal.clone(),
            data_folder,
        }
    }
}

/// A link entry, disabled while its URL is not configured.
fn link(label: &SharedString, icon: Symbol, url: &Option<String>) -> PopupMenuItem {
    match url {
        Some(url) => PopupMenuItem::link(label.clone(), url.clone()).icon(Icon::new(icon)),
        None => PopupMenuItem::new(label.clone())
            .icon(Icon::new(icon))
            .disabled(true),
    }
}

impl SvelpixApp {
    fn show_about(&mut self, cx: &mut Context<Self>) {
        self.open_settings_group(settings::Group::About, cx);
    }

    /// Open the bug report form with the version, platform and the
    /// **Copy information** report filled in. The user reviews and submits
    /// it on GitHub; nothing is posted from here.
    fn open_bug_report(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(form) = links().repository_page(BUG_REPORT) else {
            return;
        };
        let mut report = self.about_report(window, cx);
        if report.len() > REPORT_LIMIT {
            let mut end = REPORT_LIMIT;
            while !report.is_char_boundary(end) {
                end -= 1;
            }
            report.truncate(end);
        }
        cx.open_url(&prefilled(
            &form,
            &[
                ("version", &version_field()),
                ("platform", &platform_field()),
                ("logs", &report),
            ],
        ));
    }

    /// F1: the user guide in the browser.
    pub(super) fn open_user_guide(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = links().repository_page(USER_GUIDE) {
            cx.open_url(&url);
        }
    }

    fn help_labels(&self) -> HelpLabels {
        let app = [("app", Arg::from(identity().display_name.as_str()))];
        HelpLabels {
            about: self.t_args("help-about", &app),
            guide: self.t("help-user-guide"),
            whats_new: self.t("help-whats-new"),
            updates: self.t("help-check-updates"),
            bug: self.t("help-report-issue"),
            question: self.t("help-ask-question"),
            feature: self.t("help-suggest"),
            compatibility: self.t("help-report-compatibility"),
            security: self.t("help-report-security"),
            copy_info: self.t("help-copy-system-info"),
            data_folder: self.t("help-open-settings-folder"),
            website: self.t("help-website"),
            donate: self.t("help-donate"),
            sponsor_github: self.t("help-donate-github"),
            sponsor_kofi: self.t("help-donate-kofi"),
            sponsor_paypal: self.t("help-donate-paypal"),
        }
    }

    pub(super) fn render_help_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let label = self.t("help-menu");
        let folder = self
            .data_folder()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf);
        let targets = HelpTargets::new(links(), self.help_labels(), folder);
        let app = cx.entity().downgrade();
        Button::new("help-menu")
            .ghost()
            .disabled(self.editor.is_some())
            .icon(Icon::new(Symbol::CircleQuestionMark))
            .accessibility_label(label.clone())
            .tooltip_with_action(label, &OpenUserGuide, Some(KEY_CONTEXT))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                let t = &targets;
                let l = &t.labels;
                let (about_app, copy_app, update_app, bug_app) =
                    (app.clone(), app.clone(), app.clone(), app.clone());
                let folder = t.data_folder.clone();
                let donate = t.clone();
                menu.min_w(px(260.))
                    .item(
                        PopupMenuItem::new(l.about.clone())
                            .icon(Icon::new(Symbol::Info))
                            .on_click(move |_, _, cx| {
                                // The window may be closing; nothing to show then.
                                _ = about_app.update(cx, |this, cx| this.show_about(cx));
                            }),
                    )
                    .item(link(&l.website, Symbol::Github, &t.website))
                    .submenu_with_icon(
                        Some(Icon::new(Symbol::HandHeart)),
                        l.donate.clone(),
                        window,
                        cx,
                        move |menu: PopupMenu, _, _| {
                            let l = &donate.labels;
                            menu.item(link(
                                &l.sponsor_github,
                                Symbol::Github,
                                &donate.sponsor_github,
                            ))
                            .item(link(&l.sponsor_kofi, Symbol::Coffee, &donate.sponsor_kofi))
                            .item(link(
                                &l.sponsor_paypal,
                                Symbol::Heart,
                                &donate.sponsor_paypal,
                            ))
                        },
                    )
                    .separator()
                    .item(link(&l.guide, Symbol::BookOpen, &t.guide))
                    .item(link(&l.whats_new, Symbol::Sparkles, &t.changelog))
                    .item(
                        PopupMenuItem::new(l.updates.clone())
                            .icon(Icon::new(Symbol::Download))
                            .on_click(move |_, _, cx| {
                                _ = update_app.update(cx, |this, cx| {
                                    this.open_settings_group(settings::Group::Updates, cx);
                                    this.check_for_updates(true, cx);
                                });
                            }),
                    )
                    .separator()
                    .item(
                        // A link item (external-link marker like the others),
                        // whose URL is built on click with the report filled in.
                        PopupMenuItem::link(l.bug.clone(), String::new())
                            .icon(Icon::new(Symbol::Bug))
                            .disabled(t.bug.is_none())
                            .on_click(move |_, window, cx| {
                                _ = bug_app.update(cx, |this, cx| this.open_bug_report(window, cx));
                            }),
                    )
                    .item(link(
                        &l.question,
                        Symbol::MessageCircleQuestionMark,
                        &t.question,
                    ))
                    .item(link(&l.feature, Symbol::Lightbulb, &t.feature))
                    .item(link(&l.compatibility, Symbol::Camera, &t.compatibility))
                    .item(link(&l.security, Symbol::ShieldAlert, &t.security))
                    .separator()
                    .item(
                        PopupMenuItem::new(l.copy_info.clone())
                            .icon(Icon::new(Symbol::Copy))
                            .on_click(move |_, window, cx| {
                                _ = copy_app.update(cx, |this, cx| this.copy_about(window, cx));
                            }),
                    )
                    .item(
                        PopupMenuItem::new(l.data_folder.clone())
                            .icon(Icon::new(Symbol::FolderOpen))
                            .disabled(folder.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(dir) = &folder {
                                    cx.open_with_system(dir);
                                }
                            }),
                    )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> HelpLabels {
        let s = SharedString::from("x");
        HelpLabels {
            about: s.clone(),
            guide: s.clone(),
            whats_new: s.clone(),
            updates: s.clone(),
            bug: s.clone(),
            question: s.clone(),
            feature: s.clone(),
            compatibility: s.clone(),
            security: s.clone(),
            copy_info: s.clone(),
            data_folder: s.clone(),
            website: s.clone(),
            donate: s.clone(),
            sponsor_github: s.clone(),
            sponsor_kofi: s.clone(),
            sponsor_paypal: s,
        }
    }

    #[test]
    fn targets_follow_the_repository_and_stay_unset_without_one() {
        let with = Links {
            repository: Some("https://example.invalid/o/r/".into()),
            sponsor_github: None,
            sponsor_paypal: Some("https://example.invalid/pay".into()),
            ..Links::default()
        };
        let t = HelpTargets::new(&with, labels(), None);
        assert_eq!(
            t.bug.as_deref(),
            Some("https://example.invalid/o/r/issues/new?template=bug_report.yml")
        );
        assert_eq!(
            t.feature.as_deref(),
            Some("https://example.invalid/o/r/issues/new?template=feature_request.yml")
        );
        assert_eq!(t.sponsor_github, None);
        assert_eq!(
            t.sponsor_paypal.as_deref(),
            Some("https://example.invalid/pay")
        );

        let t = HelpTargets::new(&Links::default(), labels(), None);
        assert!(
            [&t.website, &t.guide, &t.bug, &t.question, &t.security]
                .iter()
                .all(|u| u.is_none())
        );
    }

    #[test]
    fn prefilled_forms_encode_values_for_existing_fields() {
        let url = prefilled(
            "https://example.invalid/o/r/issues/new?template=bug_report.yml",
            &[("version", "0.1.0 (release)"), ("logs", "a: b\n[ç]&x=1")],
        );
        assert_eq!(
            url,
            "https://example.invalid/o/r/issues/new?template=bug_report.yml\
             &version=0.1.0%20%28release%29&logs=a%3A%20b%0A%5B%C3%A7%5D%26x%3D1"
        );
        // Every prefilled id must be a text field of the form, or GitHub
        // ignores it silently.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ISSUE_TEMPLATE");
        for (form, ids) in [
            ("bug_report.yml", &["version", "platform", "logs"][..]),
            ("hdr_compatibility.yml", &["version", "platform"][..]),
        ] {
            let text = std::fs::read_to_string(dir.join(form)).expect("form");
            for id in ids {
                let at = text
                    .find(&format!("id: {id}\n"))
                    .unwrap_or_else(|| panic!("{form}: no field {id}"));
                let kind = text[..at].rsplit("type:").next().unwrap_or_default();
                assert!(
                    kind.trim_start().starts_with("input")
                        || kind.trim_start().starts_with("textarea"),
                    "{form}: {id} is not a text field"
                );
            }
        }
    }

    /// The issue templates the menu links to must exist in the repository.
    #[test]
    fn linked_issue_templates_exist() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ISSUE_TEMPLATE");
        for page in [BUG_REPORT, FEATURE_REQUEST, COMPATIBILITY_REPORT] {
            let name = page.rsplit('=').next().unwrap_or_default();
            assert!(dir.join(name).is_file(), "{name} is missing");
        }
        for page in [USER_GUIDE, CHANGELOG] {
            let file = page.trim_start_matches("blob/main/");
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(file)
                    .is_file(),
                "{file} is missing"
            );
        }
    }
}
