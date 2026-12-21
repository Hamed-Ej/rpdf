//! Navigation sidebar: Pages (thumbnails), Outline, Bookmarks and Search
//! results. In-flow (it pushes the document viewport rather than overlaying
//! it), resizable from its right edge, collapsible via the toolbar toggle or
//! Ctrl+B, and persisted across sessions.

use super::icons::Icon;
use super::*;

/// Move one selectable row, skipping outline headings without destinations.
fn step_row(
    current: Option<usize>,
    count: usize,
    delta: isize,
    selectable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let current = current.filter(|&i| i < count && selectable(i));
    let next = if delta < 0 {
        (0..current.unwrap_or(count)).rev().find(|&i| selectable(i))
    } else {
        (current.map_or(0, |i| i + 1)..count).find(|&i| selectable(i))
    };
    next.or(current)
}

impl ReaderView {
    /// The sidebar element, or `None` when closed / no document is open.
    pub(super) fn sidebar(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.rail_visible() || self.tabs.is_empty() {
            return None;
        }
        let width = self.rail_effective_width();
        // Only the body below the fixed mode switcher can scroll.
        let header = theme::SIDEBAR_TILE_H + 2.0 * theme::SPACE_2 + 1.0;
        let height = (self.canvas_size(window).1 - header).max(1.0);
        self.rail_view = height;

        let header = self.sidebar_header(theme, cx);
        let body: AnyElement = match self.sidebar_tab {
            SidebarTab::Pages => self.sidebar_pages(theme, window, cx, height),
            SidebarTab::Outline => self.sidebar_outline(theme, window, cx, height),
            SidebarTab::Bookmarks => self.sidebar_bookmarks(theme, window, cx, height),
            SidebarTab::Search => self.sidebar_search(theme, cx, height),
        };

        Some(
            div()
                .id("sidebar")
                .key_context("Rail")
                .track_focus(&self.rail_focus)
                .relative()
                .flex()
                .flex_col()
                .w(px(width))
                .flex_none()
                .h_full()
                .overflow_hidden()
                .bg(theme.sidebar)
                .border_r_1()
                .border_color(theme.hairline)
                .on_scroll(cx.listener(Self::on_rail_wheel))
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }

    fn sidebar_header(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut tabs: Vec<SidebarTab> = SidebarTab::SWITCHABLE.to_vec();
        if self.search.open {
            tabs.push(SidebarTab::Search);
        }
        let labels = self.rail_effective_width() >= 266.0 && !self.search.open;
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_1))
            .px(px(theme::SPACE_2))
            .py(px(theme::SPACE_2))
            .flex_none()
            .border_b_1()
            .border_color(theme.hairline);
        for tab in tabs {
            let active = tab == self.sidebar_tab;
            let icon = match tab {
                SidebarTab::Pages => Icon::Grid,
                SidebarTab::Outline => Icon::List,
                SidebarTab::Bookmarks => Icon::Bookmark,
                SidebarTab::Search => Icon::Search,
            };
            let id = match tab {
                SidebarTab::Pages => "sidebar-tab-pages",
                SidebarTab::Outline => "sidebar-tab-outline",
                SidebarTab::Bookmarks => "sidebar-tab-bookmarks",
                SidebarTab::Search => "sidebar-tab-search",
            };
            let tint = if active {
                theme.accent_text
            } else {
                theme.muted
            };
            let button = super::chrome::segment(id, active, theme)
                .gap(px(4.0))
                .h(px(theme::SIDEBAR_TILE_H))
                .flex_auto()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_sidebar_tab(tab, cx);
                    window.focus(&this.rail_focus, cx);
                }))
                .child(Icon::element(icon, 15.0, tint))
                .when(labels, |d| {
                    d.text_size(px(theme::TEXT_SIDEBAR))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tint)
                        .whitespace_nowrap()
                        .child(tab.label(self.language))
                });
            row = row.child(if labels {
                button
            } else {
                super::chrome::with_tooltip(button, tab.label(self.language), None, theme)
            });
        }
        row.into_any_element()
    }

    /// Thin invisible strip centred on the sidebar's right edge that drags its
    /// width. It lives in the body overlay above both the sidebar and canvas so
    /// the full strip is grabbable on either side of the divider.
    pub(super) fn resize_handle(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let left = self.rail_effective_width() - RESIZE_HANDLE_W * 0.5;
        div()
            .id("sidebar-resize")
            .absolute()
            .top_0()
            .left(px(left))
            .bottom_0()
            .w(px(RESIZE_HANDLE_W))
            .hover(move |style| style.bg(theme.accent_soft))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.resizing_rail = Some((event.position.x.as_f32(), this.rail_width));
                    this.hover_cursor = CursorStyle::ResizeLeftRight;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    pub(super) fn resize_rail_to(&mut self, x: f32, cx: &mut Context<Self>) {
        // `resizing_rail` stores the pointer x and sidebar width at grab time,
        // both in window coordinates anchored at the left edge. The sidebar's
        // right edge follows the pointer by the same delta, clamped to the
        // allowed width range on every move in either direction.
        let Some((grab_x, start_w)) = self.resizing_rail else {
            return;
        };
        let new_w = (start_w + (x - grab_x)).clamp(RAIL_MIN_W, RAIL_MAX_W);
        if (new_w - self.rail_width).abs() > 0.01 {
            self.rail_width = new_w;
            cx.notify();
        }
    }

    fn on_rail_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let pixels = match event.delta {
            ScrollDelta::Pixels(delta) => delta.y.as_f32(),
            ScrollDelta::Lines(lines) => lines.y * WHEEL_LINE,
        };
        self.scroll_tau = if event.delta.precise() {
            TRACKPAD_TAU
        } else {
            WHEEL_TAU
        };
        let max = (self.rail_content - self.rail_view).max(0.0);
        self.rail_target = (self.rail_target - pixels).clamp(0.0, max);
        self.rail_scrolling = true;
        self.last_tick.get_or_insert_with(Instant::now);
        cx.notify();
        cx.stop_propagation();
    }

    /// Move the sidebar target just enough to show `index`, if off-screen.
    fn reveal_index(&mut self, index: usize, layout: &RailLayout) {
        let Some(&top) = layout.tops.get(index) else {
            return;
        };
        self.reveal_row(top, layout.heights[index], layout.total);
    }

    fn reveal_row(&mut self, top: f32, row_height: f32, total: f32) {
        let bottom = top + row_height;
        let view = self.rail_view;
        if view <= 0.0 {
            return;
        }
        let max = (total - view).max(0.0);
        if top < self.rail_target {
            self.rail_target = (top - RAIL_TOP).max(0.0);
        } else if bottom > self.rail_target + view {
            self.rail_target = (bottom - view + RAIL_BOTTOM.min(24.0)).min(max);
        }
        self.rail_target = self.rail_target.clamp(0.0, max);
        if (self.rail_target - self.rail_offset).abs() > MIN_STEP {
            self.rail_scrolling = true;
            self.last_tick.get_or_insert_with(Instant::now);
        }
    }

    // ------------------------------------------------------------ pages view

    fn sidebar_pages(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
        height: f32,
    ) -> AnyElement {
        let active = self.active;
        let Some(tab) = self.tabs.get(active) else {
            return div().into_any_element();
        };
        let layout = tab.rail.clone();
        let current = tab.page;
        let count = layout.tops.len();
        if count == 0 {
            return div().into_any_element();
        }
        let mode = tab.mode;
        self.rail_content = layout.total;
        let max = (layout.total - height).max(0.0);
        self.rail_target = self.rail_target.clamp(0.0, max);
        self.rail_offset = self.rail_offset.clamp(0.0, max);

        // Follow the page being read once scrolling settles, unless the user
        // is scrubbing the sidebar by hand.
        if !self.scrolling && self.rail_page != Some(current) {
            self.rail_page = Some(current);
            if !self.rail_scrolling {
                self.reveal_index(current, &layout);
            }
        }
        let offset = self.rail_offset;

        // Visible slice with one item of runway each way.
        let (first, last) = layout.visible_range(offset, offset + height);
        let selection = self.rail_selection;
        let sidebar_w = self.rail_effective_width();
        let thumb_w = THUMB_W.min(sidebar_w - 32.0).max(80.0);
        let mut items: Vec<AnyElement> = Vec::with_capacity((last + 1).saturating_sub(first));
        // Thumbnails are scheduled by `schedule_tiles` at THUMB_W * dpr;
        // read that exact pixel width here.
        let dpr = window.scale_factor().max(1.0);
        let width_px = (THUMB_W * dpr).round().clamp(16.0, f32::from(u16::MAX)) as u16;
        for index in first..=last {
            let item_h = layout.heights[index];
            let thumb_h = (item_h - THUMB_LABEL_GAP - THUMB_LABEL_H).max(1.0);
            let kind = RenderKind::Thumb(ThumbKey {
                page: index as u32,
                width_px,
            });
            let image = self.tabs[active].touch_image(kind, mode);
            let is_current = index == current;
            let is_selected = selection == Some(index);

            let thumb: AnyElement = match image {
                Some(image) => img(image)
                    .w(px(thumb_w))
                    .h(px(thumb_w * thumb_h / THUMB_W))
                    .into_any_element(),
                None => div()
                    .w(px(thumb_w))
                    .h(px(thumb_w * thumb_h / THUMB_W))
                    .bg(theme.skeleton)
                    .into_any_element(),
            };

            items.push(
                div()
                    .absolute()
                    .top(px(layout.tops[index]))
                    .left_0()
                    .right_0()
                    .h(px(item_h))
                    .child(
                        div()
                            .id(("rail-item", index))
                            .mx(px(theme::SPACE_2))
                            .h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&this.rail_focus, cx);
                                this.rail_selection = Some(index);
                                this.scroll_to_page(index, window, cx);
                                cx.notify();
                            }))
                            .child(
                                div().flex().justify_center().child(
                                    div()
                                        .w(px(thumb_w + 4.0))
                                        .h(px(thumb_w * thumb_h / THUMB_W + 4.0))
                                        .rounded(px(8.0))
                                        .border_2()
                                        .border_color(if is_current || is_selected {
                                            theme.accent
                                        } else {
                                            theme.hairline
                                        })
                                        .overflow_hidden()
                                        .bg(theme.paper)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(!is_current && !is_selected, |this| {
                                            this.opacity(0.94)
                                        })
                                        .child(thumb),
                                ),
                            )
                            .child(
                                div()
                                    .mt(px(THUMB_LABEL_GAP))
                                    .h(px(THUMB_LABEL_H))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .h(px(theme::THUMB_BADGE_H))
                                            .min_w(px(28.0))
                                            .px(px(8.0))
                                            .rounded_full()
                                            .when(is_current, |this| {
                                                this.bg(theme.accent_dim)
                                                    .text_color(theme.accent_text)
                                            })
                                            .when(!is_current, |this| {
                                                this.bg(theme.surface).text_color(theme.muted)
                                            })
                                            .text_size(px(theme::TEXT_CAPTION))
                                            .font_features(tabular_numerals())
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(format!("{}", index + 1)),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .h(px(layout.total))
                    .children(items),
            )
            .child(self.rail_progress(theme, layout.total, height, offset))
            .into_any_element()
    }

    fn rail_progress(&self, theme: Theme, total: f32, height: f32, offset: f32) -> AnyElement {
        let max = (total - height).max(0.0);
        let progress = (total > height).then(|| {
            let track_h = (height - RAIL_TOP - RAIL_BOTTOM).max(1.0);
            let thumb_h = (height * track_h / total).clamp(24.0_f32.min(track_h), track_h);
            let ratio = (offset / max).clamp(0.0, 1.0);
            (thumb_h, RAIL_TOP + ratio * (track_h - thumb_h))
        });
        match progress {
            Some((thumb_h, thumb_y)) => div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .absolute()
                        .right(px(3.0))
                        .top(px(thumb_y))
                        .w(px(2.0))
                        .h(px(thumb_h))
                        .rounded_full()
                        .bg(theme.muted)
                        .opacity(0.4),
                )
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    // ---------------------------------------------------------- outline view

    fn sidebar_outline(
        &mut self,
        theme: Theme,
        _window: &mut Window,
        cx: &mut Context<Self>,
        height: f32,
    ) -> AnyElement {
        let active = self.active;
        let Some(tab) = self.tabs.get(active) else {
            return div().into_any_element();
        };
        let outline = tab.doc.outline();
        if outline.is_empty() {
            self.rail_content = height;
            return div()
                .flex_1()
                .flex()
                .items_start()
                .px(px(theme::SPACE_4))
                .pt(px(theme::SPACE_4))
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme.muted)
                        .child(i18n::pick(
                            self.language,
                            "This document has no outline.",
                            "Este documento não possui sumário.",
                        )),
                )
                .into_any_element();
        }
        let current = tab.page;
        let outline_len = outline.len();
        let total = RAIL_TOP + outline_len as f32 * OUTLINE_ROW_H + RAIL_BOTTOM;
        self.rail_content = total;
        let max = (total - height).max(0.0);
        self.rail_target = self.rail_target.clamp(0.0, max);
        self.rail_offset = self.rail_offset.clamp(0.0, max);
        let offset = self.rail_offset;

        let first = ((offset - RAIL_TOP) / OUTLINE_ROW_H).floor().max(0.0) as usize;
        let last = (((offset + height - RAIL_TOP) / OUTLINE_ROW_H).ceil() as usize + 1)
            .min(outline_len)
            .max(first + 1)
            .min(outline_len.max(1));

        let mut items: Vec<AnyElement> = Vec::with_capacity(last.saturating_sub(first));
        for (index, entry) in outline.iter().enumerate().take(last).skip(first) {
            let top = RAIL_TOP + index as f32 * OUTLINE_ROW_H;
            let page = entry.page;
            let depth = entry.depth;
            let is_current = page == Some(current);
            let clickable = page.is_some();
            let label = entry.title.clone();
            let mut row = div()
                .id(("outline-row", index))
                .absolute()
                .top(px(top))
                .left_0()
                .right_0()
                .h(px(OUTLINE_ROW_H))
                .flex()
                .items_center()
                .px(px(theme::SPACE_2))
                .text_size(px(theme::TEXT_LABEL))
                .text_color(if clickable {
                    if is_current { theme.accent } else { theme.ink }
                } else {
                    theme.muted
                })
                .font_weight(if is_current {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                });
            if self.rail_selection.map_or(is_current, |i| i == index) {
                row = row.bg(theme.accent_soft);
            }
            if clickable {
                let target = page.unwrap();
                row = row
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.rail_selection = Some(index);
                        this.navigate_to(target, window, cx);
                    }));
            }
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_1))
                    .pl(px(depth as f32 * 14.0))
                    .min_w(px(0.0))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(label),
                    )
                    .when_some(page, |this, p| {
                        this.child(
                            div()
                                .flex_none()
                                .text_size(px(theme::TEXT_CAPTION))
                                .font_features(tabular_numerals())
                                .text_color(theme.muted)
                                .child(format!("{}", p + 1)),
                        )
                    }),
            );
            items.push(row.into_any_element());
        }

        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.rail_focus, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .h(px(total))
                    .children(items),
            )
            .into_any_element()
    }

    // --------------------------------------------------------- bookmarks view

    fn sidebar_bookmarks(
        &mut self,
        theme: Theme,
        _window: &mut Window,
        cx: &mut Context<Self>,
        height: f32,
    ) -> AnyElement {
        let bookmarks = self.active_bookmarks();
        let Some(tab) = self.tabs.get(self.active) else {
            return div().into_any_element();
        };
        let total_pages = tab.doc.page_count();
        let current = tab.page;

        if bookmarks.is_empty() {
            self.rail_content = height;
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_2))
                .px(px(theme::SPACE_4))
                .pt(px(theme::SPACE_4))
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme.muted)
                        .child(i18n::pick(
                            self.language,
                            "No bookmarks yet.",
                            "Nenhum favorito ainda.",
                        )),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme.muted)
                        .child(i18n::pick(
                            self.language,
                            "Press Ctrl+D on a page to bookmark it.",
                            "Pressione Ctrl+D em uma página para favoritá-la.",
                        )),
                )
                .into_any_element();
        }

        let total = RAIL_TOP + bookmarks.len() as f32 * BOOKMARK_ROW_H + RAIL_BOTTOM;
        self.rail_content = total;
        let max = (total - height).max(0.0);
        self.rail_target = self.rail_target.clamp(0.0, max);
        self.rail_offset = self.rail_offset.clamp(0.0, max);
        let offset = self.rail_offset;

        let first = ((offset - RAIL_TOP) / BOOKMARK_ROW_H).floor().max(0.0) as usize;
        let last = (((offset + height - RAIL_TOP) / BOOKMARK_ROW_H).ceil() as usize + 1)
            .min(bookmarks.len())
            .max(first + 1)
            .min(bookmarks.len().max(1));

        let mut items: Vec<AnyElement> = Vec::new();
        for (index, bookmark) in bookmarks.iter().enumerate().take(last).skip(first) {
            let page_one_based = bookmark.page;
            let page = page_one_based
                .saturating_sub(1)
                .min(total_pages.saturating_sub(1));
            let top = RAIL_TOP + index as f32 * BOOKMARK_ROW_H;
            let is_current = page == current;
            items.push(
                div()
                    .id(("bookmark-row", index))
                    .absolute()
                    .top(px(top))
                    .left_0()
                    .right_0()
                    .h(px(BOOKMARK_ROW_H))
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .px(px(theme::SPACE_3))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .mx(px(theme::SPACE_1))
                    .when(
                        self.rail_selection.map_or(is_current, |i| i == index),
                        |this| this.bg(theme.accent_soft),
                    )
                    .text_size(px(theme::TEXT_LABEL))
                    .text_color(if is_current { theme.accent } else { theme.ink })
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.rail_selection = Some(index);
                        this.navigate_to(page, window, cx);
                    }))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(theme::TEXT_CAPTION))
                            .font_features(tabular_numerals())
                            .text_color(theme.muted)
                            .child(match self.language {
                                Language::En => format!("Page {page_one_based}"),
                                Language::PtBr => format!("Página {page_one_based}"),
                            }),
                    )
                    .child(
                        div()
                            .id(("bookmark-remove", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .ml_auto()
                            .rounded(px(4.0))
                            .text_color(theme.muted)
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.hover).text_color(theme.danger))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let path = this
                                    .tabs
                                    .get(this.active)
                                    .map(|t| t.path_display.clone())
                                    .unwrap_or_default();
                                if let Some(at) = this.bookmarks.iter().position(|b| {
                                    b.path == path.as_str() && b.page == page_one_based
                                }) {
                                    this.bookmarks.remove(at);
                                    this.rail_selection = None;
                                }
                                this.persist_state();
                                cx.notify();
                            }))
                            .child(super::icons::Icon::element(
                                super::icons::Icon::Close,
                                theme::ICON_SIZE_SMALL,
                                theme.muted,
                            )),
                    )
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.rail_focus, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .h(px(total))
                    .children(items),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------ search view

    fn sidebar_search(&mut self, theme: Theme, cx: &mut Context<Self>, height: f32) -> AnyElement {
        let tab_id = self.tabs.get(self.active).map(|tab| tab.id);
        let hits_len = if self.search.tab_id == tab_id.unwrap_or(0) {
            self.search.hits.len()
        } else {
            0
        };
        let current_hit = self.search.current;
        let spacing = RAIL_TOP;

        if hits_len == 0 {
            self.rail_content = height;
            let message = if self.search.query.is_empty() {
                i18n::pick(
                    self.language,
                    "Search the document with Ctrl+F.",
                    "Pesquise no documento com Ctrl+F.",
                )
            } else if self.search.tab_id == tab_id.unwrap_or(0)
                && self.search.scanned.len()
                    >= self
                        .tabs
                        .get(self.active)
                        .map(|t| t.doc.page_count())
                        .unwrap_or(0)
            {
                i18n::pick(self.language, "No results.", "Sem resultados.")
            } else {
                i18n::pick(self.language, "Searching…", "Pesquisando…")
            };
            return div()
                .flex_1()
                .flex()
                .items_start()
                .px(px(theme::SPACE_4))
                .pt(px(theme::SPACE_4))
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme.muted)
                        .child(message),
                )
                .into_any_element();
        }

        let total = spacing + hits_len as f32 * SEARCH_ROW_H + RAIL_BOTTOM;
        self.rail_content = total;
        let max = (total - height).max(0.0);
        self.rail_target = self.rail_target.clamp(0.0, max);
        self.rail_offset = self.rail_offset.clamp(0.0, max);
        let offset = self.rail_offset;

        // Follow a new result once, then allow the user to browse other rows.
        if self.search.revealed_row != current_hit
            && let Some(current) = current_hit
        {
            self.search.revealed_row = current_hit;
            self.reveal_row(spacing + current as f32 * SEARCH_ROW_H, SEARCH_ROW_H, total);
        }

        let first = ((offset - spacing) / SEARCH_ROW_H).floor().max(0.0) as usize;
        let last = (((offset + height - spacing) / SEARCH_ROW_H).ceil() as usize + 1)
            .min(hits_len)
            .max(first + 1)
            .min(hits_len.max(1));

        let active = self.active;
        let mut items: Vec<AnyElement> = Vec::with_capacity(last.saturating_sub(first));
        for index in first..last {
            let hit = self.search.hits[index];
            let top = spacing + index as f32 * SEARCH_ROW_H;
            let is_current = current_hit == Some(index);
            let snippet = self
                .tabs
                .get(active)
                .and_then(|tab| tab.texts.get(&hit.page))
                .map(|text| text.snippet(hit.start, hit.end, 48))
                .unwrap_or_else(|| (String::new(), 0, 0));
            let (line1, line2) = split_snippet(&snippet.0, snippet.1, snippet.2, theme);
            items.push(
                div()
                    .id(("search-item", index))
                    .absolute()
                    .top(px(top))
                    .left_0()
                    .right_0()
                    .h(px(SEARCH_ROW_H))
                    .px(px(theme::SPACE_1))
                    .child(
                        div()
                            .id(("search-row", index))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap(px(2.0))
                            .h_full()
                            .px(px(theme::SPACE_2))
                            .py(px(theme::SPACE_1))
                            .rounded(px(theme::RADIUS_CONTROL))
                            .when(is_current, |this| this.bg(theme.accent_soft))
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.search.current = Some(index);
                                if let Some(hit) = this.search.hits.get(index).copied() {
                                    this.scroll_to_hit(hit, cx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(theme::SPACE_2))
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .font_features(tabular_numerals())
                                    .child(
                                        div()
                                            .text_color(theme.muted)
                                            .child(format!("p. {}", hit.page + 1)),
                                    )
                                    .child(
                                        div()
                                            .text_color(if is_current {
                                                theme.accent
                                            } else {
                                                theme.muted
                                            })
                                            .child(format!("{}/{}", index + 1, hits_len)),
                                    ),
                            )
                            .child(line1)
                            .child(line2),
                    )
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.rail_focus, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .h(px(total))
                    .children(items),
            )
            .into_any_element()
    }

    // ------------------------------------------------------- rail keyboard

    pub(super) fn rail_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let current = self.rail_selection;
        match self.sidebar_tab {
            SidebarTab::Pages => {
                let layout = tab.rail.clone();
                let next = step_row(
                    current.or(Some(tab.page)),
                    tab.doc.page_count(),
                    delta,
                    |_| true,
                );
                self.rail_selection = next;
                if let Some(index) = next {
                    self.reveal_index(index, &layout);
                }
            }
            SidebarTab::Search => {
                self.search_step(delta, cx);
                return;
            }
            SidebarTab::Outline | SidebarTab::Bookmarks => {
                let (next, height) = if self.sidebar_tab == SidebarTab::Outline {
                    let rows = tab.doc.outline();
                    let current =
                        current.or_else(|| rows.iter().position(|row| row.page == Some(tab.page)));
                    (
                        step_row(current, rows.len(), delta, |i| rows[i].page.is_some()),
                        OUTLINE_ROW_H,
                    )
                } else {
                    let rows = self.active_bookmarks();
                    let current =
                        current.or_else(|| rows.iter().position(|row| row.page == tab.page + 1));
                    (
                        step_row(current, rows.len(), delta, |_| true),
                        BOOKMARK_ROW_H,
                    )
                };
                self.rail_selection = next;
                if let Some(index) = next {
                    self.reveal_row(RAIL_TOP + index as f32 * height, height, self.rail_content);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn rail_up(&mut self, _: &RailUp, _: &mut Window, cx: &mut Context<Self>) {
        self.rail_step(-1, cx);
    }

    pub(super) fn rail_down(&mut self, _: &RailDown, _: &mut Window, cx: &mut Context<Self>) {
        self.rail_step(1, cx);
    }

    pub(super) fn rail_activate(
        &mut self,
        _: &RailActivate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.sidebar_tab {
            SidebarTab::Pages => {
                if let Some(index) = self.rail_selection {
                    self.scroll_to_page(index, window, cx);
                }
            }
            SidebarTab::Outline | SidebarTab::Bookmarks => {
                let Some(row) = self.rail_selection else {
                    return;
                };
                let target = if self.sidebar_tab == SidebarTab::Outline {
                    self.tabs
                        .get(self.active)
                        .and_then(|tab| tab.doc.outline().get(row))
                        .and_then(|entry| entry.page)
                } else {
                    self.active_bookmarks()
                        .get(row)
                        .map(|b| b.page.saturating_sub(1))
                };
                if let Some(page) = target {
                    self.navigate_to(page, window, cx);
                }
            }
            SidebarTab::Search => {
                if let Some(hit) = self
                    .search
                    .current
                    .and_then(|i| self.search.hits.get(i))
                    .copied()
                {
                    self.scroll_to_hit(hit, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn rail_dismiss(
        &mut self,
        _: &RailDismiss,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}

/// Split a search snippet into two single lines, highlighting the match byte
/// range on the first line. Line 2 is the muted continuation.
fn split_snippet(text: &str, start: usize, end: usize, theme: Theme) -> (AnyElement, AnyElement) {
    let start = start.min(text.len());
    let end = end.min(text.len()).max(start);
    let before = &text[..start];
    let matched = &text[start..end];
    let mut line1 = div()
        .flex()
        .text_size(px(theme::TEXT_LABEL))
        .overflow_hidden()
        .whitespace_nowrap()
        .truncate();
    if !before.is_empty() {
        line1 = line1.child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .whitespace_nowrap()
                .text_color(theme.ink)
                .child(before.to_string()),
        );
    }
    if !matched.is_empty() {
        line1 = line1.child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .rounded(px(2.0))
                .bg(theme.search_hit_current)
                .text_color(theme.ink)
                .font_weight(FontWeight::MEDIUM)
                .child(matched.to_string()),
        );
    }
    let after = &text[end..];
    let line2 = div()
        .flex()
        .text_size(px(theme::TEXT_CAPTION))
        .overflow_hidden()
        .whitespace_nowrap()
        .truncate()
        .when(!after.is_empty(), |this| {
            this.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(theme.muted)
                    .child(after.to_string()),
            )
        })
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_color(theme.muted)
                .child(""),
        );
    (line1.into_any_element(), line2.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::step_row;

    #[test]
    fn keyboard_skips_headings_and_stops_at_list_edges() {
        let enabled = |i| i == 1 || i == 3;
        assert_eq!(step_row(None, 4, 1, enabled), Some(1));
        assert_eq!(step_row(Some(1), 4, 1, enabled), Some(3));
        assert_eq!(step_row(Some(3), 4, 1, enabled), Some(3));
        assert_eq!(step_row(Some(3), 4, -1, enabled), Some(1));
        assert_eq!(step_row(None, 0, -1, enabled), None);
        assert_eq!(step_row(Some(99), 2, -1, enabled), Some(1));
    }
}
