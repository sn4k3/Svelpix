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

    /// Read the sizes of files that were just added, off the UI thread.
    pub(super) fn measure_pending(&mut self, cx: &mut Context<Self>) {
        let waiting = || self.pending.iter().chain(&self.pending_conversions);
        // Forget files that left the lists; they may change before they return.
        if self.sizes.len() > self.pending.len() + self.pending_conversions.len() {
            let keep: HashSet<&PathBuf> = waiting().collect();
            self.sizes.retain(|path, _| keep.contains(path));
        }
        let new: HashSet<PathBuf> = waiting()
            .filter(|path| !self.sizes.contains_key(*path))
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        self.sizes
            .extend(new.iter().map(|path| (path.clone(), None)));
        cx.spawn(async move |this, cx| {
            let sizes = cx
                .background_executor()
                .spawn(async move {
                    new.into_iter()
                        .map(|path| {
                            let meta = std::fs::metadata(&path).ok();
                            (path, meta.filter(|m| m.is_file()).map(|m| m.len()))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            _ = this.update(cx, |this, cx| {
                this.sizes.extend(sizes);
                cx.notify();
            });
        })
        .detach();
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
        self.sort
            .sort_pending(&self.pending, &self.sizes, &mut self.visible_pending);
        self.convert_visible_pending = (0..self.pending_conversions.len()).collect();
        self.convert_sort.sort_pending(
            &self.pending_conversions,
            &self.sizes,
            &mut self.convert_visible_pending,
        );
        // Selection never outlives its rows.
        self.selection.retain(&self.queue, &self.pending);
        self.convert_selection
            .retain(&self.conversions, &self.pending_conversions);
    }

    fn order_mut(&mut self, list: Worklist) -> &mut SortOrder {
        match list {
            Worklist::Queue => &mut self.sort,
            Worklist::Convert => &mut self.convert_sort,
        }
    }

    pub(super) fn selection(&self, list: Worklist) -> &Selection {
        match list {
            Worklist::Queue => &self.selection,
            Worklist::Convert => &self.convert_selection,
        }
    }

    pub(super) fn selection_mut(&mut self, list: Worklist) -> &mut Selection {
        match list {
            Worklist::Queue => &mut self.selection,
            Worklist::Convert => &mut self.convert_selection,
        }
    }

    /// Keys of the rows a list shows, in display order: results first, then
    /// files still to do.
    fn visible_keys(&self, list: Worklist) -> Vec<RowKey> {
        let (files, pending) = self.files(list);
        let (visible, visible_pending) = match list {
            Worklist::Queue => (&self.visible, &self.visible_pending),
            Worklist::Convert => (&self.convert_visible, &self.convert_visible_pending),
        };
        let rows = files.rows();
        visible
            .iter()
            .map(|&i| RowKey::Row(rows[i].key))
            .chain(
                visible_pending
                    .iter()
                    .map(|&i| RowKey::Pending(pending[i].clone())),
            )
            .collect()
    }

    /// Click selects one row; Ctrl/Cmd+click toggles; Shift+click selects
    /// the range from the last plainly clicked row.
    pub(super) fn click_row(
        &mut self,
        list: Worklist,
        key: RowKey,
        event: &ClickEvent,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        let toggle = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        let visible = modifiers.shift.then(|| self.visible_keys(list));
        let selection = self.selection_mut(list);
        if let Some(visible) = visible
            && let Some(anchor) = &selection.anchor
        {
            let pos = |k: &RowKey| visible.iter().position(|v| v == k);
            if let (Some(a), Some(b)) = (pos(anchor), pos(&key)) {
                let (a, b) = (a.min(b), a.max(b));
                selection.keys.extend(visible[a..=b].iter().cloned());
            }
            selection.cursor = Some(key);
        } else if toggle {
            if !selection.keys.remove(&key) {
                selection.keys.insert(key.clone());
            }
            selection.cursor = Some(key.clone());
            selection.anchor = Some(key);
        } else {
            let only = selection.keys.len() == 1 && selection.contains(&key);
            selection.keys.clear();
            if !only {
                selection.keys.insert(key.clone());
            }
            selection.cursor = Some(key.clone());
            selection.anchor = Some(key);
        }
        cx.notify();
    }

    /// The list the list keys act on: the Queue or Convert page with its
    /// list showing and nothing on top of it.
    pub(super) fn keyboard_list(&self) -> Option<Worklist> {
        let blocked = self.editor.is_some()
            || self.active_preview().is_some()
            || self.format_comparison.visible()
            || self.close_dialog
            || self.remove_dialog.is_some()
            || self.updates.dialog;
        (!blocked && matches!(self.page, Page::Queue | Page::Convert)).then(|| self.worklist())
    }

    fn scroll_handle(&self, list: Worklist) -> &gpui_kit::UniformListScrollHandle {
        match list {
            Worklist::Queue => &self.queue_scroll,
            Worklist::Convert => &self.convert_scroll,
        }
    }

    /// Whole rows the list shows at once, from its last layout.
    fn rows_per_page(&self, list: Worklist, rows: usize) -> usize {
        let state = self.scroll_handle(list).0.borrow();
        let Some(size) = state.last_item_size else {
            return 1;
        };
        let content = size.contents.height.to_f64();
        if content <= 0. {
            return 1;
        }
        // `item` is the viewport; every row has the same height.
        let row = content / rows.max(1) as f64;
        (size.item.height.to_f64() / row).floor().max(1.) as usize
    }

    /// Home, End, Page Up, Page Down and the arrows: select the row moved
    /// to and scroll it into view; with Shift, select from the anchor to it.
    pub(super) fn list_key(&mut self, step: ListMove, window: &Window, cx: &mut Context<Self>) {
        let Some(list) = self.keyboard_list() else {
            cx.propagate();
            return;
        };
        let visible = self.visible_keys(list);
        let page = self.rows_per_page(list, visible.len());
        let pos = |key: Option<&RowKey>| key.and_then(|k| visible.iter().position(|v| v == k));
        let selection = self.selection(list);
        let current = pos(selection.cursor.as_ref().or(selection.anchor.as_ref()));
        let anchor = pos(selection.anchor.as_ref());
        let Some(target) = step.target(current, visible.len(), page) else {
            return;
        };
        let key = visible[target].clone();
        let selection = self.selection_mut(list);
        match anchor.filter(|_| window.modifiers().shift) {
            Some(a) => {
                selection.keys = visible[a.min(target)..=a.max(target)]
                    .iter()
                    .cloned()
                    .collect();
            }
            None => {
                selection.keys.clear();
                selection.keys.insert(key.clone());
                selection.anchor = Some(key.clone());
            }
        }
        selection.cursor = Some(key);
        self.scroll_handle(list)
            .scroll_to_item(target, gpui_kit::ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Rows Remove would take out of the list.
    fn removable_count(&self, list: Worklist) -> usize {
        self.selected_pending(list).count()
            + self
                .selected_rows(list)
                .filter(|r| matches!(r.state, RowState::Done(_)))
                .count()
    }

    /// Delete: ask before removing the selected rows from the list.
    pub(super) fn ask_remove(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.keyboard_list() else {
            cx.propagate();
            return;
        };
        if self.can_remove(list) {
            self.remove_dialog = Some(list);
            cx.notify();
        }
    }

    /// Enter while the question is open. Returns whether it was open.
    pub(super) fn confirm_remove(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(list) = self.remove_dialog.take() else {
            return false;
        };
        self.remove_selected(list, cx);
        true
    }

    /// Esc or Cancel. Returns whether the question was open.
    pub(super) fn dismiss_remove_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        if self.remove_dialog.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    pub(super) fn render_remove_dialog(
        &self,
        list: Worklist,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let key = match list {
            Worklist::Queue => "remove-confirm-queue",
            Worklist::Convert => "remove-confirm-convert",
        };
        let count = Arg::from(self.removable_count(list));
        Self::render_alert(
            "remove-dialog",
            self.t("remove-confirm-title"),
            format!(
                "{} {}",
                self.t_args(key, &[("count", count)]),
                self.t("remove-confirm-note")
            )
            .into(),
            [
                Button::new("remove-dialog-remove")
                    .small()
                    .danger()
                    .label(self.t("action-remove"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_remove(cx);
                    })),
                Button::new("remove-dialog-cancel")
                    .small()
                    .label(self.t("action-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_remove_dialog(cx);
                    })),
            ],
            cx,
        )
    }

    pub(super) fn select_all_visible(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let keys = self.visible_keys(list);
        self.selection_mut(list).keys.extend(keys);
        cx.notify();
    }

    fn selected_rows(&self, list: Worklist) -> impl Iterator<Item = &QueueRow> {
        let selection = self.selection(list);
        self.files(list)
            .0
            .rows()
            .iter()
            .filter(|r| selection.contains(&RowKey::Row(r.key)))
    }

    /// Selected files that are still to do.
    fn selected_pending(&self, list: Worklist) -> impl Iterator<Item = &PathBuf> {
        self.selection(list).keys.iter().filter_map(|k| match k {
            RowKey::Pending(path) => Some(path),
            RowKey::Row(_) => None,
        })
    }

    /// Whether Remove has something to do: a finished row or a file still
    /// to do. Rows of the running batch stay.
    fn can_remove(&self, list: Worklist) -> bool {
        self.selected_pending(list).next().is_some()
            || self
                .selected_rows(list)
                .any(|r| matches!(r.state, RowState::Done(_)))
    }

    /// Whether Retry has something to do. Conversions are only queued again
    /// while no batch runs, like "Retry skipped".
    fn can_retry(&self, list: Worklist) -> bool {
        (list == Worklist::Queue || self.running.is_none())
            && self.selected_rows(list).any(QueueRow::retryable)
    }

    /// Queue failed, cancelled or skipped files again, in their own list.
    /// Their earlier results leave the totals, as with "Retry skipped".
    fn retry_selected(&mut self, list: Worklist, cx: &mut Context<Self>) {
        if !self.can_retry(list) {
            return;
        }
        let keys: HashSet<_> = self.selected_rows(list).map(|r| r.key).collect();
        let model = match list {
            Worklist::Queue => &mut self.queue,
            Worklist::Convert => &mut self.conversions,
        };
        let paths = model.take_retryable(&keys);
        self.selection_mut(list).clear();
        self.add_to_list(list, paths, cx);
    }

    /// Remove finished rows and files still to do from the list; files on
    /// disk are untouched.
    fn remove_selected(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let keys = std::mem::take(&mut self.selection_mut(list).keys);
        let mut rows = HashSet::new();
        let mut paths = HashSet::new();
        for key in keys {
            match key {
                RowKey::Row(key) => _ = rows.insert(key),
                RowKey::Pending(path) => _ = paths.insert(path),
            }
        }
        let (model, pending) = match list {
            Worklist::Queue => (&mut self.queue, &mut self.pending),
            Worklist::Convert => (&mut self.conversions, &mut self.pending_conversions),
        };
        model.remove(&rows);
        if !paths.is_empty() {
            pending.retain(|path| !paths.contains(path));
            if list == Worklist::Queue {
                self.persist_queue();
            }
        }
        cx.notify();
    }

    /// The files the selection stands for on disk: a result's copy when
    /// there is one, otherwise the original.
    fn selected_files(&self, list: Worklist) -> Vec<PathBuf> {
        self.selected_rows(list)
            .map(|row| row.output_path.clone().unwrap_or_else(|| row.path.clone()))
            .chain(self.selected_pending(list).cloned())
            .collect()
    }

    /// Inspect the selected files, each original followed by its copy.
    fn inspect_selected(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let paths = self
            .selected_rows(list)
            .flat_map(|row| {
                let copy = row.output_path.clone().filter(|copy| *copy != row.path);
                std::iter::once(row.path.clone()).chain(copy)
            })
            .chain(self.selected_pending(list).cloned())
            .collect();
        self.open_inspector(paths, cx);
    }

    pub(super) fn open_inspector(&self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        if roots.is_empty() {
            return;
        }
        crate::inspector::open(
            crate::inspector::Options {
                roots,
                locale: self.l10n.locale(),
                ui_scale: self.settings.ui_scale,
                settings: None,
            },
            Some(cx.entity()),
            cx,
        );
    }

    /// Inspect the selection, or files the user picks when there is none.
    pub(super) fn inspect(&mut self, cx: &mut Context<Self>) {
        let list = self.worklist();
        let on_list = matches!(self.page, Page::Queue | Page::Convert) && self.editor.is_none();
        if on_list && !self.selection(list).is_empty() {
            self.inspect_selected(list, cx);
            return;
        }
        let picker = self.image_dialog().pick_files();
        cx.spawn(async move |this, cx| {
            if let Some(files) = picker.await {
                let paths = files.iter().map(|f| f.path().to_path_buf()).collect();
                let _ = this.update(cx, |this, cx| this.open_inspector(paths, cx));
            }
        })
        .detach();
    }

    /// Show the selected files in the system file manager, one window per
    /// folder.
    fn reveal_selected(&mut self, list: Worklist, cx: &mut Context<Self>) {
        let mut folders = HashSet::new();
        for path in self.selected_files(list) {
            if path.exists() && folders.insert(path.parent().map(Path::to_path_buf)) {
                cx.reveal_path(&path);
            }
        }
    }

    /// Open the selected files (their copies when there are some) with the
    /// system's default app.
    fn open_selected(&mut self, list: Worklist, cx: &mut Context<Self>) {
        for path in self.selected_files(list) {
            if path.is_file() {
                cx.open_with_system(&path);
            }
        }
    }

    /// A right-click on a row outside the selection selects just that row,
    /// so the menu always acts on what is highlighted.
    fn select_for_menu(&mut self, list: Worklist, key: &RowKey, cx: &mut Context<Self>) {
        let selection = self.selection_mut(list);
        if !selection.contains(key) {
            selection.keys.clear();
            selection.keys.insert(key.clone());
            selection.anchor = Some(key.clone());
            selection.cursor = Some(key.clone());
            cx.notify();
        }
    }

    fn compare_row_formats(
        &mut self,
        list: Worklist,
        key: &RowKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = match key {
            RowKey::Pending(path) => Some(path.clone()),
            RowKey::Row(key) => self
                .files(list)
                .0
                .rows()
                .iter()
                .find(|row| row.key == *key)
                .map(|row| row.path.clone()),
        };
        if let Some(path) = path {
            self.open_format_comparison(path, window, cx);
        }
    }

    pub(super) fn compare_selected_formats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.keyboard_list() else {
            return;
        };
        let selection = self.selection(list);
        if selection.keys.len() == 1
            && let Some(key) = selection.keys.iter().next().cloned()
        {
            self.compare_row_formats(list, &key, window, cx);
        }
    }

    /// Context menu of a queue or conversion row; every entry acts on the
    /// selection of that list.
    pub(super) fn row_context_menu<E>(
        &self,
        item: E,
        list: Worklist,
        key: RowKey,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E>
    where
        E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
    {
        let app = cx.entity().downgrade();
        let compare_key = key.clone();
        let compare = self.t("compare-formats");
        let open = self.t("action-open-default");
        let inspect = self.t("action-inspect");
        let reveal = self.t("action-show-in-folder");
        let remove = self.t("action-remove");
        item.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| this.select_for_menu(list, &key, cx)),
        )
        .context_menu(move |menu, _, cx| {
            let can_compare = app
                .upgrade()
                .is_some_and(|app| app.read(cx).can_compare_formats());
            let compare_app = app.clone();
            let compare_key = compare_key.clone();
            let removable = app
                .upgrade()
                .is_some_and(|app| app.read(cx).can_remove(list));
            let act = |f: fn(&mut SvelpixApp, Worklist, &mut Context<SvelpixApp>)| {
                let app = app.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    _ = app.update(cx, |this, cx| f(this, list, cx));
                }
            };
            menu.item(
                PopupMenuItem::new(inspect.clone())
                    .icon(Icon::new(Symbol::ScanSearch))
                    .on_click(act(Self::inspect_selected)),
            )
            .item(
                PopupMenuItem::new(compare.clone())
                    .icon(Icon::new(Symbol::ArrowRightLeft))
                    .disabled(!can_compare)
                    .on_click(move |_, window, cx| {
                        _ = compare_app.update(cx, |this, cx| {
                            this.compare_row_formats(list, &compare_key, window, cx);
                        });
                    }),
            )
            .item(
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
                    .disabled(!removable)
                    .on_click(act(Self::remove_selected)),
            )
        })
    }

    /// Column titles; a click sorts by that column, a second click
    /// reverses the order and a third returns to the order files were
    /// added in.
    pub(super) fn render_column_header(&self, list: Worklist, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let order = match list {
            Worklist::Queue => self.sort,
            Worklist::Convert => self.convert_sort,
        };
        let foreground = theme.foreground;
        let (size_width, status_width) = column_widths(self.narrow_list);
        let column = |sort: QueueSort, title: &str| {
            let title = self.t(title);
            let active = order.sort == sort;
            // Names and formats run A–Z, sizes and savings largest first.
            let ascending = matches!(sort, QueueSort::Name | QueueSort::Format) != order.reversed;
            h_flex()
                .id(SharedString::from(format!(
                    "{}-column-{}",
                    list.id(),
                    sort.key()
                )))
                .gap_1()
                .cursor_pointer()
                .aria_label(title.clone())
                .hover(move |s| s.text_color(foreground))
                .when(active, |el| el.text_color(foreground))
                .child(div().truncate().child(title))
                .when(active, |el| {
                    el.child(
                        Icon::new(if ascending {
                            IconName::SortAscending
                        } else {
                            IconName::SortDescending
                        })
                        .xsmall(),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let order = this.order_mut(list);
                    *order = order.click(sort);
                    cx.notify();
                }))
        };
        h_flex()
            .px_4()
            .gap_3()
            .h_8()
            .flex_shrink_0()
            .text_xs()
            .text_color(theme.muted_foreground)
            .bg(theme.background)
            .child(
                div()
                    .flex_1()
                    .min_w(rems(NAME_COLUMN_MIN_REMS))
                    .child(column(QueueSort::Name, "queue-col-file")),
            )
            // A narrow list shows the format under the name; the sort buttons
            // above the list still order by it.
            .when(!self.narrow_list, |el| {
                el.child(
                    h_flex()
                        .w(rems(FORMAT_COLUMN_REMS))
                        .justify_end()
                        .child(column(QueueSort::Format, "queue-col-format")),
                )
            })
            .child(
                h_flex()
                    .w(rems(size_width))
                    .justify_end()
                    .child(column(QueueSort::Size, "queue-col-size")),
            )
            .child(
                div()
                    .w(rems(status_width))
                    .min_w_0()
                    .child(column(QueueSort::Savings, "queue-col-status")),
            )
            .when(!self.narrow_list, |el| {
                el.child(div().w(rems(PREVIEW_SLOT_REMS)).flex_shrink_0())
            })
    }

    /// Order buttons for one list; each list keeps its own order.
    pub(super) fn render_sort_buttons(&self, list: Worklist, cx: &Context<Self>) -> gpui_kit::Div {
        let current = match list {
            Worklist::Queue => self.sort.sort,
            Worklist::Convert => self.convert_sort.sort,
        };
        h_flex()
            .gap_1()
            .flex_wrap()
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
                        *this.order_mut(list) = SortOrder::new(s);
                        cx.notify();
                    }))
            }))
    }

    pub(super) fn render_queue_toolbar(&self, tight: bool, cx: &Context<Self>) -> impl IntoElement {
        let filters = h_flex()
            .gap_1()
            .flex_wrap()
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
            .when(tight, |el| el.px_3().pb_1p5().gap_1p5())
            .flex_wrap()
            .flex_shrink_0()
            .child(
                div().w(rems(if tight { 10. } else { 13. })).child(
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

    pub(super) fn render_selection_bar(
        &self,
        list: Worklist,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement> {
        let selection = self.selection(list);
        if selection.keys.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let removable = self.can_remove(list);
        Some(
            // As high as the column header it replaces; a narrow window
            // wraps the buttons onto more lines, spaced like the padding.
            h_flex()
                .px_4()
                .py_1p5()
                .min_h_8()
                .gap_x_2()
                .gap_y_1p5()
                .flex_wrap()
                .flex_shrink_0()
                .bg(theme.accent)
                .text_sm()
                .child(div().flex_grow(1.).whitespace_nowrap().child(self.t_args(
                    "queue-selected",
                    &[("count", Arg::from(selection.keys.len()))],
                )))
                .child(
                    Button::new("selection-retry")
                        .xsmall()
                        .icon(IconName::RefreshCw)
                        .label(self.t("action-retry"))
                        .disabled(!self.can_retry(list))
                        .on_click(cx.listener(move |this, _, _, cx| this.retry_selected(list, cx))),
                )
                .child(
                    Button::new("selection-remove")
                        .xsmall()
                        .icon(IconName::Delete)
                        .label(self.t("action-remove"))
                        .disabled(!removable)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove_selected(list, cx)),
                        ),
                )
                .child(
                    Button::new("selection-inspect")
                        .xsmall()
                        .icon(Symbol::ScanSearch)
                        .label(self.t("action-inspect"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.inspect_selected(list, cx)),
                        ),
                )
                .child(
                    Button::new("selection-reveal")
                        .xsmall()
                        .icon(IconName::FolderOpen)
                        .label(self.t("action-show-in-folder"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.reveal_selected(list, cx)),
                        ),
                )
                .child(
                    Button::new("selection-clear")
                        .xsmall()
                        .icon(IconName::Close)
                        .label(self.t("action-clear-selection"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selection_mut(list).clear();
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
            // The files of a dry run are still pending.
            .filter(|run| run.list == Worklist::Queue && !run.estimate)
            .map(|r| r.roots.clone())
            .unwrap_or_default();
        entries.extend(self.pending.iter().cloned());
        if let Err(e) = svelpix_runtime::queue::save_queue(&path, &entries) {
            eprintln!("save queue: {e}");
        }
    }
}

/// A row of a list: a file's result, or a file still to do. Files still to
/// do have no job yet, so their path identifies them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum RowKey {
    Row((u64, u64)),
    Pending(PathBuf),
}

/// Selected rows of one list and the start of a Shift+click range.
#[derive(Default)]
pub(super) struct Selection {
    keys: HashSet<RowKey>,
    /// Last plainly clicked row, the start of a Shift+click range.
    anchor: Option<RowKey>,
    /// Row the list keys last moved to or that was last clicked.
    cursor: Option<RowKey>,
}

/// A list key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListMove {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

impl ListMove {
    /// Row a key moves to among `len` rows, from `current` (none yet: the
    /// first row, or the last for End), `page` rows at a time.
    fn target(self, current: Option<usize>, len: usize, page: usize) -> Option<usize> {
        let last = len.checked_sub(1)?;
        let page = page.max(1);
        let Some(i) = current.map(|i| i.min(last)) else {
            return Some(if self == Self::End { last } else { 0 });
        };
        Some(match self {
            Self::Home => 0,
            Self::End => last,
            Self::Up => i.saturating_sub(1),
            Self::Down => (i + 1).min(last),
            Self::PageUp => i.saturating_sub(page),
            Self::PageDown => i.saturating_add(page).min(last),
        })
    }
}

impl Selection {
    pub(super) fn contains(&self, key: &RowKey) -> bool {
        self.keys.contains(key)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.keys.clear();
    }

    /// Drop keys whose rows are gone.
    fn retain(&mut self, model: &QueueModel, pending: &[PathBuf]) {
        if self.keys.is_empty() {
            return;
        }
        let rows: HashSet<_> = model.rows().iter().map(|r| r.key).collect();
        let pending: HashSet<_> = pending.iter().collect();
        self.keys.retain(|k| match k {
            RowKey::Row(key) => rows.contains(key),
            RowKey::Pending(path) => pending.contains(path),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::ListMove::{self, *};

    #[test]
    fn list_keys_stay_inside_the_list() {
        let at = |step: ListMove, current| step.target(current, 10, 4);
        assert_eq!(at(Home, Some(7)), Some(0));
        assert_eq!(at(End, Some(2)), Some(9));
        assert_eq!(at(Up, Some(0)), Some(0));
        assert_eq!(at(Down, Some(9)), Some(9));
        assert_eq!(at(Down, Some(3)), Some(4));
        assert_eq!(at(PageDown, Some(3)), Some(7));
        assert_eq!(at(PageDown, Some(8)), Some(9));
        assert_eq!(at(PageUp, Some(5)), Some(1));
        assert_eq!(at(PageUp, Some(2)), Some(0));
        // No current row yet: start at the top, or the bottom for End.
        assert_eq!(at(Down, None), Some(0));
        assert_eq!(at(PageUp, None), Some(0));
        assert_eq!(at(End, None), Some(9));
        // A stale row past the end counts as the last one.
        assert_eq!(at(Up, Some(20)), Some(8));
        assert_eq!(PageDown.target(Some(0), 3, 0), Some(1));
        assert_eq!(Home.target(None, 0, 4), None);
    }
}
