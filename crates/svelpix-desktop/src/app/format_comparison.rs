//! Read-only format trials and the handoff to the Convert list. Results stay
//! until the comparison closes, so each profile converts a format only once.
//! Formats are converted at the same time, up to the workers of a batch.
//! A thumbnail of the original shows which image the results belong to.

use super::*;
use std::cmp::Ordering as Sorted;
use std::sync::atomic::AtomicBool;

use gpui_kit::base::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{RenderImage, Role, Styled, Task};

use svelpix_core::ExportFormat;
use svelpix_core::export::Exported;
use svelpix_core::optimize::CheckStatus;
use svelpix_runtime::compare_formats::{ComparisonSource, TARGETS, same_conversion};
use svelpix_runtime::request::ProfileChoice;

// Keep compressed copies only. Uncached results are converted again on demand.
const COPY_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// A copy this much larger than the original, or more, is tinted as much larger.
const MUCH_LARGER_PERCENT: u64 = 25;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Column {
    Format,
    Size,
    Savings,
    Score,
}

impl Column {
    const ALL: [Self; 4] = [Self::Format, Self::Size, Self::Savings, Self::Score];

    fn key(self) -> &'static str {
        match self {
            Self::Format => "queue-col-format",
            Self::Size => "compare-column-size",
            Self::Savings => "queue-sort-savings",
            Self::Score => "compare-column-score",
        }
    }

    /// The same widths for the header and the rows.
    fn style<E: Styled>(self, cell: E) -> E {
        let cell = cell.flex().flex_col().min_w_0().px_2();
        match self {
            Self::Format => cell.w(rems(9.)).items_start(),
            Self::Size => cell.w(rems(7.5)).items_end().text_right(),
            Self::Savings => cell.w(rems(10.5)).items_end().text_right(),
            Self::Score => cell.w(rems(10.)).items_end().text_right(),
        }
    }
}

/// The column the results are sorted by, the target size at first, smallest on
/// top.
#[derive(Clone, Copy)]
struct Order {
    column: Column,
    reversed: bool,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            column: Column::Size,
            reversed: true,
        }
    }
}

impl Order {
    /// As in the file lists: names run A–Z, numbers largest first.
    fn ascending(self) -> bool {
        (self.column == Column::Format) != self.reversed
    }

    fn click(self, column: Column) -> Self {
        Self {
            column,
            reversed: self.column == column && !self.reversed,
        }
    }

    /// Rows without a value come last either way; ties run by format name.
    fn compare(self, a: &SortKey, b: &SortKey) -> Sorted {
        let directed = |order: Sorted| {
            if self.ascending() {
                order
            } else {
                order.reverse()
            }
        };
        let values = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => directed(a.total_cmp(&b)),
            (a, b) => b.is_some().cmp(&a.is_some()),
        };
        let size = |key: &SortKey| key.size.map(|size| size as f64);
        let names = a.name.cmp(&b.name);
        match self.column {
            Column::Format => directed(names),
            Column::Size => values(size(a), size(b)).then(names),
            // The smaller the copy, the more it saves.
            Column::Savings => values(size(a).map(|n| -n), size(b).map(|n| -n)).then(names),
            Column::Score => values(a.score, b.score).then(names),
        }
    }
}

/// What a row is sorted by.
struct SortKey {
    /// The format name in lower case.
    name: String,
    size: Option<u64>,
    /// Infinite for exact pixels.
    score: Option<f64>,
}

/// The colour of a row, from the size of its copy against the original.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tint {
    MuchLarger,
    Larger,
    Smaller,
    Smallest,
}

