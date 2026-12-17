//! Observed outcomes for the running session and retained local history.
use super::*;

impl SvelpixApp {
    pub(super) fn render_statistics(&self, cx: &App) -> impl IntoElement {
        let session = &self.queue.summary;
        // The session includes files processed while history was disabled.
        // Never add the two totals, since they can overlap.
        let current = HistoryStats {
            entries: session.processed,
            optimized: session.optimized,
            skipped: session.skipped,
            failed: session.failed,
            cancelled: session.cancelled,
            original_bytes: session.original_bytes,
            output_bytes: session.output_bytes,
            saved_bytes: session.saved_bytes,
            ..Default::default()
        };
        let history = match &self.history_stats {
            Some(Ok(view)) => Ok(&view.stats),
            Some(Err(error)) => Err(self.t_args(
                "settings-history-unavailable",
                &[("error", Arg::from(error.clone()))],
            )),
            None => Err(self.t("settings-history-loading")),
        };
        v_flex()
            .flex_shrink_0()
            .gap_4()
            .w_full()
            .max_w(rems(72.))
            .mx_auto()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.t("nav-statistics")),
            )
            .child(
                h_flex()
                    .items_stretch()
                    .gap_4()
                    .child(self.statistics_panel(
                        "session-title",
                        IconName::ChartPie,
                        Ok(&current),
                        cx,
                    ))
                    .child(self.statistics_panel(
                        "statistics-history",
                        IconName::Calendar,
                        history,
                        cx,
                    )),
            )
    }

    fn statistics_panel(
        &self,
        title: &str,
        icon: IconName,
        result: Result<&HistoryStats, SharedString>,
        cx: &App,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        let panel = v_flex()
            .flex_1()
            .min_w_0()
            .gap_4()
            .p_5()
            .rounded_lg()
            .bg(theme.group_box)
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(icon).text_color(theme.primary))
                    .child(self.t(title)),
            );
        let stats = match result {
            Ok(stats) => stats,
            Err(message) => {
                return panel.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(message),
                );
            }
        };
        let outcomes = [
            ("history-status-optimized", stats.optimized, theme.chart_2),
            ("history-status-skipped", stats.skipped, theme.chart_1),
            (
                "history-status-cancelled",
                stats.cancelled,
                theme.muted_foreground,
            ),
            ("history-status-failed", stats.failed, theme.danger),
        ];
        let slices = if stats.entries == 0 {
            vec![(1., theme.muted)]
        } else {
            outcomes
                .iter()
                .filter(|(_, n, _)| *n > 0)
                .map(|(_, n, color)| (*n as f32, *color))
                .collect()
        };
        let chart = div()
            .relative()
            .flex_shrink_0()
            .size(rems(8.))
            .child(
                PieChart::new(slices)
                    .value(|s| s.0)
                    .color(|s| s.1)
                    .inner_radius_ratio(0.82)
                    .interactive(false)
                    .appear(false),
            )
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .items_center()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(stats.entries.to_string()),
                    ),
            );
        let legend = v_flex()
            .gap_2()
            .flex_1()
            .min_w_0()
            .children(outcomes.into_iter().map(|(key, n, color)| {
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(div().size_2().rounded_full().bg(color))
                    .child(div().flex_1().child(self.t(key)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(n.to_string()))
            }));
        let panel = panel.child(h_flex().gap_5().child(chart).child(legend));
        if stats.entries == 0 {
            return panel.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.t("statistics-empty")),
            );
        }
        let fraction = |n: u64| n as f64 / stats.original_bytes.max(1) as f64;
        let size_row = |key, n, color| {
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .text_sm()
                        .justify_between()
                        .child(div().text_color(theme.muted_foreground).child(self.t(key)))
                        .child(self.l10n.bytes(n)),
                )
                .child(track(fraction(n) as f32, color, theme.muted))
        };
        panel
            .child(div().h(px(1.)).bg(theme.border))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.t("statistics-savings")),
            )
            .child(
                h_flex()
                    .gap_3()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.l10n.bytes(stats.saved_bytes))
                    .child(
                        div()
                            .text_color(theme.success)
                            .child(self.l10n.percent(fraction(stats.saved_bytes))),
                    ),
            )
            .child(size_row(
                "summary-original",
                stats.original_bytes,
                theme.chart_1,
            ))
            .child(size_row(
                "summary-output",
                stats.output_bytes,
                theme.chart_2,
            ))
    }
}
