use super::chrome::{caret_bar, step_button};
use super::icons::Icon;
use super::*;

/// Keep a visible match stationary. For an oversized match, show its start.
fn reveal_match(start: f32, end: f32, current: f32, view: f32, max: f32) -> f32 {
    let margin = 24.0_f32.min(view * 0.25);
    let desired = if start >= current + margin && end <= current + view - margin {
        current
    } else if end - start > view - 2.0 * margin {
        start - margin
    } else {
        (start + end - view) * 0.5
    };
    desired.clamp(0.0, max)
}

impl ReaderView {
    /// Queue the next page whose text is missing: the nearest unextracted page
    /// in the visible slice first, and, while a search is open, every other
    /// page afterwards (starting at the page being read and wrapping around).
    pub(super) fn request_texts(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        let active = self.active;
        let search_wants_all = self.search.open && !self.search.query.is_empty();
        let candidate = {
            let Some(tab) = self.tabs.get_mut(active) else {
                return;
            };
            if tab.text_in_flight.is_some() {
                return;
            }
            if !search_wants_all
                && tab.selection.is_none()
                && tab.texts.len() > TEXT_KEEP_RADIUS * 2 + 16
            {
                tab.trim_texts(
                    TEXT_KEEP_RADIUS
                        .max(first.abs_diff(tab.page))
                        .max(last.abs_diff(tab.page)),
                );
            }
            let count = tab.doc.page_count();
            if count == 0 || tab.texts.len() + tab.text_failed.len() >= count {
                return;
            }
            let current = tab.page;
            let mut candidate: Option<(usize, usize)> = None;
            for index in first..=last.min(count.saturating_sub(1)) {
                if tab.texts.contains_key(&index) || tab.text_failed.contains(&index) {
                    continue;
                }
                let distance = index.abs_diff(current);
                if candidate.is_none_or(|(_, other)| distance < other) {
                    candidate = Some((index, distance));
                }
            }
            // Visible pages already have text, or none are left: keep prefetching
            // the rest in the background so selection and search can start
            // instantly. Search extracts every page; reading stays local to the
            // current page so a huge document does not spin the CPU.
            if candidate.is_none() {
                if search_wants_all {
                    if !tab.text_searching {
                        tab.text_searching = true;
                        tab.text_cursor = current % count;
                    }
                    let cursor = tab.text_cursor % count;
                    for step in 0..count {
                        let index = (cursor + step) % count;
                        if tab.texts.contains_key(&index) || tab.text_failed.contains(&index) {
                            continue;
                        }
                        candidate = Some((index, index.abs_diff(current)));
                        tab.text_cursor = (index + 1) % count;
                        break;
                    }
                } else {
                    tab.text_searching = false;
                    let lo = current.saturating_sub(4);
                    let hi = (current + 4).min(count - 1);
                    for index in lo..=hi {
                        if tab.texts.contains_key(&index) || tab.text_failed.contains(&index) {
                            continue;
                        }
                        candidate = Some((index, index.abs_diff(current)));
                        break;
                    }
                }
            }
            candidate
        };
        if let Some((index, _)) = candidate {
            self.request_text(index, cx);
        }
    }

