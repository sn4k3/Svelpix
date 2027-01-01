//! "Preview savings": a dry run over the files that wait in a list. It runs
//! the same batch as the real start, writes nothing, leaves the files waiting
//! and shows what the run would save.
use super::*;
use gpui_kit::AnyElement;
use svelpix_runtime::BatchSummary;

/// How many reasons for missing copies the result lists.
const SHOWN_REASONS: usize = 3;

/// A dry run of one list, running or finished.
pub(super) struct Estimate {
    list: Worklist,
    /// The files and the settings it is about; the result is dropped when
    /// either changes.
    files: Vec<PathBuf>,
    settings: String,
    summary: BatchSummary,
    /// Why files get no copy, with how many each.
    reasons: Vec<(ReasonCode, u64)>,
    finished: bool,
}

impl Estimate {
    pub(super) fn apply(&mut self, event: &BatchEvent) {
        match event {
            BatchEvent::Discovered { .. } => self.summary.discovered += 1,
            BatchEvent::Started { .. } => {}
            BatchEvent::Finished(result) => {
                self.summary.record(result);
                if let Some(reason) = result.reason {
                    match self.reasons.iter_mut().find(|(r, _)| *r == reason) {
                        Some((_, count)) => *count += 1,
                        None => self.reasons.push((reason, 1)),
                    }
                }
            }
        }
    }
}

/// Everything about a request but its files.
fn settings_key(req: &BatchRequest) -> String {
    let req = BatchRequest {
        roots: Vec::new(),
        ..req.clone()
    };
    format!("{req:?}")
}

impl Estimate {
    /// Done and found, as the button shows them while it runs.
    #[cfg(windows)]
    pub(super) fn counted(&self) -> (u64, u64) {
        (self.summary.processed, self.summary.discovered)
    }
}

impl SvelpixApp {
    /// The request the start button would run now.
    fn list_request(
        &self,
        list: Worklist,
        files: Vec<PathBuf>,
    ) -> Result<BatchRequest, RequestError> {
        let settings = &self.settings;
        match list {
            Worklist::Queue => settings.optimize_request(files, settings.selected_profile()),
            Worklist::Convert => {
                settings.convert_request(files, settings.convert.format, settings.convert_profile())
            }
        }
    }

    pub(super) fn preview_savings(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let files = self.files(list).1.to_vec();
        if self.closing || self.updates.installing() || self.batch_busy() || files.is_empty() {
            return;
        }
        match self.list_request(list, files.clone()) {
            Ok(mut req) => {
                let settings = settings_key(&req);
                req.dry_run = true;
                self.estimate = Some(Estimate {
                    list,
                    files,
                    settings,
                    summary: BatchSummary::default(),
                    reasons: Vec::new(),
                    finished: false,
                });
                self.run_request(list, req, None, cx);
            }
            Err(error) => {
                let convert = list == Worklist::Convert;
                self.notice = Some(self.t(request_error_key(error, convert)));
                cx.notify();
            }
        }
    }

    /// The dry run has ended. A cancelled one says nothing about the files.
    pub(super) fn estimate_finished(&mut self, cancelled: bool) {
        if cancelled {
            self.estimate = None;
        } else if let Some(estimate) = &mut self.estimate {
            estimate.finished = true;
        }
    }

    /// Settings changed: drop an estimate made with other ones.
    pub(super) fn check_estimate(&mut self) {
        let Some(estimate) = &self.estimate else {
            return;
        };
        let current = self
            .list_request(estimate.list, Vec::new())
            .is_ok_and(|req| settings_key(&req) == estimate.settings);
        if current {
            return;
        }
        if !estimate.finished
            && let Some(run) = &self.running
        {
            run.control.cancel.store(true, Ordering::Relaxed);
        }
        self.estimate = None;
    }

    /// The button that starts a dry run, its progress, and its result.
    pub(super) fn render_estimate(&self, list: Worklist, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let pending = self.files(list).1;
        let running = self
            .running
            .as_ref()
            .is_some_and(|run| run.estimate && run.list == list);
        let result = self
            .estimate
            .as_ref()
            .filter(|e| e.list == list && e.finished && e.files == pending);
        // Until the first file is found there is nothing to count.
        let counted = self
            .estimate
            .as_ref()
            .filter(|e| running && e.summary.discovered > 0);
        let label = match counted {
            Some(e) => self.t_args(
                "estimate-running",
                &[
                    ("done", Arg::from(e.summary.processed)),
                    ("total", Arg::from(e.summary.discovered)),
                ],
            ),
            None => self.t("action-preview-savings"),
        };
        v_flex()
            .gap_2()
            .pb_2()
            .when_some(result, |el, estimate| {
                let (copies, original, saved) = estimate.summary.copies();
                let output = estimate.summary.output_bytes + estimate.summary.exported_output_bytes;
                let text = if saved > 0 {
                    self.t_args(
                        "estimate-saved",
                        &[
                            ("saved", Arg::from(self.l10n.bytes(saved))),
                            (
                                "percent",
                                Arg::from(self.l10n.percent(saved as f64 / original as f64)),
                            ),
                        ],
                    )
                } else if output > original {
                    self.t_args(
                        "estimate-larger",
                        &[("size", Arg::from(self.l10n.bytes(output - original)))],
                    )
                } else {
                    self.t("estimate-none")
                };
                let files = self.t_args(
                    "estimate-files",
                    &[
                        ("count", Arg::from(copies)),
                        ("total", Arg::from(estimate.summary.discovered)),
                    ],
                );
                // The most common ones; the real run shows every file's own.
                let mut reasons = estimate.reasons.clone();
                reasons.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
                let reasons: Vec<String> = reasons
                    .iter()
                    .take(SHOWN_REASONS)
                    .map(|(reason, count)| format!("{count} × {}", self.t(&reason.l10n_key())))
                    .collect();
                el.child(
                    v_flex()
                        .id("estimate")
                        .role(Role::Status)
                        .aria_label(format!("{text}. {files}. {}", reasons.join(" ")))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .when(saved > 0, |el| el.text_color(theme.success))
                                .child(text),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(files),
                        )
                        .children(reasons.into_iter().map(|reason| {
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(reason)
                        })),
                )
            })
            .child(
                Button::new("preview-savings")
                    .outline()
                    .w_full()
                    .icon(IconName::ChartPie)
                    .label(self.request_label(watched::Request::Preview(list), label))
                    .tooltip(self.t("action-preview-savings-tooltip"))
                    .disabled(!self.can_request() || pending.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request(watched::Request::Preview(list), cx);
                    })),
            )
            .into_any_element()
    }
}
