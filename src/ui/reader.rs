use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::*;

use crate::document::Document;
use crate::theme::{self, Theme};

actions!(
    rpdf,
    [
        OpenDocument,
        NextPage,
        PrevPage,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        CloseTab,
        NextTab,
        PrevTab,
    ]
);

/// Horizontal breathing room around the page, in CSS pixels.
const PAGE_GUTTER: f32 = 56.0;
/// Vertical gap between stacked pages, in CSS pixels.
const PAGE_GAP: f32 = 28.0;
/// Height of the top chrome, in CSS pixels. Also the window's title bar.
const HEADER_HEIGHT: f32 = 44.0;
/// Extra scrollable space under the last page so it can clear the pill.
const PILL_CLEARANCE: f32 = 88.0;
/// How many rasterized pages to keep per tab.
const CACHE_LIMIT: usize = 24;
/// Pixels covered by one wheel "line" when the platform reports lines.
const WHEEL_LINE: f32 = 34.0;
/// Time constant for wheel notches: a short glide that still feels attached.
const WHEEL_TAU: f32 = 0.05;
/// Time constant for precise (trackpad) input, which already carries momentum.
const TRACKPAD_TAU: f32 = 0.028;
/// Longest frame the ease integrates in one step, so a stall does not teleport.
const MAX_FRAME_SECS: f32 = 0.05;
/// Below this distance the ease snaps to the target and stops.
const MIN_STEP: f32 = 0.35;

/// One open document. Every tab keeps its own zoom, position and page cache, so
/// switching documents never re-renders what is already cached.
struct Tab {
    /// Stable handle for background render tasks, which outlive tab indices.
    id: u64,
    doc: Arc<Document>,
    /// Rasterized pages keyed by `(page index, scale bucket)`.
    cache: HashMap<(usize, i32), Arc<Image>>,
    in_flight: HashSet<(usize, i32)>,
    /// User zoom on top of fit-width. 1.0 = fit width.
    zoom: f32,
    /// Page under the viewport centre.
    page: usize,
    /// Widest page in PDF points, cached because it is read every frame.
    widest: f32,
    /// Scroll offset in CSS pixels from the top of the content.
    offset: f32,
    /// Where `offset` is easing to.
    target: f32,
    /// Content height including the trailing clearance, measured at render.
    content_height: f32,
    /// Viewport height, measured at render.
    view_height: f32,
}

impl Tab {
    fn new(id: u64, doc: Document) -> Self {
        let widest = (0..doc.page_count())
            .filter_map(|index| doc.page_size(index))
            .map(|(width, _)| width)
            .fold(0.0_f32, f32::max);

        Self {
            id,
            doc: Arc::new(doc),
            cache: HashMap::new(),
            in_flight: HashSet::new(),
            zoom: 1.0,
            page: 0,
            widest,
            offset: 0.0,
            target: 0.0,
            content_height: 0.0,
            view_height: 0.0,
        }
    }

    fn max_offset(&self) -> f32 {
        (self.content_height - self.view_height).max(0.0)
    }

    /// Move the viewport to `offset`, clamped to the current content.
    fn jump_to(&mut self, offset: f32) {
        self.target = offset.clamp(0.0, self.max_offset());
    }
}

pub struct ReaderView {
    focus_handle: FocusHandle,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    /// True while an easing loop is running.
    scrolling: bool,
    /// Time constant for the current gesture: wheel notches glide longer than
    /// trackpad input, which already arrives smooth.
    scroll_tau: f32,
    /// When the last scroll frame was drawn, for frame-rate independent easing.
    last_tick: Option<Instant>,
    error: Option<SharedString>,
}

