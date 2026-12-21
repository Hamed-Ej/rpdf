use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::prelude::*;
use gpui::*;

use crate::document::{
    Document, HighlightMask, LinkTarget, ReadingMode, RenderKind, RenderRequest, RenderResult,
    TILE_SIZE, ThumbKey, TileBase, TileKey, TilePool, build_highlight_mask, default_worker_count,
    dpr_milli, out_scale_from_micros, out_scale_micros,
};
use crate::state::{self, Bookmark, Highlight, HighlightColor, SavedState, SidebarMode};
use crate::text::{PageText, SearchOptions};
use crate::theme::{self, Theme, ThemeKind};
use crate::ui::layout::{
    MAX_SCALE, MIN_SCALE, PageLayout, ZoomMode, chrome_top_h, fit_scale, page_viewport,
    zoom_anchor_offsets,
};
use crate::update::{self, Status as UpdateStatus};

mod canvas;
mod chrome;
mod dialogs;
mod icons;
pub(crate) use icons::RpdfAssets;
mod input;
mod render;
mod search;
mod sidebar;
mod statusbar;
mod titlebar;
mod toolbar;
#[cfg(feature = "visual-tests")]
mod visual_test;

actions!(
    rpdf,
    [
        OpenDocument,
        NextPage,
        PrevPage,
        FirstPage,
        LastPage,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        FitWidthAction,
        FitPageAction,
        ToggleFullscreen,
        ToggleFocusMode,
        CloseTab,
        NextTab,
        PrevTab,
        ToggleRail,
        ToggleNight,
        ToggleBookmark,
        ToggleHighlight,
        GoBack,
        RailUp,
        RailDown,
        RailActivate,
        RailDismiss,
        SearchOpen,
        SearchDismiss,
        SearchNext,
        SearchPrev,
        SearchBackspace,
        SearchDelete,
        SearchLeft,
        SearchRight,
        SearchHome,
        SearchEnd,
        SearchSelectAll,
        SearchCopy,
        SearchPaste,
        CopySelection,
        SelectAll,
        PillBackspace,
        PillCommit,
        PillCancel,
        Dismiss,
    ]
);

/// Legacy alias kept for the canvas/search pointer arithmetic: total height
/// of the fixed chrome above the page viewport (title bar + toolbar).
const CHROME_TOP_H: f32 = chrome_top_h();
/// Keyboard zoom step (and one wheel notch), as a multiplier.
const ZOOM_STEP: f32 = 1.15;
/// Per-pixel zoom sensitivity for precise Ctrl+wheel / trackpad gestures.
const WHEEL_ZOOM_SENSITIVITY: f32 = 0.0022;
/// How long zoom must stay still before new tiles are requested. The old
/// raster is stretched under the gesture until then.
const ZOOM_DEBOUNCE: Duration = Duration::from_millis(120);
/// Duration of a smooth zoom transition for shortcuts, presets and fit modes.
const ZOOM_ANIM_SECS: f32 = 0.16;
/// Shorter zoom transition for Ctrl+wheel so continuous gestures stay attached.
const WHEEL_ZOOM_ANIM_SECS: f32 = 0.10;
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
/// Width of the scrollbar's interactive strip, in CSS pixels.
const SCROLLBAR_HIT_W: f32 = 14.0;
/// Thumb width at rest and while hovered or dragged.
const SCROLLBAR_THUMB_W: f32 = 5.0;
const SCROLLBAR_THUMB_W_ACTIVE: f32 = 8.0;
/// Distance from the top and bottom of the viewport to the scrollbar track.
const SCROLLBAR_INSET: f32 = 8.0;
/// Shortest thumb, so a long document still has something to grab.
const SCROLLBAR_MIN_THUMB: f32 = 36.0;
/// Thumb opacity when untouched, so the bar always reads as a handle.
const SCROLLBAR_REST_OPACITY: f32 = 0.35;
/// Time constant of the scrollbar's hover fade, in seconds.
const FADE_TAU: f32 = 0.055;
/// Entrance fades: dropdown menus, modal dialogs, tab switches and the
/// cross-fade when the app theme changes in Settings.
const MENU_FADE_SECS: f32 = 0.15;
const DIALOG_FADE_SECS: f32 = 0.18;
const TAB_FADE_SECS: f32 = 0.22;
const THEME_ANIM_SECS: f32 = 0.28;
/// Sidebar open/close slide, full travel.
const RAIL_ANIM_SECS: f32 = 0.22;
const RAIL_MIN_W: f32 = theme::SIDEBAR_MIN_W;
const RAIL_MAX_W: f32 = theme::SIDEBAR_MAX_W;
/// Thumbnail width inside the sidebar.
const THUMB_W: f32 = theme::THUMB_W;
/// Space between a thumbnail and its page-number badge.
const THUMB_LABEL_GAP: f32 = 6.0;
/// Height reserved for the page-number badge under a thumbnail.
const THUMB_LABEL_H: f32 = theme::THUMB_BADGE_H;
/// Vertical gap between sidebar entries.
const RAIL_GAP: f32 = 12.0;
/// Padding at the top and bottom of the sidebar list.
const RAIL_TOP: f32 = 12.0;
const RAIL_BOTTOM: f32 = 20.0;
/// Height of a search-result card in the sidebar (meta line + two snippet
/// lines with comfortable padding).
const SEARCH_ROW_H: f32 = 56.0;
const OUTLINE_ROW_H: f32 = 28.0;
/// Height of a bookmark row in the sidebar.
const BOOKMARK_ROW_H: f32 = 28.0;
/// Width of the invisible strip that resizes the sidebar.
const RESIZE_HANDLE_W: f32 = 8.0;
/// Below this window width the secondary toolbar controls collapse so the
/// document keeps its breathing room. The left and right groups share the
/// free space equally (so the pager stays centred), so each side box gets
/// only half of what is left after the pager; the widest group (right,
/// ~530 px at full width) therefore needs a ~1400 px window. 1440 leaves
/// margin for longer page counts (`/ 9999` widens the centre group).
const TOOLBAR_COMPACT_W: f32 = 1440.0;
/// Below this window width the zoom percentage field and fit buttons hide.
const TOOLBAR_MINIMAL_W: f32 = 880.0;
/// Base pixel caches are bounded independently of the GPU image cache.
const BASE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const IMAGE_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// Cropped highlighter masks are small; bound them independently of tiles.
const HIGHLIGHT_MASK_BYTES: usize = 24 * 1024 * 1024;
/// Pages of extracted text kept around the current page after a search ends.
const TEXT_KEEP_RADIUS: usize = 32;
/// Distance from the viewport edge where a selection drag starts auto-scroll.
const AUTO_SCROLL_EDGE: f32 = 44.0;
const AUTO_SCROLL_SPEED: f32 = 900.0;

/// A text caret on a page, as an inclusive cell index into `PageText`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DocPos {
    page: usize,
    cell: u32,
}

/// A text selection that may span pages. `anchor` is where the drag started,
/// `focus` where it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    anchor: DocPos,
    focus: DocPos,
}

impl Selection {
    fn is_empty(self) -> bool {
        self.anchor == self.focus
    }

