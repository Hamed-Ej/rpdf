use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::*;

use crate::document::Document;
use crate::theme::{self, Theme};

actions!(
    rpdf,
    [OpenDocument, NextPage, PrevPage, ZoomIn, ZoomOut, ResetZoom,]
);

/// Horizontal breathing room around the page, in CSS pixels.
const PAGE_GUTTER: f32 = 56.0;
/// Vertical gap between stacked pages, in CSS pixels.
const PAGE_GAP: f32 = 28.0;
/// Height of the top chrome, in CSS pixels. Also the window's title bar.
const HEADER_HEIGHT: f32 = 44.0;
/// Extra scrollable space under the last page so it can clear the pill.
const PILL_CLEARANCE: f32 = 88.0;
/// How many rasterized pages to keep in memory.
const CACHE_LIMIT: usize = 24;

pub struct ReaderView {
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
    doc: Option<Arc<Document>>,
    /// Rasterized pages keyed by `(page index, scale bucket)`.
    cache: HashMap<(usize, i32), Arc<Image>>,
    in_flight: HashSet<(usize, i32)>,
    /// User zoom on top of fit-width. 1.0 = fit width.
    zoom: f32,
    current: usize,
    error: Option<SharedString>,
}

impl ReaderView {
    pub fn new(cx: &mut Context<Self>, initial_path: Option<PathBuf>) -> Self {
        cx.bind_keys([
            KeyBinding::new("ctrl-o", OpenDocument, Some("Rpdf")),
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
            scroll: ScrollHandle::new(),
            doc: None,
            cache: HashMap::new(),
            in_flight: HashSet::new(),
            zoom: 1.0,
            current: 0,
            error: None,
        };

        if let Some(path) = initial_path {
            this.load(path, cx);
        }

        this
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    // ---------------------------------------------------------------- layout

    /// Effective CSS pixels per PDF point (fit-width * user zoom).
    fn page_scale(&self, viewport_width: f32) -> f32 {
        let Some(doc) = self.doc.as_ref() else {
            return 1.0;
        };
        let widest = (0..doc.page_count())
            .filter_map(|index| doc.page_size(index))
            .map(|(width, _)| width)
            .fold(0.0_f32, f32::max);
        if widest <= 0.0 {
            return 1.0;
        }
        let available = (viewport_width - PAGE_GUTTER * 2.0).max(240.0);
        (available / widest * self.zoom).clamp(0.05, 8.0)
    }

    /// Vertical page offsets for the current zoom. `tops[page]` is the
    /// distance from the top of the scroll content to that page.
    fn layout(&self, viewport_width: f32) -> (f32, Vec<f32>, Vec<f32>, f32) {
        let scale = self.page_scale(viewport_width);
        let Some(doc) = self.doc.as_ref() else {
            return (scale, Vec::new(), Vec::new(), 0.0);
        };

        let mut tops = Vec::with_capacity(doc.page_count());
        let mut heights = Vec::with_capacity(doc.page_count());
        let mut cursor = PAGE_GUTTER;
        for index in 0..doc.page_count() {
            let (_, height) = doc.page_size(index).unwrap_or((612.0, 792.0));
            let height = height * scale;
            tops.push(cursor);
            heights.push(height);
            cursor += height + PAGE_GAP;
        }
        let total = (cursor - PAGE_GAP + PAGE_GUTTER).max(0.0);
        (scale, tops, heights, total)
    }

    fn scroll_to_page(&mut self, index: usize, window: &mut Window) {
        let width = window.bounds().size.width.as_f32();
        let (_, tops, _, _) = self.layout(width);
        if let Some(&top) = tops.get(index) {
            self.current = index;
            self.scroll.set_offset(point(px(0.0), px(-top)));
        }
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

    fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match Document::open(&path) {
            Ok(doc) => {
                self.doc = Some(Arc::new(doc));
                self.cache.clear();
                self.in_flight.clear();
                self.current = 0;
                self.zoom = 1.0;
                self.error = None;
                self.scroll.set_offset(point(px(0.0), px(0.0)));
            }
            Err(err) => {
                self.error = Some(format!("{err:#}").into());
            }
        }
        cx.notify();
    }

    fn request_page(&mut self, index: usize, scale: f32, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else {
            return;
        };
        let key = (index, scale_bucket(scale));
        if self.cache.contains_key(&key) || self.in_flight.contains(&key) {
            return;
        }

        self.in_flight.insert(key);
        let task = cx
            .background_executor()
            .spawn(async move { doc.render_page(index, scale) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.in_flight.remove(&key);
                match result {
                    Ok(page) => {
                        this.cache
                            .insert(key, Arc::new(Image::from_bytes(ImageFormat::Png, page.png)));
                        this.prune_cache();
                    }
                    Err(err) => {
                        this.error = Some(format!("{err:#}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn prune_cache(&mut self) {
        if self.cache.len() <= CACHE_LIMIT {
            return;
        }
        // Keep the pages closest to where the reader currently is.
        let current = self.current;
        let mut keys: Vec<_> = self.cache.keys().copied().collect();
        keys.sort_by_key(|(index, _)| index.abs_diff(current));
        for key in keys.into_iter().skip(CACHE_LIMIT) {
            self.cache.remove(&key);
        }
    }

    // --------------------------------------------------------------- actions

    fn next_page(&mut self, _: &NextPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        if self.current + 1 < doc.page_count() {
            self.scroll_to_page(self.current + 1, window);
            cx.notify();
        }
    }

    fn prev_page(&mut self, _: &PrevPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.current > 0 {
            self.scroll_to_page(self.current - 1, window);
            cx.notify();
        }
    }

    fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom * 1.15, window, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom / 1.15, window, cx);
    }

    fn reset_zoom(&mut self, _: &ResetZoom, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(1.0, window, cx);
    }

    fn set_zoom(&mut self, zoom: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(0.25, 6.0);
        self.scroll_to_page(self.current, window);
        cx.notify();
    }

    fn open_document(&mut self, _: &OpenDocument, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(window, cx);
    }

    // ------------------------------------------------------------------- ui

    fn header(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let has_doc = self.doc.is_some();
        let title = self
            .doc
            .as_ref()
            .map(|doc| doc.file_name())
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
                    // The left side of the header doubles as the title bar.
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .flex_none()
                            .text_size(px(theme::TEXT_WORDMARK))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.ink)
                            // The accent appears exactly once in the chrome at rest.
                            .child(div().size(px(6.0)).rounded_full().bg(theme.accent))
                            .child("rpdf"),
                    )
                    .children(has_doc.then(|| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .overflow_hidden()
                            .child(div().w(px(1.0)).h(px(12.0)).flex_none().bg(theme.hairline))
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_LABEL))
                                    .text_color(theme.muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h_full()
                    .pr(px(4.0))
                    .children(has_doc.then(|| {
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
                                    this.set_zoom(this.zoom / 1.15, window, cx)
                                }),
                            ))
                            .child(chip_button(
                                "zoom-reset",
                                format!("{:.0}%", self.zoom * 100.0),
                                theme,
                                cx.listener(|this, _, window, cx| this.set_zoom(1.0, window, cx)),
                            ))
                            .child(chip_button(
                                "zoom-in",
                                "+",
                                theme,
                                cx.listener(|this, _, window, cx| {
                                    this.set_zoom(this.zoom * 1.15, window, cx)
                                }),
                            ))
                    }))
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

    fn canvas(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = window.bounds().size.width.as_f32();
        let height = (window.bounds().size.height.as_f32() - HEADER_HEIGHT).max(120.0);

        let Some(doc) = self.doc.clone() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(theme, cx))
                .into_any_element();
        };

        let (scale, tops, heights, total) = self.layout(width);

        // Which pages intersect the viewport, plus one page of runway.
        let scroll_top = -self.scroll.offset().y.as_f32();
        let scroll_bottom = scroll_top + height;
        let mut first = 0usize;
        let mut last = doc.page_count().saturating_sub(1);
        for index in 0..doc.page_count() {
            if tops[index] + heights[index] >= scroll_top {
                first = index;
                break;
            }
        }
        for index in (0..doc.page_count()).rev() {
            if tops[index] <= scroll_bottom {
                last = index;
                break;
            }
        }
        first = first.saturating_sub(1);
        last = (last + 1).min(doc.page_count().saturating_sub(1));

        // Track the page under the viewport centre without notifying mid-render.
        let centre = scroll_top + height * 0.5;
        if let Some(index) = tops.iter().rposition(|top| *top <= centre) {
            self.current = index;
        }

        let mut pages: Vec<AnyElement> = Vec::with_capacity(last - first + 1);
        for (index, &card_h) in heights.iter().enumerate().take(last + 1).skip(first) {
            self.request_page(index, scale, cx);
            let (base_w, _) = doc.page_size(index).unwrap_or((612.0, 792.0));
            let card_w = base_w * scale;

            let body: AnyElement = match self.cache.get(&(index, scale_bucket(scale))) {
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

        div()
            .id("page-canvas")
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(div().h(px(top_spacer)))
                    .children(pages)
                    .child(div().h(px(bottom_spacer))),
            )
            .into_any_element()
    }

    fn pill(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.doc.as_ref().map(|doc| doc.page_count()).unwrap_or(0);
        let can_go_back = self.current > 0;
        let can_go_forward = count > 0 && self.current + 1 < count;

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
                        format!("{}", self.current + 1)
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
}

impl Render for ReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(cx.window_appearance());

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.canvas)
            .text_color(theme.ink)
            .font_family(crate::theme::FONT_FAMILY)
            .key_context("Rpdf")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::next_page))
            .on_action(cx.listener(Self::prev_page))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::reset_zoom))
            .on_action(cx.listener(Self::open_document))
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
                    .children(self.doc.is_some().then(|| self.pill(theme, cx))),
            )
    }
}

// ------------------------------------------------------------------ helpers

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