impl ReaderView {
    pub fn new(cx: &mut Context<Self>, initial_paths: Vec<PathBuf>) -> Self {
        cx.bind_keys([
            KeyBinding::new("ctrl-o", OpenDocument, Some("Rpdf")),
            KeyBinding::new("ctrl-t", OpenDocument, Some("Rpdf")),
            KeyBinding::new("ctrl-w", CloseTab, Some("Rpdf")),
            KeyBinding::new("ctrl-tab", NextTab, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-tab", PrevTab, Some("Rpdf")),
            KeyBinding::new("right", NextPage, Some("Rpdf")),
            KeyBinding::new("down", NextPage, Some("Rpdf")),
            KeyBinding::new("left", PrevPage, Some("Rpdf")),
            KeyBinding::new("up", PrevPage, Some("Rpdf")),
            KeyBinding::new("ctrl-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl-+", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl--", ZoomOut, Some("Rpdf")),
            KeyBinding::new("ctrl-0", ResetZoom, Some("Rpdf")),
        ]);

        let mut this = Self {
            focus_handle: cx.focus_handle(),
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            scrolling: false,
            scroll_tau: WHEEL_TAU,
            last_tick: None,
            error: None,
        };

        for path in initial_paths {
            this.load(path, cx);
        }

        this
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    // -------------------------------------------------------------- document

    fn pick_file(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a PDF".into()),
        });

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.load(path, cx)).ok();
        })
        .detach();
    }

    /// Open `path` in a tab, or focus the tab that already has it.
    fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.doc.path() == path) {
            self.select_tab(index, cx);
            return;
        }

        match Document::open(&path) {
            Ok(doc) => {
                let id = self.next_id;
                self.next_id += 1;
                self.tabs.push(Tab::new(id, doc));
                self.active = self.tabs.len() - 1;
                self.error = None;
            }
            Err(err) => self.error = Some(format!("{err:#}").into()),
        }
        cx.notify();
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        // Abandon any easing left over from the previous tab.
        let tab = &mut self.tabs[index];
        tab.offset = tab.target;
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if self.active > index || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        cx.notify();
    }

    fn cycle_tab(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        if count < 2 {
            return;
        }
        let next = (self.active as isize + delta).rem_euclid(count as isize) as usize;
        self.select_tab(next, cx);
    }

    // ---------------------------------------------------------------- layout

    fn scroll_to_page(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.bounds().size.width.as_f32();
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let layout = layout(tab, width);
        let Some(&top) = layout.tops.get(index) else {
            return;
        };
        tab.page = index;
        tab.jump_to(top);
        self.start_scrolling(cx);
    }

    fn set_zoom(&mut self, zoom: f32, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.bounds().size.width.as_f32();
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };

        // Keep the reader at the same distance into the current page.
        let anchor = tab.page;
        let before = layout(tab, width);
        let into_page = tab.offset - before.tops.get(anchor).copied().unwrap_or(0.0);

        tab.zoom = zoom.clamp(0.25, 6.0);

        let after = layout(tab, width);
        let top = after.tops.get(anchor).copied().unwrap_or(0.0);
        tab.content_height = after.total + PILL_CLEARANCE;
        tab.jump_to(top + into_page);
        self.start_scrolling(cx);
        cx.notify();
    }

    // -------------------------------------------------------------- scrolling

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let pixels = match event.delta {
            ScrollDelta::Pixels(delta) => delta.y.as_f32(),
            ScrollDelta::Lines(lines) => lines.y * WHEEL_LINE,
        };
        self.scroll_tau = if event.delta.precise() {
            TRACKPAD_TAU
        } else {
            WHEEL_TAU
        };

        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        // Wheel deltas are positive upwards; the offset grows downwards.
        tab.target = (tab.target - pixels).clamp(0.0, tab.max_offset());
        self.start_scrolling(cx);
        cx.stop_propagation();
    }

    /// Ease the active tab's viewport towards its target.
    ///
    /// Called from `render`, then asks the window for the next animation frame,
    /// so the motion is paced by the display rather than by a timer. Setting a
    /// target during the ease simply bends the curve; wheel notches accumulate.
    fn advance_scroll(&mut self, window: &mut Window) {
        if !self.scrolling {
            return;
        }

        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|tick| (now - tick).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.000_5, MAX_FRAME_SECS);
        self.last_tick = Some(now);

        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            self.scrolling = false;
            return;
        };

        let remaining = tab.target - tab.offset;
        if remaining.abs() < MIN_STEP {
            tab.offset = tab.target;
            self.scrolling = false;
            self.last_tick = None;
            return;
        }

        // Exponential approach in real time: same feel at 60, 120 or 144 Hz,
        // and a dropped frame cannot produce a visible jump.
        tab.offset += remaining * (1.0 - (-dt / self.scroll_tau).exp());
        window.request_animation_frame();
    }

    fn start_scrolling(&mut self, cx: &mut Context<Self>) {
        if !self.scrolling {
            self.last_tick = Some(Instant::now());
        }
        self.scrolling = true;
        cx.notify();
    }

    // ---------------------------------------------------------------- render

    fn request_page(&mut self, index: usize, scale: f32, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let key = (index, scale_bucket(scale));
        if tab.cache.contains_key(&key) || tab.in_flight.contains(&key) {
            return;
        }

        tab.in_flight.insert(key);
        let tab_id = tab.id;
        let doc = tab.doc.clone();
        let task = cx
            .background_executor()
            .spawn(async move { doc.render_page(index, scale) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(position) = this.tabs.iter().position(|tab| tab.id == tab_id) else {
                    return;
                };
                let mut error = None;
                {
                    let tab = &mut this.tabs[position];
                    tab.in_flight.remove(&key);
                    match result {
                        Ok(page) => {
                            tab.cache.insert(
                                key,
                                Arc::new(Image::from_bytes(ImageFormat::Png, page.png)),
                            );
                            prune_cache(tab);
                        }
                        Err(err) => error = Some(format!("{err:#}").into()),
                    }
                }
                if let Some(error) = error {
                    this.error = Some(error);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------------- ui

    fn header(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let has_doc = !self.tabs.is_empty();
        let many = self.tabs.len() > 1;
        let title = self
            .tabs
            .get(self.active)
            .map(|tab| tab.doc.file_name())
            .unwrap_or_default();

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .pl(px(18.0))
            .bg(theme.glass)
            .border_b_1()
            .border_color(theme.hairline)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h_full()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .flex_none()
                            .h_full()
                            .pr(px(2.0))
                            // The wordmark is always a place to grab the window.
                            .window_control_area(WindowControlArea::Drag)
                            .text_size(px(theme::TEXT_WORDMARK))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.ink)
                            .child(div().size(px(6.0)).rounded_full().bg(theme.accent))
                            .child("rpdf"),
                    )
                    .when(has_doc, |this| {
                        this.child(div().w(px(1.0)).h(px(12.0)).flex_none().bg(theme.hairline))
                    })
                    .child(if many {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .h_full()
                            .overflow_hidden()
                            .children(
                                (0..self.tabs.len()).map(|index| {
                                    self.tab_chip(index, theme, cx).into_any_element()
                                }),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .h_full()
                            .overflow_hidden()
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_LABEL))
                                    .text_color(theme.muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .into_any_element()
                    })
                    // Everything left over is title bar.
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h_full()
                    .pr(px(4.0))
                    .children(has_doc.then(|| self.zoom_controls(theme, cx)))
                    .child(control_button(
                        "open",
                        "Open",
                        theme,
                        cx.listener(|this, _, window, cx| this.pick_file(window, cx)),
                    ))
                    .child(div().w(px(1.0)).h(px(14.0)).mx(px(4.0)).bg(theme.hairline))
                    .child(window_controls(theme)),
            )
    }

    fn zoom_controls(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let zoom = self
            .tabs
            .get(self.active)
            .map(|tab| tab.zoom)
            .unwrap_or(1.0);

        div()
            .flex()
            .items_center()
            .h(px(26.0))
            .rounded_full()
            .border_1()
            .border_color(theme.hairline)
            .child(chip_button(
                "zoom-out",
                "−",
                theme,
                cx.listener(|this, _, window, cx| {
                    this.set_zoom(this.current_zoom() / 1.15, window, cx)
                }),
            ))
            .child(chip_button(
                "zoom-reset",
                format!("{:.0}%", zoom * 100.0),
                theme,
                cx.listener(|this, _, window, cx| this.set_zoom(1.0, window, cx)),
            ))
            .child(chip_button(
                "zoom-in",
                "+",
                theme,
                cx.listener(|this, _, window, cx| {
                    this.set_zoom(this.current_zoom() * 1.15, window, cx)
                }),
            ))
    }

    fn tab_chip(&self, index: usize, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tabs.get(index) else {
            return div().into_any_element();
        };
        let selected = index == self.active;
        let name = tab.doc.file_name();

        div()
            .id(("tab", index))
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(26.0))
            .pl(px(10.0))
            .pr(px(5.0))
            .max_w(px(180.0))
            .flex_none()
            .rounded_full()
            .text_size(px(theme::TEXT_LABEL))
            .text_color(if selected { theme.ink } else { theme.muted })
            .when(selected, |this| this.bg(theme.hover))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
            .on_click(cx.listener(move |this, _, _, cx| this.select_tab(index, cx)))
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(name),
            )
            .child(
                div()
                    .id(("tab-close", index))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .flex_none()
                    .rounded_full()
                    .text_size(px(9.0))
                    .opacity(0.55)
                    .cursor_pointer()
                    .hover(move |style| style.opacity(1.0).bg(theme.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_tab(index, cx);
                    }))
                    .child("✕"),
            )
            .into_any_element()
    }

    fn canvas(&mut self, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = window.bounds().size.width.as_f32();
        let height = (window.bounds().size.height.as_f32() - HEADER_HEIGHT).max(120.0);

        if self.tabs.is_empty() {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(theme, cx))
                .into_any_element();
        }

        let active = self.active;
        let (scale, tops, heights, total) = {
            let tab = &self.tabs[active];
            let layout = layout(tab, width);
            (layout.scale, layout.tops, layout.heights, layout.total)
        };

        // Measure, then keep the viewport inside the new content bounds.
        let offset = {
            let tab = &mut self.tabs[active];
            tab.view_height = height;
            tab.content_height = total + PILL_CLEARANCE;
            let max = tab.max_offset();
            tab.target = tab.target.min(max);
            tab.offset = tab.offset.min(max);
            tab.offset
        };

        // Pages intersecting the viewport, plus one page of runway each way.
        let scroll_top = offset;
        let scroll_bottom = offset + height;
        let page_count = self.tabs[active].doc.page_count();
        let mut first = 0usize;
        let mut last = page_count.saturating_sub(1);
        for index in 0..page_count {
            if tops[index] + heights[index] >= scroll_top {
                first = index;
                break;
            }
        }
        for index in (0..page_count).rev() {
            if tops[index] <= scroll_bottom {
                last = index;
                break;
            }
        }
        first = first.saturating_sub(1);
        last = (last + 1).min(page_count.saturating_sub(1));

        // Track the page under the viewport centre without notifying mid-render.
        let centre = offset + height * 0.5;
        if let Some(index) = tops.iter().rposition(|top| *top <= centre) {
            self.tabs[active].page = index;
        }

        for index in first..=last {
            self.request_page(index, scale, cx);
        }

        let mut pages: Vec<AnyElement> = Vec::with_capacity(last - first + 1);
        for (index, &card_h) in heights.iter().enumerate().take(last + 1).skip(first) {
            let (base_w, _) = self.tabs[active]
                .doc
                .page_size(index)
                .unwrap_or((612.0, 792.0));
            let card_w = base_w * scale;

            let body: AnyElement = match self.tabs[active].cache.get(&(index, scale_bucket(scale)))
            {
                Some(image) => img(image.clone())
                    .w(px(card_w))
                    .h(px(card_h))
                    .into_any_element(),
                _ => div()
                    .w(px(card_w))
                    .h(px(card_h))
                    .bg(theme.skeleton)
                    .into_any_element(),
            };

            pages.push(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(PAGE_GAP))
                    .child(
                        div()
                            .w(px(card_w))
                            .h(px(card_h))
                            .rounded(px(4.0))
                            .overflow_hidden()
                            .bg(theme.paper)
                            .border_1()
                            .border_color(theme.hairline)
                            .shadow_lg()
                            .child(body),
                    )
                    .into_any_element(),
            );
        }

        // The first page must sit `PAGE_GUTTER` from the top even when the list
        // is virtualized; each card carries its own trailing gap.
        let top_spacer = tops[first].max(0.0);
        let bottom_spacer =
            (total - (tops[last] + heights[last] + PAGE_GAP)).max(0.0) + PILL_CLEARANCE;

        let indicator = scroll_indicator(theme, offset, height, total + PILL_CLEARANCE);

        div()
            .id("page-canvas")
            .relative()
            .flex_1()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::on_wheel))
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .child(div().h(px(top_spacer)))
                    .children(pages)
                    .child(div().h(px(bottom_spacer))),
            )
            .children(indicator)
            .into_any_element()
    }

    fn pill(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.tabs.get(self.active);
        let count = tab.map(|tab| tab.doc.page_count()).unwrap_or(0);
        let current = tab.map(|tab| tab.page).unwrap_or(0);
        let can_go_back = current > 0;
        let can_go_forward = count > 0 && current + 1 < count;

        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(4.0))
            .bg(theme.glass)
            .border_1()
            .border_color(theme.hairline)
            .rounded_full()
            .shadow_lg()
            .child(pill_button(
                "pill-prev",
                "‹",
                can_go_back,
                theme,
                cx.listener(|this, _, window, cx| this.prev_page(&PrevPage, window, cx)),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(10.0))
                    .text_size(px(theme::TEXT_PAGE))
                    .font_features(tabular_numerals())
                    .font_weight(FontWeight::MEDIUM)
                    .child(div().text_color(theme.accent).child(if count == 0 {
                        "—".to_string()
                    } else {
                        format!("{}", current + 1)
                    }))
                    .child(div().text_color(theme.muted).child("/"))
                    .child(div().text_color(theme.muted).child(if count == 0 {
                        "—".to_string()
                    } else {
                        format!("{count}")
                    })),
            )
            .child(pill_button(
                "pill-next",
                "›",
                can_go_forward,
                theme,
                cx.listener(|this, _, window, cx| this.next_page(&NextPage, window, cx)),
            ))
    }

    fn current_zoom(&self) -> f32 {
        self.tabs
            .get(self.active)
            .map(|tab| tab.zoom)
            .unwrap_or(1.0)
    }

    // --------------------------------------------------------------- actions

    fn next_page(&mut self, _: &NextPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.page + 1 < tab.doc.page_count() {
            self.scroll_to_page(tab.page + 1, window, cx);
            cx.notify();
        }
    }

    fn prev_page(&mut self, _: &PrevPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.page > 0 {
            self.scroll_to_page(tab.page - 1, window, cx);
            cx.notify();
        }
    }

    fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.current_zoom() * 1.15, window, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.current_zoom() / 1.15, window, cx);
    }

    fn reset_zoom(&mut self, _: &ResetZoom, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(1.0, window, cx);
    }

    fn open_document(&mut self, _: &OpenDocument, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(window, cx);
    }

    fn close_tab_action(&mut self, _: &CloseTab, _: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(self.active, cx);
    }

    fn next_tab_action(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(1, cx);
    }

    fn prev_tab_action(&mut self, _: &PrevTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(-1, cx);
    }
}