    /// Start (earlier) and end (later) positions in document order.
    fn ordered(self) -> (DocPos, DocPos) {
        if (self.anchor.page, self.anchor.cell) <= (self.focus.page, self.focus.cell) {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }
}

/// Inclusive cell range on one page covered by a selection, if any.
fn selection_range_on_page(
    selection: Selection,
    page: usize,
    cell_count: usize,
) -> Option<(u32, u32)> {
    if cell_count == 0 || selection.is_empty() {
        return None;
    }
    let last = (cell_count - 1) as u32;
    let (a, b) = selection.ordered();
    if page < a.page || page > b.page {
        return None;
    }
    if a.page == b.page {
        let start = a.cell.min(last);
        let end = b.cell.min(last);
        return (start != end).then_some((start.min(end), start.max(end)));
    }
    if page == a.page {
        let start = a.cell.min(last);
        Some((start, last))
    } else if page == b.page {
        let end = b.cell.min(last);
        Some((0, end))
    } else {
        Some((0, last))
    }
}

/// One search match on one page, as an inclusive cell range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SearchHit {
    page: usize,
    start: u32,
    end: u32,
}

/// Search bar state. `hits` always belongs to `tab_id` and the scanned
/// query/options pair; `scanned` records which pages have already been folded
/// in, so results and progress grow as background extraction finishes.
#[derive(Default)]
struct SearchState {
    open: bool,
    query: String,
    /// Caret position in bytes, always on a character boundary.
    caret: usize,
    select_all: bool,
    options: SearchOptions,
    hits: Vec<SearchHit>,
    revealed_row: Option<usize>,
    current: Option<usize>,
    tab_id: u64,
    scanned_query: String,
    normalized_query: Vec<char>,
    scanned_options: SearchOptions,
    scanned: HashSet<usize>,
}

/// Sidebar modes shown beneath the sidebar header.
/// (`Search` is reached from search; the mode switcher exposes the rest.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SidebarTab {
    #[default]
    Pages,
    Search,
    Outline,
    Bookmarks,
}

impl SidebarTab {
    const SWITCHABLE: [SidebarTab; 3] = [Self::Pages, Self::Outline, Self::Bookmarks];

    fn label(self) -> &'static str {
        match self {
            Self::Pages => "Pages",
            Self::Search => "Search",
            Self::Outline => "Outline",
            Self::Bookmarks => "Bookmarks",
        }
    }

    fn from_mode(mode: SidebarMode) -> Self {
        match mode {
            SidebarMode::Pages => Self::Pages,
            SidebarMode::Outline => Self::Outline,
            SidebarMode::Bookmarks => Self::Bookmarks,
            SidebarMode::Search => Self::Pages,
        }
    }

    fn to_mode(self) -> SidebarMode {
        match self {
            Self::Pages => SidebarMode::Pages,
            Self::Outline => SidebarMode::Outline,
            Self::Bookmarks => SidebarMode::Bookmarks,
            Self::Search => SidebarMode::Search,
        }
    }
}

struct CacheEntry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

/// Identity of a cropped highlighter mask over one tile. `revision` changes
/// whenever any highlight or highlighter colour changes, so stale masks are
/// never reused; `color` keeps marks of different colours distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct HighlightMaskKey {
    tile: TileKey,
    mode: ReadingMode,
    color: HighlightColor,
    revision: u64,
}

/// In-flight animated zoom. `scale` is the visual scale for the current frame;
/// the anchor is a normalised page point held at a canvas point that glides
/// from `from_*` to `to_*` (fixed for pointer zoom, moving to the centre for a
/// fit-page transition).
struct ZoomAnim {
    from: f32,
    to: f32,
    scale: f32,
    started: Instant,
    duration: f32,
    anchor_page: usize,
    anchor_fx: f32,
    anchor_fy: f32,
    from_x: f32,
    from_y: f32,
    to_x: f32,
    to_y: f32,
}

impl ZoomAnim {
    fn apply_eased(&mut self, eased: f32) {
        self.scale = if self.from > 0.0 && self.to > 0.0 {
            self.from * (self.to / self.from).powf(eased)
        } else {
            self.from + (self.to - self.from) * eased
        };
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Entrance-fade opacity for an element that appeared at `since`: eases
/// 0 → 1 over `dur` seconds, and is always 1 with reduced motion.
fn fade_in(since: Option<Instant>, dur: f32, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.0;
    }
    match since {
        Some(start) => ease_out_cubic(start.elapsed().as_secs_f32() / dur),
        None => 1.0,
    }
}

/// Whether an entrance fade is still running (keeps the frame loop going).
fn fade_active(since: Option<Instant>, dur: f32) -> bool {
    since.is_some_and(|start| start.elapsed().as_secs_f32() < dur)
}

/// In-flight app-theme cross-fade in Settings.
#[derive(Clone, Copy)]
struct ThemeAnim {
    from: Theme,
    to: Theme,
    started: Instant,
}

/// In-flight sidebar slide: fraction travels `from` → the `rail_open`
/// target (1 or 0) over `dur` (proportional to the remaining distance, so
/// toggling mid-animation retargets smoothly).
#[derive(Clone, Copy)]
struct RailAnim {
    started: Instant,
    from: f32,
    dur: f32,
}

type LayoutCache = RefCell<Option<(f32, f32, f32, Arc<PageLayout>)>>;

/// One open document. Every tab keeps its own page theme, zoom, position,
/// worker pool and caches, so switching documents never re-renders what is
/// already cached.
struct Tab {
    /// Stable handle for background results, which outlive tab indices.
    id: u64,
    doc: Arc<Document>,
    /// File name and full path cached once so chrome and persistence never
    /// re-format the path every frame.
    name: SharedString,
    path_display: SharedString,
    /// Page sizes cached once for layout.
    sizes: Vec<(f32, f32)>,
    /// Sidebar thumbnail geometry, derived once from page sizes.
    rail: Arc<RailLayout>,
    /// Last computed page layout, keyed by `(scale, viewport_w, viewport_h)`.
    layout_cache: LayoutCache,
    mode: ReadingMode,
    pool: TilePool,
    generation: u64,
    wanted: HashSet<(RenderKind, ReadingMode)>,
    in_flight: HashSet<(RenderKind, ReadingMode)>,
    failed: HashSet<(RenderKind, ReadingMode)>,
    bases: HashMap<RenderKind, CacheEntry<Arc<TileBase>>>,
    base_bytes: usize,
    images: HashMap<(RenderKind, ReadingMode), CacheEntry<Arc<RenderImage>>>,
    image_bytes: usize,
    highlight_masks: HashMap<HighlightMaskKey, CacheEntry<HighlightMask>>,
    highlight_mask_bytes: usize,
    clock: u64,
    /// GPU textures evicted from the cache, drained in `render` with
    /// `Window::drop_image`.
    pending_drop: Vec<Arc<RenderImage>>,
    /// Extracted text per page, requested lazily for visible pages and, while
    /// searching, for every page.
    texts: HashMap<usize, Arc<PageText>>,
    text_failed: HashSet<usize>,
    text_in_flight: Option<usize>,
    /// Next page to inspect for background extraction during a search scan.
    text_cursor: usize,
    text_searching: bool,
    selection: Option<Selection>,
    /// Scroll positions to return to from internal link / outline jumps.
    back_stack: Vec<(usize, f32)>,
    zoom_mode: ZoomMode,
    /// Effective scale, in CSS pixels per PDF point. In fit modes this is
    /// refreshed from layout so it is always safe to display or save.
    zoom: f32,
    /// Page under the viewport centre.
    page: usize,
    /// Widest and tallest page in PDF points.
    widest: f32,
    tallest: f32,
    pending_restore: Option<usize>,
    /// Scroll offset in content CSS pixels.
    offset: f32,
    target: f32,
    offset_x: f32,
    target_x: f32,
    content_height: f32,
    view_height: f32,
    /// Effective CSS scale and DPR the tile cache is currently rendering for.
    tile_scale: f32,
    tile_dpr: u16,
    zoom_deadline: Option<Instant>,
    /// Active eased zoom transition; while present, layouts use its visual
    /// scale and tile rasterization waits for the transition to settle.
    zoom_anim: Option<ZoomAnim>,
    /// Last layout used, to anchor reading position across resize/reflow.
    live_layout: Option<Arc<PageLayout>>,
}

impl Tab {
    fn new(id: u64, doc: Document) -> Self {
        let mut sizes = Vec::with_capacity(doc.page_count());
        let mut widest = 0.0_f32;
        let mut tallest = 0.0_f32;
        for index in 0..doc.page_count() {
            let size = doc.page_size(index).unwrap_or((612.0, 792.0));
            widest = widest.max(size.0);
            tallest = tallest.max(size.1);
            sizes.push(size);
        }
        let name: SharedString = doc.file_name().into();
        let path_display: SharedString = doc.path().to_string_lossy().into_owned().into();
        let rail = Arc::new(rail_layout_for(&sizes));
        Self {
            id,
            doc: Arc::new(doc),
            name,
            path_display,
            sizes,
            rail,
            layout_cache: RefCell::new(None),
            mode: ReadingMode::Normal,
            pool: TilePool::new(default_worker_count()),
            generation: 0,
            wanted: HashSet::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            bases: HashMap::new(),
            base_bytes: 0,
            images: HashMap::new(),
            image_bytes: 0,
            highlight_masks: HashMap::new(),
            highlight_mask_bytes: 0,
            clock: 0,
            pending_drop: Vec::new(),
            texts: HashMap::new(),
            text_failed: HashSet::new(),
            text_in_flight: None,
            text_cursor: 0,
            text_searching: false,
            selection: None,
            back_stack: Vec::new(),
            zoom_mode: ZoomMode::FitWidth,
            zoom: 1.0,
            page: 0,
            widest,
            tallest,
            pending_restore: None,
            offset: 0.0,
            target: 0.0,
            offset_x: 0.0,
            target_x: 0.0,
            content_height: 0.0,
            view_height: 0.0,
            tile_scale: 0.0,
            tile_dpr: 0,
            zoom_deadline: None,
            zoom_anim: None,
            live_layout: None,
        }
    }

