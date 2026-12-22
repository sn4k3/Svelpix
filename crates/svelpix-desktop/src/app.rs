//! Main window view.
//!
//! All filesystem work (discovery, decoding, encoding, metrics, writing)
//! runs on a dedicated batch thread owned by `svelpix-runtime`. The UI thread
//! only drains a coalesced event buffer every [`UI_TICK`].

mod about;
mod backups;
mod closing;
mod comparison;
mod convert;
mod copies;
mod hardware;
mod help_menu;
mod preferences;
mod profiles;
mod queue_tools;
mod quick_toggles;
mod resize;
mod settings;
mod statistics;
mod title_bar;
mod updates;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::accesskit::Role;
use gpui_kit::assets::IconName as Symbol;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::PieChart;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, Theme, ThemeMode,
};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Corners, ElementId, Entity, ExternalPaths,
    FocusHandle, FontWeight, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement,
    KeyBinding, ObjectFit, ParentElement as _, PathPromptOptions, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task, Window,
    canvas, div, img, px, relative, rems, rgb, uniform_list,
};
use svelpix_core::{ExportOptions, OptimizationPolicy, Profile, ReasonCode, identity};
use svelpix_i18n::{
    Arg, Localizer, SHIPPED_LOCALES, negotiate, resolve_explicit, system_preferences,
};
use svelpix_runtime::history::{HistoryEntry, HistoryPage, iso_utc, unix_now};
use svelpix_runtime::settings::{ConvertDestination, UI_SCALE_RANGE, is_valid_copy_suffix};
use svelpix_runtime::{
    BackupMode, BatchControl, BatchEvent, BatchRequest, CollisionPolicy, CopyDestination,
    FileStatus, History, HistoryInsights, HistoryStats, LanguagePref, Operation, RunContext,
    Settings, SettingsStore, ThemePref, run_batch,
};

const HISTORY_PAGE_SIZE: usize = 100;
const HISTORY_SEARCH_DELAY: Duration = Duration::from_millis(200);

/// Snapshot for the history page.
struct HistoryView {
    stats: HistoryStats,
    insights: HistoryInsights,
}

/// Calendar months shown in the Statistics savings chart.
const STATISTICS_MONTHS: usize = 12;

fn set_history_error(slot: &Mutex<Option<String>>, error: String) {
    if let Ok(mut e) = slot.lock() {
        *e = Some(error);
    }
}

use crate::model::{
    Compression, QueueFilter, QueueModel, QueueRow, QueueSort, RowState, SortOrder, display_name,
};
use crate::preview;

/// Fixed neutral surround for image previews, identical in every theme.
const PREVIEW_SURROUND: u32 = 0x77_77_77;

enum PreviewContent {
    Loading,
    Ready {
        before: Arc<preview::PreviewImage>,
        after: Arc<preview::PreviewImage>,
    },
    Failed(SharedString),
}

fn preview_dimensions_match(before: &preview::PreviewImage, after: &preview::PreviewImage) -> bool {
    (before.width, before.height) == (after.width, after.height)
}

struct PreviewState {
    list: Worklist,
    key: (u64, u64),
    name: String,
    original_bytes: u64,
    output_bytes: u64,
    view: comparison::View,
    content: PreviewContent,
    _task: Option<Task<()>>,
}

impl PreviewState {
    fn allows_slider(&self) -> bool {
        match &self.content {
            PreviewContent::Ready { before, after } => preview_dimensions_match(before, after),
            _ => true,
        }
    }
}

const UI_TICK: Duration = Duration::from_millis(120);
/// How long a notice stays before it hides itself.
const NOTICE_DURATION: Duration = Duration::from_secs(6);

fn h_flex() -> gpui_kit::Div {
    div().flex().flex_row().items_center()
}

fn v_flex() -> gpui_kit::Div {
    div().flex().flex_col()
}

fn switch_row(label: SharedString, control: Switch) -> gpui_kit::Div {
    h_flex()
        .gap_3()
        .text_sm()
        .child(div().min_w_0().flex_1().child(label.clone()))
        .child(control.accessibility_label(label))
}

fn track(fraction: f32, fill: Hsla, background: Hsla) -> gpui_kit::Div {
    div().h_2().rounded_full().bg(background).child(
        div()
            .h_full()
            .rounded_full()
            .bg(fill)
            .w(relative(fraction.clamp(0., 1.))),
    )
}

struct RunningBatch {
    list: Worklist,
    /// Roots of this batch, kept in the saved queue until it finishes.
    roots: Vec<PathBuf>,
    control: Arc<BatchControl>,
    paused: bool,
    _task: Task<()>,
}

/// Resolve the language intent to a shipped locale tag.
/// How much larger a written copy is than its source (0.12 = 12% larger),
/// or `None` when it is not larger or nothing was written.
fn row_growth(row: &QueueRow) -> Option<f64> {
    let written = matches!(
        row.state,
        RowState::Done(
            FileStatus::Optimized
                | FileStatus::Exported
                | FileStatus::WouldOptimize
                | FileStatus::WouldExport
        )
    );
    let output = row.output_bytes?;
    (written && row.original_bytes > 0 && output > row.original_bytes)
        .then(|| (output - row.original_bytes) as f64 / row.original_bytes as f64)
}

pub fn resolve_language(pref: &LanguagePref) -> &'static str {
    let shipped: Vec<&'static str> = SHIPPED_LOCALES.iter().map(|l| l.tag).collect();
    match pref {
        LanguagePref::System => negotiate(&system_preferences(), &shipped),
        LanguagePref::Explicit(tag) => resolve_explicit(tag, &shipped),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Queue,
    Convert,
    Statistics,
    History,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Worklist {
    Queue,
    Convert,
}

impl Worklist {
    /// Stable prefix for element IDs that exist in both lists.
    fn id(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::Convert => "convert",
        }
    }

    fn preview_output(self, row: &QueueRow) -> Option<&Path> {
        let status = match self {
            Self::Queue => FileStatus::Optimized,
            Self::Convert => FileStatus::Exported,
        };
        if row.state == RowState::Done(status) {
            row.output_path.as_deref()
        } else {
            None
        }
    }
}

/// Width of the format column, wide enough for "JPEG XL → WebP".
const FORMAT_COLUMN_REMS: f32 = 8.;

/// "PNG", or "PNG → WebP" for a conversion.
fn format_label(
    format: Option<svelpix_core::ImageFormat>,
    output: Option<svelpix_core::ImageFormat>,
) -> String {
    let name =
        |f: Option<svelpix_core::ImageFormat>| f.map_or("—", svelpix_core::ImageFormat::name);
    match output {
        Some(output) => format!("{} → {}", name(format), output.name()),
        None => name(format).to_owned(),
    }
}

pub struct SvelpixApp {
    editor: Option<profiles::Editor>,
    logo: Arc<Image>,
    _launches: Task<()>,
    artwork: Arc<Image>,
    settings: Settings,
    store: Option<SettingsStore>,
    /// Last history problem from a batch thread, shown once as a notice.
    history_error: Arc<Mutex<Option<String>>>,
    l10n: Localizer,
    queue: QueueModel,
    pending: Vec<PathBuf>,
    conversions: QueueModel,
    pending_conversions: Vec<PathBuf>,
    /// Suffix field for same-folder copies; edits persist immediately.
    copy_suffix: Entity<InputState>,
    convert_suffix: Entity<InputState>,
    convert_background: Entity<gpui_kit::base::ColorPickerState>,
    running: Option<RunningBatch>,
    batch_no: u64,
    page: Page,
    #[cfg(windows)]
    explorer_enabled: Option<bool>,
    #[cfg(windows)]
    explorer_busy: bool,
    #[cfg(windows)]
    pinned: bool,
    language: settings::LanguagePicker,
    notice: Option<SharedString>,
    /// The notice the dismiss timer belongs to.
    notice_shown: Option<SharedString>,
    _notice_timer: Option<Task<()>>,
    updates: updates::Updates,
    preview: Option<PreviewState>,
    /// History totals and breakdowns loaded off the UI thread.
    history_stats: Option<Result<HistoryView, String>>,
    history_search: Entity<InputState>,
    history_page: Option<Result<HistoryPage, String>>,
    history_page_task: Option<Task<()>>,
    clearing_history: bool,
    /// First click on "Clear history" arms it; the second one deletes.
    confirm_clear_history: bool,
    _history_task: Option<Task<()>>,
    /// Root focus target, so keyboard shortcuts work before anything else
    /// has focus.
    focus_handle: FocusHandle,
    /// Rem size before the interface scale is applied.
    base_rem: Pixels,
    /// Queue filter, order, search text (lower-case) and selection.
    filter: QueueFilter,
    sort: SortOrder,
    search: Entity<InputState>,
    query: String,
    selection: queue_tools::Selection,
    convert_selection: queue_tools::Selection,
    /// Row indices and pending indices shown, refreshed every render.
    visible: Vec<usize>,
    visible_pending: Vec<usize>,
    /// Convert list order and its row and pending indices, refreshed every render.
    convert_sort: SortOrder,
    convert_visible: Vec<usize>,
    convert_visible_pending: Vec<usize>,
    /// Exclusion patterns, one per line or separated by commas.
    exclude_input: Entity<InputState>,
    backup_retention_input: Entity<InputState>,
    /// First click on "Reset all settings" arms it.
    confirm_reset: bool,
    system_high_contrast: bool,
    /// Settings page scroll position; About scrolls it to the end.
    settings_scroll: gpui_kit::ScrollHandle,
    /// Queue list scroll position, shared with its scrollbar.
    queue_scroll: gpui_kit::UniformListScrollHandle,
    convert_scroll: gpui_kit::UniformListScrollHandle,
    /// Keyboard focus of the comparison slider's divider.
    divider_focus: gpui_kit::FocusHandle,
    /// Focus inside the comparison, so its shortcuts apply.
    preview_focus: gpui_kit::FocusHandle,
    double_ctrl: quick_toggles::DoubleCtrl,
    /// The General on/off options popup over the queue.
    quick_toggles: bool,
    /// The comparison maximized the window, so closing it restores it.
    preview_restore: bool,
    /// The "close while busy" question is shown.
    close_dialog: bool,
    /// The list whose selection the "remove from list" question is about.
    remove_dialog: Option<Worklist>,
    /// Closing confirmed: work is stopping and the window closes after.
    closing: bool,
    _subscriptions: Vec<Subscription>,
}

