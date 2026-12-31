//! The Inspect window: everything the engine can read about an image.
//!
//! The app and the Explorer menu open the same window. It only reads files,
//! on a background thread, and never sends or stores what it shows.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::assets::IconName as Symbol;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, TitleBar,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, AppContext as _, Bounds, ClickEvent, ClipboardItem, Context, Entity,
    ExternalPaths, FocusHandle, FontWeight, Image, InteractiveElement as _, IntoElement,
    KeyDownEvent, ObjectFit, ParentElement as _, Pixels, Render, RenderImage, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    Task, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img, px, rems,
    size, uniform_list,
};
use svelpix_core::details::{self, Report, Text, Value};
use svelpix_core::{ImageFormat, ResourceLimits, identity};
use svelpix_i18n::{Arg, Localizer};
use svelpix_runtime::Settings;
use svelpix_runtime::discover::{Discovery, discover};

use crate::app::SvelpixApp;
use crate::model::display_name;
use crate::preview;
use crate::rows::{Rows, row_height};

/// Height of every line.
const ROW: f32 = 1.625;
/// Most files one window steps through.
const MAX_FILES: usize = 10_000;
/// Longer values are cut in the tooltip; copying keeps them whole.
const MAX_TOOLTIP: usize = 600;

pub struct Options {
    pub roots: Vec<PathBuf>,
    pub locale: &'static str,
    /// Interface size in percent.
    pub ui_scale: u16,
    /// Set outside the main app, where nothing has applied the theme yet.
    pub settings: Option<Settings>,
}

/// Open a window for the images in `roots`. It closes together with `owner`.
pub fn open(options: Options, owner: Option<Entity<SvelpixApp>>, cx: &mut App) {
    let scale = f32::from(options.ui_scale) / 100.;
    let l10n = Localizer::new(options.locale, &identity().display_name);
    let window = WindowOptions {
        app_id: Some(identity::app_id().to_owned()),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(760. * scale), px(860. * scale)),
            cx,
        ))),
        window_min_size: Some(size(px(420.), px(320.))),
        titlebar: Some(TitlebarOptions {
            title: Some(
                format!("{} - {}", l10n.t("action-inspect"), identity().display_name).into(),
            ),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    };
    gpui_kit::open_window(window, cx, move |window, cx| {
        cx.new(|cx| Inspector::new(options, l10n, owner, window, cx))
    })
    .detach_and_log_err(cx);
}

/// One line of the list; all have the same height.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    Space,
    Title(SharedString),
    Row {
        label: SharedString,
        value: SharedString,
    },
    /// One line of a table of numbers.
    Numbers(SharedString),
}

enum Content {
    Loading,
    Ready {
        lines: Vec<Line>,
        format: ImageFormat,
        /// Latitude and longitude, when the file has them.
        location: Option<(f64, f64)>,
    },
    Failed(SharedString),
}

#[derive(Clone, Copy, PartialEq)]
enum Copied {
    Report,
    /// The section whose title is this line.
    Section(usize),
}

enum Preview {
    Loading,
    Ready(Arc<RenderImage>),
    Failed(SharedString),
}

struct Inspector {
    l10n: Localizer,
    logo: Arc<Image>,
    files: Vec<PathBuf>,
    current: usize,
    content: Content,
    preview: Preview,
    /// What was copied last, to confirm it on its button.
    copied: Option<Copied>,
    /// Title the window has now.
    title: SharedString,
    rem: Pixels,
    focus: FocusHandle,
    rows: Rows,
    task: Task<()>,
    _owner: Option<Subscription>,
}

/// What a background thread reads about a file.
struct FileFacts {
    bytes: u64,
    created: Option<SystemTime>,
    modified: Option<SystemTime>,
    report: Report,
}

fn read(path: &Path) -> std::io::Result<FileFacts> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > ResourceLimits::default().max_file_bytes {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    let report = details::describe(&std::fs::read(path)?);
    Ok(FileFacts {
        bytes: meta.len(),
        created: meta.created().ok(),
        modified: meta.modified().ok(),
        report,
    })
}

fn image_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    discover(roots, true, &[], |event| {
        if let Discovery::File(file) = event {
            files.push(file.path);
        }
        files.len() < MAX_FILES
    });
    files
}