    fn max_offset(&self) -> f32 {
        (self.content_height - self.view_height).max(0.0)
    }

    fn jump_to(&mut self, offset: f32) {
        self.target = offset.clamp(0.0, self.max_offset());
    }

    /// Scale the current zoom mode resolves to at this viewport size.
    fn target_scale(&self, viewport_w: f32, viewport_h: f32) -> f32 {
        fit_scale(
            self.zoom_mode,
            self.zoom,
            self.widest,
            self.tallest,
            viewport_w,
            viewport_h,
        )
    }

    fn cached_layout(&self, scale: f32, viewport_w: f32, viewport_h: f32) -> Arc<PageLayout> {
        if let Some((cached_scale, cached_w, cached_h, layout)) = &*self.layout_cache.borrow()
            && (cached_scale - scale).abs() < 1e-5
            && (cached_w - viewport_w).abs() < 0.01
            && (cached_h - viewport_h).abs() < 0.01
        {
            return layout.clone();
        }
        let layout = Arc::new(PageLayout::compute(
            &self.sizes,
            scale,
            viewport_w,
            viewport_h,
        ));
        *self.layout_cache.borrow_mut() = Some((scale, viewport_w, viewport_h, layout.clone()));
        layout
    }

    fn target_layout(&self, viewport_w: f32, viewport_h: f32) -> Arc<PageLayout> {
        let scale = self.target_scale(viewport_w, viewport_h);
        self.cached_layout(scale, viewport_w, viewport_h)
    }

    /// Drop extracted page text outside the local reading window, keeping
    /// any pages covered by the current selection so copy still works.
    fn trim_texts(&mut self, radius: usize) {
        let selected = self.selection.map(|selection| {
            let (a, b) = selection.ordered();
            (a.page, b.page)
        });
        let current = self.page;
        self.texts.retain(|page, _| {
            page.abs_diff(current) <= radius
                || selected.is_some_and(|(a, b)| *page >= a && *page <= b)
        });
        self.text_searching = false;
        self.text_cursor = current;
    }

    /// Layout for the frame being drawn: the animated visual scale while a
    /// zoom transition runs, otherwise the mode's target scale.
    fn compute_layout(&self, viewport_w: f32, viewport_h: f32) -> Arc<PageLayout> {
        let scale = self
            .zoom_anim
            .as_ref()
            .map(|anim| anim.scale)
            .unwrap_or_else(|| self.target_scale(viewport_w, viewport_h));
        self.cached_layout(scale, viewport_w, viewport_h)
    }

    /// Drop queued jobs and in-flight bookkeeping for a fresh tile view.
    fn invalidate_queue(&mut self) {
        let (generation, dropped) = self.pool.new_generation();
        self.generation = generation;
        self.failed.clear();
        for identity in dropped {
            self.in_flight.remove(&identity);
        }
        self.wanted.clear();
    }

    fn touch_base(&mut self, kind: RenderKind) -> Option<Arc<TileBase>> {
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        let entry = self.bases.get_mut(&kind)?;
        entry.used = clock;
        Some(entry.value.clone())
    }

    fn insert_base(&mut self, kind: RenderKind, base: Arc<TileBase>) {
        if let Some(old) = self.bases.remove(&kind) {
            self.base_bytes = self.base_bytes.saturating_sub(old.bytes);
        }
        let bytes = base.byte_len();
        self.clock = self.clock.wrapping_add(1);
        self.bases.insert(
            kind,
            CacheEntry {
                value: base,
                bytes,
                used: self.clock,
            },
        );
        self.base_bytes += bytes;
        while self.base_bytes > BASE_CACHE_BYTES && self.bases.len() > 1 {
            let Some(oldest) = self
                .bases
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(entry) = self.bases.remove(&oldest) {
                self.base_bytes = self.base_bytes.saturating_sub(entry.bytes);
            }
        }
    }

    fn touch_image(&mut self, kind: RenderKind, mode: ReadingMode) -> Option<Arc<RenderImage>> {
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        let entry = self.images.get_mut(&(kind, mode))?;
        entry.used = clock;
        Some(entry.value.clone())
    }

    fn has_image(&self, kind: RenderKind, mode: ReadingMode) -> bool {
        self.images.contains_key(&(kind, mode))
    }

    fn image_byte_len(&self, kind: RenderKind) -> usize {
        match kind {
            RenderKind::Tile(key) => {
                let (pw, ph) = self
                    .doc
                    .page_size(key.page as usize)
                    .unwrap_or((612.0, 792.0));
                let out_scale = key.out_scale();
                let full_w = (pw * out_scale).ceil().max(1.0) as u32;
                let full_h = (ph * out_scale).ceil().max(1.0) as u32;
                let x0 = u32::from(key.tile.0) * TILE_SIZE;
                let y0 = u32::from(key.tile.1) * TILE_SIZE;
                let width = full_w.saturating_sub(x0).min(TILE_SIZE);
                let height = full_h.saturating_sub(y0).min(TILE_SIZE);
                (width as usize) * (height as usize) * 4
            }
            RenderKind::Thumb(key) => {
                let (pw, ph) = self
                    .doc
                    .page_size(key.page as usize)
                    .unwrap_or((612.0, 792.0));
                let height = if pw > 0.0 {
                    (ph * f32::from(key.width_px) / pw).ceil().max(1.0) as usize
                } else {
                    1
                };
                usize::from(key.width_px) * height * 4
            }
        }
    }