/// `smallest` is the size of the smallest copy, once every format is done.
fn tint(size: u64, original: u64, smallest: Option<u64>) -> Option<Tint> {
    let limit = u128::from(original) * u128::from(100 + MUCH_LARGER_PERCENT);
    match size.cmp(&original) {
        Sorted::Greater if u128::from(size) * 100 >= limit => Some(Tint::MuchLarger),
        Sorted::Greater => Some(Tint::Larger),
        Sorted::Less if smallest == Some(size) => Some(Tint::Smallest),
        Sorted::Less => Some(Tint::Smaller),
        Sorted::Equal => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Work {
    Read,
    Trial(ExportFormat, Profile),
    Preview,
}

struct Job {
    work: Work,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Session {
    view: Option<Results>,
    jobs: Vec<Job>,
}

impl Session {
    pub(super) fn visible(&self) -> bool {
        self.view.is_some()
    }

    pub(super) fn busy(&self) -> bool {
        self.visible() || !self.jobs.is_empty()
    }

    /// Whether something that was not cancelled is still being compared.
    #[cfg(windows)]
    pub(super) fn working(&self) -> bool {
        let wanted = |job: &Job| !job.cancel.load(Ordering::Relaxed);
        self.jobs.iter().any(wanted)
    }

    pub(super) fn preview_target(&self) -> Option<ExportFormat> {
        self.view.as_ref()?.selected
    }

    fn begin(&mut self, work: Work) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.push(Job {
            work,
            cancel: cancel.clone(),
        });
        cancel
    }

    fn cancel(&self, unwanted: impl Fn(Work) -> bool) {
        for job in self.jobs.iter().filter(|job| unwanted(job.work)) {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Returns the picture, whose texture the window still holds.
    fn close(&mut self) -> Option<Arc<RenderImage>> {
        self.cancel(|_| true);
        match self.view.take()?.picture {
            Picture::Ready(image) => Some(image),
            _ => None,
        }
    }

    /// The next trial, while fewer than `limit` jobs compare.
    fn begin_trial(
        &mut self,
        limit: usize,
    ) -> Option<(Arc<ComparisonSource>, ExportFormat, Profile)> {
        let comparing = self.jobs.iter().filter(|job| job.work != Work::Preview);
        if comparing.count() >= limit {
            return None;
        }
        self.view.as_mut()?.begin_next()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel(|_| true);
    }
}

struct Results {
    path: PathBuf,
    name: String,
    /// The profile shown, and its values.
    choice: ProfileChoice,
    profile: Profile,
    /// Until the original is read.
    settings: Option<Settings>,
    source: Option<Arc<ComparisonSource>>,
    /// Every trial so far, also of the other profiles.
    trials: Vec<Trial>,
    remaining_cache: usize,
    error: Option<ReasonCode>,
    selected: Option<ExportFormat>,
    picture: Picture,
    order: Order,
}

/// The original as shown above the results.
enum Picture {
    /// Dropped with the view, so a late picture cannot reach another one.
    Loading {
        _task: Option<Task<()>>,
    },
    Ready(Arc<RenderImage>),
    Failed,
}

struct Trial {
    format: ExportFormat,
    profile: Profile,
    outcome: Outcome,
}

impl Results {
    fn new(path: PathBuf, choice: ProfileChoice, profile: Profile, settings: Settings) -> Self {
        Self {
            name: display_name(&path),
            path,
            choice,
            profile,
            settings: Some(settings),
            source: None,
            trials: Vec::new(),
            remaining_cache: COPY_CACHE_BYTES,
            error: None,
            selected: None,
            picture: Picture::Loading { _task: None },
            order: Order::default(),
        }
    }

    /// The formats to compare, once the original is read.
    fn formats(&self) -> impl Iterator<Item = ExportFormat> + use<> {
        let original = self.source.as_ref().map(|source| source.format());
        TARGETS
            .into_iter()
            .filter(move |target| original.is_some_and(|format| target.image_format() != format))
    }

    /// The outcome with the shown profile; `None` while it is queued.
    fn outcome(&self, format: ExportFormat) -> Option<&Outcome> {
        self.trials
            .iter()
            .find(|trial| {
                let exact =
                    matches!(&trial.outcome, Outcome::Accepted(copy) if copy.score.is_none());
                trial.format == format
                    && (trial.profile == self.profile
                        || same_conversion(format, trial.profile, self.profile, exact))
            })
            .map(|trial| &trial.outcome)
    }

    fn accepted(&self, format: ExportFormat) -> Option<&Accepted> {
        match self.outcome(format)? {
            Outcome::Accepted(copy) => Some(copy),
            _ => None,
        }
    }

    /// The next trial the shown profile needs, now marked as running.
    fn begin_next(&mut self) -> Option<(Arc<ComparisonSource>, ExportFormat, Profile)> {
        let source = self.source.clone()?;
        let format = self.formats().find(|f| self.outcome(*f).is_none())?;
        self.trials.push(Trial {
            format,
            profile: self.profile,
            outcome: Outcome::Running,
        });
        Some((source, format, self.profile))
    }

    /// Whether a running trial is for the shown profile.
    fn needs(&self, format: ExportFormat, profile: Profile) -> bool {
        profile == self.profile || same_conversion(format, profile, self.profile, false)
    }

    /// The size of the smallest copy, once every format has its result.
    fn smallest(&self) -> Option<u64> {
        let mut smallest = None;
        for format in self.formats() {
            match self.outcome(format)? {
                Outcome::Running => return None,
                Outcome::Rejected(_) => {}
                Outcome::Accepted(copy) => {
                    smallest = Some(smallest.map_or(copy.size, |size: u64| size.min(copy.size)));
                }
            }
        }
        smallest
    }

    fn sort_key(&self, format: ExportFormat, name: &str) -> SortKey {
        let copy = self.accepted(format);
        SortKey {
            name: name.to_lowercase(),
            size: copy.map(|copy| copy.size),
            score: copy.map(|copy| copy.score.unwrap_or(f64::INFINITY)),
        }
    }

    fn set(&mut self, format: ExportFormat, profile: Profile, outcome: Outcome) {
        self.forget(format, profile);
        self.trials.push(Trial {
            format,
            profile,
            outcome,
        });
    }

    /// Queue a cancelled trial again.
    fn forget(&mut self, format: ExportFormat, profile: Profile) {
        self.trials
            .retain(|trial| trial.format != format || trial.profile != profile);
    }
}

enum Outcome {
    Running,
    Rejected(ReasonCode),
    Accepted(Accepted),
}

struct Accepted {
    size: u64,
    score: Option<f64>,
    heic_colour_warning: bool,
    bytes: Option<Arc<Vec<u8>>>,
}

impl Accepted {
    fn new(copy: &Exported) -> Self {
        let exact =
            copy.validation.checks.iter().any(|check| {
                check.id == "decoded_pixels_exact" && check.status == CheckStatus::Passed
            });
        Self {
            size: copy.output_bytes,
            score: (!exact).then_some(copy.score),
            heic_colour_warning: cfg!(windows)
                && copy.format == Some(ExportFormat::Heic)
                && svelpix_codecs::lossless::heif::Heif::parse(&copy.bytes, false)
                    .and_then(|image| image.has_unspecified_colour_matrix())
                    .unwrap_or(false),
            bytes: None,
        }
    }
}

impl SvelpixApp {
    pub(super) fn can_compare_formats(&self) -> bool {
        !self.closing
            && !self.close_dialog
            && self.editor.is_none()
            && !self.updates.installing()
            && !self.format_comparison.busy()
            && self.can_request()
    }

    pub(super) fn open_format_comparison(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_compare_formats() {
            return;
        }
        self.close_preview(window, cx);
        self.format_comparison.view = Some(Results::new(
            path,
            self.convert_profile_choice(),
            self.settings.convert_profile(),
            self.settings.clone(),
        ));
        self.watched.finish_current_batch();
        window.focus(&self.focus_handle, cx);
        self.load_compared_picture(cx);
        self.start_format_comparison(cx);
        cx.notify();
    }

    /// Decode the thumbnail apart from the trials, which may have to wait.
    fn load_compared_picture(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &mut self.format_comparison.view else {
            return;
        };
        let path = view.path.clone();
        let heif_layout = self.l10n.t("reason-unsupported-operation");
        let codec_unavailable = self.l10n.t("reason-codec-unavailable");
        let icon_unshown = self.l10n.t("preview-icon-no-picture");
        let decoded = cx.background_executor().spawn(async move {
            preview::thumbnail(&path, &heif_layout, &codec_unavailable, &icon_unshown)
        });
        let task = cx.spawn(async move |this, cx| {
            let decoded = decoded.await;
            let _ = this.update(cx, |this, cx| {
                let Some(view) = &mut this.format_comparison.view else {
                    return;
                };
                view.picture = match decoded {
                    Ok(image) => Picture::Ready(image),
                    Err(error) => {
                        log::debug!("compared picture: {error}");
                        Picture::Failed
                    }
                };
                cx.notify();
            });
        });
        view.picture = Picture::Loading { _task: Some(task) };
    }

    /// Show the results of another profile and convert what it lacks. The
    /// Convert settings change only when a format is chosen.
    fn compare_with_profile(&mut self, choice: ProfileChoice, cx: &mut Context<Self>) {
        let Some(profile) = self.settings.resolve_profile(&choice) else {
            return;
        };
        let Some(view) = &mut self.format_comparison.view else {
            return;
        };
        view.choice = choice;
        view.profile = profile;
        // Trials of the new profile start as these stop.
        if let Some(view) = &self.format_comparison.view {
            self.format_comparison.cancel(
                |work| matches!(work, Work::Trial(format, profile) if !view.needs(format, profile)),
            );
        }
        self.start_format_comparison(cx);
        cx.notify();
    }

    /// Read the original, then keep as many conversions running as a batch
    /// has workers.
    pub(super) fn start_format_comparison(&mut self, cx: &mut Context<Self>) {
        if self.closing || self.close_dialog || self.running.is_some() || self.watched.running() {
            return;
        }
        let Some(view) = &mut self.format_comparison.view else {
            return;
        };
        if let Some(settings) = view.settings.take() {
            let path = view.path.clone();
            self.read_compared_source(path, settings, cx);
            return;
        }
        let limit = self
            .settings
            .resource_mode
            .workers(self.settings.max_workers);
        while let Some((source, format, profile)) = self.format_comparison.begin_trial(limit) {
            self.convert_for_comparison(source, format, profile, cx);
        }
    }

    fn read_compared_source(&mut self, path: PathBuf, settings: Settings, cx: &mut Context<Self>) {
        let cancel = self.format_comparison.begin(Work::Read);
        cx.spawn(async move |this, cx| {
            let stop = cancel.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move { ComparisonSource::read(&path, settings, &stop) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = &mut this.format_comparison.view {
                    match loaded {
                        Ok(source) => view.source = Some(Arc::new(source)),
                        Err(reason) => view.error = Some(reason),
                    }
                }
                this.format_job_finished(&cancel, cx);
            });
        })
        .detach();
    }

    fn convert_for_comparison(
        &mut self,
        source: Arc<ComparisonSource>,
        format: ExportFormat,
        profile: Profile,
        cx: &mut Context<Self>,
    ) {
        let cancel = self.format_comparison.begin(Work::Trial(format, profile));
        cx.spawn(async move |this, cx| {
            let stop = cancel.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    source
                        .convert(format, profile, &stop)
                        .map(|copy| (Accepted::new(&copy), copy.bytes))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = &mut this.format_comparison.view {
                    match result {
                        Ok((mut accepted, bytes)) => {
                            if bytes.capacity() <= view.remaining_cache {
                                view.remaining_cache -= bytes.capacity();
                                accepted.bytes = Some(Arc::new(bytes));
                            }
                            view.set(format, profile, Outcome::Accepted(accepted));
                        }
                        Err(ReasonCode::Cancelled) => view.forget(format, profile),
                        Err(reason) => view.set(format, profile, Outcome::Rejected(reason)),
                    }
                }
                this.format_job_finished(&cancel, cx);
            });
        })
        .detach();
    }

    /// Whether an open preview still has to be loaded.
    fn format_preview_waits(&self) -> bool {
        let loading = |p: &PreviewState| matches!(p.content, PreviewContent::Loading);
        let previewing = |job: &Job| job.work == Work::Preview;
        self.preview.as_ref().is_some_and(loading)
            && !self.format_comparison.jobs.iter().any(previewing)
    }

    fn format_job_finished(&mut self, cancel: &Arc<AtomicBool>, cx: &mut Context<Self>) {
        let session = &mut self.format_comparison;
        session.jobs.retain(|job| !Arc::ptr_eq(&job.cancel, cancel));
        if session.visible() {
            self.start_format_preview(cx);
            self.start_format_comparison(cx);
        } else if !session.busy() {
            self.resume_waiting_work(false, cx);
        }
        cx.notify();
    }

    pub(super) fn close_format_comparison(
        &mut self,
        window: &mut Window,
        resume: bool,
        cx: &mut Context<Self>,
    ) {
        if self.format_comparison.preview_target().is_some() {
            self.close_preview(window, cx);
        }
        if let Some(picture) = self.format_comparison.close() {
            cx.drop_image(picture, Some(window));
        }
        if resume {
            window.focus(&self.focus_handle, cx);
            self.resume_waiting_work(false, cx);
        }
        cx.notify();
    }

    pub(super) fn clear_format_preview(&mut self) {
        if let Some(view) = &mut self.format_comparison.view {
            view.selected = None;
            self.format_comparison.cancel(|work| work == Work::Preview);
        }
    }

    fn open_format_preview(
        &mut self,
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &mut self.format_comparison.view else {
            return;
        };
        let Some((source, accepted)) = view.source.as_ref().zip(view.accepted(format)) else {
            return;
        };
        self.preview = Some(PreviewState {
            list: Worklist::Convert,
            key: (0, 0),
            name: self.l10n.t_args(
                "compare-preview-title",
                &[
                    ("name", Arg::from(view.name.clone())),
                    (
                        "format",
                        Arg::from(self.l10n.t(&format!("settings-format-{}", format.id()))),
                    ),
                ],
            ),
            original_bytes: source.bytes().len() as u64,
            output_bytes: accepted.size,
            view: comparison::View::default(),
            content: PreviewContent::Loading,
            _task: None,
        });
        view.selected = Some(format);
        window.focus(&self.preview_focus, cx);
        self.start_format_preview(cx);
        cx.notify();
    }

    fn start_format_preview(&mut self, cx: &mut Context<Self>) {
        if !self.format_preview_waits() {
            return;
        }
        let Some(view) = &self.format_comparison.view else {
            return;
        };
        let Some((format, source)) = view.selected.zip(view.source.clone()) else {
            return;
        };
        let Some(accepted) = view.accepted(format) else {
            return;
        };
        let cached = accepted.bytes.clone();
        let profile = view.profile;
        let cancel = self.format_comparison.begin(Work::Preview);
        let heif_layout = self.l10n.t("reason-unsupported-operation");
        let codec_unavailable = self.l10n.t("reason-codec-unavailable");
        let icon_unshown = self.l10n.t("preview-icon-no-picture");
        cx.spawn(async move |this, cx| {
            let stop = cancel.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let regenerated = if cached.is_none() {
                        Some(source.convert(format, profile, &stop)?)
                    } else {
                        None
                    };
                    let bytes = cached
                        .as_deref()
                        .map(Vec::as_slice)
                        .or_else(|| regenerated.as_ref().map(|copy| copy.bytes.as_slice()))
                        .ok_or(ReasonCode::ReadFailed)?;
                    let decode = |bytes| {
                        preview::load_bytes(
                            bytes,
                            &heif_layout,
                            &codec_unavailable,
                            &icon_unshown,
                            &stop,
                        )
                    };
                    let pair = decode(source.bytes())
                        .and_then(|before| decode(bytes).map(|after| (before, after)));
                    Ok((regenerated.as_ref().map(Accepted::new), pair))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !cancel.load(Ordering::Relaxed)
                    && let Some(view) = &mut this.format_comparison.view
                    && let Some(preview) = &mut this.preview
                {
                    preview.content = match loaded {
                        Ok((accepted, pair)) => {
                            if let Some(accepted) = accepted {
                                preview.output_bytes = accepted.size;
                                view.set(format, profile, Outcome::Accepted(accepted));
                            }
                            match pair {
                                Ok((before, after)) => PreviewContent::Ready { before, after },
                                Err(error) => {
                                    log::debug!("format preview: {error}");
                                    PreviewContent::Failed(
                                        this.l10n.t("compare-preview-unavailable").into(),
                                    )
                                }
                            }
                        }
                        Err(reason) => {
                            view.set(format, profile, Outcome::Rejected(reason));
                            PreviewContent::Failed(this.l10n.t(&reason.l10n_key()).into())
                        }
                    };
                }
                this.format_job_finished(&cancel, cx);
            });
        })
        .detach();
    }

    /// Set Convert to this format and the profile shown, and add the image.
    fn use_compared_format(
        &mut self,
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &self.format_comparison.view else {
            return;
        };
        if view.accepted(format).is_none() {
            return;
        }
        let (path, choice) = (view.path.clone(), view.choice.clone());
        self.close_format_comparison(window, true, cx);
        self.settings.convert.format = format;
        convert::select_profile(&mut self.settings.convert, choice);
        if self.settings.convert_profile() == Profile::Lossless && !format.supports_lossless() {
            self.settings.convert.profile = Profile::MaximumQuality;
        }
        self.save();
        self.navigate(Page::Convert, cx);
        self.add_to_list(Worklist::Convert, vec![path], cx);
    }

    pub(super) fn render_use_compared_format(&self, cx: &Context<Self>) -> Option<Button> {
        let view = self.format_comparison.view.as_ref()?;
        let format = view.selected?;
        let accepted = view.accepted(format)?;
        let ready = self
            .preview
            .as_ref()
            .is_some_and(|p| !matches!(p.content, PreviewContent::Loading));
        Some(
            Button::new("compare-use-format")
                .small()
                .primary()
                .label(self.t("compare-use-format"))
                .disabled(accepted.bytes.is_none() && !ready)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.use_compared_format(format, window, cx);
                })),
        )
    }

    pub(super) fn render_format_comparison(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let Some(view) = &self.format_comparison.view else {
            return div();
        };
        let theme = cx.theme();
        let render_label = |key| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(self.t(key))
        };
        let info = view
            .error
            .map(|reason| self.t(&reason.l10n_key()))
            .or_else(|| {
                view.source.is_none().then(|| {
                    self.t(if view.settings.is_some() {
                        "compare-waiting"
                    } else {
                        "compare-reading"
                    })
                })
            });
        let table = self.render_compared_table(view, cx);
        // The picture grows with the window and never crowds out the results.
        let picture_height = (window.viewport_size().height * 0.22)
            .max(window.rem_size() * 6.)
            .min(window.rem_size() * 16.);
        let picture_label =
            self.t_args("compare-picture", &[("name", Arg::from(view.name.clone()))]);
        let picture = div()
            .id("compare-picture")
            .role(Role::Image)
            .aria_label(picture_label)
            .flex_shrink_0()
            .w(picture_height * 1.5)
            .h(picture_height)
            .p_1()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_center()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .map(|el| match &view.picture {
                Picture::Loading { .. } => el
                    .text_color(theme.muted_foreground)
                    .child(self.t("preview-loading")),
                Picture::Failed => el
                    .text_color(theme.muted_foreground)
                    .child(self.t("compare-preview-unavailable")),
                // The viewer's surround, so transparency looks the same.
                Picture::Ready(image) => el.bg(rgb(PREVIEW_SURROUND)).child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::ScaleDown),
                ),
            });
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(picture)
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_2()
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .id("compare-heading")
                                            .role(Role::Heading)
                                            .aria_label(self.t("compare-formats"))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(self.t("compare-formats")),
                                    )
                                    .child(div().truncate().text_sm().child(view.name.clone())),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_3()
                                    .child(render_label("compare-profile"))
                                    .child(div().w(rems(18.)).max_w_full().child(
                                        self.profile_picker(
                                            "compare-profile",
                                            view.choice.clone(),
                                            self.conversion_profiles(true),
                                            Self::compare_with_profile,
                                            cx,
                                        ),
                                    )),
                            ),
                    )
                    .child(
                        Button::new("close-format-comparison")
                            .small()
                            .outline()
                            .label(self.t("compare-close"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_format_comparison(window, true, cx)
                            })),
                    ),
            )
            .when_some(info, |el, info| {
                el.child(
                    div()
                        .id("compare-status")
                        .role(Role::Status)
                        .aria_label(info.clone())
                        .text_sm()
                        .child(info),
                )
            })
            .child(table)
    }

    /// The results as a table: the original first, then a row per format.
    fn render_compared_table(&self, view: &Results, cx: &Context<Self>) -> Table {
        let theme = cx.theme();
        let header = Column::ALL.into_iter().enumerate().fold(
            TableRow::new("compare-columns", 1)
                .flex()
                .items_center()
                .py_1()
                .border_b_1()
                .border_color(theme.border),
            |row, (index, column)| {
                let title = self.t(column.key());
                let active = view.order.column == column;
                let ascending = view.order.ascending();
                let name = if active {
                    self.t_args(
                        "compare-sorted",
                        &[
                            ("label", Arg::from(title.to_string())),
                            (
                                "direction",
                                Arg::from(if ascending { "ascending" } else { "descending" }),
                            ),
                        ],
                    )
                } else {
                    title.clone()
                };
                let button = Button::new(column.key())
                    .ghost()
                    .xsmall()
                    .compact()
                    .label(title)
                    .accessibility_label(name)
                    .when(active, |button| {
                        button.child(
                            Icon::new(if ascending {
                                IconName::SortAscending
                            } else {
                                IconName::SortDescending
                            })
                            .xsmall(),
                        )
                    })
                    .text_color(if active {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(view) = &mut this.format_comparison.view {
                            view.order = view.order.click(column);
                            cx.notify();
                        }
                    }));
                let head = TableHead::new(("compare-head", index), index + 1);
                row.child(column.style(head).child(button))
            },
        );
        let mut formats: Vec<_> = view
            .formats()
            .map(|format| {
                let key = view.sort_key(format, &self.format_name(format));
                (key, format)
            })
            .collect();
        formats.sort_by(|a, b| view.order.compare(&a.0, &b.0));
        let smallest = view.smallest();
        let original = view.source.as_ref().map(|source| {
            let size = self.l10n.bytes(source.bytes().len() as u64);
            self.render_original_row(source, size, cx)
        });
        let first = 2 + usize::from(original.is_some());
        let body = TableBody::new("compare-formats-list")
            .flex()
            .flex_col()
            .children(original)
            .children(formats.into_iter().enumerate().map(|(index, (_, format))| {
                self.render_compared_row(view, format, first + index, smallest, cx)
            }));
        Table::new("compare-table")
            .accessibility_label(self.t("compare-formats"))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(TableHeader::new("compare-header").child(header))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().child(body).overflow_y_scrollbar()),
            )
    }

    /// The original stays above the sorted results.
    fn render_original_row(
        &self,
        source: &ComparisonSource,
        size: String,
        cx: &Context<Self>,
    ) -> TableRow {
        let theme = cx.theme();
        let target = TARGETS
            .iter()
            .copied()
            .find(|f| f.image_format() == source.format());
        // Formats that are no comparison target, like icons, still have a name.
        let format = target.map_or_else(
            || match source.format() {
                svelpix_core::ImageFormat::Unknown => self.t("reason-unsupported-format"),
                format => format.name().into(),
            },
            |f| self.format_name(f),
        );
        let original = self.t("compare-original");
        TableRow::new("compare-original", 2)
            .aria_label(original.clone())
            .aria_description(format!("{format}\n{size}"))
            .flex()
            .items_center()
            .min_h(rems(2.75))
            .py_1()
            .bg(theme.group_box)
            .border_b_1()
            .border_color(theme.border)
            .child(
                Column::Format
                    .style(TableCell::new("original-format", 1))
                    .child(
                        h_flex()
                            .gap_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format)
                            .when(target.is_some(), |name| {
                                let label = self.t("compare-original-format");
                                name.child(
                                    div()
                                        .id("original-format-star")
                                        .role(Role::Image)
                                        .aria_label(label.clone())
                                        .tooltip(move |window, cx| {
                                            Tooltip::new(label.clone()).build(window, cx)
                                        })
                                        .child(Icon::new(IconName::Star).small().text_color(
                                            crate::theme::original_format_gold(theme.is_dark()),
                                        )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(original),
                    ),
            )
            .child(
                Column::Size
                    .style(TableCell::new("original-size", 2))
                    .text_sm()
                    .child(size),
            )
    }

    fn render_compared_row(
        &self,
        view: &Results,
        format: ExportFormat,
        row_index: usize,
        smallest: Option<u64>,
        cx: &Context<Self>,
    ) -> TableRow {
        let theme = cx.theme();
        let label = self.format_name(format);
        let copy = view.accepted(format);
        let original = view
            .source
            .as_ref()
            .map_or(1, |source| source.bytes().len() as u64)
            .max(1);
        let tint = copy.and_then(|copy| tint(copy.size, original, smallest));
        let colour = tint.map(|tint| match tint {
            Tint::MuchLarger => theme.red,
            Tint::Larger => theme.yellow,
            Tint::Smaller => theme.green,
            Tint::Smallest => theme.blue,
        });
        // Strong enough to tell apart, faint enough to read on.
        let shade = if theme.is_dark() { 0.14 } else { 0.11 };
        let background = colour.map(|colour| colour.opacity(shade));
        let hover = colour.map_or(theme.muted.opacity(0.6), |colour| {
            colour.opacity(shade * 1.8)
        });
        let badge = (tint == Some(Tint::Smallest)).then(|| self.t("compare-smallest"));
        let row = TableRow::new(format!("compared-format-{}", format.id()), row_index)
            .aria_label(label.clone())
            .flex()
            .items_center()
            .min_h(rems(2.75))
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .when_some(background, |row, colour| row.bg(colour))
            .hover(move |style| style.bg(hover))
            .child(
                Column::Format
                    .style(TableCell::new("format", 1))
                    .child(
                        h_flex()
                            .gap_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label.clone())
                            .when_some(badge.clone(), |name, badge| {
                                name.child(
                                    div()
                                        .id(format!("smallest-copy-prize-{}", format.id()))
                                        .role(Role::Image)
                                        .aria_label(badge.clone())
                                        .tooltip(move |window, cx| {
                                            Tooltip::new(badge.clone()).build(window, cx)
                                        })
                                        .child(
                                            Icon::new(Symbol::Trophy)
                                                .small()
                                                .text_color(theme.primary),
                                        ),
                                )
                            }),
                    )
                    .when_some(badge.clone(), |cell, badge| {
                        cell.child(
                            div()
                                .px_1()
                                .rounded_md()
                                .border_1()
                                .border_color(theme.blue)
                                .text_xs()
                                .child(badge),
                        )
                    }),
            );
        let Some(copy) = copy else {
            // No result: the message takes the rest of the row.
            let status = match view.outcome(format) {
                Some(Outcome::Rejected(reason)) => self.t(&reason.l10n_key()),
                Some(_) => self.t("compare-running"),
                None => self.t("compare-queued"),
            };
            return row.aria_description(status.clone()).child(
                TableCell::new("message", 2)
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .child(
                        div()
                            .id("format-status")
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(status),
                    ),
            );
        };
        let size = self.l10n.bytes(copy.size);
        let ratio = copy.size as f64 / original as f64 - 1.;
        let direction = match copy.size.cmp(&original) {
            Sorted::Greater => "larger",
            Sorted::Less => "smaller",
            Sorted::Equal => "same",
        };
        let change = self.t_args(
            "compare-saving",
            &[
                ("change", Arg::from(self.l10n.percent(ratio.abs()))),
                ("direction", Arg::from(direction)),
            ],
        );
        let difference = (copy.size != original).then(|| {
            let sign = if copy.size > original { '+' } else { '−' };
            format!("{sign}{}", self.l10n.bytes(copy.size.abs_diff(original)))
        });
        let score = copy.score.map_or_else(
            || self.t("compare-exact"),
            |score| self.l10n.decimal(score, 2).into(),
        );
        let below = view
            .source
            .as_ref()
            .map(|source| source.target_score(format, view.profile))
            .filter(|target| copy.score.is_some_and(|score| score < *target))
            .map(|target| {
                self.t_args(
                    "compare-below-target",
                    &[("score", Arg::from(self.l10n.decimal(target, 0)))],
                )
            });
        let colour_warning = copy
            .heic_colour_warning
            .then(|| self.t("compare-heic-colour-warning"));
        let description = [
            Some(size.as_str()),
            Some(change.as_ref()),
            difference.as_deref(),
            Some(score.as_ref()),
            below.as_deref(),
            colour_warning.as_deref(),
            badge.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
        // Darkened or lightened to stay readable on a tinted row.
        let caution = theme.warning.blend(theme.foreground.opacity(0.45));
        row.aria_description(description)
            .text_sm()
            .child(Column::Size.style(TableCell::new("size", 2)).child(size))
            .child(
                Column::Savings
                    .style(TableCell::new("savings", 3))
                    .child(change)
                    .when_some(difference, |cell, difference| {
                        cell.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(difference),
                        )
                    }),
            )
            .child(
                Column::Score
                    .style(TableCell::new("score", 4))
                    .child(score)
                    .when_some(below, |cell, below| {
                        cell.child(div().text_xs().text_color(caution).child(below))
                    })
                    .when_some(colour_warning, |cell, warning| {
                        cell.child(div().w_full().text_xs().text_color(caution).child(warning))
                    }),
            )
            .child(
                TableCell::new("actions", 5)
                    .flex()
                    .flex_1()
                    .flex_wrap()
                    .justify_end()
                    .min_w_0()
                    .gap_2()
                    .pl_2()
                    // Clear of the scrollbar.
                    .pr_4()
                    .child(
                        Button::new(format!("compare-preview-{}", format.id()))
                            .small()
                            .outline()
                            .label(self.t("compare-preview"))
                            .accessibility_label(self.t_args(
                                "compare-preview-format",
                                &[("format", Arg::from(label.to_string()))],
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_format_preview(format, window, cx)
                            })),
                    )
                    .child(
                        Button::new(format!("compare-convert-{}", format.id()))
                            .small()
                            .outline()
                            .icon(Icon::new(Symbol::ArrowRightLeft))
                            .label(self.t("nav-convert"))
                            .accessibility_label(self.t_args(
                                "compare-convert-format",
                                &[("format", Arg::from(label.to_string()))],
                            ))
                            .tooltip(self.t("compare-use-format"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.use_compared_format(format, window, cx);
                            })),
                    ),
            )
    }

    fn format_name(&self, format: ExportFormat) -> SharedString {
        self.t(&format!("settings-format-{}", format.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_a_comparison_releases_batches_only_after_its_worker_stops() {
        let mut session = Session {
            view: Some(Results::new(
                "photo.jpg".into(),
                ProfileChoice::Builtin(Profile::Balanced),
                Profile::Balanced,
                Settings::default(),
            )),
            jobs: Vec::new(),
        };
        assert!(
            session.busy(),
            "queued comparison gets its turn before arrivals"
        );
        let cancel = session.begin(Work::Trial(ExportFormat::Png, Profile::Balanced));
        session.close();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(session.busy(), "a cancelled codec can still be working");
        session.jobs.clear();
        assert!(!session.busy(), "waiting work can resume");
    }

    #[test]
    fn switching_profiles_converts_only_what_is_missing() {
        let dir = tempfile::tempdir().expect("temp directory");
        let path = dir.path().join("photo.jpg");
        std::fs::write(&path, [0xff, 0xd8, 0xff, 0xe0]).expect("write");
        let settings = Settings::default();
        let source = ComparisonSource::read(&path, settings.clone(), &AtomicBool::new(false));
        let choice = ProfileChoice::Builtin(Profile::Balanced);
        let mut view = Results::new(path, choice, Profile::Balanced, settings);
        assert!(view.begin_next().is_none(), "the original is not read yet");
        view.source = Some(Arc::new(source.expect("read")));
        let compare = |view: &mut Results| {
            let mut formats = Vec::new();
            while let Some((_, format, profile)) = view.begin_next() {
                assert_eq!(view.smallest(), None);
                let copy = Accepted {
                    size: 100 + formats.len() as u64,
                    score: (!format.always_lossless()).then_some(90.),
                    heic_colour_warning: false,
                    bytes: None,
                };
                view.set(format, profile, Outcome::Accepted(copy));
                formats.push(format);
            }
            formats
        };
        assert_eq!(compare(&mut view).len(), TARGETS.len() - 1);
        assert_eq!(view.smallest(), Some(100));

        view.profile = Profile::HighCompression;
        assert_eq!(view.smallest(), None);
        let missing = compare(&mut view);
        assert!(missing.contains(&ExportFormat::Avif));
        assert!(
            !missing.contains(&ExportFormat::Png),
            "exact for any profile"
        );
        view.profile = Profile::Balanced;
        assert!(compare(&mut view).is_empty(), "cached");

        // A trial that another profile started is stopped and queued again.
        view.profile = Profile::WebSharing;
        let (_, format, profile) = view.begin_next().expect("missing");
        assert!(view.needs(format, profile));
        view.profile = Profile::Balanced;
        assert!(!view.needs(format, profile));
        view.forget(format, profile);
        view.profile = Profile::WebSharing;
        assert!(view.outcome(format).is_none());

        // Several formats run at once, up to the limit; a preview is extra.
        let mut session = Session {
            view: Some(view),
            jobs: Vec::new(),
        };
        session.begin(Work::Preview);
        while let Some((_, format, profile)) = session.begin_trial(3) {
            session.begin(Work::Trial(format, profile));
        }
        assert_eq!(session.jobs.len(), 4);
    }

    fn sorted(order: Order) -> Vec<&'static str> {
        let rows = [
            ("webp", Some(300), Some(85.)),
            ("tiff", None, None),
            ("png", Some(900), Some(f64::INFINITY)),
            ("bmp", None, None),
            ("avif", Some(300), Some(90.)),
            ("jxl", Some(200), Some(85.)),
        ];
        let mut rows: Vec<_> = rows
            .map(|(name, size, score)| {
                let key = SortKey {
                    name: name.into(),
                    size,
                    score,
                };
                (key, name)
            })
            .into();
        rows.sort_by(|a, b| order.compare(&a.0, &b.0));
        rows.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn results_sort_by_numbers_with_missing_values_last() {
        let order = Order::default();
        assert!(order.column == Column::Size && order.ascending());
        assert_eq!(sorted(order), ["jxl", "avif", "webp", "png", "bmp", "tiff"]);
        let format = order.click(Column::Format);
        assert_eq!(
            sorted(format),
            ["avif", "bmp", "jxl", "png", "tiff", "webp"]
        );
        assert_eq!(
            sorted(format.click(Column::Format)),
            ["webp", "tiff", "png", "jxl", "bmp", "avif"]
        );
        let size = order.click(Column::Size);
        assert_eq!(sorted(size), ["png", "avif", "webp", "jxl", "bmp", "tiff"]);
        assert_eq!(sorted(size.click(Column::Size)), sorted(order));
        let savings = size.click(Column::Savings);
        assert_eq!(
            sorted(savings),
            ["jxl", "avif", "webp", "png", "bmp", "tiff"]
        );
        assert_eq!(
            sorted(savings.click(Column::Savings)),
            ["png", "avif", "webp", "jxl", "bmp", "tiff"]
        );
        let score = order.click(Column::Score);
        assert_eq!(sorted(score), ["png", "avif", "jxl", "webp", "bmp", "tiff"]);
        assert_eq!(
            sorted(score.click(Column::Score)),
            ["jxl", "webp", "avif", "png", "bmp", "tiff"]
        );
    }

    #[test]
    fn rows_are_tinted_by_size_against_the_original() {
        let smallest = Some(50);
        assert_eq!(tint(125, 100, smallest), Some(Tint::MuchLarger));
        assert_eq!(tint(124, 100, smallest), Some(Tint::Larger));
        assert_eq!(tint(101, 100, smallest), Some(Tint::Larger));
        assert_eq!(tint(100, 100, smallest), None);
        assert_eq!(tint(99, 100, smallest), Some(Tint::Smaller));
        assert_eq!(tint(50, 100, smallest), Some(Tint::Smallest));
        assert_eq!(tint(50, 100, None), Some(Tint::Smaller), "still running");
        // The smallest copy is not smaller than the original.
        assert_eq!(tint(100, 100, Some(100)), None);
        assert_eq!(tint(110, 100, Some(110)), Some(Tint::Larger));
        assert_eq!(tint(u64::MAX, u64::MAX - 1, None), Some(Tint::Larger));
    }
}