gpui_kit::actions!(
    svelpix,
    [
        AddFiles,
        AddFolder,
        Optimize,
        ToggleSettings,
        GoBack,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        SelectAll,
        OpenUserGuide,
        PreviewNative,
        PreviewFit,
        PreviewSlider,
        ShowQueue,
        ShowConvert,
        ShowStatistics,
        ShowHistory,
        SelectPrevious,
        SelectNext,
        SelectPageUp,
        SelectPageDown,
        SelectFirst,
        SelectLast,
        RemoveSelected,
        Confirm
    ]
);

/// Key context of the before/after comparison; its single-key shortcuts
/// only apply while focus is inside it.
const PREVIEW_CONTEXT: &str = "SvelpixPreview";

/// Key context of the main view; shortcuts apply anywhere inside it.
const KEY_CONTEXT: &str = "SvelpixApp";

/// Application keyboard shortcuts: Ctrl on Windows and Linux, Cmd on macOS.
/// (`KeyBinding::new` panics on `secondary-`, which needs an explicit OS.)
/// Documented in USER_GUIDE.md.
pub fn key_bindings() -> Vec<KeyBinding> {
    #[cfg(target_os = "macos")]
    macro_rules! primary {
        ($k:literal) => {
            concat!("cmd-", $k)
        };
    }
    #[cfg(not(target_os = "macos"))]
    macro_rules! primary {
        ($k:literal) => {
            concat!("ctrl-", $k)
        };
    }
    vec![
        KeyBinding::new(primary!("o"), AddFiles, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("shift-o"), AddFolder, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("enter"), Optimize, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!(","), ToggleSettings, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", GoBack, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("="), ZoomIn, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("+"), ZoomIn, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("-"), ZoomOut, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("0"), ZoomReset, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("a"), SelectAll, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("1"), ShowQueue, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("2"), ShowConvert, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("3"), ShowStatistics, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("4"), ShowHistory, Some(KEY_CONTEXT)),
        KeyBinding::new("f1", OpenUserGuide, Some(KEY_CONTEXT)),
        // List keys; with Shift they extend the selection from its anchor.
        KeyBinding::new("up", SelectPrevious, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-up", SelectPrevious, Some(KEY_CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-down", SelectNext, Some(KEY_CONTEXT)),
        KeyBinding::new("pageup", SelectPageUp, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-pageup", SelectPageUp, Some(KEY_CONTEXT)),
        KeyBinding::new("pagedown", SelectPageDown, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-pagedown", SelectPageDown, Some(KEY_CONTEXT)),
        KeyBinding::new("home", SelectFirst, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-home", SelectFirst, Some(KEY_CONTEXT)),
        KeyBinding::new("end", SelectLast, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-end", SelectLast, Some(KEY_CONTEXT)),
        KeyBinding::new("delete", RemoveSelected, Some(KEY_CONTEXT)),
        KeyBinding::new("enter", Confirm, Some(KEY_CONTEXT)),
        KeyBinding::new("1", PreviewNative, Some(PREVIEW_CONTEXT)),
        KeyBinding::new("0", PreviewFit, Some(PREVIEW_CONTEXT)),
        KeyBinding::new("s", PreviewSlider, Some(PREVIEW_CONTEXT)),
    ]
}

impl SvelpixApp {
    pub fn new(
        settings: Settings,
        store: Option<SettingsStore>,
        settings_recovered: bool,
        initial_paths: Vec<PathBuf>,
        requests: async_channel::Receiver<Vec<PathBuf>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        hardware::prefetch();
        let l10n = Localizer::new(
            resolve_language(&settings.language),
            &identity().display_name,
        );
        let notice = settings_recovered.then(|| l10n.t("notice-settings-recovered").into());
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_high_contrast = crate::theme::system_high_contrast();
            this.apply_theme(window, cx);
        });
        // OS language changes are picked up when the window regains focus
        // (no reliable cross-platform change notification; see docs).
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.settings.language == LanguagePref::System {
                this.refresh_language(window, cx);
            }
            if window.is_window_active() {
                let system = crate::theme::system_high_contrast();
                if system != this.system_high_contrast {
                    this.system_high_contrast = system;
                    this.apply_theme(window, cx);
                    cx.notify();
                }
            }
        });
        let (language, language_events) =
            Self::language_picker(&settings.language, &l10n, window, cx);
        let (copy_suffix, suffix_events) = Self::copy_suffix_input(&settings, window, cx);
        let (convert_suffix, convert_suffix_events) =
            Self::convert_suffix_input(&settings.convert, window, cx);
        let (convert_background, convert_background_events) =
            Self::convert_background_picker(&settings.convert, window, cx);
        let (search, search_events) = Self::search_input(&l10n, window, cx);
        let history_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(l10n.t("settings-history-search")));
        let history_search_events =
            cx.subscribe(&history_search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.load_history_page(0, HISTORY_SEARCH_DELAY, cx);
                }
            });
        let (exclude_input, exclude_events) = Self::exclude_input(&settings, &l10n, window, cx);
        let (backup_retention_input, backup_retention_events) =
            Self::backup_retention_input(&settings, window, cx);
        let restored = match (&store, settings.restore_queue) {
            (Some(store), true) => svelpix_runtime::queue::load_queue(&store.queue_path()),
            _ => Vec::new(),
        };
        let notice = notice.or_else(|| {
            (!restored.is_empty()).then(|| {
                l10n.t_args(
                    "notice-queue-restored",
                    &[("count", Arg::from(restored.len()))],
                )
                .into()
            })
        });
        let launches = cx.spawn_in(window, async move |this, cx| {
            while let Ok(paths) = requests.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        window.activate_window();
                        if !paths.is_empty() {
                            if this.preview.is_some() {
                                this.close_preview(window, cx);
                            }
                            this.navigate(Page::Queue, cx);
                            this.add_paths(paths, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut app = Self {
            editor: None,
            _launches: launches,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../assets/symbol.svg").to_vec(),
            )),
            artwork: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../assets/photos.svg").to_vec(),
            )),
            settings,
            store,
            history_error: Arc::default(),
            l10n,
            queue: QueueModel::default(),
            conversions: QueueModel::default(),
            pending_conversions: Vec::new(),
            pending: restored,
            copy_suffix,
            convert_suffix,
            convert_background,
            running: None,
            batch_no: 0,
            page: Page::Queue,
            #[cfg(windows)]
            explorer_enabled: None,
            #[cfg(windows)]
            explorer_busy: false,
            #[cfg(windows)]
            pinned: false,
            language,
            notice,
            notice_shown: None,
            _notice_timer: None,
            updates: updates::Updates::new(),
            preview: None,
            history_stats: None,
            history_search,
            history_page: None,
            history_page_task: None,
            clearing_history: false,
            confirm_clear_history: false,
            _history_task: None,
            focus_handle: cx.focus_handle(),
            base_rem: window.rem_size(),
            filter: QueueFilter::All,
            sort: SortOrder::default(),
            search,
            query: String::new(),
            selection: Default::default(),
            convert_selection: Default::default(),
            visible: Vec::new(),
            visible_pending: Vec::new(),
            convert_sort: SortOrder::default(),
            convert_visible: Vec::new(),
            convert_visible_pending: Vec::new(),
            exclude_input,
            backup_retention_input,
            confirm_reset: false,
            system_high_contrast: crate::theme::system_high_contrast(),
            settings_scroll: gpui_kit::ScrollHandle::new(),
            queue_scroll: gpui_kit::UniformListScrollHandle::new(),
            convert_scroll: gpui_kit::UniformListScrollHandle::new(),
            divider_focus: cx.focus_handle().tab_stop(true),
            preview_focus: cx.focus_handle(),
            double_ctrl: Default::default(),
            quick_toggles: false,
            preview_restore: false,
            close_dialog: false,
            remove_dialog: None,
            closing: false,
            _subscriptions: vec![
                appearance,
                activation,
                language_events,
                suffix_events,
                convert_suffix_events,
                convert_background_events,
                search_events,
                history_search_events,
                exclude_events,
                backup_retention_events,
            ],
        };
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| this.should_close(window, cx))
                .unwrap_or(true)
        });
        app.apply_theme(window, cx);
        app.apply_motion(cx);
        app.focus_handle.focus(window, cx);
        cx.background_executor()
            .spawn(async { svelpix_update::cleanup_stale() })
            .detach();
        app.schedule_update_checks(cx);
        // Files passed on the command line ("Open with") are queued once the
        // window exists, exactly as if they had been dropped.
        if !initial_paths.is_empty() {
            cx.defer_in(window, move |this, _, cx| this.add_paths(initial_paths, cx));
        }
        app
    }

    fn t(&self, key: &str) -> SharedString {
        self.l10n.t(key).into()
    }

    fn t_args(&self, key: &str, args: &[(&str, Arg)]) -> SharedString {
        self.l10n.t_args(key, args).into()
    }

    fn save(&mut self) {
        if let Some(store) = &self.store
            && let Err(e) = store.save(&self.settings)
        {
            self.notice = Some(format!("{}: {e}", store.path().display()).into());
        }
    }

    fn history_path(&self) -> Option<PathBuf> {
        self.store.as_ref().map(SettingsStore::history_path)
    }

    /// Load history totals in the background (`clear` deletes first).
    fn refresh_history_stats(&mut self, cx: &mut Context<Self>) {
        if self.clearing_history {
            return;
        }
        self.load_history(false, cx);
        if self.page == Page::History {
            self.load_history_page(0, Duration::ZERO, cx);
        }
    }

    fn load_history(&mut self, clear: bool, cx: &mut Context<Self>) {
        let Some(path) = self.history_path() else {
            self.history_stats = Some(Err("no settings folder".into()));
            return;
        };
        if clear {
            self.clearing_history = true;
            self.history_page_task = None;
            self.history_page = None;
        }
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let h = History::open(&path).map_err(|e| e.to_string())?;
                    let cleared = if clear {
                        Some(h.clear().map_err(|e| e.to_string())?)
                    } else {
                        None
                    };
                    let view = HistoryView {
                        stats: h.stats().map_err(|e| e.to_string())?,
                        insights: h
                            .insights(svelpix_runtime::history::unix_now(), STATISTICS_MONTHS)
                            .map_err(|e| e.to_string())?,
                    };
                    Ok::<_, String>((cleared, view))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((cleared, view)) => {
                        if let Some(n) = cleared {
                            this.notice = Some(this.t_args(
                                "notice-history-cleared",
                                &[("count", Arg::from(n as u64))],
                            ));
                        }
                        this.history_stats = Some(Ok(view));
                    }
                    Err(e) => this.history_stats = Some(Err(e)),
                }
                if clear {
                    this.clearing_history = false;
                    if this.page == Page::History {
                        this.load_history_page(0, Duration::ZERO, cx);
                    }
                }
                cx.notify();
            });
        });
        self._history_task = Some(task);
    }

    fn load_history_page(&mut self, offset: usize, delay: Duration, cx: &mut Context<Self>) {
        if self.clearing_history {
            return;
        }
        let Some(path) = self.history_path() else {
            return;
        };
        if offset == 0 {
            self.history_page = None;
        }
        let search = self.history_search.read(cx).value().trim().to_owned();
        self.history_page_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    History::open(&path)?.search_page(Some(&search), offset, HISTORY_PAGE_SIZE)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.history_page_task = None;
                match (&mut this.history_page, result) {
                    (Some(Ok(page)), Ok(next)) if offset > 0 => {
                        page.entries.extend(next.entries);
                        page.total = next.total;
                    }
                    (_, Ok(page)) => this.history_page = Some(Ok(page)),
                    (Some(Ok(_)), Err(error)) if offset > 0 => {
                        this.notice = Some(this.t_args(
                            "settings-history-unavailable",
                            &[("error", Arg::from(error.to_string()))],
                        ));
                    }
                    (_, Err(error)) => this.history_page = Some(Err(error.to_string())),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn refresh_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tag = resolve_language(&self.settings.language);
        if tag != self.l10n.locale() {
            self.l10n = Localizer::new(tag, &identity().display_name);
            self.sync_language_picker(window, cx);
            // Inputs keep the placeholder they were built with.
            let search = self.l10n.t("queue-search");
            self.search
                .update(cx, |s, cx| s.set_placeholder(search, window, cx));
            let history_search = self.l10n.t("settings-history-search");
            self.history_search
                .update(cx, |s, cx| s.set_placeholder(history_search, window, cx));
            let exclude = self.l10n.t("settings-exclude-placeholder");
            self.exclude_input
                .update(cx, |s, cx| s.set_placeholder(exclude, window, cx));
            cx.notify();
        }
    }

    fn apply_theme(&self, window: &mut Window, cx: &mut App) {
        match self.settings.theme {
            ThemePref::System => Theme::sync_system_appearance(Some(window), cx),
            ThemePref::Light => Theme::change(ThemeMode::Light, Some(window), cx),
            ThemePref::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        }
        crate::theme::apply(cx);
        if self.high_contrast() {
            crate::theme::apply_high_contrast(cx);
        }
    }

    fn set_theme(&mut self, pref: ThemePref, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme = pref;
        self.save();
        self.apply_theme(window, cx);
        cx.notify();
    }

    fn set_profile(&mut self, profile: Profile, cx: &mut Context<Self>) {
        self.settings.active_custom = None;
        self.settings.profile = profile;
        self.save();
        cx.notify();
    }

    fn auto_optimize(&self) -> bool {
        if self.settings.replace_originals {
            self.settings.auto_replace
        } else {
            self.settings.auto_optimize
        }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.pending.extend(paths);
        self.persist_queue();
        if self.needs_output_dir() {
            self.notice = Some(self.t("notice-output-required"));
        } else if self.auto_optimize() {
            self.start_batch(cx);
        }
        cx.notify();
    }

    fn worklist(&self) -> Worklist {
        if self.page == Page::Convert {
            Worklist::Convert
        } else {
            Worklist::Queue
        }
    }

    fn files(&self, list: Worklist) -> (&QueueModel, &[PathBuf]) {
        match list {
            Worklist::Queue => (&self.queue, &self.pending),
            Worklist::Convert => (&self.conversions, &self.pending_conversions),
        }
    }

    fn add_to_list(&mut self, list: Worklist, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        match list {
            Worklist::Queue => self.add_paths(paths, cx),
            Worklist::Convert => {
                self.pending_conversions.extend(paths);
                cx.notify();
            }
        }
    }

    fn prompt_add(&mut self, directories: bool, cx: &mut Context<Self>) {
        let list = self.worklist();
        if !directories {
            use svelpix_runtime::discover::{IMAGE_EXTENSION_GROUPS, has_image_extension};
            let extensions = IMAGE_EXTENSION_GROUPS
                .iter()
                .flat_map(|(_, extensions)| extensions.iter().copied())
                .collect::<Vec<_>>();
            let mut dialog =
                rfd::AsyncFileDialog::new().add_filter(self.l10n.t("image-filter"), &extensions);
            for (format, extensions) in IMAGE_EXTENSION_GROUPS {
                dialog = dialog.add_filter(format.name(), extensions);
            }
            let picker = dialog.pick_files();
            cx.spawn(async move |this, cx| {
                if let Some(files) = picker.await {
                    let paths = files
                        .into_iter()
                        .map(|file| file.path().to_path_buf())
                        .filter(|path| has_image_extension(path))
                        .collect();
                    let _ = this.update(cx, |this, cx| this.add_to_list(list, paths, cx));
                }
            })
            .detach();
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let picked = rx.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => this.add_to_list(list, paths, cx),
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(_)) => {
                    this.notice = Some(this.t("notice-dialog-failed"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn choose_output(&mut self, cx: &mut Context<Self>) {
        self.choose_list_output(Worklist::Queue, cx);
    }

    fn choose_list_output(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t("onboarding-choose")),
        });
        cx.spawn(async move |this, cx| {
            let picked = rx.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => {
                    let dir = paths.swap_remove(0);
                    match list {
                        Worklist::Queue => {
                            this.settings.output_dir = Some(dir);
                            this.settings.onboarding_complete = true;
                        }
                        Worklist::Convert => this.settings.convert.output_dir = Some(dir),
                    }
                    this.notice = None;
                    this.save();
                    if list == Worklist::Queue
                        && this.settings.auto_optimize
                        && !this.settings.replace_originals
                    {
                        this.start_batch(cx);
                    }
                    cx.notify();
                }
                Ok(Err(_)) => {
                    this.notice = Some(this.t("notice-dialog-failed"));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn start_batch(&mut self, cx: &mut Context<Self>) {
        if self.closing || self.running.is_some() || self.pending.is_empty() {
            return;
        }
        let replacement = if self.settings.replace_originals {
            let Some(store) = self.store.clone() else {
                self.notice = Some(self.t("replace-store-required"));
                cx.notify();
                return;
            };
            Some(store)
        } else {
            if self.needs_output_dir() {
                self.notice = Some(self.t("notice-output-required"));
                cx.notify();
                return;
            }
            if self.same_folder_copies() && !is_valid_copy_suffix(&self.settings.copy_suffix) {
                self.notice = Some(self.t("copy-suffix-invalid"));
                cx.notify();
                return;
            }
            None
        };
        let mut req = BatchRequest {
            output_dir: self.copy_output_dir().cloned(),
            copy_suffix: self
                .same_folder_copies()
                .then(|| self.settings.copy_suffix.clone()),
            policy: OptimizationPolicy {
                formats: self.settings.formats,
                codecs: self.settings.codecs,
                unsigned_copies: if self.settings.replace_originals {
                    self.settings.unsigned_in_place
                } else {
                    self.settings.unsigned_copies
                },
                profile: self.settings.selected_profile(),
                min_savings: self.settings.min_savings,
                strip_metadata: self.settings.strip_metadata,
                keep_debug_data: !self.settings.strip_debug_data,
                include_externally_optimized: !self.settings.skip_externally_optimized,
                omit_comment: !self.settings.optimization_comment,
                discard_hdr: self.settings.discard_hdr,
                ..Default::default()
            },
            unsigned_in_place: self.settings.replace_originals && self.settings.unsigned_in_place,
            ..self.batch_request(Worklist::Queue)
        };
        // Resize rules apply to copies only; photos they leave untouched are
        // optimized as usual.
        if !self.settings.replace_originals
            && let Some(rules) = self.settings.selected_resize()
        {
            let target = req.policy.profile.min_ssimulacra2().unwrap_or(95.0);
            req.operation = Operation::Export(ExportOptions {
                optimize_fallback: true,
                ..ExportOptions::with_rules(rules, target)
            });
        }
        self.run_request(Worklist::Queue, req, replacement, cx);
    }

    fn batch_request(&self, list: Worklist) -> BatchRequest {
        BatchRequest {
            roots: self.files(list).1.to_vec(),
            recursive: self.settings.recursive,
            collision: CollisionPolicy::Rename,
            workers: self
                .settings
                .resource_mode
                .workers(self.settings.max_workers),
            filter: svelpix_runtime::DiscoveryFilter {
                exclude: self.settings.exclude.clone(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn run_request(
        &mut self,
        list: Worklist,
        mut req: BatchRequest,
        replacement: Option<SettingsStore>,
        cx: &mut Context<Self>,
    ) {
        let backup_mode = self.settings.backup_mode;
        let backup_retention_days = self.settings.backup_retention_days;
        let backup_dir = replacement.as_ref().and_then(|_| self.backup_directory());
        let recycle_error = Arc::new(Mutex::new(None));
        self.batch_no += 1;
        let batch = self.batch_no;
        let roots = req.roots.clone();
        let control = Arc::new(BatchControl::default());
        let buffer: Arc<Mutex<Vec<BatchEvent>>> = Arc::default();
        let done = Arc::new(AtomicBool::new(false));
        let history_error = self.history_error.clone();
        let startup_error = Arc::new(Mutex::new(None));
        let history = self
            .settings
            .history
            .enabled
            .then(|| self.store.as_ref().map(SettingsStore::history_path))
            .flatten()
            .map(|path| (path, self.settings.history.clone(), req.policy.profile));
        let spawned = {
            let startup_error = startup_error.clone();
            let recycle_error = recycle_error.clone();
            let (control, buffer, done) = (control.clone(), buffer.clone(), done.clone());
            std::thread::Builder::new()
                .name("svelpix-batch".into())
                .spawn(move || {
                    if let Some(store) = replacement {
                        match svelpix_runtime::InPlace::with_backups(&store) {
                            Ok(mut replacement) => {
                                replacement.backup_dir = backup_dir;
                                req.in_place = Some(Arc::new(replacement));
                            }
                            Err(e) => {
                                if let Ok(mut error) = startup_error.lock() {
                                    *error = Some((req.roots, e.to_string()));
                                }
                                done.store(true, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                    // History is advisory: problems become a notice, never a stop.
                    let mut opened = history.and_then(|(path, hs, profile)| {
                        match History::open(&path).and_then(|h| {
                            req.known_outputs = Arc::new(h.known_outputs()?);
                            Ok(h)
                        }) {
                            Ok(h) => Some((h, hs, profile)),
                            Err(e) => {
                                set_history_error(&history_error, e.to_string());
                                None
                            }
                        }
                    });
                    let results = Mutex::new(Vec::new());
                    let record = opened.is_some();
                    run_batch(&req, &control, &|mut event| {
                        if backup_mode == BackupMode::Trash
                            && let Some(inp) = &req.in_place
                            && let BatchEvent::Finished(result) = &mut event
                            && let Some(path) = &result.backup_path
                        {
                            match inp.recycle_backup(path, |p| {
                                trash::delete(p).map_err(std::io::Error::other)
                            }) {
                                Ok(()) => result.backup_path = None,
                                Err(error) => {
                                    eprintln!("recycle backup: {error}");
                                    if let Ok(mut failed) = recycle_error.lock() {
                                        *failed = Some(path.clone());
                                    }
                                }
                            }
                        }
                        if record
                            && let BatchEvent::Finished(r) = &event
                            && let Ok(mut v) = results.lock()
                        {
                            v.push((**r).clone());
                        }
                        if let Ok(mut b) = buffer.lock() {
                            b.push(event);
                        }
                    });
                    if let Some(inp) = &req.in_place
                        && let Err(error) = svelpix_runtime::replace::apply_backup_retention(
                            &inp.journal,
                            backup_retention_days,
                            unix_now(),
                        )
                    {
                        log::warn!("automatic backup retention after batch failed: {error}");
                    }
                    if let Some((h, hs, profile)) = opened.as_mut() {
                        let now = unix_now();
                        let ctx = RunContext {
                            interface: "desktop",
                            profile: *profile,
                            privacy_mode: hs.privacy_mode,
                        };
                        let results = results.into_inner().unwrap_or_default();
                        if let Err(e) = h
                            .record(&ctx, &results, now)
                            .and_then(|_| h.prune(hs.retention_days, now))
                        {
                            set_history_error(&history_error, e.to_string());
                        }
                    }
                    done.store(true, Ordering::SeqCst);
                })
        };
        if let Err(e) = spawned {
            self.notice = Some(e.to_string().into());
            cx.notify();
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(UI_TICK).await;
                // Read `done` before draining: every event pushed before the
                // flag was set is then guaranteed to be drained below.
                let finished = done.load(Ordering::SeqCst);
                let events = buffer
                    .lock()
                    .map(|mut b| std::mem::take(&mut *b))
                    .unwrap_or_default();
                let alive = this
                    .update(cx, |this, cx| {
                        let model = match list {
                            Worklist::Queue => &mut this.queue,
                            Worklist::Convert => &mut this.conversions,
                        };
                        for e in events {
                            model.apply(batch, e);
                        }
                        if finished {
                            if let Some((paths, error)) =
                                startup_error.lock().ok().and_then(|mut e| e.take())
                            {
                                this.running = None;
                                this.pending.extend(paths);
                                this.persist_queue();
                                this.notice = Some(this.t_args(
                                    "cli-replace-unavailable",
                                    &[("error", Arg::from(error))],
                                ));
                            } else {
                                this.batch_finished(cx);
                                if let Ok(mut failed) = recycle_error.lock()
                                    && let Some(path) = failed.take()
                                {
                                    this.notice = Some(this.t_args(
                                        "backup-trash-error",
                                        &[("path", Arg::from(path.display().to_string()))],
                                    ));
                                }
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if finished || !alive {
                    break;
                }
            }
        });
        self.running = Some(RunningBatch {
            list,
            roots,
            control,
            paused: false,
            _task: task,
        });
        match list {
            Worklist::Queue => {
                self.pending.clear();
                self.persist_queue();
            }
            Worklist::Convert => self.pending_conversions.clear(),
        }
        self.notice = None;
        cx.notify();
    }

    fn batch_finished(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            // Leave the saved queue as it is, so the stopped batch's files
            // are restored on the next launch.
            self.running = None;
            return;
        }
        self.running = None;
        self.persist_queue();
        if matches!(self.page, Page::History | Page::Statistics) {
            self.refresh_history_stats(cx);
        }
        if let Some(error) = self.history_error.lock().ok().and_then(|mut e| e.take()) {
            self.notice =
                Some(self.t_args("notice-history-unavailable", &[("error", Arg::from(error))]));
        }
        if self.auto_optimize() {
            self.start_batch(cx);
        }
    }

    fn toggle_pause(&mut self, list: Worklist, cx: &mut Context<Self>) {
        if let Some(run) = self.running.as_mut().filter(|run| run.list == list) {
            run.paused = !run.paused;
            run.control.pause.store(run.paused, Ordering::Relaxed);
            cx.notify();
        }
    }

    fn cancel(&mut self, list: Worklist, cx: &mut Context<Self>) {
        if let Some(run) = self.running.as_ref().filter(|run| run.list == list) {
            run.control.cancel.store(true, Ordering::Relaxed);
            run.control.pause.store(false, Ordering::Relaxed);
        }
        match list {
            Worklist::Queue => {
                self.pending.clear();
                self.persist_queue();
            }
            Worklist::Convert => self.pending_conversions.clear(),
        }
        cx.notify();
    }

    fn output_folder(&self, list: Worklist) -> Option<&PathBuf> {
        match list {
            Worklist::Queue => self.copy_output_dir(),
            Worklist::Convert
                if self.settings.convert.copy_destination == ConvertDestination::Folder =>
            {
                self.settings.convert.output_dir.as_ref()
            }
            Worklist::Convert => None,
        }
    }

    fn open_output(&self, list: Worklist, cx: &mut Context<Self>) {
        if let Some(dir) = self.output_folder(list)
            && dir.is_dir()
        {
            cx.open_with_system(dir);
        }
    }

    // ----- rendering -----

    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.editor.is_some() || self.page == page {
            return;
        }
        self.page = page;
        self.confirm_clear_history = false;
        self.quick_toggles = false;
        #[cfg(windows)]
        if page == Page::Settings {
            self.update_explorer_shortcut(None, cx);
        }
        if matches!(page, Page::History | Page::Statistics) {
            self.refresh_history_stats(cx);
        }
        cx.notify();
    }

    fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        self.navigate(
            if self.page == Page::Settings {
                Page::Queue
            } else {
                Page::Settings
            },
            cx,
        );
    }

    fn active_preview(&self) -> Option<&PreviewState> {
        self.preview.as_ref().filter(|preview| {
            matches!(
                (self.page, preview.list),
                (Page::Queue, Worklist::Queue) | (Page::Convert, Worklist::Convert)
            )
        })
    }

    /// Escape closes what is on top: a dialog, the profile editor, a
    /// preview, then the list's selection; it also leaves Settings. It never
    /// switches between the tabs.
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismiss_close_dialog(cx)
            || self.dismiss_remove_dialog(cx)
            || self.close_update_dialog(cx)
            || self.close_quick_toggles(cx)
        {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(window, cx);
        } else if self.active_preview().is_some() {
            self.close_preview(window, cx);
        } else if self.page == Page::Settings {
            self.navigate(Page::Queue, cx);
        } else if matches!(self.page, Page::Queue | Page::Convert) {
            let selection = self.selection_mut(self.worklist());
            if !selection.is_empty() {
                selection.clear();
                cx.notify();
            }
        }
    }

    fn import_actions(&self, list: Worklist, cx: &Context<Self>) -> impl IntoElement {
        let add_actions = h_flex()
            .gap_2()
            .child(
                Button::new("add-files")
                    .icon(Icon::new(Symbol::ImagePlus))
                    .label(self.t("action-add-files"))
                    .tooltip_with_action(self.t("action-add-files"), &AddFiles, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.prompt_add(false, cx))),
            )
            .child(
                Button::new("add-folder")
                    .icon(Icon::new(Symbol::FolderPlus))
                    .label(self.t("action-add-folder"))
                    .tooltip_with_action(self.t("action-add-folder"), &AddFolder, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.prompt_add(true, cx))),
            );
        v_flex()
            .gap_2()
            .child(add_actions)
            .when(list == Worklist::Convert, |actions| {
                actions.child(
                    Button::new("copy-queue-files")
                        .outline()
                        .icon(Icon::new(Symbol::Images))
                        .label(self.t("convert-copy-queue-files"))
                        .disabled(
                            self.running.is_some()
                                || (self.queue.is_empty() && self.pending.is_empty()),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.copy_queue_files(cx))),
                )
            })
    }

    fn render_drop_zone(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let list = self.worklist();
        let (files, pending) = self.files(list);
        let running = self.running.as_ref().is_some_and(|run| run.list == list);
        let empty = files.is_empty() && pending.is_empty() && !running;
        v_flex()
            .id(if list == Worklist::Convert {
                "convert-drop-zone"
            } else {
                "drop-zone"
            })
            .flex_1()
            .min_h_0()
            .min_w_0()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .when(empty, |zone| {
                zone.border_dashed()
                    .border_color(theme.chart_1.opacity(0.65))
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_3()
                    .child(
                        img(self.artwork.clone())
                            .w(rems(if compact { 10. } else { 16. }))
                            .h(rems(if compact { 5.25 } else { 8.4 }))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.t("drop-title")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_center()
                            .text_color(theme.muted_foreground)
                            .child(self.t(if list == Worklist::Convert {
                                "convert-drop-hint"
                            } else if self.settings.replace_originals {
                                backups::hint(self.settings.backup_mode)
                            } else {
                                "drop-hint"
                            })),
                    )
                    .child(self.import_actions(list, cx))
                    .when(list == Worklist::Queue, |zone| {
                        zone.child(self.quick_toggles_tip(cx))
                    })
            })
            .when(!empty, |zone| zone.child(self.render_queue(list, cx)))
            .drag_over::<ExternalPaths>(|style, _, _, cx| {
                style.border_color(cx.theme().primary).bg(cx.theme().accent)
            })
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                let paths = paths
                    .paths()
                    .iter()
                    .filter(|path| {
                        svelpix_runtime::discover::has_image_extension(path) || path.is_dir()
                    })
                    .cloned()
                    .collect();
                this.add_to_list(list, paths, cx);
            }))
    }

    fn render_controls(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let profiles = v_flex().gap_1().children(
            [
                (Profile::Lossless, Icon::new(IconName::Frame)),
                (Profile::MaximumQuality, Icon::new(IconName::Star)),
                (Profile::Balanced, Icon::new(IconName::Settings2)),
                (Profile::HighCompression, Icon::new(Symbol::FoldVertical)),
                (Profile::MaximumCompression, Icon::new(IconName::Minimize)),
            ]
            .into_iter()
            .map(|(profile, icon)| {
                let key = format!("profile-{}", profile.id().replace('_', "-"));
                let selected = self.settings.selected_profile() == profile;
                let name = self.t(&key);
                let button = Button::new(ElementId::from(key))
                    .ghost()
                    .w_full()
                    .h_10()
                    .when(compact, |button| button.h_8())
                    .selected(selected)
                    .toggled(selected)
                    .accessibility_label(name.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .when(selected, |row| {
                                row.text_color(theme.primary)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(icon.small())
                            .child(div().flex_1().child(name.clone()))
                            .when(selected, |row| {
                                row.child(Icon::new(IconName::Check).small())
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.set_profile(profile, cx)));
                self.profile_tooltip(profile, name, button)
            }),
        );
        let action = if self.settings.replace_originals {
            "action-replace"
        } else {
            "action-optimize"
        };
        let description = match self.settings.selected_profile() {
            Profile::Custom(p) => self.custom_description(p),
            profile => self.t(&format!("profile-{}-desc", profile.id().replace('_', "-"))),
        };
        let section = |label| {
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.t(label))
        };
        let divider = || div().h(px(1.)).bg(theme.border).flex_shrink_0();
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
                    .when(compact, |panel| panel.gap_2())
                    .child(
                        h_flex()
                            .justify_between()
                            .child(section("label-profile"))
                            .child(
                                Button::new("new-profile")
                                    .small()
                                    .ghost()
                                    .icon(IconName::Plus)
                                    .label(self.t("profile-new"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.edit_profile(None, window, cx)
                                    })),
                            ),
                    )
                    .child(profiles)
                    .children(self.custom_buttons(cx))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(description),
                    )
                    .child(divider())
                    .child(self.render_resize_controls(cx))
                    .child(divider())
                    .child(section("settings-output"))
                    .child(switch_row(
                        self.t("replace-originals"),
                        Switch::new("replace-originals")
                            .checked(self.settings.replace_originals)
                            .disabled(self.running.is_some())
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.settings.replace_originals = *checked;
                                // The backup choice is kept and shown again with
                                // the switch; automatic replacement never resumes
                                // by itself.
                                this.settings.auto_replace = false;
                                this.notice = None;
                                this.save();
                                cx.notify();
                            })),
                    ))
                    .when(self.settings.replace_originals, |el| {
                        el.child(self.backup_controls(cx))
                    })
                    .when(!self.settings.replace_originals, |el| {
                        el.child(self.copy_destination_controls(cx))
                    })
                    .children(
                        self.output_folder_controls(Worklist::Queue, cx)
                            .into_iter()
                            .flatten(),
                    )
                    .when(self.needs_output_dir(), |el| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(self.t("onboarding-body")),
                        )
                    })
                    .child(divider())
                    .child(switch_row(
                        self.t("label-auto-optimize"),
                        Switch::new("auto-optimize")
                            .checked(self.auto_optimize())
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                if this.settings.replace_originals {
                                    this.settings.auto_replace = *checked;
                                    this.save();
                                    if *checked {
                                        this.start_batch(cx);
                                    }
                                } else {
                                    this.settings.auto_optimize = *checked;
                                    this.save();
                                }
                                cx.notify();
                            })),
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(
                                Icon::new(Symbol::ShieldCheck)
                                    .small()
                                    .text_color(theme.success),
                            )
                            .child(self.t("label-preservation")),
                    )
                    .overflow_y_scrollbar(),
            )
            .child(div().p_4().border_t_1().border_color(theme.border).child(
                if self.needs_output_dir() {
                    Button::new("choose-output")
                        .primary()
                        .w_full()
                        .large()
                        .icon(IconName::Folder)
                        .label(self.t("action-choose-output"))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_output(cx)))
                } else {
                    Button::new("optimize")
                        .primary()
                        .w_full()
                        .large()
                        .icon(IconName::Play)
                        .label(self.t(action))
                        .tooltip_with_action(self.t(action), &Optimize, Some(KEY_CONTEXT))
                        .disabled(self.running.is_some() || self.pending.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.start_batch(cx)))
                },
            ))
    }

    fn output_folder_controls(
        &self,
        list: Worklist,
        cx: &Context<Self>,
    ) -> Option<[gpui_kit::AnyElement; 2]> {
        let theme = cx.theme();
        let dir = self.output_folder(list)?;
        let path = dir.display().to_string();
        Some([
            h_flex()
                .id("destination")
                .gap_2()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(theme.background)
                .text_sm()
                .flex_shrink_0()
                .child(
                    Icon::new(IconName::Folder)
                        .small()
                        .text_color(theme.primary),
                )
                .child(div().flex_1().min_w_0().truncate().child(display_name(dir)))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(path.clone()).build(window, cx)
                })
                .into_any_element(),
            h_flex()
                .gap_2()
                .child(
                    Button::new("choose-output")
                        .small()
                        .flex_1()
                        .label(self.t("action-change-output"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.choose_list_output(list, cx)),
                        ),
                )
                .child(
                    Button::new("open-output")
                        .small()
                        .flex_1()
                        .icon(IconName::FolderOpen)
                        .label(self.t("action-open-output"))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_output(list, cx))),
                )
                .into_any_element(),
        ])
    }

    fn render_summary(&self, cx: &App) -> impl IntoElement {
        let s = &self.queue.summary;
        let theme = cx.theme();
        let has_sizes = s.original_bytes > 0;
        let ratio = s.savings_ratio().clamp(0., 1.) as f32;
        let bytes = |n| {
            if has_sizes {
                SharedString::from(self.l10n.bytes(n))
            } else {
                self.t("summary-none")
            }
        };
        let metric = |key, size, color: Hsla| {
            let fraction = if has_sizes {
                size as f32 / s.original_bytes as f32
            } else {
                0.
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.t(key)),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(bytes(size)),
                )
                .child(track(fraction, color, theme.muted))
        };
        let counts = if s.skipped + s.cancelled + s.failed == 0 {
            self.t_args("session-optimized", &[("count", Arg::from(s.optimized))])
        } else {
            self.t_args(
                "session-counts",
                &[
                    ("optimized", Arg::from(s.optimized)),
                    ("skipped", Arg::from(s.skipped)),
                    ("cancelled", Arg::from(s.cancelled)),
                    ("failed", Arg::from(s.failed)),
                ],
            )
        };
        let ring = div()
            .relative()
            .size(rems(4.))
            .flex_shrink_0()
            .child(
                PieChart::new([(ratio, theme.chart_2), (1. - ratio, theme.muted)])
                    .value(|slice| slice.0)
                    .color(|slice| slice.1)
                    .inner_radius_ratio(0.84)
                    .interactive(false)
                    .appear(false),
            )
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if has_sizes {
                        self.l10n.percent(s.savings_ratio()).into()
                    } else {
                        self.t("summary-none")
                    }),
            );
        v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::new(IconName::ChartPie)
                            .small()
                            .text_color(theme.primary),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.t("session-title")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(counts),
                    ),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(metric("summary-original", s.original_bytes, theme.chart_1))
                    .child(metric("summary-output", s.output_bytes, theme.chart_2))
                    .child(div().w(px(1.)).h_12().bg(theme.border))
                    .child(ring)
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(self.t("summary-saved")),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.success)
                                    .child(bytes(s.saved_bytes)),
                            ),
                    ),
            )
    }

    fn row_status(&self, row: &QueueRow, list: Worklist, cx: &App) -> (SharedString, Hsla) {
        let theme = cx.theme();
        let pct = || Arg::from(self.l10n.percent(row.savings_ratio()));
        // Exports and conversions may be larger than their source.
        if let Some(growth) = row_growth(row) {
            let key = if list == Worklist::Convert {
                "convert-status-larger"
            } else {
                "status-larger"
            };
            let pct = Arg::from(self.l10n.percent(growth));
            // Warning, not danger: a larger copy is valid, not an error.
            return (self.t_args(key, &[("percent", pct)]), theme.warning);
        }
        match row.state {
            RowState::Waiting => (self.t("status-discovered"), theme.muted_foreground),
            RowState::Optimizing if list == Worklist::Convert => {
                (self.t("convert-status-running"), theme.primary)
            }
            RowState::Optimizing => (self.t("status-optimizing"), theme.primary),
            RowState::Done(FileStatus::Exported) if list == Worklist::Convert => {
                (self.t("convert-status-done"), theme.success)
            }
            RowState::Done(FileStatus::Optimized | FileStatus::Exported) => (
                self.t_args("status-optimized", &[("percent", pct())]),
                theme.success,
            ),
            RowState::Done(FileStatus::WouldOptimize | FileStatus::WouldExport) => (
                self.t_args("status-would-optimize", &[("percent", pct())]),
                theme.success,
            ),
            RowState::Done(FileStatus::Skipped) => {
                (self.t("status-skipped"), theme.muted_foreground)
            }
            RowState::Done(FileStatus::Failed) => (self.t("status-failed"), theme.danger),
            RowState::Done(FileStatus::Cancelled) => {
                (self.t("status-cancelled"), theme.muted_foreground)
            }
        }
    }

    /// Open the before/after preview for a written copy on this list.
    fn open_preview(
        &mut self,
        list: Worklist,
        key: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.files(list).0.rows().iter().find(|r| r.key == key) else {
            return;
        };
        let Some(output) = list.preview_output(row).map(Path::to_path_buf) else {
            return;
        };
        let source = row.path.clone();
        let name = row.name.clone();
        let original_bytes = row.original_bytes;
        let output_bytes = row.output_bytes.unwrap_or(original_bytes);
        // Switching photos keeps the window as it is.
        let restore = std::mem::take(&mut self.preview_restore);
        self.close_preview(window, cx);
        self.preview_restore =
            restore || (self.settings.preview_maximize && title_bar::maximize_window(window));
        window.focus(&self.preview_focus, cx);
        let heif_layout = self.l10n.t("reason-unsupported-operation");
        let codec_unavailable = self.l10n.t("reason-codec-unavailable");
        let task = cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    preview::load_pair(&source, &output, &heif_layout, &codec_unavailable)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(p) = this
                    .preview
                    .as_mut()
                    .filter(|p| p.list == list && p.key == key)
                {
                    p.content = match loaded {
                        // A file changed since optimization. Do not silently
                        // compare different pixel grids.
                        Ok((before, after))
                            if list == Worklist::Queue
                                && !preview_dimensions_match(&before, &after) =>
                        {
                            PreviewContent::Failed(this.l10n.t("preview-size-mismatch").into())
                        }
                        Ok((before, after)) => PreviewContent::Ready { before, after },
                        Err(e) => PreviewContent::Failed(e.into()),
                    };
                    cx.notify();
                }
            });
        });
        self.preview = Some(PreviewState {
            list,
            key,
            name,
            original_bytes,
            output_bytes,
            view: comparison::View::default(),
            content: PreviewContent::Loading,
            _task: Some(task),
        });
        cx.notify();
    }

    /// Close the preview and release its images from the GPU atlas.
    fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.preview.take()
            && let PreviewContent::Ready { before, after } = p.content
        {
            before.release(window);
            after.release(window);
        }
        if std::mem::take(&mut self.preview_restore) {
            title_bar::restore_window(window);
        }
        cx.notify();
    }

    fn render_preview(&self, p: &PreviewState, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let allows_slider = p.allows_slider();
        let slider = allows_slider && self.settings.preview_slider;
        let loading = matches!(p.content, PreviewContent::Loading);
        // The image area: the images, a pulsing skeleton while they load, or
        // an empty surround after a failure.
        let surface = |pane: Option<comparison::Pane>, index| {
            div()
                .flex_1()
                .min_h(px(0.))
                .rounded_md()
                .when(!loading, |el| el.p_2().bg(rgb(PREVIEW_SURROUND)))
                .when(loading, |el| {
                    el.child(comparison::loading_surface(
                        if index == 0 { "loading-0" } else { "loading-1" },
                        cx,
                    ))
                })
                .when_some(pane, |el, pane| el.child(p.view.pane(index, pane, cx)))
        };
        let side = |index, label: SharedString, image: Option<Arc<preview::PreviewImage>>| {
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(div().text_sm().child(label))
                .child(surface(image.map(comparison::Pane::Single), index))
        };
        let before_label = self.t_args(
            "preview-before",
            &[("size", Arg::from(self.l10n.bytes(p.original_bytes)))],
        );
        let after_label = self.t_args(
            match p.list {
                Worklist::Queue => "preview-after",
                Worklist::Convert => "preview-after-convert",
            },
            &[("size", Arg::from(self.l10n.bytes(p.output_bytes)))],
        );
        let (status, before, after): (Option<SharedString>, _, _) = match &p.content {
            PreviewContent::Loading => (Some(self.t("preview-loading")), None, None),
            PreviewContent::Failed(e) => (
                Some(self.t_args("preview-failed", &[("error", Arg::from(e.to_string()))])),
                None,
                None,
            ),
            PreviewContent::Ready { before, after } => {
                (None, Some(before.clone()), Some(after.clone()))
            }
        };
        let focus = self.preview_focus.clone();
        v_flex()
            .key_context(PREVIEW_CONTEXT)
            .track_focus(&self.preview_focus)
            .on_action(cx.listener(|this, _: &PreviewNative, _, cx| this.preview_native(cx)))
            .on_action(cx.listener(|this, _: &PreviewFit, _, cx| this.preview_fit(cx)))
            .on_action(cx.listener(|this, _: &PreviewSlider, _, cx| this.toggle_preview_slider(cx)))
            // A click anywhere in the comparison brings its shortcuts back.
            .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                if !focus.contains_focused(window, cx) {
                    window.focus(&focus, cx);
                }
            })
            .flex_1()
            .min_h(px(200.))
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.name.clone()),
                    )
                    .when(before.is_some(), |row| {
                        row.child(self.zoom_controls(&p.view, cx))
                    })
                    .when(allows_slider, |row| {
                        row.child(self.preview_mode_button(slider, cx))
                    })
                    .child(
                        Button::new("preview-close")
                            .label(self.t("preview-close"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_preview(window, cx);
                            })),
                    ),
            )
            .when(before.is_some(), |el| {
                el.child(
                    h_flex()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.t(if slider {
                            "preview-slider-gestures"
                        } else {
                            "preview-gestures"
                        }))
                        .child(self.t("preview-note")),
                )
            })
            .when_some(status, |el, s| {
                el.child(div().text_sm().text_color(theme.muted_foreground).child(s))
            })
            .map(|el| {
                if !slider {
                    return el.child(
                        h_flex()
                            .flex_1()
                            .min_h(px(0.))
                            .items_stretch()
                            .gap_3()
                            .child(side(0, before_label, before))
                            .child(side(1, after_label, after))
                            .map(|row| comparison::View::track_drag(row, cx)),
                    );
                }
                let pane = before
                    .zip(after)
                    .map(|(before, after)| comparison::Pane::Split {
                        before,
                        after,
                        focus: self.divider_focus.clone(),
                        label: self.t("preview-divider"),
                    });
                el.child(
                    v_flex()
                        .flex_1()
                        .min_h(px(0.))
                        .gap_1()
                        .child(
                            h_flex()
                                .justify_between()
                                .gap_2()
                                .text_sm()
                                .child(before_label)
                                .child(after_label),
                        )
                        .child(surface(pane, 0))
                        .map(|col| comparison::View::track_drag(col, cx)),
                )
            })
    }

    fn render_item(
        &self,
        list: Worklist,
        index: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (files, pending) = self.files(list);
        let row = match list {
            Worklist::Queue => self.visible.get(index).and_then(|&i| files.rows().get(i)),
            Worklist::Convert => self
                .convert_visible
                .get(index)
                .and_then(|&i| files.rows().get(i)),
        };
        let (id, key, name, format, status, color) = if let Some(row) = row {
            let (status, color) = self.row_status(row, list, cx);
            let id = ElementId::from(format!("row-{}-{}", row.key.0, row.key.1));
            let format = format_label(row.format, row.output_format);
            let key = Some(queue_tools::RowKey::Row(row.key));
            (id, key, row.name.clone(), format, status, color)
        } else {
            let (shown, visible_pending) = match list {
                Worklist::Queue => (self.visible.len(), &self.visible_pending),
                Worklist::Convert => (self.convert_visible.len(), &self.convert_visible_pending),
            };
            let pending_index = index
                .checked_sub(shown)
                .and_then(|i| visible_pending.get(i).copied())
                .unwrap_or(usize::MAX);
            let path = pending.get(pending_index);
            let key = path.map(|path| queue_tools::RowKey::Pending(path.clone()));
            let name = path.map(|path| display_name(path)).unwrap_or_default();
            // A folder has no format of its own.
            let format = path
                .and_then(|path| crate::model::format_from_extension(path))
                .map(|f| format_label(Some(f), None))
                .unwrap_or_default();
            (
                ElementId::from(("pending", pending_index)),
                key,
                name,
                format,
                self.t("status-discovered"),
                theme.muted_foreground,
            )
        };
        let reason = row.and_then(|r| r.reason).map(|r| self.t(&r.l10n_key()));
        let not_resized = row.and_then(|r| r.not_resized).map(|code| {
            self.t_args(
                "queue-not-resized",
                &[("reason", Arg::from(self.l10n.t(&code.l10n_key())))],
            )
        });
        let mut tip = format!("{} · {}", name, reason.as_ref().unwrap_or(&status));
        if let Some(note) = &not_resized {
            tip = format!("{tip}\n{note}");
        }
        let compression = row.and_then(|r| r.compression);
        match compression {
            Some(Compression::Quality {
                quality,
                score: Some(score),
            }) => {
                let line = self.l10n.t_args(
                    "queue-compression",
                    &[
                        ("quality", Arg::from(u64::from(quality))),
                        ("score", Arg::Num((score * 10.).round() / 10.)),
                    ],
                );
                tip = format!("{tip}\n{line}");
            }
            Some(Compression::Lossless) => {
                tip = format!("{tip}\n{}", self.l10n.t("queue-compression-lossless"));
            }
            _ => {}
        }
        let mut badges = Vec::new();
        if row.is_some_and(|r| r.hdr_to_sdr) {
            badges.push(self.l10n.t("badge-hdr-sdr"));
        } else if row.is_some_and(|r| r.hdr) {
            badges.push(self.l10n.t("badge-hdr"));
        }
        if row.is_some_and(|r| r.motion) {
            badges.push(self.l10n.t("badge-motion"));
        }
        if let Some((width, height)) = row.and_then(|r| r.export_size) {
            badges.push(self.l10n.t_args(
                "badge-resized",
                &[
                    ("width", Arg::from(u64::from(width))),
                    ("height", Arg::from(u64::from(height))),
                ],
            ));
        }
        if row.is_some_and(|r| r.not_resized.is_some()) {
            badges.push(self.l10n.t("badge-not-resized"));
        }
        match compression {
            Some(Compression::Quality { quality, .. }) => badges.push(self.l10n.t_args(
                "badge-quality",
                &[("quality", Arg::from(u64::from(quality)))],
            )),
            Some(Compression::Lossless) => badges.push(self.l10n.t("badge-lossless")),
            None => {}
        }
        let preview = row.filter(|r| list.preview_output(r).is_some());
        let saving = row.filter(|r| {
            matches!(
                r.state,
                RowState::Done(
                    FileStatus::Optimized
                        | FileStatus::WouldOptimize
                        | FileStatus::Exported
                        | FileStatus::WouldExport
                )
            ) && r.saved_bytes > 0
        });
        let selected = key
            .as_ref()
            .is_some_and(|k| self.selection(list).contains(k));
        let (hover, ring, accent) = (theme.list_hover, theme.ring, theme.accent);
        let item = h_flex()
            .id(id)
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .w_full()
            .h(rems(3.))
            .px_4()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .when(selected, |el| el.bg(accent))
            .child(
                Icon::new(if selected {
                    IconName::CircleCheck
                } else {
                    IconName::File
                })
                .small()
                .text_color(if selected {
                    theme.primary
                } else {
                    theme.muted_foreground
                }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name.clone()))
                    .when(!badges.is_empty(), |file| {
                        file.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(badges.join(" · ")),
                        )
                    }),
            )
            .child(
                div()
                    .w(rems(FORMAT_COLUMN_REMS))
                    .flex_shrink_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(format),
            )
            .child(v_flex().w(rems(7.)).text_right().when_some(
                row.filter(|r| r.original_bytes > 0),
                |sizes, r| {
                    sizes
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(self.l10n.bytes(r.original_bytes)),
                        )
                        .when_some(r.output_bytes, |sizes, n| {
                            sizes.child(
                                div()
                                    .when(row_growth(r).is_some(), |size| {
                                        size.text_color(theme.warning)
                                    })
                                    .child(self.l10n.bytes(n)),
                            )
                        })
                },
            ))
            .child(
                v_flex()
                    .w(rems(11.))
                    .gap_1()
                    .child(div().truncate().text_color(color).child(status))
                    .when_some(reason, |el, reason| {
                        el.child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(reason),
                        )
                    })
                    // Shown for every saving, also when replacing originals
                    // left no separate copy to preview.
                    .when_some(saving, |el, r| {
                        el.child(track(r.savings_ratio() as f32, theme.chart_2, theme.muted))
                    }),
            )
            .when_some(preview, |el, r| {
                let key = r.key;
                let label = self.t_args("preview-open-row", &[("name", Arg::from(name.clone()))]);
                el.child(
                    Button::new(ElementId::from(format!("preview-{}-{}", key.0, key.1)))
                        .small()
                        .ghost()
                        .icon(IconName::Eye)
                        .tooltip(label.clone())
                        .accessibility_label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_preview(list, key, window, cx)
                        })),
                )
            })
            .when_some(key.clone(), |el, key| {
                el.tab_index(0)
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_selected(selected)
                    .focus_visible(move |s| s.border_2().border_color(ring))
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        this.click_row(list, key.clone(), event, cx)
                    }))
            });
        match key {
            Some(key) => self
                .row_context_menu(item, list, key, cx)
                .into_any_element(),
            None => item.into_any_element(),
        }
    }

    fn render_queue(&self, list: Worklist, cx: &mut Context<Self>) -> impl IntoElement {
        let (files, pending) = self.files(list);
        let (id, total, scroll, title) = match list {
            Worklist::Queue => (
                "queue",
                self.visible.len() + self.visible_pending.len(),
                &self.queue_scroll,
                "queue-title",
            ),
            Worklist::Convert => (
                "conversion-list",
                self.convert_visible.len() + self.convert_visible_pending.len(),
                &self.convert_scroll,
                "convert-files",
            ),
        };
        let header = self.render_column_header(list, cx);
        // The selection bar takes the column header's place at the same
        // height, so selecting never moves the rows under the pointer.
        let columns = match self.render_selection_bar(list, cx) {
            Some(bar) => bar.into_any_element(),
            None => header.into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .gap_2()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(
                        self.t_args(title, &[("count", Arg::from(files.len() + pending.len()))]),
                    ))
                    .child(self.import_actions(list, cx)),
            )
            .map(|el| match list {
                Worklist::Queue => el.child(self.render_queue_toolbar(cx)),
                Worklist::Convert => el.child(
                    h_flex()
                        .px_4()
                        .pb_2()
                        .flex_shrink_0()
                        .child(self.render_sort_buttons(Worklist::Convert, cx)),
                ),
            })
            .child(columns)
            .when(total == 0, |el| {
                el.child(div().p_4().text_sm().child(self.t(
                    if files.is_empty() && pending.is_empty() {
                        "queue-discovering"
                    } else {
                        "queue-no-match"
                    },
                )))
            })
            .when(total > 0, |el| {
                // The scrollbar sits on a fixed parent: on the list itself it
                // would scroll away with the rows.
                el.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(
                            uniform_list(
                                id,
                                total,
                                cx.processor(move |this, range: Range<usize>, _window, cx| {
                                    range
                                        .map(|i| this.render_item(list, i, cx))
                                        .collect::<Vec<_>>()
                                }),
                            )
                            .track_scroll(scroll)
                            .size_full(),
                        )
                        .vertical_scrollbar(scroll),
                )
            })
            .child(self.render_footer(list, cx))
    }

    /// Notices are transient: each one is dismissed after a while, unless a
    /// newer one replaced it first.
    fn schedule_notice_dismiss(&mut self, cx: &mut Context<Self>) {
        if self.notice == self.notice_shown {
            return;
        }
        self.notice_shown = self.notice.clone();
        self._notice_timer = self.notice.clone().map(|shown| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(NOTICE_DURATION).await;
                let _ = this.update(cx, |this, cx| {
                    if this.notice.as_ref() == Some(&shown) {
                        this.notice = None;
                        cx.notify();
                    }
                });
            })
        });
    }

    /// A floating toast over the bottom-right corner: painted above the
    /// page without moving its layout.
    fn render_notice(&self, notice: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        gpui_kit::deferred(
            h_flex()
                .id("notice")
                .role(Role::Status)
                .aria_label(notice.clone())
                .occlude()
                .absolute()
                .bottom_4()
                .right_4()
                .max_w(rems(30.))
                .gap_2()
                .py_2()
                .pl_4()
                .pr_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .text_sm()
                .shadow_lg()
                .child(div().flex_1().min_w_0().child(notice))
                .child(
                    Button::new("notice-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .accessibility_label(self.t("notice-dismiss"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.notice = None;
                            cx.notify();
                        })),
                ),
        )
        .with_priority(1)
    }

    fn render_footer(&self, list: Worklist, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (files, pending) = self.files(list);
        let done = files.finished();
        let total = files.len();
        let running = self.running.as_ref().filter(|run| run.list == list);
        let paused = running.is_some_and(|r| r.paused);
        h_flex()
            .flex_shrink_0()
            .p_3()
            .gap_2()
            .border_t_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .when(total > 0, |el| {
                        el.child(self.t_args(
                            "queue-progress",
                            &[("done", Arg::from(done)), ("total", Arg::from(total))],
                        ))
                        .child(track(
                            done as f32 / total as f32,
                            theme.chart_1,
                            theme.muted,
                        ))
                    })
                    .when(!pending.is_empty(), |el| {
                        el.child(
                            self.t_args("queue-pending", &[("count", Arg::from(pending.len()))]),
                        )
                    }),
            )
            .when(running.is_some(), |el| {
                el.child(
                    Button::new("pause")
                        .small()
                        .icon(if paused {
                            IconName::Play
                        } else {
                            IconName::Pause
                        })
                        .label(self.t(if paused {
                            "action-resume"
                        } else {
                            "action-pause"
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_pause(list, cx))),
                )
            })
            .when(running.is_some() || !pending.is_empty(), |el| {
                el.child(
                    Button::new("cancel")
                        .small()
                        .label(self.t("action-cancel"))
                        .on_click(cx.listener(move |this, _, _, cx| this.cancel(list, cx))),
                )
            })
            .when(list == Worklist::Convert, |el| {
                let count = files
                    .rows()
                    .iter()
                    .filter(|row| row.state == RowState::Done(FileStatus::Skipped))
                    .count();
                el.child(
                    Button::new("retry-skipped")
                        .small()
                        .ghost()
                        .label(self.t("convert-retry-skipped"))
                        .tooltip(self.t_args(
                            "convert-retry-skipped-tooltip",
                            &[("count", Arg::from(count))],
                        ))
                        .disabled(self.running.is_some() || count == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.retry_skipped_conversions(cx))),
                )
            })
            .when(done > 0, |el| {
                el.child(
                    Button::new("clear")
                        .small()
                        .ghost()
                        .label(self.t("action-clear"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match list {
                                Worklist::Queue => this.queue.clear_finished(),
                                Worklist::Convert => this.conversions.clear_finished(),
                            }
                            this.selection_mut(list).clear();
                            cx.notify();
                        })),
                )
            })
    }

    fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let history_line: SharedString = match &self.history_stats {
            None => self.t("settings-history-loading"),
            Some(Err(e)) => self.t_args(
                "settings-history-unavailable",
                &[("error", Arg::from(e.clone()))],
            ),
            Some(Ok(v)) if v.stats.entries == 0 => self.t("settings-history-empty"),
            Some(Ok(HistoryView { stats: s, .. })) => self.t_args(
                "settings-history-stats",
                &[
                    ("entries", Arg::from(s.entries)),
                    ("optimized", Arg::from(s.optimized)),
                    ("saved", Arg::from(self.l10n.bytes(s.saved_bytes))),
                ],
            ),
        };
        let can_clear = !self.clearing_history
            && matches!(&self.history_stats, Some(Ok(view)) if view.stats.entries > 0);
        let page_status = match &self.history_page {
            None => self.t("settings-history-loading"),
            Some(Err(error)) => self.t_args(
                "settings-history-unavailable",
                &[("error", Arg::from(error.clone()))],
            ),
            Some(Ok(page)) => self.t_args(
                "settings-history-matches",
                &[
                    ("count", Arg::from(page.entries.len())),
                    ("total", Arg::from(page.total)),
                ],
            ),
        };
        let recent_list = self
            .history_page
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|page| {
                let zone = jiff::tz::TimeZone::system();
                let offset = page.entries.len();
                v_flex()
                    .gap_1()
                    .when(offset > 0, |list| {
                        list.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(self.t("settings-history-recent")),
                        )
                    })
                    .children(
                        page.entries
                            .iter()
                            .map(|e| self.render_history_entry(e, &zone, theme.muted_foreground)),
                    )
                    .when((offset as u64) < page.total, |list| {
                        list.child(
                            Button::new("history-load-more")
                                .small()
                                .label(self.t("action-history-load-more"))
                                .disabled(self.history_page_task.is_some())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.history_page_task.is_none() {
                                        this.load_history_page(offset, Duration::ZERO, cx);
                                    }
                                })),
                        )
                    })
            });
        v_flex()
            .flex_shrink_0()
            .p_4()
            .gap_3()
            .rounded_lg()
            .bg(theme.group_box)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.t("settings-section-history")),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(history_line),
                    )
                    .child(
                        Button::new("history-clear")
                            .small()
                            .disabled(!can_clear)
                            .label(if self.confirm_clear_history {
                                self.t("action-clear-history-confirm")
                            } else {
                                self.t("action-clear-history")
                            })
                            .selected(self.confirm_clear_history)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.confirm_clear_history {
                                    this.confirm_clear_history = false;
                                    this.load_history(true, cx);
                                } else {
                                    this.confirm_clear_history = true;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .children(self.store.as_ref().map(|_| {
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div().w(rems(18.)).child(
                            Input::new(&self.history_search)
                                .small()
                                .cleanable(true)
                                .prefix(Icon::new(IconName::Search).small())
                                .aria_label(self.t("settings-history-search")),
                        ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(page_status),
                    )
            }))
            .children(recent_list)
    }

    /// One line of the recent-history list: local time, status, file and
    /// either the size change or the localized skip/failure reason.
    fn render_history_entry(
        &self,
        e: &HistoryEntry,
        zone: &jiff::tz::TimeZone,
        muted: Hsla,
    ) -> impl IntoElement {
        let status = match e.status.as_str() {
            "optimized" => self.t("history-status-optimized"),
            "skipped" => self.t("history-status-skipped"),
            "failed" => self.t("history-status-failed"),
            _ => self.t("history-status-cancelled"),
        };
        // Privacy mode stores no paths; show a short fingerprint instead.
        let what: SharedString = match (&e.source_path, &e.source_hash) {
            (Some(p), _) => display_name(Path::new(p)).into(),
            (None, Some(h)) => format!("#{}", h.get(..12).unwrap_or(h)).into(),
            (None, None) => "-".into(),
        };
        let detail: SharedString = match &e.reason {
            Some(code) => ReasonCode::ALL
                .iter()
                .find(|r| r.code() == code)
                .map_or_else(|| code.clone().into(), |r| self.t(&r.l10n_key())),
            None if e.status == "optimized" => format!(
                "{} → {}",
                self.l10n.bytes(e.original_bytes),
                self.l10n.bytes(e.output_bytes.unwrap_or(e.original_bytes))
            )
            .into(),
            None => SharedString::default(),
        };
        let stamp = jiff::Timestamp::from_second(e.recorded_at).map_or_else(
            |_| iso_utc(e.recorded_at),
            |stamp| {
                stamp
                    .to_zoned(zone.clone())
                    .strftime("%Y-%m-%d %H:%M")
                    .to_string()
            },
        );
        h_flex()
            .gap_3()
            .text_xs()
            .child(div().w(px(130.)).text_color(muted).child(stamp))
            .child(div().w(px(90.)).child(status))
            .child(div().flex_1().min_w_0().truncate().child(what))
            .child(
                div()
                    .max_w(px(320.))
                    .truncate()
                    .text_color(muted)
                    .child(detail),
            )
    }
}