    fn insert_image(
        &mut self,
        kind: RenderKind,
        mode: ReadingMode,
        image: Arc<RenderImage>,
        bytes: usize,
    ) {
        let key = (kind, mode);
        if let Some(old) = self.images.remove(&key) {
            self.image_bytes = self.image_bytes.saturating_sub(old.bytes);
            self.pending_drop.push(old.value);
        }
        self.clock = self.clock.wrapping_add(1);
        self.images.insert(
            key,
            CacheEntry {
                value: image,
                bytes,
                used: self.clock,
            },
        );
        self.image_bytes += bytes;
        while self.image_bytes > IMAGE_CACHE_BYTES && self.images.len() > 1 {
            let Some(oldest) = self
                .images
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(entry) = self.images.remove(&oldest) {
                self.image_bytes = self.image_bytes.saturating_sub(entry.bytes);
                self.pending_drop.push(entry.value);
            }
        }
    }

    /// Drop all cached highlighter masks (after highlights, their colour or
    /// the page theme change) and hand the textures back for GPU eviction.
    fn clear_highlight_masks(&mut self) {
        for (_, entry) in self.highlight_masks.drain() {
            self.pending_drop.push(entry.value.image);
        }
        self.highlight_mask_bytes = 0;
    }

    /// Cropped highlighter mask for one tile and one mark colour, built on
    /// demand from the cached tile image and LRU-cached. Returns `None` when
    /// no rect lands on the tile or the source tile has not been rendered yet.
    fn highlight_mask(
        &mut self,
        key: TileKey,
        mode: ReadingMode,
        color: HighlightColor,
        revision: u64,
        rects: &[[u32; 4]],
    ) -> Option<HighlightMask> {
        let identity = HighlightMaskKey {
            tile: key,
            mode,
            color,
            revision,
        };
        if let Some(entry) = self.highlight_masks.get_mut(&identity) {
            self.clock = self.clock.wrapping_add(1);
            entry.used = self.clock;
            return Some(entry.value.clone());
        }
        let source = self
            .images
            .get(&(RenderKind::Tile(key), mode))?
            .value
            .clone();
        let (rgb, alpha) = theme::highlight_wash(color, mode == ReadingMode::Dark);
        let mask = build_highlight_mask(&source, mode, rects, rgb, alpha)?;
        let bytes = mask.byte_len();
        self.clock = self.clock.wrapping_add(1);
        self.highlight_masks.insert(
            identity,
            CacheEntry {
                value: mask.clone(),
                bytes,
                used: self.clock,
            },
        );
        self.highlight_mask_bytes += bytes;
        while self.highlight_mask_bytes > HIGHLIGHT_MASK_BYTES && self.highlight_masks.len() > 1 {
            let Some(oldest) = self
                .highlight_masks
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(entry) = self.highlight_masks.remove(&oldest) {
                self.highlight_mask_bytes = self.highlight_mask_bytes.saturating_sub(entry.bytes);
                self.pending_drop.push(entry.value.image);
            }
        }
        Some(mask)
    }

    /// Install the wanted set and queue whatever is missing, highest priority
    /// first. Cached bases are handed to workers so mode swaps never rasterize
    /// a page twice.
    fn apply_wanted(
        &mut self,
        wanted: HashSet<(RenderKind, ReadingMode)>,
        requests: Vec<(u8, RenderKind, ReadingMode)>,
    ) {
        if self.wanted != wanted {
            let dropped = self.pool.set_wanted(&wanted);
            self.wanted = wanted;
            for identity in dropped {
                self.in_flight.remove(&identity);
            }
        }
        let generation = self.generation;
        for (priority, kind, mode) in requests {
            let identity = (kind, mode);
            if self.in_flight.contains(&identity) {
                continue;
            }
            let base = self.touch_base(kind);
            let request = RenderRequest {
                kind,
                doc: self.doc.clone(),
                base,
                mode,
            };
            if self.pool.enqueue(priority, request, generation) {
                self.in_flight.insert(identity);
            }
        }
    }

    /// Nearest cached tile scale for each page in the cache, for the given
    /// mode and excluding `target_out_micros`. Scanning the image cache once
    /// per frame is much cheaper than once per visible page with missing
    /// tiles, and keeps the same fallback raster selection.
    fn fallback_tile_scales(
        &self,
        target_out_micros: u32,
        mode: ReadingMode,
    ) -> HashMap<usize, u32> {
        let mut best: HashMap<usize, (u32, u32)> = HashMap::new();
        for (kind, image_mode) in self.images.keys() {
            if *image_mode != mode {
                continue;
            }
            let RenderKind::Tile(key) = kind else {
                continue;
            };
            if key.out_scale_micros == target_out_micros {
                continue;
            }
            let page = key.page as usize;
            let diff = key.out_scale_micros.abs_diff(target_out_micros);
            let entry = best.entry(page).or_insert((u32::MAX, 0));
            if diff < entry.0 {
                *entry = (diff, key.out_scale_micros);
            }
        }
        best.into_iter()
            .map(|(page, (_, micros))| (page, micros))
            .collect()
    }
}

#[derive(Clone, Copy)]
enum ScrollAxis {
    Horizontal,
    Vertical,
}

struct ScrollMetrics {
    thumb_start: f32,
    thumb_len: f32,
    travel: f32,
    max_offset: f32,
}

#[derive(Default)]
struct Scrollbar {
    grab: Option<(ScrollAxis, f32)>,
    hovered: bool,
    lit: f32,
}

/// Inputs that determine the scheduled tile set. When this is unchanged and
/// no zoom debounce is pending, `schedule_tiles` is a no-op.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScheduleKey {
    tab_id: u64,
    scale_bits: u32,
    viewport_w_bits: u32,
    viewport_h_bits: u32,
    offset_bits: u32,
    offset_x_bits: u32,
    dpr_milli: u16,
    mode: ReadingMode,
    animating_zoom: bool,
    rail_pages: bool,
    rail_offset_bits: u32,
    rail_view_bits: u32,
    tile_scale_bits: u32,
    tile_dpr: u16,
}

/// Vertical metrics for the sidebar's thumbnail list. Tops and bottoms grow
/// monotonically, so visible slices are found with `partition_point`.
struct RailLayout {
    tops: Vec<f32>,
    heights: Vec<f32>,
    bottoms: Vec<f32>,
    total: f32,
}

impl RailLayout {
    /// Inclusive index range of items intersecting `[top, bottom]`, plus one
    /// item of runway on each side (matching the original linear scan).
    fn visible_range(&self, top: f32, bottom: f32) -> (usize, usize) {
        let count = self.tops.len();
        if count == 0 {
            return (0, 0);
        }
        let first_match = self
            .bottoms
            .partition_point(|&item_bottom| item_bottom < top);
        let first_scan = if first_match == count { 0 } else { first_match };
        let first = first_scan.saturating_sub(1);
        let last_match = self.tops.partition_point(|&item_top| item_top <= bottom);
        let last_scan = if last_match == 0 {
            count - 1
        } else {
            last_match - 1
        };
        let last = (last_scan + 1).min(count - 1);
        (first, last)
    }
}

fn rail_layout_for(sizes: &[(f32, f32)]) -> RailLayout {
    let count = sizes.len();
    let mut tops = Vec::with_capacity(count);
    let mut heights = Vec::with_capacity(count);
    let mut bottoms = Vec::with_capacity(count);
    let mut cursor = RAIL_TOP;
    for &(width, height) in sizes {
        let thumb_h = if width > 0.0 {
            height * (THUMB_W / width)
        } else {
            THUMB_W
        };
        let item_h = thumb_h + THUMB_LABEL_GAP + THUMB_LABEL_H;
        tops.push(cursor);
        heights.push(item_h);
        bottoms.push(cursor + item_h);
        cursor += item_h + RAIL_GAP;
    }
    let total = (cursor - RAIL_GAP + RAIL_BOTTOM).max(0.0);
    RailLayout {
        tops,
        heights,
        bottoms,
        total,
    }
}

