//! Pointer and keyboard input: text selection (cross-page), link hover and
//! activation, scrollbar/rail drags, chrome reveal tracking, and the
//! action handlers that the key bindings dispatch to. All hit-testing goes
//! through the same `PageLayout` the canvas renders with, in window
//! coordinates minus the fixed chrome and sidebar.

use super::*;

fn append_digits(edit: &mut String, fresh: &mut bool, text: &str) {
    for digit in text.chars().filter(char::is_ascii_digit) {
        if std::mem::take(fresh) {
            edit.clear();
        }
        edit.push(digit);
    }
}

impl ReaderView {
    /// Page under a window-space point, with the point in that page's display
    /// coordinates. Shared by selection hit-testing, link hover and mouse-down
    /// so all three agree on the same layout and geometry.
    fn page_point_at(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        let (width, height) = (self.viewport_w, self.viewport_h);
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let tab = self.tabs.get(self.active)?;
        let computed;
        let layout = match &tab.live_layout {
            Some(layout)
                if (layout.viewport_w - width).abs() < 0.01
                    && (layout.viewport_h - height).abs() < 0.01 =>
            {
                layout
            }
            _ => {
                computed = tab.compute_layout(width, height);
                &computed
            }
        };
        if layout.pages.is_empty() {
            return None;
        }
        let rail_w = self.rail_effective_width();
        let cy = (y - self.chrome_top()) + tab.offset;
        let page = layout.page_at(cy);
        let card = layout.pages[page];
        let cx = (x - rail_w) + tab.offset_x;
        let px = (cx - card.x) / layout.scale;
        let py = (cy - card.top) / layout.scale;
        Some((page, px, py))
    }

    fn link_in_page(&self, page: usize, px: f32, py: f32) -> Option<(usize, usize)> {
        let tab = self.tabs.get(self.active)?;
        tab.doc
            .links(page)
            .iter()
            .position(|link| {
                px >= link.rect[0] && px <= link.rect[2] && py >= link.rect[1] && py <= link.rect[3]
            })
            .map(|index| (page, index))
    }

    /// Cell under a window-space point. Without `clamp` the point must land
    /// inside a page; with it, points outside map to the nearest cell, which
    /// is what a selection drag wants.
    pub(super) fn hit_cell_at(&self, x: f32, y: f32, clamp: bool) -> Option<(usize, u32)> {
        let (page, px, py) = self.page_point_at(x, y)?;
        let tab = self.tabs.get(self.active)?;
        let (base_w, base_h) = tab.doc.page_size(page).unwrap_or((612.0, 792.0));
        if !clamp && !(px >= 0.0 && px <= base_w && py >= 0.0 && py <= base_h) {
            return None;
        }
        let text = tab.texts.get(&page)?;
        Some((page, text.hit_test(px, py)?))
    }

    /// Link under a window-space point, if any.
    fn link_at(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (page, px, py) = self.page_point_at(x, y)?;
        self.link_in_page(page, px, py)
    }

    /// Mouse down on the page canvas: focus the reader, follow a link under
    /// the pointer, else start/extend/replace the text selection. Clicking
    /// off the text clears the selection.
    pub(super) fn on_canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.zoom_menu = false;
        self.highlight_menu = false;
        self.overflow_menu = false;
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        self.drag_pointer = Some((x, y));

        if event.click_count <= 1
            && let Some((page, link_index)) = self.link_at(x, y)
            && let Some(tab) = self.tabs.get(self.active)
            && let Some(link) = tab.doc.links(page).get(link_index)
        {
            match &link.target {
                LinkTarget::Page(target) => {
                    let target = *target;
                    self.navigate_to(target, window, cx);
                    return;
                }
                LinkTarget::Uri(uri) => {
                    self.external_link = Some(uri.clone());
                    cx.notify();
                    return;
                }
                LinkTarget::Unsupported => {}
            }
        }

