//! Rows, row menu and result filter of the History page.
use super::*;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::{ClipboardItem, InteractiveElement, ParentElement, Styled};

/// The original and the written copy, as recorded; empty in privacy mode.
fn recorded_files(e: &HistoryEntry) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = [&e.source_path, &e.output_path]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
    // A replaced original is its own copy.
    files.dedup();
    files
}

impl SvelpixApp {
    /// Buttons that limit the list to one kind of result.
    pub(super) fn render_history_filters(&self, cx: &Context<Self>) -> impl IntoElement {
        let filters = HistoryFilter::ALL.into_iter().map(|filter| {
            let key = match filter {
                HistoryFilter::All => "queue-filter-all",
                HistoryFilter::Optimized => "queue-filter-optimized",
                HistoryFilter::Converted => "history-filter-converted",
                HistoryFilter::Resized => "history-filter-resized",
                HistoryFilter::Skipped => "queue-filter-skipped",
                HistoryFilter::Failed => "queue-filter-failed",
            };
            let active = self.history_filter == filter;
            Button::new(SharedString::from(format!("history-{key}")))
                .xsmall()
                .ghost()
                .label(self.t(key))
                .selected(active)
                .toggled(active)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.history_filter != filter {
                        this.history_filter = filter;
                        this.load_history_page(0, Duration::ZERO, cx);
                    }
                }))
        });
        h_flex().flex_wrap().gap_1().children(filters)
    }

    /// One line of the recent-history list: local time, status, file and
    /// either the size change or the localized skip/failure reason.
    pub(super) fn render_history_entry(
        &self,
        index: usize,
        e: &HistoryEntry,
        zone: &jiff::tz::TimeZone,
        height: Pixels,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.list_hover);
        // Privacy mode stores no paths; show a short fingerprint instead.
        let what: SharedString = match (&e.source_path, &e.source_hash) {
            (Some(p), _) => display_name(Path::new(p)).into(),
            (None, Some(h)) => format!("#{}", h.get(..12).unwrap_or(h)).into(),
            (None, None) => "-".into(),
        };
        let detail: SharedString = match (&e.reason, e.written_bytes()) {
            (Some(code), _) => ReasonCode::ALL
                .iter()
                .find(|r| r.code() == code)
                .map_or_else(|| code.clone().into(), |r| self.t(&r.l10n_key())),
            (None, Some(written)) => format!(
                "{} → {}",
                self.l10n.bytes(e.original_bytes),
                self.l10n.bytes(written)
            )
            .into(),
            (None, None) => SharedString::default(),
        };
        let stamp = jiff::Timestamp::from_second(e.recorded_at).map_or_else(
            |_| iso_utc(e.recorded_at),
            |stamp| {
                stamp
                    .to_zoned_datetime(zone.clone())
                    .strftime("%Y-%m-%d %H:%M")
                    .to_string()
            },
        );
        let row = h_flex()
            .id(("history-entry", index))
            .w_full()
            .h(height)
            .flex_shrink_0()
            // Keep the text clear of the scrollbar.
            .pr_4()
            .gap_3()
            .text_xs()
            .child(div().w(px(130.)).text_color(muted).child(stamp))
            .child(div().w(px(110.)).truncate().child(self.t(e.status_key())))
            .child(div().flex_1().min_w_0().truncate().child(what))
            .child(
                div()
                    .max_w(px(320.))
                    .truncate()
                    .text_color(muted)
                    .child(detail),
            );
        let files = recorded_files(e);
        if files.is_empty() {
            return row.into_any_element();
        }
        self.history_menu(row.hover(move |s| s.bg(hover)), files, cx)
            .into_any_element()
    }

    /// Menu of a row. Files can be gone by now, so it checks when it opens:
    /// the entries act on the copy, or on the original without one.
    fn history_menu<E>(
        &self,
        row: E,
        files: Vec<PathBuf>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E>
    where
        E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
    {
        let app = cx.entity().downgrade();
        let inspect = self.t("action-inspect");
        let open = self.t("action-open-default");
        let reveal = self.t("action-show-in-folder");
        let copy = self.t("action-copy-path");
        row.context_menu(move |menu, _, _| {
            let present: Vec<PathBuf> = files.iter().filter(|f| f.is_file()).cloned().collect();
            let target = present.last().or(files.last()).cloned().unwrap_or_default();
            let gone = present.is_empty();
            let app = app.clone();
            let (to_open, to_reveal) = (target.clone(), target.clone());
            menu.item(
                PopupMenuItem::new(inspect.clone())
                    .icon(Icon::new(Symbol::ScanSearch))
                    .disabled(gone)
                    .on_click(move |_, _, cx| {
                        let roots = present.clone();
                        _ = app.update(cx, |this, cx| this.open_inspector(roots, cx));
                    }),
            )
            .item(
                PopupMenuItem::new(open.clone())
                    .icon(Icon::new(IconName::ExternalLink))
                    .disabled(gone)
                    .on_click(move |_, _, cx| cx.open_with_system(&to_open)),
            )
            .item(
                PopupMenuItem::new(reveal.clone())
                    .icon(Icon::new(IconName::FolderOpen))
                    .disabled(gone)
                    .on_click(move |_, _, cx| cx.reveal_path(&to_reveal)),
            )
            .separator()
            .item(
                PopupMenuItem::new(copy.clone())
                    .icon(Icon::new(IconName::Copy))
                    .on_click(move |_, _, cx| {
                        let path = target.display().to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(path));
                    }),
            )
        })
    }
}