pub struct ReaderView {
    update_status: UpdateStatus,
    focus_handle: FocusHandle,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    scrollbar: Scrollbar,
    rail_open: bool,
    sidebar_tab: SidebarTab,
    rail_width: f32,
    resizing_rail: Option<(f32, f32)>,
    rail_selection: Option<usize>,
    rail_focus: FocusHandle,
    rail_offset: f32,
    rail_target: f32,
    rail_scrolling: bool,
    rail_content: f32,
    rail_view: f32,
    rail_page: Option<usize>,
    scrolling: bool,
    scroll_tau: f32,
    last_tick: Option<Instant>,
    /// Zoom preset / fit dropdown in the toolbar.
    zoom_menu: bool,
    /// Highlighter colour dropdown in the toolbar.
    highlight_menu: bool,
    /// Overflow ("…") menu in the toolbar, holding secondary actions.
    overflow_menu: bool,
    /// Presentation fullscreen: window covers the display and every band of
    /// chrome (title bar, toolbar, sidebar, status bar) is hidden so only the
    /// document remains. Toggled with F11 / the fullscreen controls and exited
    /// with Esc.
    fullscreen: bool,
    /// Distraction-free focus view: still a normal window (title bar and
    /// window controls remain), but the toolbar, sidebar, status bar and
    /// scrollbar are hidden so the page gets the rest of the window. Toggled
    /// with Ctrl+Shift+F / the toolbar button / More menu, exited with Esc.
    focus_mode: bool,
    /// Editable zoom percentage field in the toolbar.
    zoom_edit: Option<String>,
    /// True while the zoom field still holds its pre-filled percentage; the
    /// first edit replaces it (select-all semantics).
    zoom_fresh: bool,
    zoom_focus: FocusHandle,
    pill_edit: Option<String>,
    /// True while the page field still holds its pre-filled value; the first
    /// edit replaces it (select-all semantics).
    pill_fresh: bool,
    pill_focus: FocusHandle,
    external_link: Option<String>,
    /// User bookmarks for the active document (loaded from `Bookmarks`).
    bookmarks: Vec<Bookmark>,
    /// User highlights across all documents (loaded from `SavedState`).
    highlights: Vec<Highlight>,
    /// Highlighter colour chosen for new marks (persisted).
    highlight_color: HighlightColor,
    /// Bumped whenever the highlight list changes, invalidating mask caches.
    highlight_rev: u64,
    last_saved: Option<SavedState>,
    /// User-selected application theme (Settings dialog).
    theme_kind: ThemeKind,
    /// Settings dialog visibility.
    settings_open: bool,
    /// Running app-theme cross-fade, if any.
    theme_anim: Option<ThemeAnim>,
    /// Entrance timestamps for pop-in surfaces, stamped on their
    /// closed→open transition in `track_transitions`.
    prev_zoom_menu: bool,
    zoom_menu_since: Option<Instant>,
    prev_highlight_menu: bool,
    highlight_menu_since: Option<Instant>,
    prev_overflow_menu: bool,
    overflow_since: Option<Instant>,
    prev_settings_open: bool,
    settings_since: Option<Instant>,
    prev_link_open: bool,
    link_since: Option<Instant>,
    prev_tab_id: Option<u64>,
    tab_fade_since: Option<Instant>,
    /// Running sidebar open/close slide, if any.
    rail_anim: Option<RailAnim>,
    error: Option<SharedString>,
    search: SearchState,
    search_focus: FocusHandle,
    selecting: bool,
    drag_pointer: Option<(f32, f32)>,
    hover_link: Option<(usize, usize)>,
    hover_cursor: CursorStyle,
    hovered_tab: Option<usize>,
    tab_scroll: ScrollHandle,
    /// Last measured page-viewport size (window minus chrome and sidebar).
    viewport_w: f32,
    viewport_h: f32,
    /// GPU textures evicted on tab close, drained with `drop_image`.
    gpu_drops: Vec<Arc<RenderImage>>,
    reduce_motion: bool,
    /// Last tile-scheduling inputs, so idle frames skip rebuilding the set.
    schedule_key: Option<ScheduleKey>,
    /// Re-renders the title bar when the window is maximized or restored.
    window_bounds_subscription: Option<Subscription>,
    window_maximized: bool,
    /// Palette the installed window icon was painted for.
    icon_key: Option<(u32, u32)>,
    /// Repaints when Windows switches light/dark while `ThemeKind::System` is active.
    appearance_subscription: Option<Subscription>,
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
            KeyBinding::new("pagedown", NextPage, Some("Rpdf")),
            KeyBinding::new("pageup", PrevPage, Some("Rpdf")),
            KeyBinding::new("home", FirstPage, Some("Rpdf")),
            KeyBinding::new("end", LastPage, Some("Rpdf")),
            KeyBinding::new("ctrl-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl-+", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl--", ZoomOut, Some("Rpdf")),
            KeyBinding::new("ctrl-0", ResetZoom, Some("Rpdf")),
            KeyBinding::new("ctrl-b", ToggleRail, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-d", ToggleNight, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-f", ToggleFocusMode, Some("Rpdf")),
            KeyBinding::new("ctrl-d", ToggleBookmark, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-h", ToggleHighlight, Some("Rpdf")),
            KeyBinding::new("alt-left", GoBack, Some("Rpdf")),
            KeyBinding::new("f11", ToggleFullscreen, Some("Rpdf")),
            KeyBinding::new("ctrl-f", SearchOpen, Some("Rpdf")),
            KeyBinding::new("ctrl-c", CopySelection, Some("Rpdf")),
            KeyBinding::new("ctrl-a", SelectAll, Some("Rpdf")),
            KeyBinding::new("escape", Dismiss, Some("Rpdf")),
            KeyBinding::new("up", RailUp, Some("Rail")),
            KeyBinding::new("down", RailDown, Some("Rail")),
            KeyBinding::new("enter", RailActivate, Some("Rail")),
            KeyBinding::new("escape", RailDismiss, Some("Rail")),
            KeyBinding::new("escape", SearchDismiss, Some("Search")),
            KeyBinding::new("enter", SearchNext, Some("Search")),
            KeyBinding::new("shift-enter", SearchPrev, Some("Search")),
            KeyBinding::new("up", SearchPrev, Some("Search")),
            KeyBinding::new("down", SearchNext, Some("Search")),
            KeyBinding::new("left", SearchLeft, Some("Search")),
            KeyBinding::new("right", SearchRight, Some("Search")),
            KeyBinding::new("home", SearchHome, Some("Search")),
            KeyBinding::new("end", SearchEnd, Some("Search")),
            KeyBinding::new("backspace", SearchBackspace, Some("Search")),
            KeyBinding::new("delete", SearchDelete, Some("Search")),
            KeyBinding::new("ctrl-a", SearchSelectAll, Some("Search")),
            KeyBinding::new("ctrl-c", SearchCopy, Some("Search")),
            KeyBinding::new("ctrl-v", SearchPaste, Some("Search")),
            KeyBinding::new("backspace", PillBackspace, Some("Pill")),
            KeyBinding::new("enter", PillCommit, Some("Pill")),
            KeyBinding::new("escape", PillCancel, Some("Pill")),
        ]);

