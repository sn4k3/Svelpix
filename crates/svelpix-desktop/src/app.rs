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
mod copy_options;
mod estimate;
mod folder_editor;
mod format_comparison;
mod hardware;
mod help_menu;
mod history;
mod history_restore;
mod integrations;
mod paste;
mod preferences;
mod profiles;
mod queue_tools;
mod quick_toggles;
mod resize;
mod settings;
mod statistics;
#[cfg(windows)]
mod taskbar;
mod title_bar;
mod tray;
mod updates;
mod watched;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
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
use svelpix_core::{Profile, ReasonCode, identity};
use svelpix_i18n::{
    Arg, Localizer, SHIPPED_LOCALES, negotiate, resolve_explicit, system_preferences,
};
use svelpix_runtime::history::{HistoryEntry, HistoryPage, iso_utc};
use svelpix_runtime::settings::{ConvertDestination, UI_SCALE_RANGE};
use svelpix_runtime::{
    BackupMode, BatchControl, BatchEvent, BatchRequest, CopyDestination, FileStatus, History,
    HistoryFilter, HistoryInsights, HistoryStats, LanguagePref, RequestError, Settings,
    SettingsStore, ThemePref,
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

#[cfg(windows)]
pub(crate) use convert::{format_choices, profile_label};
use tray::WindowParts;
pub(crate) use tray::{External, tray_menu};

/// What the batch thread returns: how the batch ended, with its sources to
/// queue again if it never started.
type Ended = (Outcome, Vec<PathBuf>);

/// Message for settings that cannot start a batch.
pub(crate) fn request_error_key(error: RequestError, convert: bool) -> &'static str {
    match error {
        RequestError::OutputRequired if convert => "convert-output-required",
        RequestError::OutputRequired => "notice-output-required",
        RequestError::InvalidName => "copy-name-invalid",
        RequestError::UnsupportedFormat => "convert-heic-unavailable",
    }
}

