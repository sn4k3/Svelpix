//! Read-only format trials and the handoff to the Convert list. Results stay
//! until the comparison closes, so each profile converts a format only once.
//! Formats are converted at the same time, up to the workers of a batch.

use super::*;
use std::sync::atomic::AtomicBool;

use svelpix_core::ExportFormat;
use svelpix_core::export::Exported;
use svelpix_core::optimize::CheckStatus;
use svelpix_runtime::compare_formats::{ComparisonSource, TARGETS, same_conversion};
use svelpix_runtime::request::ProfileChoice;

// Keep compressed copies only. Uncached results are converted again on demand.
const COPY_CACHE_BYTES: usize = 128 * 1024 * 1024;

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

    fn close(&mut self) {
        self.cancel(|_| true);
        self.view = None;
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

    /// The smallest copy, once every format has its result.
    fn smallest(&self) -> Option<ExportFormat> {
        let mut smallest = None;
        for format in self.formats() {
            match self.outcome(format)? {
                Outcome::Running => return None,
                Outcome::Rejected(_) => {}
                Outcome::Accepted(copy) => {
                    if smallest.is_none_or(|(_, size)| copy.size < size) {
                        smallest = Some((format, copy.size));
                    }
                }
            }
        }
        smallest.map(|(format, _)| format)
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
            bytes: None,
        }
    }
}

impl SvelpixApp {
    pub(super) fn can_compare_formats(&self) -> bool {
        !self.closing
            && !self.close_dialog
            && self.editor.is_none()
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
        self.start_format_comparison(cx);
        cx.notify();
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
                .spawn(async move { source.convert(format, profile, &stop) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = &mut this.format_comparison.view {
                    match result {
                        Ok(copy) => {
                            let mut accepted = Accepted::new(&copy);
                            if copy.bytes.capacity() <= view.remaining_cache {
                                view.remaining_cache -= copy.bytes.capacity();
                                accepted.bytes = Some(Arc::new(copy.bytes));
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
        self.format_comparison.close();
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
                    let decode =
                        |bytes| preview::load_bytes(bytes, &heif_layout, &codec_unavailable, &stop);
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

    pub(super) fn render_format_comparison(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let Some(view) = &self.format_comparison.view else {
            return div();
        };
        let theme = cx.theme();
        let smallest = view.smallest();
        let file_size = |bytes| self.l10n.bytes(bytes);
        let original = view
            .source
            .as_ref()
            .map(|source| source.bytes().len() as u64);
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
        let list = v_flex()
            .id("compare-formats-list")
            .role(Role::List)
            .aria_label(self.t("compare-formats"))
            .when_some(view.source.as_ref(), |list, source| {
                let format = TARGETS
                    .iter()
                    .find(|f| f.image_format() == source.format())
                    .map_or_else(
                        || self.t("reason-unsupported-format"),
                        |f| self.format_name(*f),
                    );
                let size = file_size(source.bytes().len() as u64);
                let original = self.t("compare-original");
                list.child(
                    h_flex()
                        .id("compare-original")
                        .role(Role::ListItem)
                        .aria_label(original)
                        .aria_description(format!("{format}\n{size}"))
                        .gap_3()
                        .px_3()
                        .py_2()
                        .flex_wrap()
                        .bg(theme.group_box)
                        .child(
                            div()
                                .w(rems(7.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format),
                        )
                        .child(render_label("compare-original"))
                        .child(size),
                )
            })
            .children(view.formats().map(|format| {
                let label = self.format_name(format);
                let status = match view.outcome(format) {
                    None => Some(self.t("compare-queued")),
                    Some(Outcome::Running) => Some(self.t("compare-running")),
                    Some(Outcome::Rejected(reason)) => Some(self.t(&reason.l10n_key())),
                    Some(Outcome::Accepted(_)) => None,
                };
                h_flex()
                    .id(format!("compared-format-{}", format.id()))
                    .role(Role::ListItem)
                    .aria_label(label.clone())
                    .min_h(rems(2.75))
                    .gap_3()
                    .px_3()
                    .py_2()
                    .flex_wrap()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .w(rems(7.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label.clone()),
                    )
                    .when_some(status, |row, status| {
                        row.aria_description(status.clone()).child(
                            div()
                                .id("format-status")
                                .role(Role::Status)
                                .aria_label(status.clone())
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(status),
                        )
                    })
                    .when_some(view.accepted(format), |row, copy| {
                        let original = original.unwrap_or_default().max(1);
                        let ratio = copy.size as f64 / original as f64 - 1.;
                        let change = self.t_args(
                            "compare-size-change",
                            &[
                                ("size", Arg::from(file_size(copy.size))),
                                ("change", Arg::from(self.l10n.percent(ratio.abs()))),
                                (
                                    "direction",
                                    Arg::from(if copy.size > original {
                                        "larger"
                                    } else if copy.size < original {
                                        "smaller"
                                    } else {
                                        "same"
                                    }),
                                ),
                            ],
                        );
                        let score = copy.score.map_or_else(
                            || self.t("compare-exact"),
                            |score| {
                                self.t_args(
                                    "compare-score",
                                    &[("score", Arg::from(self.l10n.decimal(score, 2)))],
                                )
                            },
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
                        let smallest =
                            (smallest == Some(format)).then(|| self.t("compare-smallest"));
                        let description = [
                            Some(change.as_ref()),
                            Some(score.as_ref()),
                            below.as_deref(),
                            smallest.as_deref(),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join("\n");
                        row.aria_description(description)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .flex_wrap()
                                    .gap_3()
                                    .text_sm()
                                    .child(change)
                                    .child(score)
                                    .when_some(below, |row, label| {
                                        row.child(div().text_color(theme.warning).child(label))
                                    })
                                    .when_some(smallest, |row, label| {
                                        row.child(
                                            div()
                                                .px_2()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(theme.success.opacity(0.5))
                                                .bg(theme.success.opacity(0.15))
                                                .text_color(theme.success)
                                                .child(label),
                                        )
                                    }),
                            )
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
                            )
                    })
            }));
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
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
                        Button::new("close-format-comparison")
                            .small()
                            .outline()
                            .label(self.t("compare-close"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_format_comparison(window, true, cx)
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(render_label("compare-profile"))
                    .child(div().w(rems(18.)).child(self.profile_picker(
                        "compare-profile",
                        view.choice.clone(),
                        self.conversion_profiles(true),
                        Self::compare_with_profile,
                        cx,
                    ))),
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
            .child(div().flex_1().min_h_0().child(list.overflow_y_scrollbar()))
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
                    bytes: None,
                };
                view.set(format, profile, Outcome::Accepted(copy));
                formats.push(format);
            }
            formats
        };
        assert_eq!(compare(&mut view).len(), TARGETS.len() - 1);
        assert_eq!(view.smallest(), Some(ExportFormat::Png));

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
}
