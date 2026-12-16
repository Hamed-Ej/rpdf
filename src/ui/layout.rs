//! Page layout: one source of truth for page sizes, positions, the visible
//! page range and the scroll extent. The page viewport is the window minus
//! the title bar, toolbar, status bar and sidebar; fitting and zoom
//! anchoring all derive from this same geometry, so toggling any chrome
//! keeps the fit result consistent with what is actually on screen.

use crate::theme;

/// Breathing room around the page, in CSS pixels. Also the smallest distance
/// a narrower page keeps from the viewport edges.
pub const PAGE_GUTTER: f32 = 32.0;
/// Vertical gap between stacked pages, in CSS pixels.
pub const PAGE_GAP: f32 = 16.0;
/// Extra scrollable room below the last page, so it can clear the status bar
/// and settle with breathing room at the end of a long document.
pub const BOTTOM_CLEARANCE: f32 = 52.0;
/// Bounds for the effective page scale, in CSS pixels per PDF point.
pub const MIN_SCALE: f32 = 0.1;
pub const MAX_SCALE: f32 = 8.0;

/// Total vertical chrome that sits above the page viewport (title bar +
/// toolbar). The status bar is part of the column layout instead, so it is
/// measured separately by the caller.
pub const fn chrome_top_h() -> f32 {
    theme::TITLEBAR_H + theme::TOOLBAR_H
}

/// Page viewport inside a window of the given size, with the sidebar (when
/// open) and the fixed chrome removed. In fullscreen/presentation mode all
/// chrome and the sidebar are hidden, so the document uses the whole window.
/// Focus mode stays windowed: the title bar remains, but the toolbar, sidebar
/// and status bar are hidden, so the page gets the full width and the rest of
/// the height. This is the single definition every fit, zoom-anchor and
/// hit-test derives from.
pub fn page_viewport(
    window_w: f32,
    window_h: f32,
    sidebar_open: bool,
    sidebar_w: f32,
    fullscreen: bool,
    focus_mode: bool,
) -> (f32, f32) {
    if fullscreen {
        return (window_w.max(1.0), window_h.max(1.0));
    }
    if focus_mode {
        return (
            window_w.max(1.0),
            (window_h - theme::TITLEBAR_H).max(160.0),
        );
    }
    let w = (window_w - if sidebar_open { sidebar_w } else { 0.0 }).max(200.0);
    let h = (window_h - chrome_top_h() - theme::STATUSBAR_H).max(160.0);
    (w, h)
}

/// How the effective page scale is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoomMode {
    /// Fit the widest page to the viewport width.
    #[default]
    FitWidth,
    /// Fit the tallest page inside the viewport.
    FitPage,
    /// Explicit scale stored in `Tab::zoom` (CSS pixels per PDF point).
    Fixed,
}

impl ZoomMode {
    pub fn from_fit(fit: crate::state::Fit) -> Self {
        match fit {
            crate::state::Fit::Custom => Self::Fixed,
            crate::state::Fit::Width => Self::FitWidth,
            crate::state::Fit::Page => Self::FitPage,
        }
    }

    pub fn fit(self) -> crate::state::Fit {
        match self {
            Self::FitWidth => crate::state::Fit::Width,
            Self::FitPage => crate::state::Fit::Page,
            Self::Fixed => crate::state::Fit::Custom,
        }
    }
}