impl Render for SvelpixApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A clicked control that disappears (for example the preview's Close
        // button) leaves nothing focused; take focus back so the shortcuts
        // keep working.
        if window.focused(cx).is_none() {
            self.focus_handle.focus(window, cx);
        }
        let rem = self.base_rem * (f32::from(self.settings.ui_scale) / 100.);
        if window.rem_size() != rem {
            window.set_rem_size(rem);
        }
        self.refresh_view();
        let theme = cx.theme();
        let (bg, fg) = (theme.background, theme.foreground);
        let root = v_flex()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &AddFiles, _, cx| {
                if this.editor.is_none() {
                    this.prompt_add(false, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &AddFolder, _, cx| {
                if this.editor.is_none() {
                    this.prompt_add(true, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Optimize, window, cx| {
                if this.editor.is_some() {
                    this.save_editor(window, cx)
                } else if this.page == Page::Convert {
                    if this.active_preview().is_none() {
                        this.start_conversion(cx)
                    }
                } else if !this.settings.replace_originals
                    || (this.page == Page::Queue && this.active_preview().is_none())
                {
                    this.start_batch(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| this.toggle_settings(cx)))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go_back(window, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.step_scale(1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.step_scale(-1, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.set_scale(100, cx)))
            .on_action(cx.listener(|this, _: &OpenUserGuide, _, cx| this.open_user_guide(cx)))
            .on_action(cx.listener(|this, _: &ShowQueue, _, cx| this.navigate(Page::Queue, cx)))
            .on_action(cx.listener(|this, _: &ShowConvert, _, cx| this.navigate(Page::Convert, cx)))
            .on_action(
                cx.listener(|this, _: &ShowStatistics, _, cx| this.navigate(Page::Statistics, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowHistory, _, cx| this.navigate(Page::History, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                // Text fields keep Ctrl+A for their own text.
                if matches!(this.page, Page::Queue | Page::Convert) && this.editor.is_none() {
                    this.select_all_visible(this.worklist(), cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.list_key(queue_tools::ListMove::Up, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| {
                this.list_key(queue_tools::ListMove::Down, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageUp, window, cx| {
                this.list_key(queue_tools::ListMove::PageUp, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectPageDown, window, cx| {
                this.list_key(queue_tools::ListMove::PageDown, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, window, cx| {
                this.list_key(queue_tools::ListMove::Home, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectLast, window, cx| {
                this.list_key(queue_tools::ListMove::End, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveSelected, _, cx| this.ask_remove(cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| {
                if !this.confirm_remove(cx) {
                    cx.propagate();
                }
            }))
            .size_full()
            .relative()
            .bg(bg)
            .text_color(fg)
            .child(self.render_header(window, cx));
        let mut root = self.detect_double_ctrl(root, cx);
        self.schedule_notice_dismiss(cx);
        if let Some(notice) = &self.notice {
            root = root.child(self.render_notice(notice.clone(), cx));
        }
        if self.updates.dialog {
            root = root.child(self.render_update_dialog(cx));
        }
        if let Some(list) = self.remove_dialog {
            root = root.child(self.render_remove_dialog(list, cx));
        }
        if self.close_dialog {
            root = root.child(self.render_close_dialog(cx));
        }
        let panel = v_flex().flex_1().min_h_0().p_4().gap_4();
        if let Some(editor) = &self.editor {
            return root.child(
                panel
                    .child(self.render_any_editor(editor, cx))
                    .overflow_y_scrollbar(),
            );
        }
        if self.page == Page::Statistics {
            return root.child(
                panel
                    .child(self.render_statistics(cx))
                    .overflow_y_scrollbar(),
            );
        }
        if self.page == Page::History {
            return root.child(panel.child(self.render_history(cx)).overflow_y_scrollbar());
        }
        let compact = window.viewport_size().height < window.rem_size() * 43.;
        if self.page == Page::Settings {
            // The scrollbar sits on a fixed parent: on the scrolled element
            // itself it would scroll away with the content.
            return root.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        panel
                            .id("settings-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll)
                            .child(self.render_settings(compact, window, cx)),
                    )
                    .vertical_scrollbar(&self.settings_scroll),
            );
        }
        if let Some(p) = self.active_preview() {
            return root.child(panel.child(self.render_preview(p, cx)));
        }
        if self.page == Page::Convert {
            return root.child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(panel.min_w_0().child(self.render_drop_zone(compact, cx)))
                    .child(self.render_convert_controls(cx)),
            );
        }
        let workspace = h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(
                panel
                    .min_w_0()
                    .gap_3()
                    .when(self.queue.summary.processed > 0, |el| {
                        el.child(self.render_summary(cx))
                    })
                    .child(self.render_drop_zone(compact, cx)),
            )
            .child(self.render_controls(compact, cx));
        root.child(workspace).when(self.quick_toggles, |el| {
            el.child(self.render_quick_toggles(cx))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `KeyBinding::new` panics on keystrokes it cannot parse; building the
    /// list here catches that before the app starts.
    #[test]
    fn key_bindings_parse() {
        assert_eq!(key_bindings().len(), 32);
    }
}