impl Render for ReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(cx.window_appearance());
        self.advance_scroll(window);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.canvas)
            .text_color(theme.ink)
            .font_family(theme::FONT_FAMILY)
            .key_context("Rpdf")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::next_page))
            .on_action(cx.listener(Self::prev_page))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::reset_zoom))
            .on_action(cx.listener(Self::open_document))
            .on_action(cx.listener(Self::close_tab_action))
            .on_action(cx.listener(Self::next_tab_action))
            .on_action(cx.listener(Self::prev_tab_action))
            .child(self.header(theme, cx))
            .child(self.canvas(theme, window, cx))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .absolute()
                        .top(px(HEADER_HEIGHT))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .mt(px(12.0))
                                .px(px(14.0))
                                .py(px(9.0))
                                .bg(theme.glass)
                                .border_1()
                                .border_color(theme.hairline)
                                .rounded_full()
                                .shadow_lg()
                                .text_size(px(theme::TEXT_LABEL))
                                .text_color(theme.danger)
                                .child(error),
                        ),
                )
            })
            .child(
                div()
                    .absolute()
                    .bottom(px(22.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .children((!self.tabs.is_empty()).then(|| self.pill(theme, cx))),
            )
    }
}

// ------------------------------------------------------------------ helpers

/// Vertical metrics for one tab at one viewport width.
struct Layout {
    scale: f32,
    /// Distance from the top of the content to each page.
    tops: Vec<f32>,
    heights: Vec<f32>,
    total: f32,
}