fn local_time(time: SystemTime) -> Option<String> {
    let stamp = jiff::Timestamp::try_from(time).ok()?;
    let local = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(local.strftime("%Y-%m-%d %H:%M:%S").to_string())
}

fn text(l10n: &Localizer, text: &Text) -> String {
    match text {
        Text::Key(key) => l10n.t(key),
        Text::Raw(raw) => raw.clone(),
    }
}

fn value(l10n: &Localizer, value: &Value) -> String {
    match value {
        Value::Text(value) => text(l10n, value),
        Value::Bytes(n) => exact_bytes(l10n, *n),
        Value::Number { value, decimals } => l10n.decimal(*value, *decimals),
        Value::Percent(ratio) => l10n.percent(*ratio),
        Value::Reason(reason) => l10n.t(&reason.l10n_key()),
        Value::Part { offset, bytes } => {
            format!("0x{offset:08X} · {}", exact_bytes(l10n, *bytes))
        }
        Value::Location {
            latitude,
            longitude,
        } => format!("{latitude:.6}, {longitude:.6}"),
    }
}

/// `1.2 MiB (1258291)`, or only the size when that is exact.
fn exact_bytes(l10n: &Localizer, n: u64) -> String {
    let short = l10n.bytes(n);
    if n < 1024 {
        short
    } else {
        format!("{short} ({n})")
    }
}

fn lines(l10n: &Localizer, path: &Path, facts: &FileFacts) -> Vec<Line> {
    let mut lines = Vec::new();
    let title = |lines: &mut Vec<Line>, key: &str| {
        if !lines.is_empty() {
            lines.push(Line::Space);
        }
        lines.push(Line::Title(l10n.t(key).into()));
    };
    let row = |label: String, value: String| Line::Row {
        label: label.into(),
        value: value.into(),
    };
    title(&mut lines, "inspect-section-file");
    lines.push(row(l10n.t("inspect-name"), display_name(path)));
    if let Some(folder) = path.parent() {
        lines.push(row(l10n.t("inspect-folder"), folder.display().to_string()));
    }
    lines.push(row(l10n.t("inspect-size"), exact_bytes(l10n, facts.bytes)));
    for (key, time) in [
        ("inspect-created", facts.created),
        ("inspect-modified", facts.modified),
    ] {
        if let Some(time) = time.and_then(local_time) {
            lines.push(row(l10n.t(key), time));
        }
    }
    for section in &facts.report.sections {
        title(&mut lines, section.title);
        for entry in &section.rows {
            lines.push(row(text(l10n, &entry.label), value(l10n, &entry.value)));
        }
        for table in &section.tables {
            let label = format!("{} {}", text(l10n, &table.label), table.id);
            // The explanation of the numbers, once per kind of table.
            let hint = if table.columns == 16 {
                "inspect-huffman-hint"
            } else {
                "inspect-quant-hint"
            };
            lines.push(row(label, l10n.t(hint)));
            let width = table.values.iter().max().map_or(1, |n| n.to_string().len());
            lines.extend(table.values.chunks(table.columns.max(1)).map(|numbers| {
                let cells: Vec<_> = numbers.iter().map(|n| format!("{n:>width$}")).collect();
                Line::Numbers(cells.join("  ").into())
            }));
        }
    }
    lines
}

fn location(report: &Report) -> Option<(f64, f64)> {
    let mut rows = report.sections.iter().flat_map(|section| &section.rows);
    rows.find_map(|row| match row.value {
        Value::Location {
            latitude,
            longitude,
        } => Some((latitude, longitude)),
        _ => None,
    })
}

