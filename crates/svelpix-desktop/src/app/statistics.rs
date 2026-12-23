//! Observed outcomes for the running session and retained local history.
use super::*;
use gpui_kit::Div;
use gpui_kit::component::chart::BarChart;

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
            // This worklist keeps the format; its exports are resized copies.
            resized: session.exported,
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
        // The Convert worklist only runs live format conversions.
        let conversions = &self.conversions.summary;
        let current_panel = self.statistics_panel(
            "session-title",
            IconName::ChartPie,
            Ok(&current),
            conversions.exported == 0,
            cx,
        );
        let current_panel = current_panel.when(conversions.exported > 0, |panel| {
            panel
                .child(div().h(px(1.)).bg(cx.theme().border))
                .child(self.conversion_totals(
                    conversions.exported,
                    conversions.exported_original_bytes,
                    conversions.exported_output_bytes,
                    cx,
                ))
        });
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
                    .flex_wrap()
                    .items_stretch()
                    .gap_4()
                    .child(current_panel)
                    .child(self.statistics_panel(
                        "statistics-history",
                        IconName::Calendar,
                        history,
                        true,
                        cx,
                    )),
            )
            .children(self.history_details(cx))
    }

    /// Breakdowns of the local history: method mix, quality, per-photo
    /// savings, format conversions, savings by month and skip reasons.
    fn history_details(&self, cx: &App) -> Option<impl IntoElement> {
        let view = match &self.history_stats {
            Some(Ok(view)) => view,
            _ => return None,
        };
        let (stats, insights) = (&view.stats, &view.insights);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let card = |title: &str, icon: IconName| {
            v_flex()
                .min_w_0()
                .gap_3()
                .p_5()
                .rounded_lg()
                .bg(theme.group_box)
                .border_1()
                .border_color(theme.border)
                .child(statistics_heading(self.t(title), icon, theme.primary))
        };
        let fact = |key: &str, value: String| {
            statistics_row(
                div().text_color(muted).child(self.t(key)),
                div().font_weight(FontWeight::SEMIBOLD).child(value),
            )
        };
        let dash = || self.t("summary-none").to_string();

        // Method mix and quality of re-encoded photos.
        let methods = insights.lossless + insights.reencoded;
        let share = |n: u64| n as f32 / methods.max(1) as f32;
        let method_row = |key: &str, n: u64, color| {
            v_flex()
                .gap_2()
                .child(statistics_row(
                    div().text_color(muted).child(self.t(key)),
                    format!("{n} · {}", self.l10n.percent(f64::from(share(n)))),
                ))
                .child(track(share(n), color, theme.muted))
        };
        let compression = card("statistics-compression", IconName::ChartPie)
            .child(method_row(
                "statistics-lossless",
                insights.lossless,
                theme.chart_1,
            ))
            .child(method_row(
                "statistics-reencoded",
                insights.reencoded,
                theme.chart_2,
            ))
            .child(fact(
                "statistics-average-quality",
                insights
                    .average_quality
                    .map_or_else(dash, |q| self.l10n.decimal(q, 0)),
            ))
            .child(fact(
                "statistics-average-score",
                insights
                    .average_score
                    .map_or_else(dash, |s| self.l10n.decimal(s, 1)),
            ));

        // Per-photo savings and the period covered.
        let average_saving = (stats.optimized > 0).then(|| {
            format!(
                "{} · {}",
                self.l10n.bytes(stats.saved_bytes / stats.optimized),
                self.l10n
                    .percent(stats.saved_bytes as f64 / stats.original_bytes.max(1) as f64)
            )
        });
        let since = stats
            .first_recorded
            .map(|t| iso_utc(t).get(..10).unwrap_or_default().to_owned());
        let per_photo = card("statistics-per-photo", IconName::Inbox)
            .child(fact(
                "statistics-average-saving",
                average_saving.unwrap_or_else(dash),
            ))
            .child(fact(
                "statistics-largest-saving",
                insights
                    .largest_saving
                    .map_or_else(dash, |n| self.l10n.bytes(n)),
            ))
            .child(fact("statistics-since", since.unwrap_or_else(dash)));

        // Optimized files by source format: which formats are used most.
        let palette = crate::theme::categories(cx);
        let format_color = |id: &str| {
            svelpix_core::ImageFormat::SWITCHABLE
                .iter()
                .position(|format| format.id() == id)
                .and_then(|at| palette.get(at).copied())
                .unwrap_or(muted)
        };
        let total = insights.formats.iter().map(|f| f.optimized).sum::<u64>();
        let formats: Vec<(SharedString, u64, Hsla)> = insights
            .formats
            .iter()
            .map(|f| {
                let name = format_name(&f.format).into();
                (name, f.optimized, format_color(&f.format))
            })
            .collect();
        let slices = if formats.is_empty() {
            vec![(1., theme.muted)]
        } else {
            formats.iter().map(|f| (f.1 as f32, f.2)).collect()
        };
        let ring = div()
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
                            .child(stats.optimized.to_string()),
                    ),
            );
        let legend = statistics_legend().children(formats.iter().map(|(name, n, color)| {
            legend_row(
                name.clone(),
                format!(
                    "{n} · {}",
                    self.l10n.percent(*n as f64 / total.max(1) as f64)
                ),
                *color,
            )
        }));
        let by_format = card("statistics-formats", IconName::File).child(if formats.is_empty() {
            div()
                .text_sm()
                .text_color(muted)
                .child(self.t("statistics-formats-none"))
                .into_any_element()
        } else {
            h_flex()
                .flex_wrap()
                .gap_5()
                .child(ring)
                .child(legend)
                .into_any_element()
        });
        let conversions = &insights.conversions;
        let conversion_card = card("statistics-conversions", IconName::File)
            .when(conversions.converted == 0, |card| {
                card.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(self.t("statistics-conversions-none")),
                )
            })
            .when(conversions.converted > 0, |card| {
                card.child(self.conversion_totals(
                    conversions.converted,
                    conversions.input_bytes,
                    conversions.output_bytes,
                    cx,
                ))
                .children(conversions.pairs.iter().take(5).map(|pair| {
                    let (_, percent, color) =
                        self.conversion_change(pair.input_bytes, pair.output_bytes, cx);
                    statistics_row(
                        format!(
                            "{} → {}",
                            format_name(&pair.source),
                            format_name(&pair.target)
                        ),
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(format!("{} · {percent}", pair.count)),
                    )
                }))
            });

        // Savings by calendar month (UTC), with the number of photos.
        let bar_color = theme.chart_2;
        let months: Vec<(SharedString, u64, u64)> = insights
            .months
            .iter()
            .map(|m| (m.month.clone().into(), m.saved_bytes, m.optimized))
            .collect();
        let locale = self.l10n.locale();
        let chart = card("statistics-months", IconName::Calendar).child(
            div().h(rems(11.)).w_full().child(
                BarChart::new(months)
                    .id("statistics-months-chart")
                    .accessibility_label(self.t("statistics-months"))
                    .band(|m| m.0.clone())
                    .value(|m| m.1 as f64)
                    .fill(move |_, _, _, _| bar_color)
                    .corner_radii(px(3.))
                    .value_axis(true)
                    .value_tick_count(3)
                    .value_tick_format(move |v| {
                        svelpix_i18n::format_bytes(v.max(0.) as u64, locale)
                    })
                    .tooltip_value(move |m, _| {
                        format!("{} · {}", svelpix_i18n::format_bytes(m.1, locale), m.2).into()
                    })
                    .appear(false),
            ),
        );

        // Why files were skipped or failed, most frequent first.
        let top = insights.reasons.first().map_or(1, |r| r.count.max(1));
        let reasons =
            card("statistics-reasons", IconName::Info).children(if insights.reasons.is_empty() {
                vec![
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(self.t("statistics-reasons-none"))
                        .into_any_element(),
                ]
            } else {
                insights
                    .reasons
                    .iter()
                    .map(|r| {
                        let label = ReasonCode::ALL
                            .iter()
                            .find(|c| c.code() == r.reason)
                            .map_or_else(|| r.reason.clone().into(), |c| self.t(&c.l10n_key()));
                        v_flex()
                            .gap_1()
                            .child(statistics_row(
                                div().text_color(muted).child(label),
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(r.count.to_string()),
                            ))
                            .child(track(
                                r.count as f32 / top as f32,
                                theme.chart_1,
                                theme.muted,
                            ))
                            .into_any_element()
                    })
                    .collect()
            });

        Some(
            v_flex()
                .gap_4()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.t("statistics-details")),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .items_stretch()
                        .gap_4()
                        .when(stats.entries > 0, |row| {
                            row.child(card_in_row(compression))
                                .child(card_in_row(per_photo))
                                .child(card_in_row(by_format))
                        })
                        .child(card_in_row(conversion_card)),
                )
                .when(stats.entries > 0, |details| {
                    details.child(chart).child(reasons)
                }),
        )
    }

    fn statistics_panel(
        &self,
        title: &str,
        icon: IconName,
        result: Result<&HistoryStats, SharedString>,
        show_empty: bool,
        cx: &App,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        let panel = card_in_row(v_flex())
            .gap_4()
            .p_5()
            .rounded_lg()
            .bg(theme.group_box)
            .border_1()
            .border_color(theme.border)
            .child(statistics_heading(self.t(title), icon, theme.primary));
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
        let palette = crate::theme::categories(cx);
        let mut outcomes = vec![("history-status-optimized", stats.optimized, theme.chart_2)];
        // Most people do only one of these, so the others stay out.
        outcomes.extend(
            [
                ("history-status-converted", stats.converted, palette[6]),
                ("history-status-resized", stats.resized, palette[3]),
            ]
            .into_iter()
            .filter(|(_, n, _)| *n > 0),
        );
        outcomes.extend([
            ("history-status-skipped", stats.skipped, theme.chart_1),
            (
                "history-status-cancelled",
                stats.cancelled,
                theme.muted_foreground,
            ),
            ("history-status-failed", stats.failed, theme.danger),
        ]);
        let slices = if outcomes.iter().all(|(_, n, _)| *n == 0) {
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
        let legend = statistics_legend().children(
            outcomes
                .into_iter()
                .map(|(key, n, color)| legend_row(self.t(key), n.to_string(), color)),
        );
        let panel = panel.child(h_flex().flex_wrap().gap_5().child(chart).child(legend));
        if stats.entries == 0 {
            return panel.when(show_empty, |panel| {
                panel.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(self.t("statistics-empty")),
                )
            });
        }
        let fraction = |n: u64| n as f64 / stats.original_bytes.max(1) as f64;
        let size_row = |key, n, color| {
            v_flex()
                .gap_2()
                .child(statistics_row(
                    div().text_color(theme.muted_foreground).child(self.t(key)),
                    self.l10n.bytes(n),
                ))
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
                    .flex_wrap()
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

    fn conversion_totals(&self, count: u64, input: u64, output: u64, cx: &App) -> Div {
        let (bytes, percent, color) = self.conversion_change(input, output, cx);
        v_flex()
            .gap_2()
            .child(statistics_row(
                self.t("statistics-converted-files"),
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(count.to_string()),
            ))
            .child(statistics_row(
                self.t("statistics-conversions-size"),
                h_flex()
                    .gap_1()
                    .child(self.l10n.bytes(input))
                    .child("→")
                    .child(self.l10n.bytes(output)),
            ))
            .child(statistics_row(
                self.t("statistics-conversions-change"),
                div()
                    .text_color(color)
                    .child(format!("{bytes} · {percent}")),
            ))
    }

    fn conversion_change(&self, input: u64, output: u64, cx: &App) -> (String, String, Hsla) {
        let theme = cx.theme();
        let (sign, color) = match output.cmp(&input) {
            std::cmp::Ordering::Less => ("−", theme.success),
            std::cmp::Ordering::Greater => ("+", theme.warning),
            std::cmp::Ordering::Equal => ("", theme.foreground),
        };
        let delta = input.abs_diff(output);
        let bytes = format!("{sign}{}", self.l10n.bytes(delta));
        let percent = if input == 0 && output != 0 {
            self.t("summary-none").to_string()
        } else {
            format!(
                "{sign}{}",
                self.l10n.percent(delta as f64 / input.max(1) as f64)
            )
        };
        (bytes, percent, color)
    }
}

fn card_in_row(card: Div) -> Div {
    // The basis sets the wrap threshold. A lone card can shrink below it.
    card.flex_1().flex_basis(rems(20.)).min_w_0().max_w_full()
}

fn statistics_heading(title: SharedString, icon: IconName, color: Hsla) -> Div {
    h_flex()
        .gap_2()
        .font_weight(FontWeight::SEMIBOLD)
        .child(Icon::new(icon).flex_shrink_0().text_color(color))
        .child(div().flex_1().min_w_0().child(title))
}

fn statistics_row(label: impl IntoElement, value: impl IntoElement) -> Div {
    h_flex()
        .flex_wrap()
        .gap_x_3()
        .text_sm()
        .child(
            div()
                .flex_1()
                .flex_basis(rems(4.))
                .min_w_0()
                .whitespace_normal()
                .child(label),
        )
        .child(
            div()
                .ml_auto()
                .flex_shrink_0()
                .text_right()
                .whitespace_nowrap()
                .child(value),
        )
}

fn statistics_legend() -> Div {
    v_flex()
        .gap_2()
        .flex_1()
        .flex_basis(rems(10.))
        .min_w_0()
        .max_w_full()
}

fn legend_row(name: SharedString, value: String, color: Hsla) -> Div {
    statistics_row(
        h_flex()
            .gap_2()
            .child(div().size_2().flex_shrink_0().rounded_full().bg(color))
            .child(div().flex_1().min_w_0().child(name)),
        div().font_weight(FontWeight::SEMIBOLD).child(value),
    )
}

fn format_name(id: &str) -> String {
    svelpix_core::ImageFormat::SWITCHABLE
        .iter()
        .find(|format| format.id() == id)
        .map_or_else(|| id.to_uppercase(), |format| format.name().into())
}