/// Effective CSS pixels per PDF point (fit-width * user zoom).
fn page_scale(tab: &Tab, viewport_width: f32) -> f32 {
    if tab.widest <= 0.0 {
        return 1.0;
    }
    let available = (viewport_width - PAGE_GUTTER * 2.0).max(240.0);
    (available / tab.widest * tab.zoom).clamp(0.05, 8.0)
}

fn layout(tab: &Tab, viewport_width: f32) -> Layout {
    let scale = page_scale(tab, viewport_width);
    let count = tab.doc.page_count();
    let mut tops = Vec::with_capacity(count);
    let mut heights = Vec::with_capacity(count);
    let mut cursor = PAGE_GUTTER;

    for index in 0..count {
        let (_, height) = tab.doc.page_size(index).unwrap_or((612.0, 792.0));
        let height = height * scale;
        tops.push(cursor);
        heights.push(height);
        cursor += height + PAGE_GAP;
    }

    let total = (cursor - PAGE_GAP + PAGE_GUTTER).max(0.0);
    Layout {
        scale,
        tops,
        heights,
        total,
    }
}

fn prune_cache(tab: &mut Tab) {
    if tab.cache.len() <= CACHE_LIMIT {
        return;
    }
    let current = tab.page;
    let mut keys: Vec<_> = tab.cache.keys().copied().collect();
    keys.sort_by_key(|(index, _)| index.abs_diff(current));
    for key in keys.into_iter().skip(CACHE_LIMIT) {
        tab.cache.remove(&key);
    }
}