    fn request_text(&mut self, index: usize, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        if tab.text_in_flight.is_some()
            || tab.texts.contains_key(&index)
            || tab.text_failed.contains(&index)
        {
            return;
        }
        tab.text_in_flight = Some(index);
        let tab_id = tab.id;
        let doc = tab.doc.clone();
        let task = cx
            .background_executor()
            .spawn(async move { doc.extract_text(index) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(position) = this.tabs.iter().position(|tab| tab.id == tab_id) else {
                    return;
                };
                let (active, visible, has_selection) = {
                    let tab = &mut this.tabs[position];
                    if tab.text_in_flight == Some(index) {
                        tab.text_in_flight = None;
                    }
                    match result {
                        Ok(text) => {
                            tab.texts.insert(index, Arc::new(text));
                        }
                        Err(_) => {
                            tab.text_failed.insert(index);
                        }
                    }
                    let visible = tab.live_layout.as_ref().is_some_and(|layout| {
                        layout
                            .visible_range(tab.offset, layout.viewport_h)
                            .contains(&index)
                    });
                    (this.active == position, visible, tab.selection.is_some())
                };
                if !active {
                    return;
                }
                let hits_added = this.fold_search_page(tab_id, index, cx);
                let search = &this.search;
                let searching = search.open && !search.query.is_empty();
                // Background prefetch normally targets off-screen pages: waking
                // the UI for those just repaints an identical frame. Search
                // progress is refreshed when hits arrive, on a coarse stride and
                // when the scan completes.
                let progress = searching
                    && (hits_added
                        || search.scanned.len().is_multiple_of(8)
                        || search.scanned.len() >= this.tabs[position].doc.page_count());
                if visible || has_selection || progress {
                    cx.notify();
                } else if searching {
                    // Continue scanning without relying on another paint.
                    let page = this.tabs[position].page;
                    this.request_texts(page, page, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Fold a newly extracted page into the active search results, keeping the
    /// current hit pointing at the same match and jumping to the first hit if
    /// there was none before.
    fn fold_search_page(&mut self, tab_id: u64, page: usize, cx: &mut Context<Self>) -> bool {
        if !self.search.open
            || self.search.query.is_empty()
            || self.search.tab_id != tab_id
            || self.search.scanned_query != self.search.query
            || self.search.scanned_options != self.search.options
            || self.search.scanned.contains(&page)
        {
            return false;
        }
        let found = match self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .and_then(|tab| tab.texts.get(&page))
        {
            Some(text) => text.find_normalized(&self.search.normalized_query, self.search.options),
            None => Vec::new(),
        };
        self.search.scanned.insert(page);
        let found_any = !found.is_empty();
        let jump = if !found_any {
            None
        } else {
            let new_hits: Vec<SearchHit> = found
                .into_iter()
                .map(|(start, end)| SearchHit { page, start, end })
                .collect();
            let previous = self
                .search
                .current
                .and_then(|index| self.search.hits.get(index))
                .copied();
            let at = self
                .search
                .hits
                .partition_point(|other| (other.page, other.start) < (page, 0));
            self.search.hits.splice(at..at, new_hits);
            match previous {
                Some(previous) => {
                    if let Some(index) = self.search.hits.iter().position(|hit| *hit == previous) {
                        self.search.current = Some(index);
                    }
                    None
                }
                None => {
                    self.search.current = Some(0);
                    self.search.hits.first().copied()
                }
            }
        };
        if let Some(hit) = jump {
            self.scroll_to_hit(hit, cx);
        }
        found_any
    }

    pub(super) fn reset_search(&mut self) {
        self.search = SearchState::default();
        // A full-document search extracts every page. Once search is closed,
        // keep only the local reading window (plus any selected pages) so a
        // large document does not retain every page's text cells forever.
        for tab in &mut self.tabs {
            tab.trim_texts(TEXT_KEEP_RADIUS);
        }
    }

    pub(super) fn search_config_matches(&self) -> bool {
        self.search.scanned_query == self.search.query
            && self.search.scanned_options == self.search.options
    }

    /// Recompute hits for the active tab from whatever page text is available.
    fn refresh_search(&mut self) {
        self.search.revealed_row = None;
        self.search.hits.clear();
        self.search.current = None;
        self.search.scanned.clear();
        self.search.scanned_query = self.search.query.clone();
        self.search.normalized_query =
            crate::text::normalize_query(&self.search.query, self.search.options.case_sensitive);
        self.search.scanned_options = self.search.options;
        let Some(tab) = self.tabs.get(self.active) else {
            self.search.tab_id = 0;
            return;
        };
        self.search.tab_id = tab.id;
        if self.search.query.is_empty() {
            return;
        }
        let normalized = &self.search.normalized_query;
        let mut hits = Vec::new();
        for (page, text) in &tab.texts {
            for (start, end) in text.find_normalized(normalized, self.search.options) {
                hits.push(SearchHit {
                    page: *page,
                    start,
                    end,
                });
            }
        }
        hits.sort_by_key(|hit| (hit.page, hit.start));
        self.search.scanned.extend(tab.texts.keys());
        self.search.scanned.extend(&tab.text_failed);
        self.search.hits = hits;
        if !self.search.hits.is_empty() {
            self.search.current = Some(0);
        }
    }

    pub(super) fn search_refresh_for_active(&mut self, jump: bool, cx: &mut Context<Self>) {
        if !self.search.open {
            return;
        }
        self.refresh_search();
        if jump
            && let Some(hit) = self
                .search
                .current
                .and_then(|index| self.search.hits.get(index))
                .copied()
        {
            self.scroll_to_hit(hit, cx);
        }
    }

    /// Bring a hit comfortably into view, but leave the viewport alone if it is
    /// already fully visible, so stepping through hits on one page is calm.
    pub(super) fn scroll_to_hit(&mut self, hit: SearchHit, cx: &mut Context<Self>) {
        let width = self.viewport_w;
        let height = self.viewport_h;
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        self.settle_zoom(width, height);
        let active = self.active;
        let Some(tab) = self.tabs.get(active) else {
            return;
        };
        if tab.id != self.search.tab_id {
            return;
        }
        let Some(text) = tab.texts.get(&hit.page).cloned() else {
            return;
        };
        let rects = text.range_rects(hit.start, hit.end);
        let Some(rect) = union_rect(&rects) else {
            return;
        };
        let layout = tab.compute_layout(width, height);
        let Some(page) = layout.page_rect(hit.page) else {
            return;
        };
        let y0 = page.top + rect[1] * layout.scale;
        let y1 = page.top + rect[3] * layout.scale;
        let x0 = page.x + rect[0] * layout.scale;
        let x1 = page.x + rect[2] * layout.scale;
        let x = reveal_match(x0, x1, tab.target_x, width, layout.max_x);
        let y = reveal_match(
            y0,
            y1,
            tab.target,
            height,
            (layout.total_h - height).max(0.0),
        );
        if x == tab.target_x && y == tab.target {
            return;
        }
        let tab = &mut self.tabs[active];
        tab.target_x = x;
        tab.target = y;
        self.scroll_tau = WHEEL_TAU;
        self.start_scrolling(cx);
    }

    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (w, h) = self.canvas_size(window);
        self.viewport_w = w;
        self.viewport_h = h;
        self.refresh_search();
        if let Some(hit) = self
            .search
            .current
            .and_then(|index| self.search.hits.get(index))
            .copied()
        {
            self.scroll_to_hit(hit, cx);
        }
        cx.notify();
    }

    fn toggle_search_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.options.case_sensitive = !self.search.options.case_sensitive;
        window.focus(&self.search_focus, cx);
        self.search_changed(window, cx);
    }

    fn toggle_search_whole_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.options.whole_word = !self.search.options.whole_word;
        window.focus(&self.search_focus, cx);
        self.search_changed(window, cx);
    }

    pub(super) fn search_open(
        &mut self,
        _: &SearchOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.is_empty() {
            return;
        }
        if self.fullscreen {
            self.set_fullscreen(false, window, cx);
        }
        if self.focus_mode {
            self.set_focus_mode(false, window, cx);
        }
        let already_open = self.search.open;
        if already_open {
            self.search.select_all = !self.search.query.is_empty();
        } else {
            self.search = SearchState {
                open: true,
                tab_id: self.tabs[self.active].id,
                ..SearchState::default()
            };
        }
        window.focus(&self.search_focus, cx);
        cx.notify();
    }

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.open && self.search.query.is_empty() {
            return;
        }
        self.reset_search();
        if self.sidebar_tab == SidebarTab::Search {
            self.set_sidebar_tab(SidebarTab::Pages, cx);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn search_dismiss(
        &mut self,
        _: &SearchDismiss,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_search(window, cx);
    }

    pub(super) fn search_next(&mut self, _: &SearchNext, _: &mut Window, cx: &mut Context<Self>) {
        self.search_step(1, cx);
    }

    pub(super) fn search_prev(&mut self, _: &SearchPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.search_step(-1, cx);
    }

    pub(super) fn search_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.search.hits.len();
        if len == 0 {
            return;
        }
        let next = match self.search.current {
            Some(index) => (index as isize + delta).rem_euclid(len as isize) as usize,
            None if delta >= 0 => 0,
            None => len - 1,
        };
        self.search.current = Some(next);
        let hit = self.search.hits[next];
        self.scroll_to_hit(hit, cx);
        cx.notify();
    }

    pub(super) fn search_backspace(
        &mut self,
        _: &SearchBackspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search.select_all {
            self.search.query.clear();
            self.search.caret = 0;
            self.search.select_all = false;
            self.search_changed(window, cx);
            return;
        }
        if self.search.caret == 0 {
            return;
        }
        let start = prev_char_boundary(&self.search.query, self.search.caret);
        self.search
            .query
            .replace_range(start..self.search.caret, "");
        self.search.caret = start;
        self.search_changed(window, cx);
    }

    pub(super) fn search_delete(
        &mut self,
        _: &SearchDelete,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search.select_all {
            self.search.query.clear();
            self.search.caret = 0;
            self.search.select_all = false;
            self.search_changed(window, cx);
            return;
        }
        if self.search.caret >= self.search.query.len() {
            return;
        }
        let end = next_char_boundary(&self.search.query, self.search.caret);
        self.search.query.replace_range(self.search.caret..end, "");
        self.search_changed(window, cx);
    }

    pub(super) fn search_left(&mut self, _: &SearchLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = prev_char_boundary(&self.search.query, self.search.caret);
        cx.notify();
    }

    pub(super) fn search_right(&mut self, _: &SearchRight, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = next_char_boundary(&self.search.query, self.search.caret);
        cx.notify();
    }

    pub(super) fn search_home(&mut self, _: &SearchHome, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = 0;
        cx.notify();
    }

    pub(super) fn search_end(&mut self, _: &SearchEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = self.search.query.len();
        cx.notify();
    }

    pub(super) fn search_select_all(
        &mut self,
        _: &SearchSelectAll,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.search.query.is_empty() {
            self.search.select_all = true;
            cx.notify();
        }
    }

    pub(super) fn search_copy(&mut self, _: &SearchCopy, _: &mut Window, cx: &mut Context<Self>) {
        if self.search.select_all && !self.search.query.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.search.query.clone()));
        }
    }

    pub(super) fn search_paste(
        &mut self,
        _: &SearchPaste,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(text) = item.text() else {
            return;
        };
        let clean: String = text
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect();
        if clean.is_empty() {
            return;
        }
        if self.search.select_all {
            self.search.query.clear();
            self.search.caret = 0;
            self.search.select_all = false;
        }
        let at = floor_char_boundary(&self.search.query, self.search.caret);
        self.search.query.insert_str(at, &clean);
        self.search.caret = at + clean.len();
        self.search_changed(window, cx);
    }

    fn search_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control
            || keystroke.modifiers.alt
            || keystroke.modifiers.platform
            || keystroke.modifiers.function
        {
            return;
        }
        let Some(text) = keystroke.key_char.as_deref() else {
            return;
        };
        let clean: String = text.chars().filter(|ch| !ch.is_control()).collect();
        if clean.is_empty() {
            return;
        }
        if self.search.select_all {
            self.search.query.clear();
            self.search.caret = 0;
            self.search.select_all = false;
        }
        let at = floor_char_boundary(&self.search.query, self.search.caret);
        self.search.query.insert_str(at, &clean);
        self.search.caret = at + clean.len();
        self.search_changed(window, cx);
        cx.stop_propagation();
    }

    /// The floating search field at the top-right of the canvas.
    pub(super) fn search_bar(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.search_focus.is_focused(window);
        let query = &self.search.query;
        let select_all = self.search.select_all && !query.is_empty();
        let caret = floor_char_boundary(query, self.search.caret);
        let (before, after) = if select_all {
            ("", "")
        } else {
            (&query[..caret], &query[caret..])
        };

        let input = div()
            .flex()
            .items_center()
            .flex_1()
            .min_w(px(56.0))
            .overflow_hidden()
            .text_size(px(theme::TEXT_LABEL))
            .text_color(theme.ink)
            .when(query.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .when(focused, |this| this.child(caret_bar(theme)))
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_color(theme.muted)
                                .child(i18n::pick(
                                    self.language,
                                    "Search in document...",
                                    "Pesquisar no documento...",
                                )),
                        ),
                )
            })
            .when(!query.is_empty() && select_all, |this| {
                this.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .rounded(px(3.0))
                        .bg(theme.accent_soft)
                        .px(px(2.0))
                        .child(query.clone()),
                )
            })
            .when(!query.is_empty() && !select_all, |this| {
                this.when(!before.is_empty(), |this| {
                    this.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .child(before.to_string()),
                    )
                })
                .when(focused, |this| this.child(caret_bar(theme)))
                .when(!after.is_empty(), |this| {
                    this.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .child(after.to_string()),
                    )
                })
            });

        let total = self.search.hits.len();
        let current = self.search.current;
        let has_query = !query.is_empty();
        let page_count = self
            .tabs
            .get(self.active)
            .map(|tab| tab.doc.page_count())
            .unwrap_or(0);
        let scanning = !query.is_empty()
            && self.search.tab_id == self.tabs.get(self.active).map(|tab| tab.id).unwrap_or(0)
            && self.search_config_matches()
            && self.search.scanned.len() < page_count;
        let count = (!query.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .flex_none()
                .text_size(px(theme::TEXT_CAPTION))
                .font_features(tabular_numerals())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_color(if current.is_some() {
                                    theme.search_accent
                                } else {
                                    theme.muted
                                })
                                .child(format!("{}", current.map(|i| i + 1).unwrap_or(0))),
                        )
                        .child(div().text_color(theme.muted).child(i18n::pick(
                            self.language,
                            "of",
                            "de",
                        )))
                        .child(div().text_color(theme.muted).child(format!("{total}"))),
                )
                .when(scanning, |this| {
                    this.child(div().text_color(theme.muted).child(format!(
                        "· {}/{}",
                        self.search.scanned.len().min(page_count),
                        page_count
                    )))
                })
        });

        let case_on = self.search.options.case_sensitive;
        let word_on = self.search.options.whole_word;
        let toggle = |id: &'static str, label: &'static str, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .h(px(20.0))
                .min_w(px(22.0))
                .px(px(5.0))
                .flex_none()
                .rounded(px(5.0))
                .text_size(px(theme::TEXT_CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { theme.accent } else { theme.muted })
                .when(on, |this| this.bg(theme.accent_soft))
                .cursor_pointer()
                .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
                .child(label)
        };

        let can_step = total > 0;
        let prev = step_button(
            "search-prev",
            Icon::ChevronLeft,
            can_step,
            theme,
            cx.listener(|this, _, window, cx| this.search_prev(&SearchPrev, window, cx)),
        );
        let next = step_button(
            "search-next",
            Icon::ChevronRight,
            can_step,
            theme,
            cx.listener(|this, _, window, cx| this.search_next(&SearchNext, window, cx)),
        );
        let close = div()
            .id("search-close")
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
            .flex_none()
            .rounded_full()
            .text_size(px(10.0))
            .text_color(theme.muted)
            .cursor_pointer()
            .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
            .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child(Icon::element(
                Icon::Close,
                theme::ICON_SIZE_SMALL,
                theme.muted,
            ));

        let case_button = toggle("search-case", "Aa", case_on)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_search_case(window, cx)));
        let word_button = toggle("search-word", "ab", word_on)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_search_whole_word(window, cx)));

        div()
            .id("search-bar")
            .key_context("Search")
            .track_focus(&self.search_focus)
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(theme::CONTROL_H))
            .flex_1()
            .min_w(px(112.0))
            .max_w(px(if has_query { 320.0 } else { 220.0 }))
            .pl(px(theme::SPACE_3))
            .pr(px(theme::SPACE_2))
            .rounded_full()
            .bg(theme.surface)
            .border_1()
            .border_color(if focused {
                theme.accent
            } else {
                theme.hairline
            })
            .hover(move |style| style.border_color(theme.hairline))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    if !this.search.open {
                        let tab_id = this.tabs.get(this.active).map(|tab| tab.id).unwrap_or(0);
                        this.search = SearchState {
                            open: true,
                            tab_id,
                            ..SearchState::default()
                        };
                    }
                    window.focus(&this.search_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::search_key_down))
            .child(Icon::element(Icon::Search, 16.0, theme.muted))
            .child(input)
            .when(has_query, |this| {
                this.child(case_button)
                    .child(word_button)
                    .children(count)
                    .child(prev)
                    .child(next)
            })
            .when(has_query || focused, |this| this.child(close))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::reveal_match;

    #[test]
    fn search_reveals_offscreen_columns_without_moving_visible_lines() {
        assert_eq!(reveal_match(900., 940., 0., 400., 1000.), 720.);
        assert_eq!(reveal_match(100., 130., 50., 400., 1000.), 50.);
        assert_eq!(reveal_match(10., 40., 700., 400., 1000.), 0.);
        assert_eq!(reveal_match(1350., 1390., 0., 400., 1000.), 1000.);
        assert_eq!(reveal_match(300., 900., 0., 400., 1000.), 276.);
    }
}