use crate::instance::{Launch, Open};
use crate::job::{Job, Outcome};
use crate::model::{
    Compression, QueueFilter, QueueModel, QueueRow, QueueSort, RowState, SortOrder, display_name,
};
use crate::preview;
use crate::tray::Tray;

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
    /// Roots without any discovered file yet, so without a row.
    undiscovered: HashSet<PathBuf>,
    control: Arc<BatchControl>,
    paused: bool,
    /// A dry run for "Preview savings": the files stay in the list.
    estimate: bool,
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PreviewWindow {
    #[default]
    Unchanged,
    Maximizing,
    Maximized,
    RestoreAfterMaximize,
    Restoring,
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
/// The preview button's place. Wide rows without one, and the header, keep
/// it free so the columns share their edges.
const PREVIEW_SLOT_REMS: f32 = 1.5;

/// Width of the status column, wide enough for "Saved 17.7% (215 KiB)" in
/// every language.
const STATUS_COLUMN_REMS: f32 = 13.;
const SIZE_COLUMN_REMS: f32 = 7.;
/// Smallest width of the file name column.
const NAME_COLUMN_MIN_REMS: f32 = 8.;
/// Below this window width the list cannot hold every column beside a usable
/// name: the format moves under the name and size and status narrow.
const NARROW_LIST_WINDOW_REMS: f32 = 66.;
const NARROW_SIZE_COLUMN_REMS: f32 = 6.;
const NARROW_STATUS_COLUMN_REMS: f32 = 11.;

/// Widths of the size and status columns, shared by the header and the rows.
fn column_widths(narrow: bool) -> (f32, f32) {
    if narrow {
        (NARROW_SIZE_COLUMN_REMS, NARROW_STATUS_COLUMN_REMS)
    } else {
        (SIZE_COLUMN_REMS, STATUS_COLUMN_REMS)
    }
}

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
    /// Later launches and the tray menu.
    _requests: Task<()>,
    artwork: Arc<Image>,
    settings: Settings,
    store: Option<SettingsStore>,
    l10n: Localizer,
    queue: QueueModel,
    pending: Vec<PathBuf>,
    conversions: QueueModel,
    pending_conversions: Vec<PathBuf>,
    /// Sizes of the files in both pending lists.
    sizes: crate::model::FileSizes,
    convert_background: Entity<gpui_kit::base::ColorPickerState>,
    /// Size limit and name pattern fields of each list.
    queue_copies: copy_options::CopyOptions,
    convert_copies: copy_options::CopyOptions,
    running: Option<RunningBatch>,
    watched: watched::Watched,
    format_comparison: format_comparison::Session,
    /// What the waiting files would save, for one list at a time.
    estimate: Option<estimate::Estimate>,
    batch_no: u64,
    page: Page,
    /// Files added with "Open in queue" wait for an explicit start.
    hold_queue: bool,
    #[cfg(windows)]
    explorer_menu: crate::explorer_menu::Sync,
    #[cfg(windows)]
    _explorer_errors: Task<()>,
    #[cfg(windows)]
    pinned: bool,
    start_at_logon: std::io::Result<crate::logon_startup::LogonStart>,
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
    history_filter: HistoryFilter,
    history_page: Option<Result<HistoryPage, String>>,
    history_page_task: Option<Task<()>>,
    history_restore: history_restore::State,
    history_rows: crate::rows::Rows,
    /// The window is too narrow for every queue column.
    narrow_list: bool,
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
    system_high_contrast: bool,
    settings_group: settings::Group,
    integrations: integrations::Integrations,
    settings_scroll: gpui_kit::ScrollHandle,
    /// The component list in About, which scrolls inside its box.
    about_components_scroll: gpui_kit::ScrollHandle,
    about_components_focus: gpui_kit::FocusHandle,
    settings_nav_scroll: gpui_kit::ScrollHandle,
    settings_nav_focus: [FocusHandle; settings::Group::ALL.len()],
    settings_restore_focus: FocusHandle,
    settings_restore_dialog_focus: FocusHandle,
    settings_restore_cancel_focus: FocusHandle,
    settings_restore_pending: Option<settings::SettingsChange>,
    maintenance_action_focus: [FocusHandle; 3],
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
    preview_window: PreviewWindow,
    #[cfg(target_os = "linux")]
    last_windowed_size: gpui_kit::Size<Pixels>,
    /// The "close while busy" question is shown.
    close_dialog: bool,
    /// The list whose selection the "remove from list" question is about.
    remove_dialog: Option<Worklist>,
    /// Closing confirmed: work is stopping and the window closes after.
    closing: bool,
    tray: Tray,
    #[cfg(windows)]
    taskbar: taskbar::TaskbarState,
    /// What the tray menu shows: language and whether folders are watched.
    tray_state: Option<(&'static str, Option<bool>)>,
    /// Only the tray icon is shown. On Linux there is no window then.
    hidden: bool,
    /// Started hidden, so GPUI still has to place the window.
    #[cfg(windows)]
    unshown: bool,
    /// Size and maximized state for the next window; none before the first
    /// one was shown.
    #[cfg(target_os = "linux")]
    reopen_size: Option<(u32, u32, bool)>,
    window: gpui_kit::AnyWindowHandle,
    _subscriptions: Vec<Subscription>,
    /// Bound to `window`.
    _window_subscriptions: Vec<Subscription>,
}

gpui_kit::actions!(
    svelpix,
    [
        AddFiles,
        AddFolder,
        PasteFiles,
        Optimize,
        ToggleSettings,
        Quit,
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
        InspectSelected,
        CompareSelectedFormats,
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
        KeyBinding::new(primary!("v"), PasteFiles, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("enter"), Optimize, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!(","), ToggleSettings, Some(KEY_CONTEXT)),
        KeyBinding::new(primary!("q"), Quit, Some(KEY_CONTEXT)),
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
        KeyBinding::new(primary!("i"), InspectSelected, Some(KEY_CONTEXT)),
        KeyBinding::new(
            primary!("shift-f"),
            CompareSelectedFormats,
            Some(KEY_CONTEXT),
        ),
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
        External {
            launch,
            requests,
            tray,
        }: External,
        hidden: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        hardware::prefetch();
        let l10n = Localizer::new(
            resolve_language(&settings.language),
            &identity().display_name,
        );
        let notice = settings_recovered.then(|| l10n.t("notice-settings-recovered").into());
        let settings_nav_focus = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        let WindowParts {
            language,
            convert_background,
            queue_copies,
            convert_copies,
            search,
            history_search,
            exclude_input,
            backup_retention_input,
            subscriptions: window_subscriptions,
        } = Self::window_parts(&settings, &l10n, &settings_nav_focus, window, cx);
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
        let requests = cx.spawn(async move |this, cx| {
            while let Ok(request) = requests.recv().await {
                let Some(app) = this.upgrade() else {
                    break;
                };
                if let Err(error) = Self::handle(&app, request, cx).await {
                    log::warn!("showing the window: {error}");
                }
            }
        });
        #[cfg(windows)]
        let (explorer_menu, errors) = crate::explorer_menu::Sync::start();
        #[cfg(windows)]
        let explorer_errors = cx.spawn(async move |this, cx| {
            while let Ok(error) = errors.recv().await {
                log::warn!("Explorer menu: {error}");
                let shown = this.update(cx, |this, cx| {
                    let message = this.t("settings-explorer-change-error");
                    this.notice = Some(format!("{message} ({error})").into());
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        });
        let settings_nav_scroll = gpui_kit::ScrollHandle::new();

        let mut app = Self {
            editor: None,
            _requests: requests,
            tray,
            #[cfg(windows)]
            taskbar: taskbar::TaskbarState::new(window, cx),
            tray_state: None,
            hidden,
            #[cfg(windows)]
            unshown: hidden,
            #[cfg(target_os = "linux")]
            reopen_size: None,
            window: window.window_handle(),
            logo: crate::assets::logo(),
            artwork: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../assets/photos.svg").to_vec(),
            )),
            settings,
            store,
            l10n,
            queue: QueueModel::default(),
            conversions: QueueModel::default(),
            pending_conversions: Vec::new(),
            pending: restored,
            sizes: Default::default(),
            convert_background,
            queue_copies,
            convert_copies,
            running: None,
            watched: watched::Watched::default(),
            estimate: None,
            batch_no: 0,
            page: Page::Queue,
            hold_queue: false,
            #[cfg(windows)]
            explorer_menu,
            #[cfg(windows)]
            _explorer_errors: explorer_errors,
            #[cfg(windows)]
            pinned: false,
            start_at_logon: crate::logon_startup::mode(),
            language,
            notice,
            notice_shown: None,
            _notice_timer: None,
            updates: updates::Updates::new(),
            preview: None,
            format_comparison: format_comparison::Session::default(),
            history_stats: None,
            history_search,
            history_filter: HistoryFilter::All,
            history_page: None,
            history_page_task: None,
            history_restore: history_restore::State::new(cx),
            history_rows: crate::rows::Rows::default(),
            narrow_list: false,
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
            system_high_contrast: crate::theme::system_high_contrast(),
            settings_scroll: gpui_kit::ScrollHandle::new(),
            about_components_scroll: gpui_kit::ScrollHandle::new(),
            about_components_focus: cx.focus_handle().tab_stop(true),
            settings_group: settings::Group::Appearance,
            settings_nav_scroll,
            settings_nav_focus,
            settings_restore_focus: cx.focus_handle().tab_stop(true),
            settings_restore_dialog_focus: cx.focus_handle(),
            settings_restore_cancel_focus: cx.focus_handle().tab_stop(true),
            settings_restore_pending: None,
            maintenance_action_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            integrations: Default::default(),
            queue_scroll: gpui_kit::UniformListScrollHandle::new(),
            convert_scroll: gpui_kit::UniformListScrollHandle::new(),
            divider_focus: cx.focus_handle().tab_stop(true),
            preview_focus: cx.focus_handle(),
            double_ctrl: Default::default(),
            quick_toggles: false,
            preview_window: PreviewWindow::Unchanged,
            #[cfg(target_os = "linux")]
            last_windowed_size: window.window_bounds().get_bounds().size,
            close_dialog: false,
            remove_dialog: None,
            closing: false,
            _subscriptions: Vec::new(),
            _window_subscriptions: window_subscriptions,
        };
        let view = cx.weak_entity();
        app._subscriptions.push(App::on_app_quit(cx, move |cx| {
            if let Some(app) = view.upgrade() {
                let window = app.update(cx, |this, _| {
                    this.tray.hide();
                    this.window
                });
                let _ = window.update(cx, |_, window, cx| {
                    app.update(cx, |this, _| this.save_window_size(window));
                });
            }
            std::future::ready(())
        }));
        app._subscriptions
            .push(cx.observe_self(|this, _| this.sync_tray()));
        #[cfg(windows)]
        app._subscriptions.push(cx.observe_self(Self::sync_taskbar));
        app.apply_theme(window, cx);
        app.apply_motion(cx);
        app.focus_handle.focus(window, cx);
        cx.background_executor()
            .spawn(async { svelpix_update::cleanup_stale() })
            .detach();
        app.schedule_update_checks(cx);
        // Files passed on the command line ("Open with") are queued once the
        // window exists, exactly as if they had been dropped.
        if !launch.paths.is_empty() {
            cx.defer_in(window, move |this, _, cx| this.open_launch(launch, cx));
        }
        app.sync_watched(cx);
        app.sync_tray();
        #[cfg(target_os = "linux")]
        if hidden {
            cx.defer_in(window, |this, window, cx| this.leave_window(window, cx));
        }
        #[cfg(windows)]
        {
            app.sync_explorer_menu();
            cx.background_executor()
                .spawn(async { crate::explorer_menu::remove_send_to_shortcut() })
                .detach();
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
        self.check_estimate();
        if let Some(store) = &self.store
            && let Err(e) = store.save(&self.settings)
        {
            self.notice = Some(format!("{}: {e}", store.path().display()).into());
        }
        #[cfg(windows)]
        self.sync_explorer_menu();
    }

    /// Bring the Explorer menu in line with the settings and language.
    #[cfg(windows)]
    fn sync_explorer_menu(&self) {
        self.explorer_menu.update(
            &self.settings,
            self.store.as_ref().map(SettingsStore::path),
            self.l10n.locale(),
        );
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
            self.history_restore.clear();
            let top = gpui_kit::ScrollStrategy::Top;
            self.history_rows.scroll.scroll_to_item(0, top);
        }
        let search = self.history_search.read(cx).value().trim().to_owned();
        let filter = self.history_filter;
        self.history_page_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    History::open(&path)?.search_page(
                        Some(&search),
                        filter,
                        offset,
                        HISTORY_PAGE_SIZE,
                    )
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
                this.check_history_restore(cx);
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
            #[cfg(windows)]
            self.sync_explorer_menu();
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
        crate::theme::apply_scrollbars(self.settings.scrollbars, cx);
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

    /// Files from the command line, "Open with" or the Explorer menu.
    fn open_launch(&mut self, launch: Launch, cx: &mut Context<Self>) {
        let paths = launch.paths.into_iter().map(PathBuf::from).collect();
        match launch.open {
            Open::Auto => {
                self.navigate(Page::Queue, cx);
                self.add_paths(paths, cx);
            }
            Open::Queue => {
                self.navigate(Page::Queue, cx);
                self.hold_queue = true;
                let paths = self.without_waiting(Worklist::Queue, paths);
                self.pending.extend(paths);
                self.persist_queue();
            }
            Open::Convert => {
                self.navigate(Page::Convert, cx);
                self.add_to_list(Worklist::Convert, paths, cx);
            }
        }
        if let Some(notice) = launch.notice {
            self.notice = Some(notice.into());
        }
        cx.notify();
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if self.pending.is_empty() {
            self.hold_queue = false;
        }
        let paths = self.without_waiting(Worklist::Queue, paths);
        self.pending.extend(paths);
        self.persist_queue();
        if self.settings.needs_output_dir() {
            self.notice = Some(self.t("notice-output-required"));
        } else if self.auto_optimize() && !self.hold_queue {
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

    /// `paths` without repeats and without what already waits in the list,
    /// to start or in the running batch. Finished files can be added again.
    fn without_waiting(&self, list: Worklist, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let (files, pending) = self.files(list);
        let mut waiting: HashSet<&Path> = pending.iter().map(PathBuf::as_path).collect();
        // A cancelled batch no longer gets to its waiting files.
        if let Some(run) = self
            .running
            .as_ref()
            .filter(|run| run.list == list && !run.control.cancel.load(Ordering::Relaxed))
        {
            waiting.extend(run.undiscovered.iter().map(PathBuf::as_path));
            waiting.extend(files.waiting(&run.roots));
        }
        let mut added = HashSet::new();
        paths
            .into_iter()
            .filter(|path| !waiting.contains(path.as_path()) && added.insert(path.clone()))
            .collect()
    }

    fn add_to_list(&mut self, list: Worklist, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        match list {
            Worklist::Queue => self.add_paths(paths, cx),
            Worklist::Convert => {
                let paths = self.without_waiting(list, paths);
                self.pending_conversions.extend(paths);
                cx.notify();
            }
        }
    }

    /// File dialog that offers the supported image types.
    fn image_dialog(&self) -> rfd::AsyncFileDialog {
        use svelpix_runtime::discover::IMAGE_EXTENSION_GROUPS;
        let extensions = IMAGE_EXTENSION_GROUPS
            .iter()
            .flat_map(|(_, extensions)| extensions.iter().copied())
            .collect::<Vec<_>>();
        let dialog =
            rfd::AsyncFileDialog::new().add_filter(self.l10n.t("image-filter"), &extensions);
        IMAGE_EXTENSION_GROUPS
            .iter()
            .fold(dialog, |dialog, (format, extensions)| {
                dialog.add_filter(format.name(), extensions)
            })
    }

    fn prompt_add(&mut self, directories: bool, cx: &mut Context<Self>) {
        let list = self.worklist();
        if !directories {
            use svelpix_runtime::discover::has_image_extension;
            let picker = self.image_dialog().pick_files();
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
                        && !this.hold_queue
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
        if self.closing || self.updates.installing() || self.batch_busy() || self.pending.is_empty()
        {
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
            None
        };
        let profile = self.settings.selected_profile();
        match self
            .settings
            .optimize_request(self.pending.clone(), profile)
        {
            Ok(req) => self.run_request(Worklist::Queue, req, replacement, cx),
            Err(error) => {
                self.notice = Some(self.t(request_error_key(error, false)));
                cx.notify();
            }
        }
    }

    fn run_request(
        &mut self,
        list: Worklist,
        req: BatchRequest,
        replacement: Option<SettingsStore>,
        cx: &mut Context<Self>,
    ) {
        self.batch_no += 1;
        let batch = self.batch_no;
        let estimate = req.dry_run;
        if !estimate {
            self.estimate = None;
        }
        let roots = req.roots.clone();
        let control = Arc::new(BatchControl::default());
        let buffer: Arc<Mutex<Vec<BatchEvent>>> = Arc::default();
        let mut job = Job::new(&self.settings, self.store.as_ref(), req, replacement);
        let spawned = {
            let (control, buffer) = (control.clone(), buffer.clone());
            std::thread::Builder::new()
                .name("svelpix-batch".into())
                .spawn(move || -> Ended {
                    let outcome = job.run(&control, &|event| {
                        if let Ok(mut b) = buffer.lock() {
                            b.push(event);
                        }
                    });
                    (outcome, job.into_roots())
                })
        };
        let mut worker = match spawned {
            Ok(worker) => Some(worker),
            Err(e) => {
                self.notice = Some(e.to_string().into());
                cx.notify();
                return;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(UI_TICK).await;
                // Ask before draining: every event pushed before the thread
                // ended is then guaranteed to be drained below.
                let finished = worker.as_ref().is_some_and(|w| w.is_finished());
                let events = buffer
                    .lock()
                    .map(|mut b| std::mem::take(&mut *b))
                    .unwrap_or_default();
                let ended = if finished { worker.take() } else { None };
                let ended = ended.map(std::thread::JoinHandle::join);
                let alive = this
                    .update(cx, |this, cx| {
                        let model = match list {
                            Worklist::Queue => &mut this.queue,
                            Worklist::Convert => &mut this.conversions,
                        };
                        for e in events {
                            if estimate {
                                if let Some(estimate) = &mut this.estimate {
                                    estimate.apply(&e);
                                }
                                continue;
                            }
                            if let BatchEvent::Discovered { path, .. } = &e
                                && let Some(run) = &mut this.running
                                && !run.undiscovered.is_empty()
                            {
                                for root in path.ancestors() {
                                    run.undiscovered.remove(root);
                                }
                            }
                            #[cfg(windows)]
                            if let BatchEvent::Finished(result) = &e
                                && result.status == FileStatus::Failed
                            {
                                this.taskbar.controls.state.failed(1);
                            }
                            model.apply(batch, e);
                        }
                        if let Some(Err(_)) = ended {
                            this.batch_crashed(batch, cx);
                        } else if let Some(Ok((outcome, paths))) = ended {
                            if let Some(error) = outcome.unavailable {
                                this.running = None;
                                this.pending.extend(paths);
                                this.persist_queue();
                                this.notice = Some(this.t_args(
                                    "cli-replace-unavailable",
                                    &[("error", Arg::from(error.to_string()))],
                                ));
                                this.start_watched(cx);
                            } else {
                                if estimate {
                                    let cancelled = this.running.as_ref().is_none_or(|run| {
                                        run.control.cancel.load(Ordering::Relaxed)
                                    });
                                    this.estimate_finished(cancelled);
                                }
                                this.batch_finished(outcome, estimate, cx);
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
            undiscovered: roots.iter().cloned().collect(),
            roots,
            control,
            paused: false,
            estimate,
            _task: task,
        });
        match list {
            _ if estimate => {}
            Worklist::Queue => {
                self.pending.clear();
                self.hold_queue = false;
                self.persist_queue();
            }
            Worklist::Convert => self.pending_conversions.clear(),
        }
        self.notice = None;
        cx.notify();
    }

    fn batch_finished(&mut self, outcome: Outcome, estimate: bool, cx: &mut Context<Self>) {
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
        if let Some(error) = outcome.history_error {
            self.notice =
                Some(self.t_args("notice-history-unavailable", &[("error", Arg::from(error))]));
        }
        // Files queued with "Open in queue" wait for an explicit start, and
        // so do the files of a dry run: a preview never starts the real run.
        if self.auto_optimize() && !self.hold_queue && !estimate {
            self.start_batch(cx);
        }
        if let Some(path) = outcome.recycle_failed {
            self.notice = Some(self.t_args(
                "backup-trash-error",
                &[("path", Arg::from(path.display().to_string()))],
            ));
        }
        self.start_watched(cx);
    }

    /// The batch thread died. Stop "working" and let what it did not finish
    /// wait again, as after a restart.
    fn batch_crashed(&mut self, batch: u64, cx: &mut Context<Self>) {
        let Some(run) = self.running.take() else {
            return;
        };
        // A dead batch leaves nothing on the taskbar.
        #[cfg(windows)]
        self.taskbar.controls.forget();
        // Closing keeps the saved queue, which still holds the whole batch.
        if self.closing {
            return;
        }
        if run.estimate {
            self.estimate = None;
        } else {
            let (model, pending) = match run.list {
                Worklist::Queue => (&mut self.queue, &mut self.pending),
                Worklist::Convert => (&mut self.conversions, &mut self.pending_conversions),
            };
            let waiting: HashSet<PathBuf> = pending.iter().cloned().collect();
            let again = model.abandon(batch, run.roots);
            // A batch that was being cancelled leaves nothing to do.
            if !run.control.cancel.load(Ordering::Relaxed) {
                pending.extend(again.into_iter().filter(|root| !waiting.contains(root)));
            }
            // What may have caused it must not start again on its own.
            if run.list == Worklist::Queue {
                self.hold_queue = true;
            }
            self.persist_queue();
        }
        self.notice = Some(self.t("notice-batch-crashed"));
        self.start_watched(cx);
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
            // Stopping a dry run keeps the files to do.
            if run.estimate {
                return;
            }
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
            Worklist::Queue => self.settings.copy_output_dir(),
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
        if self.editor.is_some() || self.format_comparison.visible() || self.page == page {
            return;
        }
        self.page = page;
        self.settings_restore_pending = None;
        self.confirm_clear_history = false;
        self.history_restore.close_question();
        self.quick_toggles = false;
        if page == Page::Settings {
            self.settings_scroll = gpui_kit::ScrollHandle::new();
            self.settings_nav_scroll
                .scroll_to_item(self.settings_group as usize);
            if self.settings_group == settings::Group::Integrations {
                self.open_integrations(cx);
            }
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
            self.format_comparison.preview_target().is_some()
                || matches!(
                    (self.page, preview.list),
                    (Page::Queue, Worklist::Queue) | (Page::Convert, Worklist::Convert)
                )
        })
    }

    /// Escape closes what is on top: a dialog, the profile editor, a
    /// preview, then the list's selection; it also leaves Settings. It never
    /// switches between the tabs.
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if self.dismiss_stop_question(cx) {
            return;
        }
        if self.dismiss_close_dialog(cx)
            || self.dismiss_restore_section(window, cx)
            || self.dismiss_remove_dialog(cx)
            || self.dismiss_history_restore(window, cx)
            || self.dismiss_remove_folder(cx)
            || self.close_update_dialog(cx)
            || self.close_quick_toggles(cx)
        {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(window, cx);
        } else if self.active_preview().is_some() {
            self.close_preview(window, cx);
        } else if self.format_comparison.visible() {
            self.close_format_comparison(window, true, cx);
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

    fn import_actions(&self, list: Worklist, tight: bool, cx: &Context<Self>) -> impl IntoElement {
        let add_actions = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("add-files")
                    .when(tight, |b| b.small())
                    .icon(Icon::new(Symbol::ImagePlus))
                    .label(self.t("action-add-files"))
                    .tooltip_with_action(self.t("action-add-files"), &AddFiles, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.prompt_add(false, cx))),
            )
            .child(
                Button::new("add-folder")
                    .when(tight, |b| b.small())
                    .icon(Icon::new(Symbol::FolderPlus))
                    .label(self.t("action-add-folder"))
                    .tooltip_with_action(self.t("action-add-folder"), &AddFolder, Some(KEY_CONTEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.prompt_add(true, cx))),
            );
        v_flex().max_w_full().gap_2().child(add_actions).when(
            list == Worklist::Convert,
            |actions| {
                actions.child(
                    Button::new("copy-queue-files")
                        .when(tight, |b| b.small())
                        .outline()
                        .icon(Icon::new(Symbol::Images))
                        .label(self.t("convert-copy-queue-files"))
                        .disabled(
                            self.running.is_some()
                                || (self.queue.is_empty() && self.pending.is_empty()),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.copy_queue_files(cx))),
                )
            },
        )
    }

    fn render_drop_zone(
        &self,
        compact: bool,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                    .child(self.import_actions(list, tight, cx))
                    .when(list == Worklist::Queue, |zone| {
                        zone.child(self.quick_toggles_tip(cx))
                    })
            })
            .when(!empty, |zone| {
                zone.child(self.render_queue(list, tight, cx))
            })
            .drag_over::<ExternalPaths>(|style, _, _, cx| {
                style.border_color(cx.theme().primary).bg(cx.theme().accent)
            })
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                this.add_to_list(list, paste::importable(paths.paths()), cx);
            }))
    }

    fn render_controls(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let profiles = v_flex().gap_1().children(
            [
                Profile::Lossless,
                Profile::MaximumQuality,
                Profile::Balanced,
                Profile::HighCompression,
                Profile::MaximumCompression,
                Profile::WebSharing,
            ]
            .into_iter()
            .map(|profile| {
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
                            .child(profiles::profile_icon(profile).small())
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
                            .gap_1()
                            .child(section("label-profile"))
                            .child(self.profile_view_button(cx))
                            .child(div().flex_1())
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
                    .when(self.settings.profile_dropdown, |panel| {
                        panel.child(self.profile_dropdown(cx))
                    })
                    .when(!self.settings.profile_dropdown, |panel| {
                        panel.child(profiles)
                    })
                    .children(self.custom_buttons(cx))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(description),
                    )
                    .child(divider())
                    .child(self.render_resize_controls(cx))
                    .child(self.render_copy_limit(Worklist::Queue, cx))
                    .child(divider())
                    .child(section("settings-output"))
                    .child({
                        let on = self.settings.replace_originals;
                        // Off, it looks like the labels of other switches.
                        let title = self
                            .option_title("replace-originals", on, cx)
                            .when(!on, |title| title.font_weight(FontWeight::NORMAL));
                        h_flex().gap_3().child(title.min_w_0().flex_1()).child(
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
                                }))
                                .accessibility_label(self.t("replace-originals")),
                        )
                    })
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
                    .when(self.settings.needs_output_dir(), |el| {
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
            .child(
                div()
                    .p_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .when(!self.settings.needs_output_dir(), |el| {
                        el.child(self.render_estimate(Worklist::Queue, cx))
                    })
                    .child(if self.settings.needs_output_dir() {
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
                            .label(self.request_label(
                                watched::Request::Optimize { replace: false },
                                self.t(action),
                            ))
                            .tooltip_with_action(self.t(action), &Optimize, Some(KEY_CONTEXT))
                            .disabled(!self.can_request() || self.pending.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.request_optimize(cx)))
                    }),
            )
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

    fn render_summary(&self, tight: bool, cx: &App) -> impl IntoElement {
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
        if tight {
            let percent = if has_sizes {
                self.l10n.percent(s.savings_ratio()).into()
            } else {
                self.t("summary-none")
            };
            return v_flex()
                .flex_shrink_0()
                .gap_1()
                .px_3()
                .py_1p5()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(theme.group_box)
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .gap_1()
                                .child(
                                    Icon::new(IconName::ChartPie)
                                        .xsmall()
                                        .text_color(theme.primary),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(self.t("session-title")),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "{} → {}",
                                    bytes(s.original_bytes),
                                    bytes(s.output_bytes)
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.success)
                                .child(format!("{} ({percent})", bytes(s.saved_bytes))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_right()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(counts),
                        ),
                );
        }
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
        // "Saved 17.7% (215 KiB)"
        let saved = |key| {
            let percent = Arg::from(self.l10n.percent(row.savings_ratio()));
            let saved = Arg::from(self.l10n.bytes(row.saved_bytes));
            self.t_args(key, &[("percent", percent), ("saved", saved)])
        };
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
            RowState::Done(FileStatus::Exported)
                if list == Worklist::Convert && row.saved_bytes == 0 =>
            {
                (self.t("convert-status-done"), theme.success)
            }
            RowState::Done(FileStatus::Optimized | FileStatus::Exported) => {
                (saved("status-optimized"), theme.success)
            }
            RowState::Done(FileStatus::WouldOptimize | FileStatus::WouldExport) => {
                (saved("status-would-optimize"), theme.success)
            }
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
        let preview_window = std::mem::take(&mut self.preview_window);
        self.close_preview(window, cx);
        self.preview_window = if preview_window == PreviewWindow::Unchanged
            && self.settings.preview_maximize
            && title_bar::maximize_window(window)
        {
            PreviewWindow::Maximizing
        } else {
            preview_window
        };
        window.focus(&self.preview_focus, cx);
        let heif_layout = self.l10n.t("reason-unsupported-operation");
        let codec_unavailable = self.l10n.t("reason-codec-unavailable");
        let icon_unshown = self.l10n.t("preview-icon-no-picture");
        let task = cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    preview::load_pair(
                        &source,
                        &output,
                        &heif_layout,
                        &codec_unavailable,
                        &icon_unshown,
                    )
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
        let from_formats = self.format_comparison.preview_target().is_some();
        self.clear_format_preview();
        if let Some(p) = self.preview.take()
            && let PreviewContent::Ready { before, after } = p.content
        {
            before.release(window);
            after.release(window);
        }
        self.preview_window = match self.preview_window {
            PreviewWindow::Maximizing | PreviewWindow::Maximized if window.is_maximized() => {
                title_bar::restore_window(window);
                PreviewWindow::Restoring
            }
            PreviewWindow::Maximizing => PreviewWindow::RestoreAfterMaximize,
            PreviewWindow::Maximized => PreviewWindow::Unchanged,
            state => state,
        };
        if from_formats {
            window.focus(&self.focus_handle, cx);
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
            .id("comparison-preview")
            .role(Role::Group)
            .aria_label(p.name.clone())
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
                    .children(self.render_use_compared_format(cx))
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
        let (id, key, name, format, status, color, bytes) = if let Some(row) = row {
            let (status, color) = self.row_status(row, list, cx);
            let id = ElementId::from(format!("row-{}-{}", row.key.0, row.key.1));
            let format = format_label(row.format, row.output_format);
            let key = Some(queue_tools::RowKey::Row(row.key));
            let bytes = Some(row.original_bytes).filter(|n| *n > 0);
            (id, key, row.name.clone(), format, status, color, bytes)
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
                path.and_then(|path| self.sizes.get(path).copied().flatten()),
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
        let narrow = self.narrow_list;
        let (size_width, status_width) = column_widths(narrow);
        let mut badges = Vec::new();
        if narrow && !format.is_empty() {
            badges.push(format.to_string());
        }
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
        // The line under the name shortens when it does not fit, so the row
        // tooltip repeats it. It already describes the compression.
        if !badges.is_empty() {
            tip = format!("{tip}\n{}", badges.join(" · "));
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
                    .min_w(rems(NAME_COLUMN_MIN_REMS))
                    .child(div().truncate().child(name.clone()))
                    .when(!badges.is_empty(), |file| {
                        file.child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(badges.join(" · ")),
                        )
                    }),
            )
            .when(!narrow, |el| {
                el.child(
                    div()
                        .w(rems(FORMAT_COLUMN_REMS))
                        .flex_shrink_0()
                        .truncate()
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(format),
                )
            })
            .child(
                v_flex()
                    .w(rems(size_width))
                    .text_right()
                    .when_some(bytes, |sizes, n| {
                        sizes.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(self.l10n.bytes(n)),
                        )
                    })
                    .when_some(
                        row.and_then(|r| Some((r, r.output_bytes?))),
                        |sizes, (r, n)| {
                            sizes.child(
                                div()
                                    .when(row_growth(r).is_some(), |size| {
                                        size.text_color(theme.warning)
                                    })
                                    .child(self.l10n.bytes(n)),
                            )
                        },
                    ),
            )
            .child(
                v_flex()
                    .w(rems(status_width))
                    .min_w_0()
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
            .map(|el| {
                let button = preview.map(|r| {
                    let key = r.key;
                    let label =
                        self.t_args("preview-open-row", &[("name", Arg::from(name.clone()))]);
                    Button::new(ElementId::from(format!("preview-{}-{}", key.0, key.1)))
                        .small()
                        .ghost()
                        .icon(IconName::Eye)
                        .tooltip(label.clone())
                        .accessibility_label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_preview(list, key, window, cx)
                        }))
                });
                if narrow {
                    el.children(button)
                } else {
                    el.child(
                        div()
                            .w(rems(PREVIEW_SLOT_REMS))
                            .flex_shrink_0()
                            .children(button),
                    )
                }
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

    fn render_queue(
        &self,
        list: Worklist,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
        let header_row =
            h_flex()
                .px_4()
                .py_3()
                .gap_2()
                .when(tight, |el| el.px_3().py_1p5().gap_1p5())
                .flex_wrap()
                .flex_shrink_0()
                .justify_between()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(
                    self.t_args(title, &[("count", Arg::from(files.len() + pending.len()))]),
                ))
                .child(self.import_actions(list, tight, cx));
        let toolbar_row = match list {
            Worklist::Queue => self.render_queue_toolbar(tight, cx).into_any_element(),
            Worklist::Convert => h_flex()
                .px_4()
                .pb_2()
                .when(tight, |el| el.px_3().pb_1p5().flex_wrap())
                .flex_shrink_0()
                .child(self.render_sort_buttons(Worklist::Convert, cx))
                .into_any_element(),
        };
        let top_controls = if tight {
            v_flex()
                .id(match list {
                    Worklist::Queue => "queue-controls-scroll",
                    Worklist::Convert => "convert-controls-scroll",
                })
                .flex_shrink_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(header_row)
                .child(toolbar_row)
                .into_any_element()
        } else {
            v_flex()
                .flex_shrink_0()
                .child(header_row)
                .child(toolbar_row)
                .into_any_element()
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(top_controls)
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
                // would scroll away with the rows. At high UI scale keep room
                // for at least two full rows (3 rem each).
                el.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(rems(if tight { 6.5 } else { 0. }))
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
            .child(self.render_footer(list, tight, cx))
    }

    /// Notices are transient: each one is dismissed after a while, unless a
    /// newer one replaced it first. That work stopped unexpectedly stays, for
    /// a user who was elsewhere.
    fn schedule_notice_dismiss(&mut self, cx: &mut Context<Self>) {
        if self.notice == self.notice_shown {
            return;
        }
        self.notice_shown = self.notice.clone();
        let stays = ["notice-batch-crashed", "notice-watch-crashed"].map(|key| self.t(key));
        let passing = self.notice.clone().filter(|shown| !stays.contains(shown));
        self._notice_timer = passing.map(|shown| {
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

    fn render_footer(&self, list: Worklist, tight: bool, cx: &Context<Self>) -> impl IntoElement {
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
            .when(tight, |el| el.p_2().gap_1p5().flex_wrap())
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

    fn render_history(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                let offset = page.entries.len();
                let row = crate::rows::row_height(rems(1.375), window);
                let zone = jiff::tz::TimeZone::system();
                let list = uniform_list(
                    "history-entries",
                    offset,
                    cx.processor(move |this, range: Range<usize>, _, cx| {
                        let Some(Ok(page)) = &this.history_page else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|i| Some((i, page.entries.get(i)?)))
                            .map(|(i, e)| this.render_history_entry(i, e, &zone, row, cx))
                            .collect()
                    }),
                );
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .when(offset > 0, |list| {
                        list.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(self.t("settings-history-recent")),
                        )
                    })
                    .child(self.history_rows.render(list, row, cx.entity_id()))
                    .when((offset as u64) < page.total, |list| {
                        list.child(
                            h_flex().child(
                                Button::new("history-load-more")
                                    .small()
                                    .label(self.t("action-history-load-more"))
                                    .disabled(self.history_page_task.is_some())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.history_page_task.is_none() {
                                            this.load_history_page(offset, Duration::ZERO, cx);
                                        }
                                    })),
                            ),
                        )
                    })
            });
        v_flex()
            .flex_1()
            .min_h_0()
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
                            .icon(Symbol::Trash)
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
                    .child(self.render_history_filters(cx))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(page_status),
                    )
            }))
            .children(recent_list)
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
        self.narrow_list = window.viewport_size().width < rem * NARROW_LIST_WINDOW_REMS;
        self.measure_pending(cx);
        self.refresh_view();
        let theme = cx.theme();
        let (bg, fg) = (theme.background, theme.foreground);
        let root = v_flex()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &AddFiles, _, cx| {
                if this.editor.is_none() && !this.format_comparison.visible() {
                    this.prompt_add(false, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &AddFolder, _, cx| {
                if this.editor.is_none() && !this.format_comparison.visible() {
                    this.prompt_add(true, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &PasteFiles, _, cx| this.paste_files(cx)))
            .on_action(cx.listener(|this, _: &Optimize, window, cx| {
                if this.format_comparison.visible() {
                    return;
                }
                if this.editor.is_some() {
                    this.save_editor(window, cx)
                } else if this.page == Page::Convert {
                    if this.active_preview().is_none() {
                        this.request(watched::Request::Convert, cx)
                    }
                } else if !this.settings.replace_originals
                    || (this.page == Page::Queue && this.active_preview().is_none())
                {
                    this.request_optimize(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| this.toggle_settings(cx)))
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.request_quit(window, cx)))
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
                if let Some(list) = this.keyboard_list() {
                    this.select_all_visible(list, cx)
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
            .on_action(cx.listener(|this, _: &InspectSelected, _, cx| {
                if !this.format_comparison.visible() {
                    this.inspect(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CompareSelectedFormats, window, cx| {
                this.compare_selected_formats(window, cx);
            }))
            .on_action(cx.listener(|this, _: &RemoveSelected, _, cx| this.ask_remove(cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| {
                if !this.confirm_remove(cx) && !this.confirm_remove_folder(cx) {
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
        if let Some(path) = self.watched.removing() {
            root = root.child(self.render_remove_folder(path, cx));
        }
        if self.history_restore.has_question() {
            root = root.child(self.render_history_restore_dialog(cx));
        }
        if self.close_dialog {
            root = root.child(self.render_close_dialog(cx));
        }
        #[cfg(windows)]
        {
            root = root.children(self.render_stop_question(cx));
        }
        if let Some(change) = self.settings_restore_pending {
            root = root.child(self.render_restore_section_dialog(change, cx));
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
            return root.child(panel.child(self.render_history(window, cx)));
        }
        let compact = window.viewport_size().height < window.rem_size() * 43.;
        let tight = window.viewport_size().height < window.rem_size() * 35.;
        if self.page == Page::Settings {
            return root.child(self.render_settings_page(compact, window, cx));
        }
        if let Some(p) = self.active_preview() {
            return root.child(panel.child(self.render_preview(p, cx)));
        }
        if self.format_comparison.visible() {
            return root.child(panel.child(self.render_format_comparison(window, cx)));
        }
        if self.page == Page::Convert {
            return root.child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(
                        panel
                            .min_w_0()
                            .when(tight, |el| el.p_2().gap_2())
                            .child(self.render_drop_zone(compact, tight, cx)),
                    )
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
                    .when(tight, |el| el.p_2().gap_2())
                    .when(self.queue.summary.processed > 0, |el| {
                        el.child(self.render_summary(tight, cx))
                    })
                    .child(self.render_drop_zone(compact, tight, cx)),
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
        assert_eq!(key_bindings().len(), 36);
    }
}