fn scroll_indicator(
    theme: Theme,
    offset: f32,
    view_height: f32,
    content_height: f32,
) -> Option<AnyElement> {
    let max = content_height - view_height;
    if max <= 1.0 || view_height <= 0.0 {
        return None;
    }

    let inset = 12.0;
    let track = (view_height - inset * 2.0).max(1.0);
    let bar = (view_height * view_height / content_height).clamp(36.0, track);
    let y = inset + (offset / max) * (track - bar);

    Some(
        div()
            .absolute()
            .right(px(4.0))
            .top(px(y))
            .w(px(3.0))
            .h(px(bar))
            .rounded_full()
            .bg(theme.muted)
            .opacity(0.35)
            .into_any_element(),
    )
}

fn scale_bucket(scale: f32) -> i32 {
    (scale * 100.0).round() as i32
}

/// Tabular figures, so a changing page count or zoom does not jitter.
fn tabular_numerals() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

fn control_button(
    id: &'static str,
    label: impl IntoElement,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .min_w(px(30.0))
        .px(px(9.0))
        .rounded_full()
        .text_size(px(theme::TEXT_LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
        .on_click(on_click)
        .child(label)
}

/// A borderless control inside the zoom capsule.
fn chip_button(
    id: &'static str,
    label: impl IntoElement,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h_full()
        .min_w(px(26.0))
        .px(px(8.0))
        .rounded_full()
        .text_size(px(theme::TEXT_LABEL))
        .font_features(tabular_numerals())
        .text_color(theme.muted)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
        .on_click(on_click)
        .child(label)
}

fn pill_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded_full()
        .text_size(px(15.0))
        .text_color(if enabled { theme.ink } else { theme.muted })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(move |style| style.bg(theme.hover))
                .on_click(on_click)
        })
        .child(label)
}

