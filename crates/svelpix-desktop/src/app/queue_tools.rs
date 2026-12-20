//! Queue search, filter, order, multi-selection and the selection actions;
//! also keeps the saved queue current.
use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::{InteractiveElement, MouseButton, ParentElement, Styled};

impl SvelpixApp {
    pub(super) fn search_input(
        l10n: &Localizer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let placeholder = l10n.t("queue-search");
        let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = state.read(cx).value().trim().to_lowercase();
                cx.notify();
            }
        });
        (state, events)
    }

    /// Recompute the visible rows; cheap enough to run every render.
    pub(super) fn refresh_view(&mut self) {
        self.visible = self.queue.view(self.filter, self.sort, &self.query);
        self.convert_visible = self
            .conversions
            .view(QueueFilter::All, self.convert_sort, "");
        let pending_shown = matches!(self.filter, QueueFilter::All | QueueFilter::Active);
        self.visible_pending = if pending_shown {
            self.pending
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    self.query.is_empty() || display_name(p).to_lowercase().contains(&self.query)
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            Vec::new()
        };
        // Selection never outlives its rows.
        let rows = self.queue.rows();
        self.selected.retain(|k| rows.iter().any(|r| r.key == *k));
    }

    /// Click selects one row; Ctrl/Cmd+click toggles; Shift+click selects
    /// the range from the last plainly clicked row.
    pub(super) fn click_row(
        &mut self,
        key: (u64, u64),
        event: &ClickEvent,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        let toggle = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        if modifiers.shift
            && let Some(anchor) = self.anchor
        {
            let rows = self.queue.rows();
            let pos = |k| self.visible.iter().position(|&i| rows[i].key == k);
            if let (Some(a), Some(b)) = (pos(anchor), pos(key)) {
                let (a, b) = (a.min(b), a.max(b));
                let range: Vec<_> = self.visible[a..=b].iter().map(|&i| rows[i].key).collect();
                self.selected.extend(range);
            }
        } else if toggle {
            if !self.selected.remove(&key) {
                self.selected.insert(key);
            }
            self.anchor = Some(key);
        } else {
            let only = self.selected.len() == 1 && self.selected.contains(&key);
            self.selected.clear();
            if !only {
                self.selected.insert(key);
            }
            self.anchor = Some(key);
        }
        cx.notify();
    }

    pub(super) fn select_all_visible(&mut self, cx: &mut Context<Self>) {
        let rows = self.queue.rows();
        let keys: Vec<_> = self.visible.iter().map(|&i| rows[i].key).collect();
        self.selected.extend(keys);
        cx.notify();
    }

    fn selected_rows(&self) -> impl Iterator<Item = &QueueRow> {
        self.queue
            .rows()
            .iter()
            .filter(|r| self.selected.contains(&r.key))
    }

    /// Queue failed, cancelled or skipped files again.
    fn retry_selected(&mut self, cx: &mut Context<Self>) {
        let keys: HashSet<_> = self
            .selected_rows()
            .filter(|r| r.retryable())
            .map(|r| r.key)
            .collect();
        let paths = self
            .queue
            .remove(&keys)
            .into_iter()
            .map(|r| r.path)
            .collect();
        self.selected.clear();
        self.add_paths(paths, cx);
    }

    /// Remove finished rows from the list; files on disk are untouched.
    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let keys = std::mem::take(&mut self.selected);
        self.queue.remove(&keys);
        cx.notify();
    }

    /// The file a row stands for on disk: its copy when there is one.
    fn row_file(row: &QueueRow) -> PathBuf {
        row.output_path.clone().unwrap_or_else(|| row.path.clone())
    }

    /// Show the selected files in the system file manager, one window per
    /// folder.
    fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        let mut folders = HashSet::new();
        let files: Vec<_> = self
            .selected_rows()
            .map(Self::row_file)
            .filter(|p| p.exists() && folders.insert(p.parent().map(Path::to_path_buf)))
            .collect();
        for path in files {
            cx.reveal_path(&path);
        }
    }

    /// Open the selected files (their copies when there are some) with the
    /// system's default app.
    fn open_selected(&mut self, cx: &mut Context<Self>) {
        let files: Vec<_> = self
            .selected_rows()
            .map(Self::row_file)
            .filter(|p| p.is_file())
            .collect();
        for path in files {
            cx.open_with_system(&path);
        }
    }

    /// A right-click on a row outside the selection selects just that row,
    /// so the menu always acts on what is highlighted.
    fn select_for_menu(&mut self, key: (u64, u64), cx: &mut Context<Self>) {
        if !self.selected.contains(&key) {
            self.selected.clear();
            self.selected.insert(key);
            self.anchor = Some(key);
            cx.notify();
        }
    }

    /// Context menu of a queue row; every entry acts on the selection.
    pub(super) fn row_context_menu<E>(
        &self,
        item: E,
        key: (u64, u64),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E>
    where
        E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
    {
        let app = cx.entity().downgrade();
        let open = self.t("action-open-default");
        let reveal = self.t("action-show-in-folder");
        let remove = self.t("action-remove");
        item.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| this.select_for_menu(key, cx)),
        )
        .context_menu(move |menu, _, cx| {
            let finished = app.upgrade().is_some_and(|app| {
                app.read(cx)
                    .selected_rows()
                    .any(|r| matches!(r.state, RowState::Done(_)))
            });
            let act = |f: fn(&mut SvelpixApp, &mut Context<SvelpixApp>)| {
                let app = app.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    _ = app.update(cx, f);
                }
            };
            menu.item(
                PopupMenuItem::new(open.clone())
                    .icon(Icon::new(IconName::ExternalLink))
                    .on_click(act(Self::open_selected)),
            )
            .item(
                PopupMenuItem::new(reveal.clone())
                    .icon(Icon::new(IconName::FolderOpen))
                    .on_click(act(Self::reveal_selected)),
            )
            .separator()
            .item(
                PopupMenuItem::new(remove.clone())
                    .icon(Icon::new(IconName::Delete))
                    .disabled(!finished)
                    .on_click(act(Self::remove_selected)),
            )
        })
    }

    /// Order buttons for one list; each list keeps its own order.
    pub(super) fn render_sort_buttons(&self, list: Worklist, cx: &Context<Self>) -> gpui_kit::Div {
        let current = match list {
            Worklist::Queue => self.sort,
            Worklist::Convert => self.convert_sort,
        };
        h_flex()
            .gap_1()
            .child(
                Icon::new(IconName::SortAscending)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
            .children(QueueSort::ALL.into_iter().map(|s| {
                Button::new(SharedString::from(format!("{}-{}", list.id(), s.key())))
                    .xsmall()
                    .ghost()
                    .label(self.t(s.key()))
                    .selected(current == s)
                    .toggled(current == s)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match list {
                            Worklist::Queue => this.sort = s,
                            Worklist::Convert => this.convert_sort = s,
                        }
                        cx.notify();
                    }))
            }))
    }

    pub(super) fn render_queue_toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
        let filters = h_flex()
            .gap_1()
            .children(QueueFilter::ALL.into_iter().map(|f| {
                Button::new(f.key())
                    .xsmall()
                    .ghost()
                    .label(self.t(f.key()))
                    .selected(self.filter == f)
                    .toggled(self.filter == f)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = f;
                        cx.notify();
                    }))
            }));
        let sorts = self.render_sort_buttons(Worklist::Queue, cx);
        h_flex()
            .px_4()
            .pb_2()
            .gap_3()
            .flex_wrap()
            .flex_shrink_0()
            .child(
                div().w(rems(13.)).child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small())
                        .aria_label(self.t("queue-search")),
                ),
            )
            .child(filters)
            .child(sorts)
    }

    pub(super) fn render_selection_bar(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        if self.selected.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let retryable = self.selected_rows().any(QueueRow::retryable);
        let finished = self
            .selected_rows()
            .any(|r| matches!(r.state, RowState::Done(_)));
        Some(
            // Same height as the column header it replaces.
            h_flex()
                .px_4()
                .h_8()
                .gap_2()
                .flex_shrink_0()
                .bg(theme.accent)
                .text_sm()
                .child(div().flex_1().child(self.t_args(
                    "queue-selected",
                    &[("count", Arg::from(self.selected.len()))],
                )))
                .child(
                    Button::new("selection-retry")
                        .xsmall()
                        .icon(IconName::RefreshCw)
                        .label(self.t("action-retry"))
                        .disabled(!retryable)
                        .on_click(cx.listener(|this, _, _, cx| this.retry_selected(cx))),
                )
                .child(
                    Button::new("selection-remove")
                        .xsmall()
                        .icon(IconName::Delete)
                        .label(self.t("action-remove"))
                        .disabled(!finished)
                        .on_click(cx.listener(|this, _, _, cx| this.remove_selected(cx))),
                )
                .child(
                    Button::new("selection-reveal")
                        .xsmall()
                        .icon(IconName::FolderOpen)
                        .label(self.t("action-show-in-folder"))
                        .on_click(cx.listener(|this, _, _, cx| this.reveal_selected(cx))),
                )
                .child(
                    Button::new("selection-clear")
                        .xsmall()
                        .ghost()
                        .label(self.t("action-clear-selection"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected.clear();
                            cx.notify();
                        })),
                ),
        )
    }

    /// Save what is still to do: pending roots and the running batch's
    /// roots. Saving problems are not shown; the queue is a convenience.
    pub(super) fn persist_queue(&self) {
        let Some(store) = &self.store else {
            return;
        };
        let path = store.queue_path();
        if !self.settings.restore_queue {
            let _ = std::fs::remove_file(path);
            return;
        }
        let mut entries: Vec<PathBuf> = self
            .running
            .as_ref()
            .filter(|run| run.list == Worklist::Queue)
            .map(|r| r.roots.clone())
            .unwrap_or_default();
        entries.extend(self.pending.iter().cloned());
        if let Err(e) = svelpix_runtime::queue::save_queue(&path, &entries) {
            eprintln!("save queue: {e}");
        }
    }
}