        let saved = state::load();
        let mut this = Self {
            update_status: UpdateStatus::Idle,
            focus_handle: cx.focus_handle(),
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            scrollbar: Scrollbar::default(),
            rail_open: saved.rail,
            sidebar_tab: SidebarTab::from_mode(saved.sidebar_mode),
            rail_width: saved.sidebar_width.clamp(RAIL_MIN_W, RAIL_MAX_W),
            resizing_rail: None,
            rail_selection: None,
            rail_focus: cx.focus_handle(),
            rail_offset: 0.0,
            rail_target: 0.0,
            rail_scrolling: false,
            rail_content: 0.0,
            rail_view: 0.0,
            rail_page: None,
            scrolling: false,
            scroll_tau: WHEEL_TAU,
            last_tick: None,
            zoom_menu: false,
            highlight_menu: false,
            overflow_menu: false,
            fullscreen: false,
            focus_mode: false,
            zoom_edit: None,
            zoom_fresh: false,
            zoom_focus: cx.focus_handle(),
            pill_edit: None,
            pill_fresh: false,
            pill_focus: cx.focus_handle(),
            external_link: None,
            bookmarks: saved.bookmarks.clone(),
            highlights: saved.highlights.clone(),
            highlight_color: saved.highlight_color,
            highlight_rev: 0,
            last_saved: None,
            theme_kind: saved.theme,
            settings_open: false,
            theme_anim: None,
            prev_zoom_menu: false,
            zoom_menu_since: None,
            prev_highlight_menu: false,
            highlight_menu_since: None,
            prev_overflow_menu: false,
            overflow_since: None,
            prev_settings_open: false,
            settings_since: None,
            prev_link_open: false,
            link_since: None,
            prev_tab_id: None,
            tab_fade_since: None,
            rail_anim: None,
            error: None,
            search: SearchState::default(),
            search_focus: cx.focus_handle(),
            selecting: false,
            drag_pointer: None,
            hover_link: None,
            hover_cursor: CursorStyle::Arrow,
            hovered_tab: None,
            tab_scroll: ScrollHandle::new(),
            viewport_w: 0.0,
            viewport_h: 0.0,
            gpu_drops: Vec::new(),
            reduce_motion: false,
            schedule_key: None,
            window_bounds_subscription: None,
            window_maximized: false,
            icon_key: None,
            appearance_subscription: None,
        };

        if initial_paths.is_empty() {
            this.restore_session(&saved, cx);
        } else {
            for path in initial_paths {
                this.load(path, cx);
            }
        }
        if this.tabs.is_empty() {
            this.rail_open = false;
        }
        this.persist_state();