/// Resolve the effective scale for a tab. Fit width and fit page both measure
/// the same page viewport (window minus chrome and sidebar).
pub fn fit_scale(
    mode: ZoomMode,
    explicit: f32,
    widest: f32,
    tallest: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> f32 {
    let available_w = (viewport_w - PAGE_GUTTER * 2.0).max(240.0);
    let fit_width = if widest > 0.0 {
        available_w / widest
    } else {
        1.0
    };
    let scale = match mode {
        ZoomMode::FitWidth => fit_width,
        ZoomMode::FitPage => {
            let available_h = (viewport_h - PAGE_GUTTER * 2.0).max(160.0);
            let fit_height = if tallest > 0.0 {
                available_h / tallest
            } else {
                fit_width
            };
            fit_width.min(fit_height)
        }
        ZoomMode::Fixed => explicit,
    };
    scale.clamp(MIN_SCALE, MAX_SCALE)
}

/// Geometry of one page in content coordinates (CSS pixels). `x` already
/// includes the horizontal rule: `max(gutter, (viewport_w - width) / 2)`, so a
/// page narrower than the viewport is centred while a wider page keeps its
/// gutter and scrolls horizontally.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageBox {
    pub x: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// Vertical metrics for one tab at one viewport size and scale.
#[derive(Clone, Debug, Default)]
pub struct PageLayout {
    pub scale: f32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub pages: Vec<PageBox>,
    /// Distance from the top of the content to the bottom of the last page
    /// plus the trailing gutter and bottom clearance (so the last page can
    /// settle inside the viewport).
    pub total_h: f32,
    /// Largest horizontal scroll needed to bring the widest page's right edge
    /// (plus gutter) into view.
    pub max_x: f32,
}

impl PageLayout {
    pub fn compute(
        sizes: &[(f32, f32)],
        scale: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Self {
        let mut pages = Vec::with_capacity(sizes.len());
        let mut cursor = PAGE_GUTTER;
        let mut max_x = 0.0_f32;
        for &(width_pts, height_pts) in sizes {
            let width = width_pts * scale;
            let height = height_pts * scale;
            let x = ((viewport_w - width) * 0.5).max(PAGE_GUTTER);
            pages.push(PageBox {
                x,
                top: cursor,
                width,
                height,
            });
            max_x = max_x.max((width + PAGE_GUTTER * 2.0 - viewport_w).max(0.0));
            cursor += height + PAGE_GAP;
        }
        let total_h = if sizes.is_empty() {
            0.0
        } else {
            cursor - PAGE_GAP + PAGE_GUTTER + BOTTOM_CLEARANCE
        };
        Self {
            scale,
            viewport_w,
            viewport_h,
            pages,
            total_h,
            max_x,
        }
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page_rect(&self, index: usize) -> Option<PageBox> {
        self.pages.get(index).copied()
    }

    /// Index of the page containing content coordinate `y`; the first/last
    /// page is sticky before the start and past the end so callers never need
    /// a bounds check beyond an empty document.
    pub fn page_at(&self, y: f32) -> usize {
        let count = self.pages.len();
        if count == 0 {
            return 0;
        }
        self.pages
            .partition_point(|page| page.top <= y)
            .saturating_sub(1)
            .min(count - 1)
    }

    /// Half-open range of pages intersecting content coordinates
    /// `[offset, offset + height]`. Pages are sorted by `top`, so both ends
    /// are binary searches.
    pub fn visible_range(&self, offset: f32, height: f32) -> std::ops::Range<usize> {
        let bottom = offset + height;
        let first = self
            .pages
            .partition_point(|page| page.top + page.height < offset);
        let last = self.pages.partition_point(|page| page.top <= bottom);
        first.min(last)..last.max(first.min(last))
    }

    /// Page cards intersecting an arbitrary content rectangle (used for the
    /// one-tile render margin around the viewport).
    pub fn pages_in_y(&self, y0: f32, y1: f32) -> std::ops::Range<usize> {
        let first = self.pages.partition_point(|page| page.top + page.height < y0);
        let last = self.pages.partition_point(|page| page.top <= y1);
        first..last.max(first)
    }

}

/// Scroll offsets (`offset_y`, `offset_x`) that place a normalised page point
/// (`fx`, `fy` inside `page`) under a canvas point during zoom. The page is
/// clamped to the document stack and the result to the scrollable bounds, so
/// pointer-anchored zooms and animated fit-page transitions share one formula.
pub fn zoom_anchor_offsets(
    layout: &PageLayout,
    page: usize,
    fx: f32,
    fy: f32,
    anchor_x: f32,
    anchor_y: f32,
    viewport_h: f32,
) -> (f32, f32) {
    let Some(target) = layout
        .page_rect(page)
        .or_else(|| layout.pages.last().copied())
    else {
        return (0.0, 0.0);
    };
    let max_y = (layout.total_h - viewport_h).max(0.0);
    let y = (target.top + fy * target.height - anchor_y).clamp(0.0, max_y);
    let x = (target.x + fx * target.width - anchor_x).clamp(0.0, layout.max_x);
    (y, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(heights: &[f32]) -> Vec<(f32, f32)> {
        heights.iter().map(|&h| (600.0, h)).collect()
    }

    fn layout(scale: f32, heights: &[f32], viewport_w: f32) -> PageLayout {
        PageLayout::compute(&sizes(heights), scale, viewport_w, 800.0)
    }

    #[test]
    fn visible_range_is_exact_and_uses_binary_search_order() {
        let l = layout(1.0, &[800.0, 800.0, 800.0], 900.0);
        // Viewport fully inside page 0 near the top.
        assert_eq!(l.visible_range(0.0, 100.0), 0..1);
        // Spanning the gap between page 0 and page 1.
        let y = l.pages[0].top + l.pages[0].height - 5.0;
        assert_eq!(l.visible_range(y, 50.0), 0..2);
        // Near the end.
        let bottom = l.pages[2].top + l.pages[2].height;
        assert_eq!(l.visible_range(bottom - 100.0, 100.0), 2..3);
        // Empty document never panics.
        let empty = PageLayout::compute(&[], 1.0, 900.0, 800.0);
        assert_eq!(empty.visible_range(0.0, 800.0), 0..0);
        assert_eq!(empty.page_at(50.0), 0);
    }

    #[test]
    fn horizontal_rule_centres_narrow_pages_and_keeps_gutter_for_wide_ones() {
        let narrow = PageLayout::compute(&[(400.0, 600.0)], 1.0, 900.0, 800.0);
        // (900 - 400) / 2 = 250 > gutter.
        assert!((narrow.pages[0].x - 250.0).abs() < 1e-4);
        assert_eq!(narrow.max_x, 0.0);

        let tight = PageLayout::compute(&[(700.0, 600.0)], 1.0, 900.0, 800.0);
        // Centred offset would be 100 > gutter; still centred.
        assert!((tight.pages[0].x - 100.0).abs() < 1e-4);

        let wide = PageLayout::compute(&[(1200.0, 600.0)], 1.0, 900.0, 800.0);
        assert!((wide.pages[0].x - PAGE_GUTTER).abs() < 1e-4);
        assert!((wide.max_x - (1200.0 + 2.0 * PAGE_GUTTER - 900.0)).abs() < 1e-4);
    }

    #[test]
    fn fit_modes_measure_the_viewport_minus_sidebar() {
        let full = fit_scale(ZoomMode::FitWidth, 1.0, 600.0, 800.0, 900.0, 800.0);
        let with_rail = fit_scale(ZoomMode::FitWidth, 1.0, 600.0, 800.0, 720.0, 800.0);
        assert!((full - (900.0 - PAGE_GUTTER * 2.0) / 600.0).abs() < 1e-5);
        assert!(with_rail < full);
        let page = fit_scale(ZoomMode::FitPage, 1.0, 600.0, 800.0, 900.0, 800.0);
        assert!(page <= full);
        assert!((page - (800.0 - PAGE_GUTTER * 2.0) / 800.0).abs() < 1e-5);
    }

    #[test]
    fn page_viewport_subtracts_chrome_and_sidebar() {
        let (w, h) = page_viewport(1200.0, 900.0, false, 232.0, false, false);
        assert_eq!(w, 1200.0);
        assert_eq!(h, 900.0 - chrome_top_h() - theme::STATUSBAR_H);
        let (w2, _) = page_viewport(1200.0, 900.0, true, 232.0, false, false);
        assert_eq!(w2, 1200.0 - 232.0);
        let (fw, fh) = page_viewport(1200.0, 900.0, true, 232.0, true, false);
        assert_eq!((fw, fh), (1200.0, 900.0));
        let (fo_w, fo_h) = page_viewport(1200.0, 900.0, true, 232.0, false, true);
        assert_eq!((fo_w, fo_h), (1200.0, 900.0 - theme::TITLEBAR_H));
    }

    #[test]
    fn zoom_anchor_keeps_the_same_pdf_point_under_the_pointer() {
        let before = layout(1.0, &[800.0, 800.0], 900.0);
        let after = layout(2.0, &[800.0, 800.0], 900.0);
        let offset = 120.0;
        let anchor = 300.0;
        let point = offset + anchor;
        let page = before.page_at(point);
        let fraction = (point - before.pages[page].top) / before.pages[page].height;
        let (new_offset, _) = zoom_anchor_offsets(&after, page, 0.5, fraction, 450.0, anchor, 800.0);
        let new_point = new_offset + anchor;
        let new_page = after.page_at(new_point);
        let new_fraction = (new_point - after.pages[new_page].top) / after.pages[new_page].height;
        assert_eq!((page, new_page), (0, 0));
        assert!((fraction - new_fraction).abs() < 1e-5);
    }

    #[test]
    fn zoom_anchor_works_on_a_later_page_and_zooming_out() {
        let before = layout(1.0, &[800.0, 800.0, 800.0], 900.0);
        let after = layout(1.5, &[800.0, 800.0, 800.0], 900.0);
        let offset = 1400.0;
        let anchor = 200.0;
        let page = before.page_at(offset + anchor);
        let fraction = (offset + anchor - before.pages[page].top) / before.pages[page].height;
        let (new_offset, _) = zoom_anchor_offsets(&after, page, 0.5, fraction, 450.0, anchor, 800.0);
        let new_page = after.page_at(new_offset + anchor);
        let new_fraction =
            (new_offset + anchor - after.pages[new_page].top) / after.pages[new_page].height;
        assert_eq!((page, new_page), (1, 1));
        assert!((fraction - new_fraction).abs() < 1e-5);

        let (back, _) = zoom_anchor_offsets(&before, page, 0.5, fraction, 450.0, anchor, 800.0);
        let back_page = before.page_at(back + anchor);
        let back_fraction = (back + anchor - before.pages[back_page].top)
            / before.pages[back_page].height;
        assert_eq!(back_page, page);
        assert!((fraction - back_fraction).abs() < 1e-5);
    }

    #[test]
    fn horizontal_zoom_keeps_the_same_document_column_under_the_anchor() {
        let before = PageLayout::compute(&[(1200.0, 600.0)], 1.0, 900.0, 800.0);
        let after = PageLayout::compute(&[(1200.0, 600.0)], 2.0, 900.0, 800.0);
        let offset_x = 200.0;
        let anchor_x = 300.0;
        let page_old = (offset_x + anchor_x - before.pages[0].x) / before.pages[0].width;
        let (_, new_x) = zoom_anchor_offsets(&after, 0, page_old, 0.5, anchor_x, 400.0, 800.0);
        let page_new = (new_x + anchor_x - after.pages[0].x) / after.pages[0].width;
        assert!((page_old - page_new).abs() < 1e-5);
    }

    #[test]
    fn page_at_clamps_before_and_after_the_stack() {
        let l = layout(1.0, &[800.0, 800.0], 900.0);
        assert_eq!(l.page_at(0.0), 0);
        assert_eq!(l.page_at(10_000.0), 1);
    }
}