/// Map sites and their link to a pin at the place.
fn map_links((lat, lon): (f64, f64)) -> [(&'static str, String); 6] {
    let (lat, lon) = (format!("{lat:.6}"), format!("{lon:.6}"));
    [
        (
            "Google Maps",
            format!("https://www.google.com/maps/search/?api=1&query={lat}%2C{lon}"),
        ),
        (
            "Apple Maps",
            format!("https://maps.apple.com/place?coordinate={lat},{lon}"),
        ),
        (
            "Bing Maps",
            format!(
                "https://www.bing.com/maps?cp={lat}~{lon}&lvl=16&sp=point.{lat}_{lon}_{lat}%2C{lon}"
            ),
        ),
        (
            "OpenStreetMap",
            format!("https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map=16/{lat}/{lon}"),
        ),
        (
            "HERE WeGo",
            format!("https://share.here.com/l/{lat},{lon}?z=16"),
        ),
        // Longitude comes first here.
        (
            "Yandex Maps",
            format!("https://yandex.com/maps/?ll={lon},{lat}&z=16&pt={lon},{lat}"),
        ),
    ]
}

/// What copying the line at `index` takes: a title with its whole section, a
/// row with the numbers below it, or nothing.
fn copied_lines(lines: &[Line], index: usize) -> &[Line] {
    let Some((first, rest)) = lines.get(index..).and_then(<[Line]>::split_first) else {
        return &[];
    };
    let more = match first {
        Line::Title(_) => rest.iter().take_while(|l| **l != Line::Space).count(),
        Line::Row { .. } => rest
            .iter()
            .take_while(|l| matches!(l, Line::Numbers(_)))
            .count(),
        Line::Space | Line::Numbers(_) => return &[],
    };
    &lines[index..=index + more]
}

/// The lines as plain text.
fn plain_text(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        match line {
            Line::Space => {}
            Line::Title(title) => out.push_str(&format!("[{title}]")),
            Line::Row { label, value } => out.push_str(&format!("{label}: {value}")),
            Line::Numbers(numbers) => out.push_str(numbers),
        }
        out.push('\n');
    }
    out
}

impl Inspector {
    fn new(
        options: Options,
        l10n: Localizer,
        owner: Option<Entity<SvelpixApp>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(windows)]
        if let Some(settings) = &options.settings {
            crate::theme::apply_settings(settings, window, cx);
        }
        #[cfg(not(windows))]
        let _ = &options.settings;
        // Left open, it would keep the app running without its main window.
        let owner = owner.map(|owner| {
            cx.observe_release_in(&owner, window, |_, _, window, _| window.remove_window())
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            l10n,
            logo: crate::assets::logo(),
            files: Vec::new(),
            current: 0,
            content: Content::Loading,
            preview: Preview::Loading,
            copied: None,
            title: SharedString::default(),
            rem: window.rem_size() * (f32::from(options.ui_scale) / 100.),
            focus,
            rows: Rows::default(),
            task: Task::ready(()),
            _owner: owner,
        };
        this.find(options.roots, cx);
        this
    }

    fn t(&self, key: &str) -> SharedString {
        self.l10n.t(key).into()
    }

    /// Replace the files with the images in `roots` and show the first.
    fn find(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.content = Content::Loading;
        self.files.clear();
        self.drop_preview(cx);
        let files = cx
            .background_executor()
            .spawn(async move { image_files(&roots) });
        self.task = cx.spawn(async move |this, cx| {
            let files = files.await;
            let _ = this.update(cx, |this, cx| {
                this.files = files;
                if this.files.is_empty() {
                    this.content = Content::Failed(this.t("inspect-no-files"));
                    cx.notify();
                } else {
                    this.show(0, cx);
                }
            });
        });
        cx.notify();
    }