        if update::AUTOMATIC {
            this.check_updates(cx);
            cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(6 * 60 * 60))
                        .await;
                    if view.update(cx, |this, cx| this.check_updates(cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        cx.on_app_quit(|this, _cx| {
            this.persist_state();
            async {}
        })
        .detach();

        this
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.update_status,
            UpdateStatus::Checking | UpdateStatus::Installed(_)
        ) {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        cx.notify();
        let task = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |view, cx| {
            let status = task.await.unwrap_or_else(|error| {
                eprintln!("rpdf update: {error:#}");
                UpdateStatus::Failed
            });
            view.update(cx, |this, cx| {
                this.update_status = status;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Sidebar progress: 0 fully closed, 1 fully open, animating between
    /// on toggle. Always 0 in fullscreen/focus mode, where the sidebar is
    /// not part of the layout at all.
    pub(super) fn rail_fraction(&self) -> f32 {
        if self.fullscreen || self.focus_mode {
            return 0.0;
        }
        let target = if self.rail_open { 1.0 } else { 0.0 };
        match self.rail_anim {
            Some(anim) => {
                let t = anim.started.elapsed().as_secs_f32() / anim.dur.max(0.001);
                if t >= 1.0 {
                    target
                } else {
                    anim.from + (target - anim.from) * ease_out_cubic(t)
                }
            }
            None => target,
        }
    }

    /// Sidebar width on screen right now (full width × progress).
    pub(super) fn rail_effective_width(&self) -> f32 {
        self.rail_width * self.rail_fraction()
    }

    /// Begin sliding toward the current `rail_open` target from fraction
    /// `from` (captured before the toggle flipped the target).
    fn begin_rail_anim(&mut self, from: f32) {
        let target = if self.rail_open { 1.0 } else { 0.0 };
        let dist = (target - from).abs();
        if self.reduce_motion || dist < 0.001 {
            self.rail_anim = None;
        } else {
            self.rail_anim = Some(RailAnim {
                started: Instant::now(),
                from,
                dur: RAIL_ANIM_SECS * dist,
            });
        }
    }

    /// Whether the sidebar occupies layout space and is painted. True
    /// throughout the close animation until fully collapsed. Hidden in
    /// both fullscreen presentation mode and windowed focus mode.
    pub(super) fn rail_visible(&self) -> bool {
        self.rail_fraction() > 0.001
    }

    /// Fixed chrome height above the canvas in window coordinates. Zero in
    /// fullscreen presentation mode (all chrome hidden) and just the title bar
    /// in focus mode (toolbar hidden).
    pub(super) fn chrome_top(&self) -> f32 {
        if self.fullscreen {
            0.0
        } else if self.focus_mode {
            theme::TITLEBAR_H
        } else {
            CHROME_TOP_H
        }
    }

    /// Page viewport size: the window minus chrome and sidebar, the whole
    /// window in fullscreen, or window minus the title bar in focus mode.
    /// Single definition for fit/zoom/hit-testing.
    pub(super) fn canvas_size(&self, window: &Window) -> (f32, f32) {
        let size = window.bounds().size;
        page_viewport(
            size.width.as_f32(),
            size.height.as_f32(),
            self.rail_visible(),
            self.rail_effective_width(),
            self.fullscreen,
            self.focus_mode,
        )
    }

    fn spawn_pump(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else {
            return;
        };
        let rx = tab.pool.results();
        cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                // Results often arrive in bursts (one frame of tiles finishing
                // together). Install the whole burst under a single UI update
                // and notification instead of waking the window per tile.
                let mut batch = vec![first];
                while let Ok(result) = rx.try_recv() {
                    batch.push(result);
                }
                let alive = this
                    .update(cx, |this, cx| this.handle_render_results(tab_id, batch, cx))
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_render_results(
        &mut self,
        tab_id: u64,
        results: Vec<RenderResult>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(position) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            // The tab is gone; drop the textures on its next frame if any.
            for result in results {
                if let Some(image) = result.image {
                    self.gpu_drops.push(image);
                }
            }
            return false;
        };
        let active = self.active == position;
        let tab = &mut self.tabs[position];
        for result in results {
            tab.in_flight.remove(&(result.kind, result.mode));
            match result.error {
                Some(error) => {
                    tab.failed.insert((result.kind, result.mode));
                    if active {
                        self.error = Some(error.into());
                    }
                }
                None => {
                    let mut base_bytes = 0usize;
                    if let Some(base) = result.base {
                        base_bytes = base.byte_len();
                        tab.insert_base(result.kind, base);
                    }
                    if let Some(image) = result.image {
                        let bytes = tab.image_byte_len(result.kind).max(base_bytes);
                        tab.insert_image(result.kind, result.mode, image, bytes);
                    }
                    if active && self.error.is_some() {
                        self.error = None;
                    }
                }
            }
        }
        if active {
            cx.notify();
        }
        true
    }

    fn snapshot_state(&self) -> SavedState {
        let chrome = SavedState {
            sidebar_width: self.rail_width,
            sidebar_mode: self.sidebar_tab.to_mode(),
            bookmarks: self.bookmarks.clone(),
            highlights: self.highlights.clone(),
            highlight_color: self.highlight_color,
            theme: self.theme_kind,
            ..SavedState::default()
        };
        let Some(tab) = self.tabs.get(self.active) else {
            return SavedState {
                rail: self.rail_open,
                ..chrome
            };
        };
        let count = tab.doc.page_count();
        let page = if count == 0 {
            1
        } else {
            (tab.page + 1).min(count)
        };
        let mode = tab.mode;
        SavedState {
            path: Some(tab.path_display.to_string()),
            page,
            zoom: tab.zoom,
            night: mode == ReadingMode::Dark,
            rail: self.rail_open,
            fit: tab.zoom_mode.fit(),
            mode: (mode != ReadingMode::Normal).then_some(mode),
            sidebar_width: chrome.sidebar_width,
            sidebar_mode: chrome.sidebar_mode,
            bookmarks: chrome.bookmarks,
            highlights: chrome.highlights,
            highlight_color: chrome.highlight_color,
            theme: self.theme_kind,
        }
    }

    /// Bookmarks belonging to the active document, in page order.
    fn active_bookmarks(&self) -> Vec<Bookmark> {
        let Some(tab) = self.tabs.get(self.active) else {
            return Vec::new();
        };
        let path = tab.path_display.as_str();
        let mut mine: Vec<Bookmark> = self
            .bookmarks
            .iter()
            .filter(|b| b.path == path)
            .cloned()
            .collect();
        mine.sort_by_key(|b| b.page);
        mine
    }

    fn is_bookmarked(&self, page_zero_based: usize) -> bool {
        let Some(tab) = self.tabs.get(self.active) else {
            return false;
        };
        let path = tab.path_display.as_str();
        let page = page_zero_based + 1;
        self.bookmarks
            .iter()
            .any(|b| b.path == path && b.page == page)
    }

    /// Toggle a bookmark on the current page of the active document.
    fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let path = tab.path_display.as_str();
        let page = (tab.page + 1).min(tab.doc.page_count().max(1));
        if let Some(at) = self
            .bookmarks
            .iter()
            .position(|b| b.path == path && b.page == page)
        {
            self.bookmarks.remove(at);
        } else {
            let path = tab.path_display.to_string();
            self.bookmarks.push(Bookmark { path, page });
            self.bookmarks.sort_by_key(|b| b.page);
        }
        if self.sidebar_tab == SidebarTab::Bookmarks {
            self.rail_selection = None;
        }
        self.persist_state();
        cx.notify();
    }

    /// Inclusive cell ranges `(page, start, end)` covered by the current
    /// selection, or the word under a plain click. Empty when there is no
    /// text to mark (no selection, no extracted text, or a click on
    /// whitespace).
    fn highlight_segments(&self) -> Vec<(usize, u32, u32)> {
        let Some(tab) = self.tabs.get(self.active) else {
            return Vec::new();
        };
        let Some(selection) = tab.selection else {
            return Vec::new();
        };
        if selection.is_empty() {
            let pos = selection.focus;
            let Some(text) = tab.texts.get(&pos.page) else {
                return Vec::new();
            };
            if text
                .cells
                .get(pos.cell as usize)
                .is_none_or(|cell| cell.ch.is_whitespace())
            {
                return Vec::new();
            }
            let (start, end) = text.word_at(pos.cell);
            return vec![(pos.page, start, end)];
        }
        let (a, b) = selection.ordered();
        let mut segments = Vec::new();
        for page in a.page..=b.page {
            let Some(text) = tab.texts.get(&page) else {
                continue;
            };
            if let Some((start, end)) = selection_range_on_page(selection, page, text.cells.len()) {
                segments.push((page, start, end));
            }
        }
        segments
    }

    /// Whether any highlight in the active document touches these segments,
    /// matching the toggle action's remove condition.
    fn segments_touch_highlight(&self, segments: &[(usize, u32, u32)]) -> bool {
        if segments.is_empty() {
            return false;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return false;
        };
        let path = tab.path_display.as_str();
        segments.iter().any(|&(page, start, end)| {
            self.highlights.iter().any(|highlight| {
                highlight.path == path
                    && highlight.page == page + 1
                    && highlight.start <= end
                    && start <= highlight.end
            })
        })
    }

    /// Whether the current selection (or the word under the caret) touches an
    /// existing highlight, so the toolbar button and More menu offer removal.
    fn selection_highlighted(&self) -> bool {
        let segments = self.highlight_segments();
        self.segments_touch_highlight(&segments)
    }

    /// `Ctrl+Shift+H` / the toolbar marker / More menu: highlight the current
    /// selection (or the word under a plain click), or remove every highlight
    /// it touches. Purely an overlay + state entry, so it is instant, costs no
    /// re-render and never modifies the PDF on disk.
    fn toggle_highlight(&mut self, cx: &mut Context<Self>) {
        let segments = self.highlight_segments();
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if segments.is_empty() {
            return;
        }
        let color = self.highlight_color;
        let path = tab.path_display.to_string();
        let touches = |highlight: &Highlight| {
            highlight.path == path
                && segments.iter().any(|&(page, start, end)| {
                    highlight.page == page + 1 && highlight.start <= end && start <= highlight.end
                })
        };
        if self.highlights.iter().any(touches) {
            self.highlights.retain(|highlight| !touches(highlight));
        } else {
            let added = segments.into_iter().map(|(page, start, end)| Highlight {
                path: path.clone(),
                page: page + 1,
                start,
                end,
                color,
            });
            self.highlights.extend(added);
            self.highlights.sort_by(|a, b| {
                (a.path.as_str(), a.page, a.start).cmp(&(b.path.as_str(), b.page, b.start))
            });
        }
        self.highlight_rev = self.highlight_rev.wrapping_add(1);
        for tab in &mut self.tabs {
            tab.clear_highlight_masks();
        }
        self.persist_state();
        cx.notify();
    }

    /// Choose the highlighter colour used for new marks. Existing marks keep
    /// the colour they were made with; the selection is persisted.
    fn set_highlight_color(&mut self, color: HighlightColor, cx: &mut Context<Self>) {
        self.highlight_menu = false;
        if self.highlight_color != color {
            self.highlight_color = color;
            self.persist_state();
        }
        cx.notify();
    }

    fn persist_state(&mut self) {
        let snapshot = self.snapshot_state();
        if self.last_saved.as_ref() == Some(&snapshot) {
            return;
        }
        if let Err(err) = state::save(&snapshot) {
            eprintln!("rpdf: could not save reader state: {err:#}");
        }
        self.last_saved = Some(snapshot);
    }

    fn restore_session(&mut self, saved: &SavedState, cx: &mut Context<Self>) {
        let Some(path) = saved.path_buf() else {
            return;
        };
        let Ok(doc) = Document::open(&path) else {
            return;
        };
        let id = self.next_id;
        self.next_id += 1;
        let mut tab = Tab::new(id, doc);
        tab.mode = saved.reading_mode();
        tab.zoom_mode = ZoomMode::from_fit(saved.fit);
        tab.zoom = if saved.zoom.is_finite() {
            saved.zoom.clamp(MIN_SCALE, MAX_SCALE)
        } else {
            1.0
        };
        let count = tab.doc.page_count();
        let page = saved.page.saturating_sub(1).min(count.saturating_sub(1));
        tab.page = page;
        tab.pending_restore = Some(page);
        self.tabs.push(tab);
        self.spawn_pump(id, cx);
        self.active = 0;
        self.rail_selection = (count > 0 && self.sidebar_tab == SidebarTab::Pages).then_some(page);
        self.error = None;
        cx.notify();
    }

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
        if let Some(index) = self.tabs.iter().position(|tab| tab.doc.path() == path) {
            self.select_tab(index, cx);
            return;
        }
        match Document::open(&path) {
            Ok(doc) => {
                let id = self.next_id;
                self.next_id += 1;
                self.tabs.push(Tab::new(id, doc));
                self.spawn_pump(id, cx);
                self.error = None;
                self.activate_tab(self.tabs.len() - 1, cx);
                return;
            }
            Err(err) => self.error = Some(format!("{err:#}").into()),
        }
        cx.notify();
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.active && index < self.tabs.len() {
            self.activate_tab(index, cx);
        }
    }

    fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.active
            && let Some(previous) = self.tabs.get_mut(self.active)
        {
            let dropped = previous.pool.set_wanted(&HashSet::new());
            for identity in dropped {
                previous.in_flight.remove(&identity);
            }
        }
        self.active = index;
        self.tab_scroll.scroll_to_item(index);
        let tab = &mut self.tabs[index];
        tab.offset = tab.target;
        tab.offset_x = tab.target_x;
        let page = tab.page;
        self.scrollbar = Scrollbar::default();
        self.scrolling = false;
        self.rail_page = None;
        self.rail_selection = (self.sidebar_tab == SidebarTab::Pages).then_some(page);
        self.rail_offset = 0.0;
        self.rail_target = 0.0;
        self.rail_scrolling = false;
        self.selecting = false;
        self.drag_pointer = None;
        self.hover_link = None;
        self.hover_cursor = CursorStyle::Arrow;
        self.pill_edit = None;
        self.pill_fresh = false;
        self.zoom_edit = None;
        self.zoom_fresh = false;
        self.zoom_menu = false;
        self.highlight_menu = false;
        self.overflow_menu = false;
        self.search_refresh_for_active(true, cx);
        self.persist_state();
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let closing_active = self.active == index;
        let mut removed = self.tabs.remove(index);
        for image in removed.pending_drop.drain(..) {
            self.gpu_drops.push(image);
        }
        for (_, entry) in removed.images.drain() {
            self.gpu_drops.push(entry.value);
        }
        for (_, entry) in removed.highlight_masks.drain() {
            self.gpu_drops.push(entry.value.image);
        }
        self.hovered_tab = None;
        if !closing_active {
            // Keep the same document, search result and sidebar position.
            if index < self.active {
                self.active -= 1;
            }
            self.tab_scroll.scroll_to_item(self.active);
            cx.notify();
            return;
        }
        if !self.tabs.is_empty() {
            self.activate_tab(index.min(self.tabs.len() - 1), cx);
            return;
        }
        self.active = 0;
        self.rail_open = false;
        self.rail_anim = None;
        self.rail_selection = None;
        self.rail_page = None;
        self.selecting = false;
        self.drag_pointer = None;
        self.hover_link = None;
        self.pill_edit = None;
        self.zoom_edit = None;
        self.reset_search();
        if self.sidebar_tab == SidebarTab::Search {
            self.sidebar_tab = SidebarTab::Pages;
        }
        self.persist_state();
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

    fn set_mode(&mut self, mode: ReadingMode, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if tab.mode == mode {
            return;
        }
        tab.mode = mode;
        tab.clear_highlight_masks();
        tab.invalidate_queue();
        self.persist_state();
        cx.notify();
    }
}

/// Tabular figures, so a changing page count or zoom does not jitter.
fn tabular_numerals() -> FontFeatures {
    static FEATURES: OnceLock<FontFeatures> = OnceLock::new();
    FEATURES
        .get_or_init(|| FontFeatures(Arc::new(vec![("tnum".to_string(), 1)])))
        .clone()
}

fn prev_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    if at == 0 {
        return 0;
    }
    at -= 1;
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn next_char_boundary(text: &str, at: usize) -> usize {
    let at = at.min(text.len());
    if at >= text.len() {
        return text.len();
    }
    let mut next = at + 1;
    while next < text.len() && !text.is_char_boundary(next) {
        next += 1;
    }
    next
}

fn floor_char_boundary(text: &str, at: usize) -> usize {
    let at = at.min(text.len());
    if text.is_char_boundary(at) {
        at
    } else {
        prev_char_boundary(text, at)
    }
}

fn union_rect(rects: &[[f32; 4]]) -> Option<[f32; 4]> {
    let mut iter = rects.iter();
    let first = *iter.next()?;
    let mut out = first;
    for rect in iter {
        out[0] = out[0].min(rect[0]);
        out[1] = out[1].min(rect[1]);
        out[2] = out[2].max(rect[2]);
        out[3] = out[3].max(rect[3]);
    }
    Some(out)
}

impl ScrollMetrics {
    fn new(view: f32, max_offset: f32, offset: f32, corner: f32) -> Option<Self> {
        let track = view - 2.0 * SCROLLBAR_INSET - corner;
        if max_offset <= 1.0 || track <= SCROLLBAR_MIN_THUMB {
            return None;
        }
        let thumb_len = (track * view / (view + max_offset)).max(SCROLLBAR_MIN_THUMB);
        let travel = track - thumb_len;
        let thumb_start = SCROLLBAR_INSET + (offset / max_offset).clamp(0.0, 1.0) * travel;
        Some(Self {
            thumb_start,
            thumb_len,
            travel,
            max_offset,
        })
    }

    fn offset(&self, pointer: f32, grab: f32) -> f32 {
        ((pointer - grab - SCROLLBAR_INSET) / self.travel).clamp(0.0, 1.0) * self.max_offset
    }
}

impl ScrollAxis {
    fn metrics(self, tab: &Tab) -> Option<ScrollMetrics> {
        match self {
            Self::Vertical => {
                ScrollMetrics::new(tab.view_height, tab.max_offset(), tab.offset, 0.0)
            }
            Self::Horizontal => {
                let layout = tab.live_layout.as_ref()?;
                let corner = if tab.max_offset() > 1.0 {
                    SCROLLBAR_HIT_W
                } else {
                    0.0
                };
                ScrollMetrics::new(layout.viewport_w, layout.max_x, tab.offset_x, corner)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::selection_range_on_page;
    use super::{DocPos, Selection, ZoomAnim, ease_out_cubic};
    use std::time::Instant;

    #[test]
    fn zoom_animation_eases_monotonically_with_geometric_scale() {
        let mut anim = ZoomAnim {
            from: 1.0,
            to: 2.0,
            scale: 1.0,
            started: Instant::now(),
            duration: 0.16,
            anchor_page: 0,
            anchor_fx: 0.5,
            anchor_fy: 0.5,
            from_x: 100.0,
            from_y: 100.0,
            to_x: 100.0,
            to_y: 100.0,
        };
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert!(ease_out_cubic(0.25) > 0.25);
        anim.apply_eased(0.5);
        assert!((anim.scale - 2.0_f32.sqrt()).abs() < 1e-5);
        anim.apply_eased(1.0);
        assert!((anim.scale - 2.0).abs() < 1e-5);
    }

    #[test]
    fn selection_ranges_cover_cross_page_selections() {
        let selection = Selection {
            anchor: DocPos { page: 0, cell: 5 },
            focus: DocPos { page: 2, cell: 3 },
        };
        assert_eq!(selection_range_on_page(selection, 0, 10), Some((5, 9)));
        assert_eq!(selection_range_on_page(selection, 1, 4), Some((0, 3)));
        assert_eq!(selection_range_on_page(selection, 2, 8), Some((0, 3)));
        assert_eq!(selection_range_on_page(selection, 3, 8), None);
        let reversed = Selection {
            anchor: selection.focus,
            focus: selection.anchor,
        };
        assert_eq!(selection_range_on_page(reversed, 0, 10), Some((5, 9)));
        let same = Selection {
            anchor: DocPos { page: 1, cell: 2 },
            focus: DocPos { page: 1, cell: 2 },
        };
        assert_eq!(selection_range_on_page(same, 1, 5), None);
        let within = Selection {
            anchor: DocPos { page: 1, cell: 5 },
            focus: DocPos { page: 1, cell: 2 },
        };
        assert_eq!(selection_range_on_page(within, 1, 5), Some((2, 4)));
    }
}