fn window_controls(theme: Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h_full()
        .child(win_control("win-min", "─", WindowControlArea::Min, theme))
        .child(win_control("win-max", "□", WindowControlArea::Max, theme))
        .child(win_control(
            "win-close",
            "✕",
            WindowControlArea::Close,
            theme,
        ))
}

fn win_control(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    theme: Theme,
) -> impl IntoElement {
    let is_close = matches!(area, WindowControlArea::Close);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(46.0))
        .h_full()
        .text_xs()
        .text_color(theme.muted)
        .window_control_area(area)
        .hover(move |style| {
            if is_close {
                style.bg(rgb(0xe81123)).text_color(rgb(0xffffff))
            } else {
                style.bg(theme.hover).text_color(theme.ink)
            }
        })
        .child(glyph)
}

fn empty_state(theme: Theme, cx: &mut Context<ReaderView>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(9.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(19.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.ink)
                        .child(div().size(px(8.0)).rounded_full().bg(theme.accent))
                        .child("rpdf"),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_LABEL))
                        .text_color(theme.muted)
                        .child("Open a PDF to start reading"),
                ),
        )
        .child(
            div()
                .id("empty-open")
                .flex()
                .items_center()
                .gap(px(12.0))
                .h(px(34.0))
                .px(px(16.0))
                .rounded_full()
                .bg(theme.accent)
                .text_size(px(theme::TEXT_LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.accent_ink)
                .cursor_pointer()
                .hover(|style| style.opacity(0.9))
                .on_click(cx.listener(|this, _, window, cx| this.pick_file(window, cx)))
                .child("Open a PDF")
                .child(
                    div()
                        .opacity(0.65)
                        .text_size(px(theme::TEXT_CAPTION))
                        .child("Ctrl O"),
                ),
        )
}