    /// Forget the picture and free its texture.
    fn drop_preview(&mut self, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.preview, Preview::Loading);
        if let Preview::Ready(image) = old {
            cx.drop_image(image, None);
        }
    }

    fn show(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(path) = self.files.get(index).cloned() else {
            return;
        };
        self.current = index;
        self.content = Content::Loading;
        self.copied = None;
        self.drop_preview(cx);
        self.rows.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let facts = cx.background_executor().spawn({
            let path = path.clone();
            async move { read(&path) }
        });
        // Replacing the task drops the result of a file already left behind.
        self.task = cx.spawn(async move |this, cx| {
            let facts = facts.await;
            let picture = this.update(cx, |this, cx| {
                cx.notify();
                match facts {
                    Ok(facts) => {
                        this.content = Content::Ready {
                            lines: lines(&this.l10n, &path, &facts),
                            format: facts.report.format,
                            location: location(&facts.report),
                        };
                        let heif_layout = this.l10n.t("reason-unsupported-operation");
                        let codec_unavailable = this.l10n.t("reason-codec-unavailable");
                        let icon_unshown = this.l10n.t("preview-icon-no-picture");
                        // Decoding can take longer than reading the facts.
                        Some(cx.background_executor().spawn(async move {
                            preview::thumbnail(
                                &path,
                                &heif_layout,
                                &codec_unavailable,
                                &icon_unshown,
                            )
                        }))
                    }
                    Err(error) => {
                        this.content = Content::Failed(error.to_string().into());
                        None
                    }
                }
            });
            let Ok(Some(picture)) = picture else { return };
            let picture = picture.await;
            let _ = this.update(cx, |this, cx| {
                this.preview = match picture {
                    Ok(image) => Preview::Ready(image),
                    Err(error) => Preview::Failed(
                        this.l10n
                            .t_args("preview-failed", &[("error", Arg::from(error))])
                            .into(),
                    ),
                };
                cx.notify();
            });
        });
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let next = if forward {
            Some(self.current + 1)
        } else {
            self.current.checked_sub(1)
        };
        if let Some(next) = next {
            self.show(next, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Content::Ready { lines, .. } = &self.content {
            cx.write_to_clipboard(ClipboardItem::new_string(plain_text(lines)));
            self.copied = Some(Copied::Report);
            cx.notify();
        }
    }

    /// Copy the row or the section at `index`, names included.
    fn copy_line(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Content::Ready { lines, .. } = &self.content {
            let text = plain_text(copied_lines(lines, index));
            cx.write_to_clipboard(ClipboardItem::new_string(text.trim_end().to_owned()));
            self.copied =
                matches!(lines.get(index), Some(Line::Title(_))).then_some(Copied::Section(index));
            cx.notify();
        }
    }

    /// Open the file with the system's default app.
    fn open_file(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.files.get(self.current).filter(|path| path.is_file()) {
            cx.open_with_system(path);
        }
    }

    /// Show the file, selected, in the system file manager.
    fn reveal_file(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.files.get(self.current).filter(|path| path.exists()) {
            cx.reveal_path(path);
        }
    }

    /// What the window shows, then the product name, as other windows do.
    fn window_title(&self) -> SharedString {
        match self.files.get(self.current) {
            Some(path) => self
                .l10n
                .t_args("inspect-title", &[("name", Arg::from(display_name(path)))])
                .into(),
            None => format!(
                "{} - {}",
                self.l10n.t("action-inspect"),
                identity().display_name
            )
            .into(),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" => window.remove_window(),
            "left" => self.step(false, cx),
            "right" => self.step(true, cx),
            "c" if key.modifiers.secondary(cx) => self.copy(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_line(
        &self,
        index: usize,
        line: &Line,
        row: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let base = div().w_full().h(row).px_4().flex().items_center();
        match line {
            Line::Space => base.into_any_element(),
            Line::Title(title) => base
                .border_b_1()
                .border_color(theme.border)
                .font_weight(FontWeight::SEMIBOLD)
                .gap_2()
                .child(title.clone())
                .child({
                    let copied = self.copied == Some(Copied::Section(index));
                    let label = self.t(if copied {
                        "inspect-copied"
                    } else {
                        "inspect-copy-section"
                    });
                    Button::new(("copy-section", index))
                        .xsmall()
                        .ghost()
                        .icon(if copied { Symbol::Check } else { Symbol::Copy })
                        .accessibility_label(format!("{label}: {title}"))
                        .tooltip(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_line(index, cx)))
                })
                .into_any_element(),
            Line::Numbers(numbers) => base
                .pl_8()
                .font_family(theme.mono_font_family.clone())
                .whitespace_nowrap()
                .child(numbers.clone())
                .into_any_element(),
            Line::Row { label, value } => {
                let hint: SharedString = format!(
                    "{}\n{}",
                    value.chars().take(MAX_TOOLTIP).collect::<String>(),
                    self.l10n.t("inspect-copy-value")
                )
                .into();
                base.id(("line", index))
                    .gap_3()
                    .cursor_pointer()
                    .hover(|el| el.bg(theme.accent))
                    .aria_label(format!("{label}: {value}"))
                    .tooltip(move |window, cx| {
                        let hint = hint.clone();
                        Tooltip::element(move |_, _| div().max_w(rems(28.)).child(hint.clone()))
                            .build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_line(index, cx)))
                    .child(
                        div()
                            .w(rems(17.))
                            .flex_shrink_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(label.clone()),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(value.clone()))
                    .into_any_element()
            }
        }
    }

    fn render_preview(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let height = (window.viewport_size().height * 0.3).min(window.rem_size() * 16.);
        let inspector = cx.entity().downgrade();
        let open = self.t("action-open-default");
        let reveal = self.t("action-show-in-folder");
        div()
            .id("preview")
            .flex_shrink_0()
            .w_full()
            .h(height)
            .p_3()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.group_box)
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .child(match &self.preview {
                Preview::Loading => self.t("preview-loading").into_any_element(),
                Preview::Failed(error) => error.clone().into_any_element(),
                Preview::Ready(image) => img(image.clone())
                    .size_full()
                    .object_fit(ObjectFit::ScaleDown)
                    .into_any_element(),
            })
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.open_file(cx);
                }
            }))
            .context_menu(move |menu, _, _| {
                let act = |f: fn(&mut Self, &mut Context<Self>)| {
                    let inspector = inspector.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        _ = inspector.update(cx, f);
                    }
                };
                menu.item(
                    PopupMenuItem::new(open.clone())
                        .icon(Icon::new(IconName::ExternalLink))
                        .on_click(act(Self::open_file)),
                )
                .item(
                    PopupMenuItem::new(reveal.clone())
                        .icon(Icon::new(IconName::FolderOpen))
                        .on_click(act(Self::reveal_file)),
                )
            })
    }

    /// Tooltip and entries of the map menu, when the file has a location.
    fn maps(&self) -> Option<(SharedString, Vec<(SharedString, String)>)> {
        let Content::Ready {
            location: Some(place),
            ..
        } = &self.content
        else {
            return None;
        };
        let items = map_links(*place).map(|(name, url)| {
            let label = self
                .l10n
                .t_args("inspect-open-map", &[("name", Arg::from(name))]);
            (label.into(), url)
        });
        Some((self.t("inspect-maps"), items.into()))
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let name = self
            .files
            .get(self.current)
            .map(|path| display_name(path))
            .unwrap_or_default();
        // From the contents, so a wrong extension stands out.
        let format = match &self.content {
            Content::Ready { format, .. } if *format != ImageFormat::Unknown => Some(*format),
            _ => None,
        };
        let many = self.files.len() > 1;
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .when(many, |el| {
                el.child(
                    Button::new("inspect-previous")
                        .small()
                        .ghost()
                        .icon(IconName::ChevronLeft)
                        .tooltip(self.t("inspect-previous"))
                        .accessibility_label(self.t("inspect-previous"))
                        .disabled(self.current == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
                )
                .child(
                    Button::new("inspect-next")
                        .small()
                        .ghost()
                        .icon(IconName::ChevronRight)
                        .tooltip(self.t("inspect-next"))
                        .accessibility_label(self.t("inspect-next"))
                        .disabled(self.current + 1 >= self.files.len())
                        .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
                )
            })
            .when_some(format, |el, format| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .px_1p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.secondary)
                        .text_color(theme.secondary_foreground)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format.name()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .when(many, |el| {
                let position = self.l10n.t_args(
                    "inspect-position",
                    &[
                        ("done", Arg::from(self.current + 1)),
                        ("total", Arg::from(self.files.len())),
                    ],
                );
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .child(position),
                )
            })
            .when_some(self.maps(), |el, (label, items)| {
                el.child(
                    Button::new("maps")
                        .small()
                        .icon(Symbol::MapPin)
                        .dropdown_caret(true)
                        // A button without a label is square, which cuts the arrow.
                        .w(rems(2.75))
                        .accessibility_label(label.clone())
                        .tooltip(label)
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                            items.iter().fold(menu, |menu, (label, url)| {
                                menu.item(PopupMenuItem::link(label.clone(), url.clone()))
                            })
                        }),
                )
            })
            .child(
                Button::new("inspect-copy")
                    .small()
                    .icon(Symbol::Copy)
                    .label(self.t(if self.copied == Some(Copied::Report) {
                        "inspect-copied"
                    } else {
                        "inspect-copy"
                    }))
                    .disabled(!matches!(self.content, Content::Ready { .. }))
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.rem_size() != self.rem {
            window.set_rem_size(self.rem);
        }
        let title = self.window_title();
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
        let theme = cx.theme();
        let message = |text: SharedString| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element()
        };
        let body = match &self.content {
            Content::Loading => message(self.t("inspect-reading")),
            Content::Failed(error) => message(error.clone()),
            Content::Ready { lines, .. } => {
                let row = row_height(rems(ROW), window);
                let list = uniform_list(
                    "inspect-lines",
                    lines.len(),
                    cx.processor(move |this, range: Range<usize>, _, cx| {
                        let Content::Ready { lines, .. } = &this.content else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|i| Some(this.render_line(i, lines.get(i)?, row, cx)))
                            .collect()
                    }),
                );
                // The margins stay in place while the lines scroll.
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .pt_2()
                    .pb_4()
                    .child(self.rows.render(list, row, cx.entity_id()))
                    .into_any_element()
            }
        };
        let title_bar = TitleBar::new()
            .bg(theme.group_box)
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        img(self.logo.clone())
                            .size_5()
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(div().min_w_0().truncate().child(self.title.clone())),
            );
        #[cfg(windows)]
        let title_bar =
            title_bar
                .window_controls(false)
                .child(crate::window_controls::window_controls(
                    &self.l10n, window, cx,
                ));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.find(paths.paths().to_vec(), cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_sm()
            .child(title_bar)
            .child(self.render_header(cx))
            .when(matches!(self.content, Content::Ready { .. }), |el| {
                el.child(self.render_preview(window, cx))
            })
            .child(div().flex_1().min_h_0().child(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_core::ReasonCode;

    /// Every label the report uses must be in the catalogs, which would
    /// otherwise show the raw key.
    #[test]
    fn every_report_key_is_translated() {
        let l10n = Localizer::new("en", "App");
        let sources = [
            include_str!("../../svelpix-core/src/details.rs"),
            include_str!("../../svelpix-core/src/details/exif.rs"),
            include_str!("../../svelpix-core/src/details/formats.rs"),
            include_str!("../../svelpix-core/src/details/jpeg.rs"),
            include_str!("../../svelpix-core/src/details/text.rs"),
            include_str!("inspector.rs"),
        ];
        // An element ID, and the prefixes this test looks for.
        let ids = ["inspect-lines", "inspect-", "cli-inspect-"];
        let keys: Vec<_> = sources
            .iter()
            .flat_map(|source| source.split('"').skip(1))
            .filter(|text| text.starts_with("inspect-") || text.starts_with("cli-inspect-"))
            .filter(|text| !ids.contains(text))
            .collect();
        assert!(keys.len() > 80);
        for key in keys {
            assert!(l10n.has_message(key), "{key}");
        }
    }

    #[test]
    fn report_becomes_lines_and_text() {
        let l10n = Localizer::new("en", "App");
        let facts = FileFacts {
            bytes: 2048,
            created: None,
            modified: None,
            report: details::describe(b"not an image"),
        };
        let lines = lines(&l10n, Path::new("photos/a.jpg"), &facts);
        let text = plain_text(&lines);
        assert!(text.starts_with("[File]\nName: a.jpg\n"), "{text}");
        assert!(text.contains("2.0 KiB (2048)"), "{text}");
        let reason = l10n.t(&ReasonCode::UnsupportedFormat.l10n_key());
        assert!(text.contains(&reason), "{text}");
        assert_eq!(location(&facts.report), None);
    }

    #[test]
    fn copying_a_line_takes_what_belongs_to_it() {
        let row = |label: &'static str| Line::Row {
            label: label.into(),
            value: "1".into(),
        };
        let lines = [
            Line::Title("First".into()),
            row("a"),
            row("b"),
            Line::Space,
            Line::Title("Tables".into()),
            row("DC 0"),
            Line::Numbers("0  1".into()),
            Line::Numbers("2  3".into()),
            row("DC 1"),
        ];
        let copy = |index| plain_text(copied_lines(&lines, index));
        assert_eq!(copy(0), "[First]\na: 1\nb: 1\n");
        assert_eq!(copy(1), "a: 1\n");
        assert_eq!(copy(4), "[Tables]\nDC 0: 1\n0  1\n2  3\nDC 1: 1\n");
        assert_eq!(copy(5), "DC 0: 1\n0  1\n2  3\n");
        assert_eq!(copy(3), "");
        assert_eq!(copy(99), "");
    }

    #[test]
    fn map_links_put_the_place_in_each_sites_order() {
        for (name, url) in map_links((-33.8568, 151.2153)) {
            assert!(url.starts_with("https://"), "{url}");
            let (lat, lon) = (url.find("-33.856800"), url.find("151.215300"));
            let (lat, lon) = (lat.expect("latitude"), lon.expect("longitude"));
            assert_eq!(lon < lat, name == "Yandex Maps", "{url}");
        }
    }
}