        let hit = self.hit_cell_at(x, y, false);
        let mut start_drag = false;
        let mut notify = false;
        let active = self.active;
        if let Some(tab) = self.tabs.get_mut(active) {
            match hit {
                Some((page, cell)) => {
                    let pos = DocPos { page, cell };
                    let selection = if event.click_count >= 3 {
                        tab.texts.get(&page).map(|text| {
                            let (a, b) = text.line_at(cell);
                            Selection {
                                anchor: DocPos { page, cell: a },
                                focus: DocPos { page, cell: b },
                            }
                        })
                    } else if event.click_count == 2 {
                        tab.texts.get(&page).map(|text| {
                            let (a, b) = text.word_at(cell);
                            Selection {
                                anchor: DocPos { page, cell: a },
                                focus: DocPos { page, cell: b },
                            }
                        })
                    } else {
                        start_drag = true;
                        Some(Selection {
                            anchor: pos,
                            focus: pos,
                        })
                    };
                    if let Some(selection) = selection
                        && tab.selection != Some(selection)
                    {
                        tab.selection = Some(selection);
                        notify = true;
                    }
                }
                None => {
                    if tab.selection.take().is_some() {
                        notify = true;
                    }
                }
            }
        }
        self.selecting = start_drag;
        if notify {
            cx.notify();
        }
    }

    /// Continue a text-selection drag while the left button is held. Unlike
    /// v2 the selection may span pages: the focus follows the nearest cell
    /// anywhere in the document.
    fn selection_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        self.drag_pointer = Some((x, y));
        if self.refresh_drag_focus() {
            cx.notify();
        }
    }

    /// Recompute the selection focus from the stored drag pointer. Runs both
    /// during plain drags and while auto-scrolling near the viewport edge
    /// keeps the drag alive. Returns whether the focus moved.
    pub(super) fn refresh_drag_focus(&mut self) -> bool {
        if !self.selecting {
            return false;
        }
        let Some((x, y)) = self.drag_pointer else {
            return false;
        };
        let Some((page, cell)) = self.hit_cell_at(x, y, true) else {
            return false;
        };
        let active = self.active;
        let focus = DocPos { page, cell };
        if let Some(tab) = self.tabs.get_mut(active)
            && let Some(selection) = tab.selection.as_mut()
            && selection.focus != focus
        {
            selection.focus = focus;
            return true;
        }
        false
    }

    /// Track the pointer for link hover/cursors, sidebar resizing, scrollbar
    /// drags and selection drags — all from the root, so drags survive leaving
    /// their originating strip.
    pub(super) fn on_pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let y = event.position.y.as_f32();
        let x = event.position.x.as_f32();

        // Sidebar resize drag. The root handler owns the motion, so the drag
        // keeps working after the pointer leaves the narrow edge strip.
        if let Some((grab_x, start_width)) = self.resizing_rail {
            if event.pressed_button == Some(MouseButton::Left) {
                // Give the minimum width a little travel before snapping closed.
                if self.rail_open && start_width + x - grab_x < RAIL_MIN_W - 24.0 {
                    self.resizing_rail = None;
                    self.hover_cursor = CursorStyle::Arrow;
                    self.rail_width = start_width;
                    self.toggle_rail(&ToggleRail, window, cx);
                    return;
                }
                self.resize_rail_to(x, cx);
                if self.hover_cursor != CursorStyle::ResizeLeftRight {
                    self.hover_cursor = CursorStyle::ResizeLeftRight;
                    cx.notify();
                }
                return;
            }
            self.resizing_rail = None;
            self.persist_state();
            cx.notify();
        }

        // Link hover (skipped while a selection drag owns the pointer). The
        // page lookup is shared by link and text hit-testing, and points over
        // chrome or the sidebar never map into the scrolled document.
        if !self.selecting {
            let rail_w = self.rail_effective_width();
            let window_size = window.bounds().size;
            let over_chrome =
                x < rail_w || y < self.chrome_top() || y >= window_size.height.as_f32();
            let (link, cursor) = if over_chrome {
                (None, CursorStyle::Arrow)
            } else if let Some((page, px, py)) = self.page_point_at(x, y) {
                let link = self.link_in_page(page, px, py);
                let over_text = self
                    .tabs
                    .get(self.active)
                    .filter(|tab| {
                        tab.doc
                            .page_size(page)
                            .is_some_and(|(w, h)| px >= 0.0 && px <= w && py >= 0.0 && py <= h)
                    })
                    .and_then(|tab| tab.texts.get(&page))
                    .and_then(|text| text.hit_test(px, py))
                    .is_some();
                let cursor = if link.is_some() {
                    CursorStyle::PointingHand
                } else if over_text {
                    CursorStyle::IBeam
                } else {
                    CursorStyle::Arrow
                };
                (link, cursor)
            } else {
                (None, CursorStyle::Arrow)
            };
            if self.hover_link != link || self.hover_cursor != cursor {
                self.hover_link = link;
                self.hover_cursor = cursor;
                cx.notify();
            }
        }

        self.scrollbar_drag(event, window, cx);
        self.selection_drag(event, cx);
    }

    /// A drag that leaves the window never sees its mouse-up, so drop it here.
    pub(super) fn leave_window(
        &mut self,
        _: &MouseExitEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resized = self.resizing_rail.take().is_some();
        let ended =
            self.scrollbar.grab.take().is_some() | std::mem::take(&mut self.selecting) | resized;
        self.drag_pointer = None;
        if resized {
            self.persist_state();
        }
        if ended {
            cx.notify();
        }
    }

    /// Any mouse-down outside a menu or its trigger dismisses open menus.
    pub(super) fn root_mouse_down(
        &mut self,
        _: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let over = std::mem::take(&mut self.overflow_menu);
        let zoom = std::mem::take(&mut self.zoom_menu);
        let highlight = std::mem::take(&mut self.highlight_menu);
        if over || zoom || highlight {
            cx.notify();
        }
    }

    /// Open PDFs dropped from the file manager onto the window as tabs.
    pub(super) fn drop_files(
        &mut self,
        paths: &ExternalPaths,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette = None;
        let files: Vec<PathBuf> = paths
            .paths()
            .iter()
            .filter(|path| path.is_file())
            .cloned()
            .collect();
        for path in files {
            self.load(path, cx);
        }
    }

    /// Mouse-up anywhere ends scrollbar, selection and resize drags.
    pub(super) fn release_drag(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let released = self.scrollbar.grab.take().is_some();
        let stopped_drag = std::mem::take(&mut self.selecting);
        let stopped_resize = self.resizing_rail.take().is_some();
        if stopped_resize || released {
            self.persist_state();
        }
        if released || stopped_drag || stopped_resize {
            if stopped_resize {
                self.hover_cursor = CursorStyle::Arrow;
            }
            cx.notify();
        }
    }

    // ------------------------------------------------------------- selection

    pub(super) fn copy_selection(
        &mut self,
        _: &CopySelection,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let Some(selection) = tab.selection else {
            return;
        };
        if selection.is_empty() {
            return;
        }
        let (a, b) = selection.ordered();
        let mut parts: Vec<String> = Vec::new();
        for page in a.page..=b.page {
            let Some(text) = tab.texts.get(&page) else {
                continue;
            };
            if let Some((start, end)) = selection_range_on_page(selection, page, text.cells.len()) {
                let chunk = text.text_range(start, end);
                if !chunk.is_empty() {
                    parts.push(chunk);
                }
            }
        }
        let copied = parts.join("\n");
        if !copied.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(copied));
        }
    }

    /// Ctrl+A selects all extracted text in the document. Pages whose text
    /// has not been extracted yet are skipped by the range helper and fill
    /// in as extraction arrives.
    pub(super) fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let count = tab.doc.page_count();
        if count == 0 {
            return;
        }
        let last_page = count - 1;
        let last_cell = tab
            .texts
            .get(&last_page)
            .map(|text| text.cells.len().saturating_sub(1) as u32)
            .unwrap_or(0);
        tab.selection = Some(Selection {
            anchor: DocPos { page: 0, cell: 0 },
            focus: DocPos {
                page: last_page,
                cell: last_cell,
            },
        });
        self.selecting = false;
        cx.notify();
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        let active = self.active;
        if let Some(tab) = self.tabs.get_mut(active)
            && tab.selection.take().is_some()
        {
            cx.notify();
        }
        self.selecting = false;
    }

    // --------------------------------------------------------------- actions

    /// Esc priority: cancel in-progress edits, close popovers/dialogs, close
    /// search, then clear the text selection.
    pub(super) fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        if self.external_link.is_some() {
            self.external_link = None;
            cx.notify();
            return;
        }
        if self.settings_open {
            self.settings_open = false;
            cx.notify();
            return;
        }
        if self.zoom_menu || self.highlight_menu || self.overflow_menu {
            self.zoom_menu = false;
            self.highlight_menu = false;
            self.overflow_menu = false;
            cx.notify();
            return;
        }
        if self.zoom_edit.is_some() {
            self.zoom_edit = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        if self.pill_edit.is_some() {
            self.pill_edit = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
            return;
        }
        if self.fullscreen {
            self.set_fullscreen(false, window, cx);
            return;
        }
        if self.focus_mode {
            self.set_focus_mode(false, window, cx);
            return;
        }
        if self.search.open {
            self.close_search(window, cx);
        } else {
            self.clear_selection(cx);
        }
    }

    pub(super) fn first_page(
        &mut self,
        _: &FirstPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_to_page(0, window, cx);
        cx.notify();
    }

    pub(super) fn last_page(&mut self, _: &LastPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let count = tab.doc.page_count();
        if count > 0 {
            self.scroll_to_page(count - 1, window, cx);
            cx.notify();
        }
    }

    pub(super) fn fit_width_action(
        &mut self,
        _: &FitWidthAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_zoom(ZoomMode::FitWidth, 1.0, None, window, cx);
    }

    pub(super) fn fit_page_action(
        &mut self,
        _: &FitPageAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_zoom(ZoomMode::FitPage, 1.0, None, window, cx);
    }

    pub(super) fn toggle_fullscreen(
        &mut self,
        _: &ToggleFullscreen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = !self.fullscreen;
        self.set_fullscreen(next, window, cx);
    }

    /// Enter or leave presentation fullscreen. Fullscreen hides every band of
    /// chrome and stretches the window over the display, so only the PDF page
    /// remains visible. Exiting restores the normal frame.
    pub(super) fn set_fullscreen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen == on {
            return;
        }
        self.fullscreen = on;
        if on {
            self.focus_mode = false;
        }
        window.toggle_fullscreen();
        self.zoom_menu = false;
        self.highlight_menu = false;
        self.overflow_menu = false;
        self.zoom_edit = None;
        self.zoom_fresh = false;
        self.pill_edit = None;
        self.pill_fresh = false;
        self.selecting = false;
        self.drag_pointer = None;
        self.hover_link = None;
        self.hover_cursor = CursorStyle::Arrow;
        self.resizing_rail = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn toggle_focus_mode(
        &mut self,
        _: &ToggleFocusMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = !self.focus_mode;
        self.set_focus_mode(next, window, cx);
    }

    /// Enter or leave windowed focus mode. The window keeps its normal size
    /// and title bar, while the toolbar, sidebar, status bar and scrollbar are
    /// hidden so the page fills the rest of the window.
    pub(super) fn set_focus_mode(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_mode == on {
            return;
        }
        if on && self.fullscreen {
            self.set_fullscreen(false, window, cx);
        }
        if on && (self.search.open || !self.search.query.is_empty()) {
            self.reset_search();
            if self.sidebar_tab == SidebarTab::Search {
                self.set_sidebar_tab(SidebarTab::Pages, cx);
            }
        }
        self.focus_mode = on;
        self.zoom_menu = false;
        self.highlight_menu = false;
        self.overflow_menu = false;
        self.zoom_edit = None;
        self.zoom_fresh = false;
        self.pill_edit = None;
        self.pill_fresh = false;
        self.selecting = false;
        self.drag_pointer = None;
        self.hover_link = None;
        self.hover_cursor = CursorStyle::Arrow;
        self.resizing_rail = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Ctrl+Shift+D cycles the page themes (Normal → Dim → Dark → Sepia).
    pub(super) fn toggle_night(&mut self, _: &ToggleNight, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let next = match tab.mode {
            ReadingMode::Normal => ReadingMode::Dim,
            ReadingMode::Dim => ReadingMode::Dark,
            ReadingMode::Dark => ReadingMode::Sepia,
            ReadingMode::Sepia => ReadingMode::Normal,
        };
        self.set_mode(next, cx);
    }

    pub(super) fn toggle_bookmark_action(
        &mut self,
        _: &ToggleBookmark,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_bookmark(cx);
    }

    pub(super) fn toggle_highlight_action(
        &mut self,
        _: &ToggleHighlight,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_highlight(cx);
    }

    pub(super) fn toggle_rail(
        &mut self,
        _: &ToggleRail,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.is_empty() || self.fullscreen || self.focus_mode {
            return;
        }
        let from = self.rail_fraction();
        self.rail_open = !self.rail_open;
        self.begin_rail_anim(from);
        self.zoom_menu = false;
        self.highlight_menu = false;
        self.overflow_menu = false;

        if self.rail_open {
            let page = self.tabs[self.active].page;
            self.rail_selection = (self.sidebar_tab == SidebarTab::Pages).then_some(page);
            self.rail_page = None;
            window.focus(&self.rail_focus, cx);
        } else {
            self.rail_selection = None;
            window.focus(&self.focus_handle, cx);
        }
        self.persist_state();
        cx.notify();
    }

    pub(super) fn set_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        self.sidebar_tab = tab;
        self.rail_selection = None;
        self.search.revealed_row = None;
        self.rail_offset = 0.0;
        self.rail_target = 0.0;
        self.rail_scrolling = false;
        self.rail_page = None;
        self.persist_state();
        cx.notify();
    }

    // ------------------------------------------------------------ page field

    pub(super) fn pill_backspace(
        &mut self,
        _: &PillBackspace,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pill_fresh {
            self.pill_fresh = false;
            self.pill_edit = Some(String::new());
        } else if let Some(edit) = self.pill_edit.as_mut() {
            edit.pop();
        }
        cx.notify();
    }

    pub(super) fn pill_commit(
        &mut self,
        _: &PillCommit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = self.pill_edit.take();
        self.pill_fresh = false;
        window.focus(&self.focus_handle, cx);
        let Some(text) = edit else {
            cx.notify();
            return;
        };
        let Some(tab) = self.tabs.get(self.active) else {
            cx.notify();
            return;
        };
        let count = tab.doc.page_count();
        if count == 0 {
            cx.notify();
            return;
        }
        match text.trim().parse::<usize>() {
            Ok(n) if n >= 1 => {
                let index = (n - 1).min(count - 1);
                self.scroll_to_page(index, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn pill_cancel(
        &mut self,
        _: &PillCancel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pill_edit = None;
        self.pill_fresh = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Typed characters for the page field (digits only, appended at the
    /// caret; the first keystroke replaces the pre-filled page number).
    pub(super) fn pill_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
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
        if let Some(edit) = self.pill_edit.as_mut() {
            append_digits(edit, &mut self.pill_fresh, text);
        }
        cx.stop_propagation();
        cx.notify();
    }

    // ------------------------------------------------------------ zoom field

    fn zoom_backspace(&mut self, cx: &mut Context<Self>) {
        if self.zoom_fresh {
            self.zoom_fresh = false;
            self.zoom_edit = Some(String::new());
        } else if let Some(edit) = self.zoom_edit.as_mut() {
            edit.pop();
        }
        cx.notify();
    }

    fn zoom_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edit = self.zoom_edit.take();
        self.zoom_fresh = false;
        window.focus(&self.focus_handle, cx);
        let Some(text) = edit else {
            cx.notify();
            return;
        };
        let digits: String = text.chars().filter(|ch| ch.is_ascii_digit()).collect();
        if let Ok(percent) = digits.parse::<f32>()
            && percent > 0.0
        {
            let scale = (percent / 100.0).clamp(MIN_SCALE, MAX_SCALE);
            self.set_zoom(ZoomMode::Fixed, scale, None, window, cx);
            return;
        }
        cx.notify();
    }

    fn zoom_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_edit = None;
        self.zoom_fresh = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn zoom_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "backspace" {
            cx.stop_propagation();
            self.zoom_backspace(cx);
            return;
        }
        if event.keystroke.key == "enter" {
            cx.stop_propagation();
            self.zoom_commit(window, cx);
            return;
        }
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            self.zoom_cancel(window, cx);
            return;
        }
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
        if let Some(edit) = self.zoom_edit.as_mut() {
            append_digits(edit, &mut self.zoom_fresh, text);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::append_digits;

    #[test]
    fn numeric_fields_only_replace_the_prefill_on_a_digit() {
        let mut edit = String::from("125");
        let mut fresh = true;
        append_digits(&mut edit, &mut fresh, "x");
        assert_eq!(edit, "125");
        assert!(fresh);
        append_digits(&mut edit, &mut fresh, "2");
        append_digits(&mut edit, &mut fresh, "00%");
        assert_eq!(edit, "200");
    }
}
