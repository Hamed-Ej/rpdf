use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::*;

use crate::document::Document;
use crate::state::{self, Fit, SavedState};
use crate::text::PageText;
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
        ToggleRail,
        ToggleNight,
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
        Dismiss,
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
/// Bounds for the effective page scale, in CSS pixels per PDF point. Used for
/// both fit modes and explicit zoom, so zooming in at a fit limit can never
/// silently go backwards.
const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 8.0;
/// Keyboard zoom step (and one wheel notch), as a multiplier.
const ZOOM_STEP: f32 = 1.15;
/// Per-pixel zoom sensitivity for precise Ctrl+wheel / trackpad gestures.
const WHEEL_ZOOM_SENSITIVITY: f32 = 0.0022;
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
/// Width of the thumbnails rail, in CSS pixels.
const RAIL_W: f32 = 180.0;
/// Thumbnail width inside the rail.
const THUMB_W: f32 = 132.0;
/// Space between a thumbnail and its page number.
const THUMB_LABEL_GAP: f32 = 6.0;
/// Height reserved for the page number under a thumbnail.
const THUMB_LABEL_H: f32 = 14.0;
/// Vertical gap between rail items.
const RAIL_GAP: f32 = 14.0;
/// Padding at the top and bottom of the rail list.
const RAIL_TOP: f32 = 16.0;
const RAIL_BOTTOM: f32 = 24.0;
/// How many thumbnails to keep per tab; the rest are re-rendered on demand.
const THUMB_LIMIT: usize = 40;
/// Height of the top band that brings the chrome back.
const CHROME_REVEAL_BAND: f32 = 56.0;
/// Continuous scrolling before the chrome fades away.
const CHROME_HIDE_DELAY: Duration = Duration::from_millis(400);
/// Idle time after scrolling before the chrome returns.
const CHROME_RETURN_DELAY: Duration = Duration::from_millis(900);
/// Time after the pointer leaves the window before the chrome hides.
const CHROME_LEAVE_DELAY: Duration = Duration::from_millis(1200);
/// Time constant of the chrome fade; settles in about 180 ms.
const CHROME_FADE_TAU: f32 = 0.06;

/// How the effective page scale is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ZoomMode {
    /// Fit the widest page to the viewport width.
    #[default]
    FitWidth,
    /// Fit the tallest page inside the viewport.
    FitPage,
    /// Explicit scale stored in `Tab::zoom` (CSS pixels per PDF point).
    Fixed,
}

impl ZoomMode {
    fn from_fit(fit: Fit) -> Self {
        match fit {
            Fit::Custom => Self::Fixed,
            Fit::Width => Self::FitWidth,
            Fit::Page => Self::FitPage,
        }
    }

    fn fit(self) -> Fit {
        match self {
            Self::FitWidth => Fit::Width,
            Self::FitPage => Fit::Page,
            Self::Fixed => Fit::Custom,
        }
    }
}

/// A text selection on one page, as inclusive cell indices into its
/// `PageText`. `anchor` is where the drag started, `focus` where it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    page: usize,
    anchor: u32,
    focus: u32,
}

impl Selection {
    fn range(self) -> (u32, u32) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }

    fn is_empty(self) -> bool {
        self.anchor == self.focus
    }
}

/// One search match on one page, as an inclusive cell range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SearchHit {
    page: usize,
    start: u32,
    end: u32,
}

/// Search bar state. `hits` always belongs to `tab_id` and `scanned_query`;
/// `scanned` records which pages of that tab have already been folded in, so
/// results grow incrementally as background text extraction finishes.
#[derive(Default)]
struct SearchState {
    open: bool,
    query: String,
    /// Caret position in bytes, always on a character boundary.
    caret: usize,
    select_all: bool,
    hits: Vec<SearchHit>,
    current: Option<usize>,
    tab_id: u64,
    scanned_query: String,
    scanned: HashSet<usize>,
}

/// One open document. Every tab keeps its own zoom, position and page cache, so
/// switching documents never re-renders what is already cached.
struct Tab {
    /// Stable handle for background render tasks, which outlive tab indices.
    id: u64,
    doc: Arc<Document>,
    /// Rasterized pages keyed by `(page index, scale bucket, night)`.
    cache: HashMap<(usize, i32, bool), Arc<Image>>,
    in_flight: HashSet<(usize, i32, bool)>,
    /// Small thumbnails for the rail, keyed by `(page, night)`.
    thumbs: HashMap<(usize, bool), Arc<Image>>,
    /// One thumbnail renders at a time so the rail never competes with pages.
    thumb_in_flight: Option<(usize, bool)>,
    /// Pages whose thumbnail failed, so they are not retried every frame.
    thumb_failed: HashSet<usize>,
    /// Extracted text per page, requested lazily for visible pages and, while
    /// searching, for every page.
    texts: HashMap<usize, Arc<PageText>>,
    text_failed: HashSet<usize>,
    /// One page is extracted at a time per tab.
    text_in_flight: Option<usize>,
    /// Active text selection on this tab, if any.
    selection: Option<Selection>,
    /// How the scale is chosen; see `ZoomMode`.
    zoom_mode: ZoomMode,
    /// Effective scale, in CSS pixels per PDF point. In fit modes this is
    /// refreshed from the last layout so it is always safe to display or save.
    zoom: f32,
    /// Page under the viewport centre.
    page: usize,
    /// Widest and tallest page in PDF points, cached because they are read
    /// every frame.
    widest: f32,
    tallest: f32,
    /// Page to bring to the top on the next layout (used when restoring a
    /// saved session, when the viewport size is not known yet).
    pending_restore: Option<usize>,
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
        let mut widest = 0.0_f32;
        let mut tallest = 0.0_f32;
        for index in 0..doc.page_count() {
            if let Some((width, height)) = doc.page_size(index) {
                widest = widest.max(width);
                tallest = tallest.max(height);
            }
        }

        Self {
            id,
            doc: Arc::new(doc),
            cache: HashMap::new(),
            in_flight: HashSet::new(),
            thumbs: HashMap::new(),
            thumb_in_flight: None,
            thumb_failed: HashSet::new(),
            texts: HashMap::new(),
            text_failed: HashSet::new(),
            text_in_flight: None,
            selection: None,
            zoom_mode: ZoomMode::FitWidth,
            zoom: 1.0,
            page: 0,
            widest,
            tallest,
            pending_restore: None,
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

/// Track and thumb geometry for the scrollbar, in canvas coordinates.
struct ScrollMetrics {
    track_y: f32,
    track_h: f32,
    thumb_y: f32,
    thumb_h: f32,
}

/// The scrollbar is drawn from the active tab every frame, but a drag needs a
/// little memory of its own: where inside the thumb the pointer landed, and how
/// lit the bar currently is.
#[derive(Default)]
struct Scrollbar {
    /// Pointer offset inside the thumb while dragging, in CSS pixels. `None`
    /// when no drag is in progress.
    grab: Option<f32>,
    /// True while the pointer is over the bar's hit strip.
    hovered: bool,
    /// Eased emphasis, 0 at rest and 1 when hovered or dragged.
    lit: f32,
}

/// Why the chrome is hidden. Scrolling brings it back after the idle window;
/// leaving the window waits for the pointer to come back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HideReason {
    Scroll,
    Leave,
}

/// Header and rail share one auto-hide state and one opacity.
struct Chrome {
    opacity: f32,
    hidden: Option<HideReason>,
    /// Pointer is inside the top reveal band.
    near_top: bool,
    /// Pointer is over the header or the open rail.
    over_chrome: bool,
    /// A wheel gesture started here, for the hide delay.
    scroll_started: Option<Instant>,
    /// Last scroll motion, for the return delay.
    last_scroll: Option<Instant>,
    /// When the pointer left the window.
    left_at: Option<Instant>,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            hidden: None,
            near_top: false,
            over_chrome: false,
            scroll_started: None,
            last_scroll: None,
            left_at: None,
        }
    }
}

/// Vertical metrics for the rail list, in rail content coordinates.
struct RailLayout {
    /// Top of each item.
    tops: Vec<f32>,
    /// Item height, thumbnail plus page number.
    heights: Vec<f32>,
    total: f32,
}

fn rail_layout(tab: &Tab) -> RailLayout {
    let count = tab.doc.page_count();
    let mut tops = Vec::with_capacity(count);
    let mut heights = Vec::with_capacity(count);
    let mut cursor = RAIL_TOP;

    for index in 0..count {
        let (width, height) = tab.doc.page_size(index).unwrap_or((612.0, 792.0));
        let thumb_h = if width > 0.0 {
            height * (THUMB_W / width)
        } else {
            THUMB_W
        };
        let item_h = thumb_h + THUMB_LABEL_GAP + THUMB_LABEL_H;
        tops.push(cursor);
        heights.push(item_h);
        cursor += item_h + RAIL_GAP;
    }

    let total = (cursor - RAIL_GAP + RAIL_BOTTOM).max(0.0);
    RailLayout {
        tops,
        heights,
        total,
    }
}

pub struct ReaderView {
    focus_handle: FocusHandle,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    scrollbar: Scrollbar,
    chrome: Chrome,
    rail_open: bool,
    rail_selection: Option<usize>,
    rail_focus: FocusHandle,
    rail_offset: f32,
    rail_target: f32,
    rail_scrolling: bool,
    /// Measured at render.
    rail_content: f32,
    rail_view: f32,
    /// Last page the rail auto-revealed, so it only follows real page changes.
    rail_page: Option<usize>,
    /// True while an easing loop is running.
    scrolling: bool,
    /// Time constant for the current gesture: wheel notches glide longer than
    /// trackpad input, which already arrives smooth.
    scroll_tau: f32,
    /// When the last scroll frame was drawn, for frame-rate independent easing.
    last_tick: Option<Instant>,
    /// Night reading switch: dims and warms rasterized pages. Saved in
    /// `state.json`; chrome is not tinted.
    night: bool,
    /// Last snapshot written to `state.json`, so unchanged state costs no I/O.
    last_saved: Option<SavedState>,
    error: Option<SharedString>,
    /// Search bar and its input focus.
    search: SearchState,
    search_focus: FocusHandle,
    /// True while a left-button text selection drag is in progress.
    selecting: bool,
    /// Last measured canvas size, so background results can scroll into view
    /// without a window handle.
    viewport_w: f32,
    viewport_h: f32,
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
            // Some layouts report the shifted key as `=` with shift still set.
            KeyBinding::new("ctrl-shift-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl--", ZoomOut, Some("Rpdf")),
            KeyBinding::new("ctrl-0", ResetZoom, Some("Rpdf")),
            KeyBinding::new("ctrl-b", ToggleRail, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-d", ToggleNight, Some("Rpdf")),
            KeyBinding::new("ctrl-f", SearchOpen, Some("Rpdf")),
            KeyBinding::new("ctrl-c", CopySelection, Some("Rpdf")),
            KeyBinding::new("ctrl-a", SelectAll, Some("Rpdf")),
            KeyBinding::new("escape", Dismiss, Some("Rpdf")),
            // While the rail has focus, arrows navigate thumbnails instead of pages.
            KeyBinding::new("up", RailUp, Some("Rail")),
            KeyBinding::new("down", RailDown, Some("Rail")),
            KeyBinding::new("enter", RailActivate, Some("Rail")),
            KeyBinding::new("escape", RailDismiss, Some("Rail")),
            // While the search bar has focus, it owns the keys the reader
            // would otherwise take (arrows, Enter, Esc, Ctrl+A/C).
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
        ]);

        let saved = state::load();
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            scrollbar: Scrollbar::default(),
            chrome: Chrome::default(),
            rail_open: saved.rail,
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
            night: saved.night,
            last_saved: None,
            error: None,
            search: SearchState::default(),
            search_focus: cx.focus_handle(),
            selecting: false,
            viewport_w: 0.0,
            viewport_h: 0.0,
        };

        // Explicit command-line files win over the remembered session.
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

        // Also make a final write on a graceful quit, after any last-moment
        // page change that has not been rendered yet.
        cx.on_app_quit(|this, _cx| {
            this.persist_state();
            async {}
        })
        .detach();

        this
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    fn snapshot_state(&self) -> SavedState {
        let Some(tab) = self.tabs.get(self.active) else {
            return SavedState {
                rail: false,
                night: self.night,
                ..SavedState::default()
            };
        };
        let count = tab.doc.page_count();
        let page = if count == 0 {
            1
        } else {
            (tab.page + 1).min(count)
        };
        SavedState {
            path: Some(tab.doc.path().to_string_lossy().into_owned()),
            page,
            zoom: tab.zoom,
            night: self.night,
            rail: self.rail_open,
            fit: tab.zoom_mode.fit(),
        }
    }

    /// Mirror the active document into `state.json` when anything persisted
    /// has changed. Cheap to call often: an unchanged snapshot does no I/O.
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

    /// Reopen the last document at its page, zoom mode and reading switches.
    /// A missing or unreadable file falls through to the empty state silently.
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
        self.active = 0;
        self.rail_selection = (count > 0).then_some(page);
        self.error = None;
        cx.notify();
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
        self.search_refresh_for_active(true, cx);
        self.persist_state();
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
        let page = tab.page;
        // The rail belongs to the document, so it restarts at the new one.
        self.rail_page = None;
        self.rail_selection = Some(page);
        self.rail_offset = 0.0;
        self.rail_target = 0.0;
        self.rail_scrolling = false;
        self.selecting = false;
        self.search_refresh_for_active(true, cx);
        self.persist_state();
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
            self.rail_open = false;
            self.rail_selection = None;
            self.rail_page = None;
            self.reset_search();
        } else if self.active > index || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
            self.rail_page = None;
        }
        self.selecting = false;
        self.search_refresh_for_active(true, cx);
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

    // ---------------------------------------------------------------- layout

    fn scroll_to_page(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.bounds().size.width.as_f32();
        let height = canvas_height(window);
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let layout = layout(tab, width, height);
        let Some(&top) = layout.tops.get(index) else {
            return;
        };
        tab.page = index;
        tab.jump_to(top);
        self.start_scrolling(cx);
    }

    /// Change the zoom mode, or the explicit scale in `ZoomMode::Fixed`.
    ///
    /// `anchor_y` is a point in canvas coordinates (0 at the top of the page
    /// viewport) that should keep showing the same PDF point after the zoom.
    /// `None` anchors at the viewport centre. Switching to fit-page instead
    /// centres the page currently under the viewport, which is what makes a
    /// whole page land neatly in the window.
    fn set_zoom(
        &mut self,
        mode: ZoomMode,
        scale: f32,
        anchor_y: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let width = window.bounds().size.width.as_f32();
        let height = canvas_height(window);
        let active = self.active;

        {
            let Some(tab) = self.tabs.get_mut(active) else {
                return;
            };

            if tab.zoom_mode == mode {
                match mode {
                    ZoomMode::Fixed
                        if (tab.zoom - scale.clamp(MIN_SCALE, MAX_SCALE)).abs() < 0.000_2 =>
                    {
                        return;
                    }
                    ZoomMode::FitWidth | ZoomMode::FitPage => return,
                    ZoomMode::Fixed => {}
                }
            }

            let before = layout(tab, width, height);
            let count = before.tops.len();
            let offset = tab.offset;
            let anchor = anchor_y.unwrap_or(height * 0.5).clamp(0.0, height);

            // The page under the viewport centre is the one fit-page shows.
            let centre_page = page_at(&before, offset + height * 0.5);

            let previous_mode = tab.zoom_mode;
            tab.zoom_mode = mode;
            if mode == ZoomMode::Fixed {
                tab.zoom = scale.clamp(MIN_SCALE, MAX_SCALE);
            }

            let after = layout(tab, width, height);
            let max = (after.total + PILL_CLEARANCE - height).max(0.0);
            let target = if mode == ZoomMode::FitPage && previous_mode != ZoomMode::FitPage {
                let top = after.tops.get(centre_page).copied().unwrap_or(0.0);
                let page_h = after.heights.get(centre_page).copied().unwrap_or(0.0);
                top - (height - page_h) * 0.5
            } else {
                zoom_offset(&before, &after, offset, anchor)
            }
            .clamp(0.0, max);

            tab.zoom = after.scale;
            tab.content_height = after.total + PILL_CLEARANCE;
            tab.view_height = height;
            tab.target = target;
            // Zoom is not a scroll: the layout is already at the new scale, so
            // an eased offset would read as a slide on top of the zoom.
            tab.offset = target;

            if count > 0 {
                let centre = target + height * 0.5;
                tab.page = after
                    .tops
                    .partition_point(|&top| top <= centre)
                    .saturating_sub(1)
                    .min(count - 1);
            }
        }

        self.scrolling = false;
        self.persist_state();
        cx.notify();
    }

    /// Ctrl+wheel zooms around the pointer, keeping the PDF line under the
    /// cursor where it is. Notches use the same 15% step as the keyboard;
    /// precise trackpad deltas zoom proportionally.
    fn zoom_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.bounds().size.width.as_f32();
        let height = canvas_height(window);
        let Some(current) = self
            .tabs
            .get(self.active)
            .map(|tab| page_scale(tab, width, height))
        else {
            return;
        };

        let factor = match event.delta {
            ScrollDelta::Lines(lines) => ZOOM_STEP.powf(lines.y),
            ScrollDelta::Pixels(delta) => (delta.y.as_f32() * WHEEL_ZOOM_SENSITIVITY).exp(),
        };
        if !factor.is_finite() || (factor - 1.0).abs() < 1e-6 {
            return;
        }
        let next = (current * factor).clamp(MIN_SCALE, MAX_SCALE);
        if (next - current).abs() < 0.000_2 {
            return;
        }

        let anchor_y = (event.position.y.as_f32() - HEADER_HEIGHT).clamp(0.0, height);
        self.set_zoom(ZoomMode::Fixed, next, Some(anchor_y), window, cx);
    }

    // -------------------------------------------------------------- scrolling

    fn on_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Scrolling or zooming the document means the reader has the floor again.
        if self.rail_open && self.rail_focus.is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
        if event.modifiers.secondary(cx) {
            self.zoom_wheel(event, window, cx);
            cx.stop_propagation();
            return;
        }

        let pixels = match event.delta {
            ScrollDelta::Pixels(delta) => delta.y.as_f32(),
            ScrollDelta::Lines(lines) => lines.y * WHEEL_LINE,
        };
        self.scroll_tau = if event.delta.precise() {
            TRACKPAD_TAU
        } else {
            WHEEL_TAU
        };

        // A wheel gesture is also the hide signal for the chrome: keep the
        // gesture start and its most recent motion.
        let now = Instant::now();
        if self.chrome.scroll_started.is_none() {
            self.chrome.scroll_started = Some(now);
        }
        self.chrome.last_scroll = Some(now);

        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        // Wheel deltas are positive upwards; the offset grows downwards.
        tab.target = (tab.target - pixels).clamp(0.0, tab.max_offset());
        self.start_scrolling(cx);
        cx.stop_propagation();
    }

    /// One frame of reader motion: the viewport ease and the scrollbar fade.
    ///
    /// Called from `render`, then asks the window for the next animation frame,
    /// so the motion is paced by the display rather than by a timer. Setting a
    /// target during the ease simply bends the curve; wheel notches accumulate.
    fn advance_motion(&mut self, window: &mut Window) {
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|tick| (now - tick).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.000_5, MAX_FRAME_SECS);
        self.last_tick = Some(now);

        let mut animating = false;
        if self.scrolling {
            animating |= self.step_scroll(dt);
        }
        if self.rail_scrolling {
            animating |= self.step_rail(dt);
        }

        // The thumb rests faint and lights up on hover, drag, or any scroll.
        let target = if self.scrolling || self.scrollbar.hovered || self.scrollbar.grab.is_some() {
            1.0
        } else {
            0.0
        };
        let lit = self.scrollbar.lit;
        if (target - lit).abs() > 0.004 {
            self.scrollbar.lit = lit + (target - lit) * (1.0 - (-dt / FADE_TAU).exp());
            animating = true;
        } else {
            self.scrollbar.lit = target;
        }

        animating |= self.step_chrome(now, dt, window);

        if animating {
            window.request_animation_frame();
        } else {
            self.last_tick = None;
        }
    }

    /// Ease the active tab's viewport one step towards its target.
    fn step_scroll(&mut self, dt: f32) -> bool {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            self.scrolling = false;
            return false;
        };

        let remaining = tab.target - tab.offset;
        if remaining.abs() < MIN_STEP {
            tab.offset = tab.target;
            self.scrolling = false;
            return false;
        }

        // Exponential approach in real time: same feel at 60, 120 or 144 Hz,
        // and a dropped frame cannot produce a visible jump.
        tab.offset += remaining * (1.0 - (-dt / self.scroll_tau).exp());
        true
    }

    /// Ease the rail list one step towards its target.
    fn step_rail(&mut self, dt: f32) -> bool {
        let remaining = self.rail_target - self.rail_offset;
        if remaining.abs() < MIN_STEP {
            self.rail_offset = self.rail_target;
            self.rail_scrolling = false;
            return false;
        }
        self.rail_offset += remaining * (1.0 - (-dt / self.scroll_tau).exp());
        true
    }

    /// Decide whether the chrome should be out, and fade it. Returns true while
    /// a fade or a pending deadline still needs frames.
    fn step_chrome(&mut self, now: Instant, dt: f32, window: &Window) -> bool {
        let mut pending = false;
        // While the rail or the search bar has keyboard focus, the chrome is
        // in use, not being read past: keep it up.
        let rail_focused = self.rail_open && self.rail_focus.is_focused(window);
        let search_focused = self.search.open && self.search_focus.is_focused(window);
        let chrome = &mut self.chrome;

        if chrome.hidden.is_none() {
            // Visible: look for a reason to hide.
            if rail_focused || search_focused {
                chrome.scroll_started = None;
                chrome.last_scroll = None;
                chrome.left_at = None;
            } else if let Some(start) = chrome.scroll_started {
                let still_scrolling = chrome.last_scroll.is_some_and(|last| {
                    now.saturating_duration_since(last) < Duration::from_millis(200)
                });
                if !still_scrolling {
                    // The gesture ended before the hide delay; nothing to hide.
                    chrome.scroll_started = None;
                    chrome.last_scroll = None;
                } else if !chrome.over_chrome
                    && now.saturating_duration_since(start) >= CHROME_HIDE_DELAY
                {
                    chrome.hidden = Some(HideReason::Scroll);
                    chrome.scroll_started = None;
                } else {
                    pending = true;
                }
            } else if let Some(left) = chrome.left_at {
                if now.saturating_duration_since(left) >= CHROME_LEAVE_DELAY {
                    chrome.hidden = Some(HideReason::Leave);
                } else {
                    pending = true;
                }
            }
        } else {
            // Hidden: look for a reason to return.
            if chrome.over_chrome || rail_focused || search_focused {
                chrome.hidden = None;
            } else if chrome.hidden == Some(HideReason::Scroll) {
                match chrome.last_scroll {
                    Some(last) if now.saturating_duration_since(last) < CHROME_RETURN_DELAY => {
                        pending = true;
                    }
                    _ => {
                        chrome.hidden = None;
                        chrome.last_scroll = None;
                    }
                }
            }
            // `Leave` stays hidden until the pointer moves back into the window.
        }

        let target = if chrome.hidden.is_some() { 0.0 } else { 1.0 };
        if (target - chrome.opacity).abs() > 0.004 {
            chrome.opacity += (target - chrome.opacity) * (1.0 - (-dt / CHROME_FADE_TAU).exp());
            pending = true;
        } else {
            chrome.opacity = target;
        }
        pending
    }

    fn start_scrolling(&mut self, cx: &mut Context<Self>) {
        if !self.scrolling {
            self.last_tick = Some(Instant::now());
        }
        self.scrolling = true;
        cx.notify();
    }

    // -------------------------------------------------------------- scrollbar

    fn scrollbar_hover(&mut self, hovered: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.scrollbar.hovered != *hovered {
            self.scrollbar.hovered = *hovered;
            cx.notify();
        }
    }

    fn scrollbar_press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let Some(metrics) = scrollbar_metrics(tab) else {
            return;
        };

        let y = event.position.y.as_f32() - HEADER_HEIGHT;
        if y >= metrics.thumb_y && y <= metrics.thumb_y + metrics.thumb_h {
            self.scrollbar.grab = Some(y - metrics.thumb_y);
            cx.stop_propagation();
            cx.notify();
            return;
        }

        // Track click: send the viewport to the clicked position through the
        // same ease as a page jump, and leave the thumb under the pointer so a
        // drag can start from there.
        let Some(offset) = scrollbar_offset(tab, y, metrics.thumb_h * 0.5) else {
            return;
        };
        let tab = &mut self.tabs[self.active];
        tab.jump_to(offset);
        self.scrollbar.grab = Some(metrics.thumb_h * 0.5);
        cx.stop_propagation();
        self.start_scrolling(cx);
    }

    /// Continue a scrollbar drag. Registered on the root, so the thumb keeps
    /// following the pointer even when it leaves the bar's narrow strip.
    fn scrollbar_drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(grab) = self.scrollbar.grab else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.scrollbar.grab = None;
            cx.notify();
            return;
        }

        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let y = event.position.y.as_f32() - HEADER_HEIGHT;
        let Some(offset) = scrollbar_offset(tab, y, grab) else {
            return;
        };
        // Dragging is direct manipulation: the thumb stays under the pointer,
        // so the viewport follows without an ease of its own.
        tab.offset = offset;
        tab.target = offset;
        self.scrolling = false;
        cx.notify();
    }

    fn release_scrollbar(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let released = self.scrollbar.grab.take().is_some();
        let stopped_drag = std::mem::take(&mut self.selecting);
        if released || stopped_drag {
            cx.notify();
        }
    }

    /// Cell under a window-space point on the active tab. Without `clamp` the
    /// point has to land inside a page; with it, points outside the page are
    /// still mapped to the nearest cell, which is what a drag wants.
    fn hit_cell_at(&self, x: f32, y: f32, clamp: bool) -> Option<(usize, u32)> {
        let tab = self.tabs.get(self.active)?;
        let width = self.viewport_w;
        let height = self.viewport_h;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let layout = layout(tab, width, height);
        if layout.tops.is_empty() {
            return None;
        }
        let cy = y - HEADER_HEIGHT + tab.offset;
        let page = layout
            .tops
            .partition_point(|&top| top <= cy)
            .saturating_sub(1);
        let top = layout.tops[page];
        let page_h = layout.heights[page];
        if !clamp && !(cy >= top && cy <= top + page_h) {
            return None;
        }
        let (base_w, base_h) = tab.doc.page_size(page).unwrap_or((612.0, 792.0));
        let scale = layout.scale;
        let card_w = base_w * scale;
        let left = (width - card_w) * 0.5;
        let px = (x - left) / scale;
        let py = (cy - top) / scale;
        if !clamp && !(px >= 0.0 && px <= base_w && py >= 0.0 && py <= base_h) {
            return None;
        }
        let text = tab.texts.get(&page)?;
        Some((page, text.hit_test(px, py)?))
    }

    /// Cell nearest to a window-space point on a specific page of the active
    /// tab, using that page's text if it has been extracted.
    fn cell_on_page(&self, page: usize, x: f32, y: f32) -> Option<u32> {
        let tab = self.tabs.get(self.active)?;
        let width = self.viewport_w;
        let height = self.viewport_h;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let scale = page_scale(tab, width, height);
        let layout = layout(tab, width, height);
        let top = *layout.tops.get(page)?;
        let (base_w, _) = tab.doc.page_size(page)?;
        let left = (width - base_w * scale) * 0.5;
        let cy = y - HEADER_HEIGHT + tab.offset;
        let px = (x - left) / scale;
        let py = (cy - top) / scale;
        let text = tab.texts.get(&page)?;
        text.hit_test(px, py)
    }

    /// Mouse down on the page canvas: focus the reader and start, extend or
    /// replace the text selection (single click, double-click word, triple-click
    /// line). Clicking off the text clears the selection.
    fn on_canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Clicking the page takes focus back from the rail or the search bar.
        window.focus(&self.focus_handle, cx);
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        let hit = self.hit_cell_at(x, y, false);
        let mut start_drag = false;
        let mut notify = false;
        let active = self.active;
        if let Some(tab) = self.tabs.get_mut(active) {
            match hit {
                Some((page, cell)) => {
                    let selection = if event.click_count >= 3 {
                        tab.texts.get(&page).map(|text| {
                            let (a, b) = text.line_at(cell);
                            Selection {
                                page,
                                anchor: a,
                                focus: b,
                            }
                        })
                    } else if event.click_count == 2 {
                        tab.texts.get(&page).map(|text| {
                            let (a, b) = text.word_at(cell);
                            Selection {
                                page,
                                anchor: a,
                                focus: b,
                            }
                        })
                    } else {
                        start_drag = true;
                        Some(Selection {
                            page,
                            anchor: cell,
                            focus: cell,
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

    /// Continue a text-selection drag while the left button is held. The drag
    /// stays on the anchor page (selection is per page in v2); points outside
    /// the page clamp to the nearest line or character.
    fn selection_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let active = self.active;
        let Some(selection) = self.tabs.get(active).and_then(|tab| tab.selection) else {
            self.selecting = false;
            return;
        };
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        let Some(cell) = self.cell_on_page(selection.page, x, y) else {
            return;
        };
        if cell != selection.focus
            && let Some(tab) = self.tabs.get_mut(active)
            && let Some(current) = tab.selection.as_mut()
        {
            current.focus = cell;
            cx.notify();
        }
    }

    /// Track where the pointer is for the chrome: near the top, over the rail,
    /// or gone. Also continues a scrollbar drag, which needs root-level moves.
    fn on_pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let y = event.position.y.as_f32();
        let x = event.position.x.as_f32();
        let near_top = y <= CHROME_REVEAL_BAND;
        let over_rail = self.rail_open && x <= RAIL_W;
        let over_chrome = near_top || over_rail;

        let mut changed = false;
        if self.chrome.near_top != near_top {
            self.chrome.near_top = near_top;
            changed = true;
        }
        if self.chrome.over_chrome != over_chrome {
            self.chrome.over_chrome = over_chrome;
            changed = true;
        }
        if self.chrome.left_at.take().is_some() {
            changed = true;
        }
        if over_chrome && self.chrome.hidden.take().is_some() {
            changed = true;
        }
        if changed {
            self.last_tick.get_or_insert_with(Instant::now);
            cx.notify();
        }

        self.scrollbar_drag(event, window, cx);
        self.selection_drag(event, cx);
    }

    /// A drag that leaves the window never sees its mouse-up, so drop it here.
    /// Leaving is also a reason to put the chrome away after a pause.
    fn leave_window(&mut self, _: &MouseExitEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.scrollbar.grab.take().is_some() || std::mem::take(&mut self.selecting) {
            cx.notify();
        }
        self.chrome.left_at = Some(Instant::now());
        self.chrome.near_top = false;
        self.chrome.over_chrome = false;
        self.last_tick.get_or_insert_with(Instant::now);
        cx.notify();
    }

    // ---------------------------------------------------------------- render

    fn request_page(&mut self, index: usize, scale: f32, cx: &mut Context<Self>) {
        let night = self.night;
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let key = (index, scale_bucket(scale), night);
        if tab.cache.contains_key(&key) || tab.in_flight.contains(&key) {
            return;
        }

        tab.in_flight.insert(key);
        let tab_id = tab.id;
        let doc = tab.doc.clone();
        let task = cx
            .background_executor()
            .spawn(async move { doc.render_page(index, scale, night) });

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

    /// Queue the next page whose text is missing: the nearest unextracted page
    /// in the visible slice first, and, while a search is open, every other
    /// page afterwards (starting at the page being read and wrapping around).
    fn request_texts(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        let active = self.active;
        let search_wants_all = self.search.open && !self.search.query.is_empty();
        let Some(tab) = self.tabs.get(active) else {
            return;
        };
        if tab.text_in_flight.is_some() {
            return;
        }
        let current = tab.page;
        let mut candidate: Option<(usize, usize)> = None;
        for index in first..=last {
            if tab.texts.contains_key(&index) || tab.text_failed.contains(&index) {
                continue;
            }
            let distance = index.abs_diff(current);
            if candidate.is_none_or(|(_, other)| distance < other) {
                candidate = Some((index, distance));
            }
        }
        if candidate.is_none() && search_wants_all {
            let count = tab.doc.page_count();
            for offset in 0..count {
                let index = (current + offset) % count;
                if tab.texts.contains_key(&index) || tab.text_failed.contains(&index) {
                    continue;
                }
                candidate = Some((index, 0));
                break;
            }
        }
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
                {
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
                }
                if this
                    .tabs
                    .get(this.active)
                    .is_some_and(|tab| tab.id == tab_id)
                {
                    this.fold_search_page(tab_id, index, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fold a newly extracted page into the active search results, keeping the
    /// current hit pointing at the same match and jumping to the first hit if
    /// there was none before.
    fn fold_search_page(&mut self, tab_id: u64, page: usize, cx: &mut Context<Self>) {
        if !self.search.open
            || self.search.query.is_empty()
            || self.search.tab_id != tab_id
            || self.search.scanned_query != self.search.query
            || self.search.scanned.contains(&page)
        {
            return;
        }
        let Some(text) = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .and_then(|tab| tab.texts.get(&page))
            .cloned()
        else {
            return;
        };
        self.search.scanned.insert(page);
        let found = text.find(&self.search.query);
        if found.is_empty() {
            return;
        }
        let previous = self
            .search
            .current
            .and_then(|index| self.search.hits.get(index))
            .copied();
        let mut added = false;
        for (start, end) in found {
            let hit = SearchHit { page, start, end };
            let at = self
                .search
                .hits
                .partition_point(|other| (other.page, other.start) < (hit.page, hit.start));
            self.search.hits.insert(at, hit);
            added = true;
        }
        if !added {
            return;
        }
        match previous {
            Some(previous) => {
                if let Some(index) = self.search.hits.iter().position(|hit| *hit == previous) {
                    self.search.current = Some(index);
                }
            }
            None => {
                self.search.current = Some(0);
                if let Some(hit) = self.search.hits.first().copied() {
                    self.scroll_to_hit(hit, cx);
                }
            }
        }
    }

    // ------------------------------------------------------------------- ui

    /// Queue the nearest missing thumbnail in the visible slice. One renders at
    /// a time, so the rail never competes with the page for CPU.
    fn request_thumbs(&mut self, first: usize, last: usize, dpr: f32, cx: &mut Context<Self>) {
        let night = self.night;
        let active = self.active;
        let Some(tab) = self.tabs.get(active) else {
            return;
        };
        if tab.thumb_in_flight.is_some() {
            return;
        }
        let current = tab.page;
        let mut best: Option<(usize, usize)> = None;
        for index in first..=last {
            if tab.thumbs.contains_key(&(index, night)) || tab.thumb_failed.contains(&index) {
                continue;
            }
            let distance = index.abs_diff(current);
            if best.is_none_or(|(_, other)| distance < other) {
                best = Some((index, distance));
            }
        }
        if let Some((index, _)) = best {
            self.request_thumb(index, dpr, night, cx);
        }
    }

    fn request_thumb(&mut self, index: usize, dpr: f32, night: bool, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let key = (index, night);
        if tab.thumb_in_flight.is_some()
            || tab.thumbs.contains_key(&key)
            || tab.thumb_failed.contains(&index)
        {
            return;
        }

        let (width, _) = tab.doc.page_size(index).unwrap_or((612.0, 792.0));
        let scale = if width > 0.0 {
            THUMB_W * dpr.max(1.0) / width
        } else {
            0.2
        };
        tab.thumb_in_flight = Some(key);
        let tab_id = tab.id;
        let doc = tab.doc.clone();
        let task = cx
            .background_executor()
            .spawn(async move { doc.render_page(index, scale, night) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(position) = this.tabs.iter().position(|tab| tab.id == tab_id) else {
                    return;
                };
                let tab = &mut this.tabs[position];
                if tab.thumb_in_flight == Some(key) {
                    tab.thumb_in_flight = None;
                }
                match result {
                    Ok(page) => {
                        tab.thumbs
                            .insert(key, Arc::new(Image::from_bytes(ImageFormat::Png, page.png)));
                        prune_thumbs(tab);
                    }
                    // A page that fails once is unlikely to succeed on retry.
                    Err(_) => {
                        tab.thumb_failed.insert(index);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn header(&self, theme: Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let has_doc = !self.tabs.is_empty();
        let many = self.tabs.len() > 1;
        let hidden = self.chrome.opacity <= 0.02;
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
            .opacity(self.chrome.opacity)
            .when(hidden, |this| this.invisible())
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
                    .children(has_doc.then(|| self.zoom_controls(theme, window, cx)))
                    .children(has_doc.then(|| self.rail_toggle(theme, cx)))
                    .children(has_doc.then(|| self.night_toggle(theme, cx)))
                    .child(control_button(
                        "open",
                        "Open",
                        theme,
                        cx.listener(|this, _, window, cx| this.pick_file(window, cx)),
                    ))
                    .child(div().w(px(1.0)).h(px(14.0)).mx(px(4.0)).bg(theme.hairline))
                    .child(window_controls(theme)),
            )
            .into_any_element()
    }

    fn zoom_controls(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let zoom = self.current_scale(window);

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
                    let scale = this.current_scale(window) / ZOOM_STEP;
                    this.set_zoom(ZoomMode::Fixed, scale, None, window, cx)
                }),
            ))
            .child(chip_button(
                "zoom-reset",
                format!("{:.0}%", zoom * 100.0),
                theme,
                cx.listener(Self::cycle_zoom_mode),
            ))
            .child(chip_button(
                "zoom-in",
                "+",
                theme,
                cx.listener(|this, _, window, cx| {
                    let scale = this.current_scale(window) * ZOOM_STEP;
                    this.set_zoom(ZoomMode::Fixed, scale, None, window, cx)
                }),
            ))
    }

    /// The rail toggle: three stacked bars, indigo when the rail is open.
    fn rail_toggle(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.rail_open;
        let bar = |width: f32| {
            div().w(px(width)).h(px(1.5)).rounded_full().bg(if open {
                theme.accent
            } else {
                theme.muted
            })
        };

        div()
            .id("toggle-rail")
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .flex_none()
            .rounded_full()
            .when(open, |this| this.bg(theme.hover))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.hover))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_rail(&ToggleRail, window, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(3.0))
                    .child(bar(12.0))
                    .child(bar(12.0))
                    .child(bar(8.0)),
            )
    }

    /// The night reading toggle: a crescent moon, indigo while night mode is on.
    fn night_toggle(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.night;
        div()
            .id("toggle-night")
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .flex_none()
            .rounded_full()
            .when(on, |this| this.bg(theme.hover))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.hover))
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_night(&ToggleNight, window, cx)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(if on { theme.accent } else { theme.muted })
                    .child("☾"),
            )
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
        let height = canvas_height(window);
        // Remembered for pointer hit-testing and for background search results
        // that need to scroll a hit into view without a window handle.
        self.viewport_w = width;
        self.viewport_h = height;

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
            let layout = layout(tab, width, height);
            (layout.scale, layout.tops, layout.heights, layout.total)
        };

        // Measure, then keep the viewport inside the new content bounds.
        let offset = {
            let tab = &mut self.tabs[active];
            tab.view_height = height;
            tab.content_height = total + PILL_CLEARANCE;
            // Keep the cached effective scale current for fit modes, which
            // depend on the viewport size.
            tab.zoom = scale;
            let max = tab.max_offset();

            if let Some(index) = tab.pending_restore.take() {
                let index = index.min(tab.doc.page_count().saturating_sub(1));
                let top = tops.get(index).copied().unwrap_or(0.0);
                let target = if tab.zoom_mode == ZoomMode::FitPage {
                    let page_h = heights.get(index).copied().unwrap_or(0.0);
                    top - (height - page_h) * 0.5
                } else {
                    top
                };
                tab.page = index;
                tab.offset = target.clamp(0.0, max);
                tab.target = tab.offset;
            }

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
        // No-op most frames; writes when the page, zoom, rail or document has
        // actually changed since the last snapshot.
        self.persist_state();

        for index in first..=last {
            self.request_page(index, scale, cx);
        }
        self.request_texts(first, last, cx);

        // Search highlights and the selection are painted as overlays on the
        // page cards, in page points scaled to the card.
        let active_tab = &self.tabs[active];
        let search_here = self.search.open
            && self.search.tab_id == active_tab.id
            && !self.search.query.is_empty();
        let current_hit = self.search.current;
        let selection = active_tab.selection;
        let mut hits_by_page: HashMap<usize, Vec<(usize, SearchHit)>> = HashMap::new();
        if search_here {
            for (hit_index, hit) in self.search.hits.iter().enumerate() {
                if hit.page >= first && hit.page <= last {
                    hits_by_page
                        .entry(hit.page)
                        .or_default()
                        .push((hit_index, *hit));
                }
            }
        }

        let mut pages: Vec<AnyElement> = Vec::with_capacity(last - first + 1);
        for (index, &card_h) in heights.iter().enumerate().take(last + 1).skip(first) {
            let (base_w, _) = self.tabs[active]
                .doc
                .page_size(index)
                .unwrap_or((612.0, 792.0));
            let card_w = base_w * scale;

            let body: AnyElement = {
                let bucket = scale_bucket(scale);
                let night = self.night;
                let cache = &self.tabs[active].cache;
                let cached = cache.get(&(index, bucket, night)).or_else(|| {
                    // Keep the previous raster on screen while the new scale
                    // renders. A slightly stretched page beats the blank flash
                    // that a skeleton on every zoom step produces. Never fall
                    // back across night modes, so toggling does not flash the
                    // other treatment.
                    cache
                        .iter()
                        .filter(|((page, _, other_night), _)| {
                            *page == index && *other_night == night
                        })
                        .min_by_key(|((_, other, _), _)| (*other).abs_diff(bucket))
                        .map(|(_, image)| image)
                });
                match cached {
                    Some(image) => img(image.clone())
                        .w(px(card_w))
                        .h(px(card_h))
                        .into_any_element(),
                    None => div()
                        .w(px(card_w))
                        .h(px(card_h))
                        .bg(theme.skeleton)
                        .into_any_element(),
                }
            };

            let mut overlay: Vec<AnyElement> = Vec::new();
            if let Some(text) = self.tabs[active].texts.get(&index) {
                if let Some(hits) = hits_by_page.get(&index) {
                    for (hit_index, hit) in hits {
                        let is_current = current_hit == Some(*hit_index);
                        for rect in text.range_rects(hit.start, hit.end) {
                            let left = rect[0] * scale;
                            let top = rect[1] * scale;
                            let w = (rect[2] - rect[0]) * scale;
                            let h = (rect[3] - rect[1]) * scale;
                            if w <= 0.0 || h <= 0.0 {
                                continue;
                            }
                            let mut el = div()
                                .absolute()
                                .left(px(left))
                                .top(px(top))
                                .w(px(w))
                                .h(px(h))
                                .rounded(px(2.0))
                                .bg(theme.accent_soft);
                            if is_current {
                                el = el.border_2().border_color(theme.accent);
                            }
                            overlay.push(el.into_any_element());
                        }
                    }
                }
                if let Some(selection) = selection
                    && selection.page == index
                    && !selection.is_empty()
                {
                    let (start, end) = selection.range();
                    for rect in text.range_rects(start, end) {
                        let left = rect[0] * scale;
                        let top = rect[1] * scale;
                        let w = (rect[2] - rect[0]) * scale;
                        let h = (rect[3] - rect[1]) * scale;
                        if w <= 0.0 || h <= 0.0 {
                            continue;
                        }
                        overlay.push(
                            div()
                                .absolute()
                                .left(px(left))
                                .top(px(top))
                                .w(px(w))
                                .h(px(h))
                                .rounded(px(2.0))
                                .bg(theme.accent_soft)
                                .into_any_element(),
                        );
                    }
                }
            }

            pages.push(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(PAGE_GAP))
                    .child(
                        div()
                            .relative()
                            .w(px(card_w))
                            .h(px(card_h))
                            .rounded(px(4.0))
                            .overflow_hidden()
                            .bg(theme.paper)
                            .border_1()
                            .border_color(theme.hairline)
                            .shadow_lg()
                            .child(body)
                            .children(overlay),
                    )
                    .into_any_element(),
            );
        }

        // The first page must sit `PAGE_GUTTER` from the top even when the list
        // is virtualized; each card carries its own trailing gap.
        let top_spacer = tops[first].max(0.0);
        let bottom_spacer =
            (total - (tops[last] + heights[last] + PAGE_GAP)).max(0.0) + PILL_CLEARANCE;

        let indicator = self.scrollbar(theme, cx);

        div()
            .id("page-canvas")
            .relative()
            .flex_1()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::on_wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_canvas_mouse_down))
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

    /// The thumbnails rail. It overlays the left edge and never reflows the
    /// page, so opening it does not move the text you are reading.
    fn rail(&mut self, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active;
        let height = (window.bounds().size.height.as_f32() - HEADER_HEIGHT).max(120.0);
        let dpr = window.scale_factor().max(1.0);

        let Some(tab) = self.tabs.get(active) else {
            return div().into_any_element();
        };
        let layout = rail_layout(tab);
        let current = tab.page;
        let count = layout.tops.len();
        if count == 0 {
            return div().into_any_element();
        }

        self.rail_view = height;
        self.rail_content = layout.total;
        let max = (layout.total - height).max(0.0);
        self.rail_target = self.rail_target.clamp(0.0, max);
        self.rail_offset = self.rail_offset.clamp(0.0, max);

        // Follow the page being read once the document settles, but never
        // chase it through a long eased jump or fight a manual rail scroll.
        if !self.scrolling && self.rail_page != Some(current) {
            self.rail_page = Some(current);
            if !self.rail_scrolling {
                self.reveal_index(current, &layout);
            }
        }
        let offset = self.rail_offset;

        // Visible slice of the list, with one item of runway each way.
        let top = offset;
        let bottom = offset + height;
        let mut first = 0usize;
        let mut last = count - 1;
        for index in 0..count {
            if layout.tops[index] + layout.heights[index] >= top {
                first = index;
                break;
            }
        }
        for index in (0..count).rev() {
            if layout.tops[index] <= bottom {
                last = index;
                break;
            }
        }
        first = first.saturating_sub(1);
        last = (last + 1).min(count - 1);

        self.request_thumbs(first, last, dpr, cx);

        let selection = self.rail_selection;
        let mut items: Vec<AnyElement> = Vec::with_capacity(last - first + 1);
        for index in first..=last {
            let item_h = layout.heights[index];
            let thumb_h = (item_h - THUMB_LABEL_GAP - THUMB_LABEL_H).max(1.0);
            let image = self.tabs[active].thumbs.get(&(index, self.night)).cloned();
            let is_current = index == current;
            let is_selected = selection == Some(index);

            let thumb: AnyElement = match image {
                Some(image) => img(image).w(px(THUMB_W)).h(px(thumb_h)).into_any_element(),
                None => div()
                    .w(px(THUMB_W))
                    .h(px(thumb_h))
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
                    .when(is_current, |this| {
                        this.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .w(px(2.0))
                                .h(px(thumb_h))
                                .rounded_full()
                                .bg(theme.accent),
                        )
                    })
                    .child(
                        div()
                            .id(("rail-item", index))
                            .mx(px(8.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .rounded(px(6.0))
                            .when(is_selected, |this| this.bg(theme.hover))
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.rail_selection = Some(index);
                                this.scroll_to_page(index, window, cx);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(THUMB_W))
                                    .h(px(thumb_h))
                                    .rounded(px(3.0))
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(theme.hairline)
                                    .bg(theme.paper)
                                    .child(thumb),
                            )
                            .child(
                                div()
                                    .mt(px(THUMB_LABEL_GAP))
                                    .h(px(THUMB_LABEL_H))
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .font_features(tabular_numerals())
                                    .text_color(if is_current {
                                        theme.accent
                                    } else {
                                        theme.muted
                                    })
                                    .child(format!("{}", index + 1)),
                            ),
                    )
                    .into_any_element(),
            );
        }

        // A slim position hint on the rail's edge, so a long list is not blind.
        let progress = (layout.total > height).then(|| {
            let track_h = (height - RAIL_TOP - RAIL_BOTTOM).max(1.0);
            let thumb_h = (height * height / layout.total).clamp(24.0, track_h);
            let ratio = (offset / max).clamp(0.0, 1.0);
            (thumb_h, RAIL_TOP + ratio * (track_h - thumb_h))
        });

        let hidden = self.chrome.opacity <= 0.02;
        div()
            .id("rail")
            .key_context("Rail")
            .track_focus(&self.rail_focus)
            .absolute()
            .top(px(HEADER_HEIGHT))
            .left_0()
            .bottom_0()
            .w(px(RAIL_W))
            .bg(theme.glass)
            .border_r_1()
            .border_color(theme.hairline)
            .overflow_hidden()
            .opacity(self.chrome.opacity)
            .when(hidden, |this| this.invisible())
            .on_scroll(cx.listener(Self::on_rail_wheel))
            .child(
                div()
                    .absolute()
                    .top(px(-offset))
                    .left_0()
                    .right_0()
                    .h(px(layout.total))
                    .children(items),
            )
            .when_some(progress, |this, (thumb_h, thumb_y)| {
                this.child(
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
            })
            .into_any_element()
    }

    /// Wheel over the rail scrolls the rail, not the document.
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

    /// Move the rail target just enough to show `index`, if it is off-screen.
    fn reveal_index(&mut self, index: usize, layout: &RailLayout) {
        let Some(&top) = layout.tops.get(index) else {
            return;
        };
        let bottom = top + layout.heights[index];
        let view = self.rail_view;
        if view <= 0.0 {
            return;
        }
        let max = (layout.total - view).max(0.0);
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

    /// The scrollbar: a wide invisible strip that receives the pointer, with a
    /// growing, brightening thumb inside it.
    fn scrollbar(&self, theme: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.get(self.active)?;
        let metrics = scrollbar_metrics(tab)?;
        let lit = self.scrollbar.lit;
        let width = SCROLLBAR_THUMB_W + (SCROLLBAR_THUMB_W_ACTIVE - SCROLLBAR_THUMB_W) * lit;
        let opacity = SCROLLBAR_REST_OPACITY + (1.0 - SCROLLBAR_REST_OPACITY) * lit;

        Some(
            div()
                .id("scrollbar")
                .absolute()
                .top_0()
                .right_0()
                .bottom_0()
                .w(px(SCROLLBAR_HIT_W))
                .on_hover(cx.listener(Self::scrollbar_hover))
                .on_mouse_down(MouseButton::Left, cx.listener(Self::scrollbar_press))
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.thumb_y))
                        .left(px((SCROLLBAR_HIT_W - width) * 0.5))
                        .w(px(width))
                        .h(px(metrics.thumb_h))
                        .rounded_full()
                        .bg(theme.muted)
                        .opacity(opacity),
                )
                .into_any_element(),
        )
    }

    /// The floating search field at the top-right of the canvas. Its text is
    /// edited directly from key events, so the bar itself owns the `Search`
    /// key context.
    fn search_bar(&self, theme: Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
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
            .w(px(196.0))
            .flex_none()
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
                                .child("Search in document"),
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
        let count = (!query.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .flex_none()
                .text_size(px(theme::TEXT_CAPTION))
                .font_features(tabular_numerals())
                .child(
                    div()
                        .text_color(if current.is_some() {
                            theme.accent
                        } else {
                            theme.muted
                        })
                        .child(format!("{}", current.map(|i| i + 1).unwrap_or(0))),
                )
                .child(div().text_color(theme.muted).child("/"))
                .child(div().text_color(theme.muted).child(format!("{total}")))
        });

        let can_step = total > 0;
        let prev = search_step_button(
            "search-prev",
            "‹",
            can_step,
            theme,
            cx.listener(|this, _, window, cx| this.search_prev(&SearchPrev, window, cx)),
        );
        let next = search_step_button(
            "search-next",
            "›",
            can_step,
            theme,
            cx.listener(|this, _, window, cx| this.search_next(&SearchNext, window, cx)),
        );
        let close = div()
            .id("search-close")
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.0))
            .flex_none()
            .rounded_full()
            .text_size(px(10.0))
            .text_color(theme.muted)
            .cursor_pointer()
            .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
            .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child("✕");

        div()
            .id("search-bar")
            .key_context("Search")
            .track_focus(&self.search_focus)
            .occlude()
            .absolute()
            .top(px(HEADER_HEIGHT + 12.0))
            .right(px(20.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(38.0))
            .pl(px(14.0))
            .pr(px(7.0))
            .bg(theme.glass)
            .border_1()
            .border_color(if focused {
                theme.accent
            } else {
                theme.hairline
            })
            .rounded_full()
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.chrome.hidden = None;
                    this.chrome.scroll_started = None;
                    this.chrome.last_scroll = None;
                    this.chrome.left_at = None;
                    this.last_tick.get_or_insert_with(Instant::now);
                    window.focus(&this.search_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::search_key_down))
            .child(input)
            .children(count)
            .child(prev)
            .child(next)
            .child(close)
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
            .opacity(0.88 + 0.12 * self.chrome.opacity)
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

    /// Effective CSS pixels per PDF point at the current window size.
    fn current_scale(&self, window: &Window) -> f32 {
        let width = window.bounds().size.width.as_f32();
        let height = canvas_height(window);
        self.tabs
            .get(self.active)
            .map(|tab| page_scale(tab, width, height))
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
        let scale = self.current_scale(window) * ZOOM_STEP;
        self.set_zoom(ZoomMode::Fixed, scale, None, window, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        let scale = self.current_scale(window) / ZOOM_STEP;
        self.set_zoom(ZoomMode::Fixed, scale, None, window, cx);
    }

    fn reset_zoom(&mut self, _: &ResetZoom, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(ZoomMode::FitWidth, 1.0, None, window, cx);
    }

    /// Clicking the percentage cycles fit-width → fit-page → 100% → fit-width.
    fn cycle_zoom_mode(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let (mode, scale) = match tab.zoom_mode {
            ZoomMode::FitWidth => (ZoomMode::FitPage, 1.0),
            ZoomMode::FitPage => (ZoomMode::Fixed, 1.0),
            ZoomMode::Fixed => (ZoomMode::FitWidth, 1.0),
        };
        self.set_zoom(mode, scale, None, window, cx);
    }

    fn open_document(&mut self, _: &OpenDocument, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(window, cx);
    }

    fn close_tab_action(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(self.active, cx);
        // Closing the last document also removes the rail, which may have had
        // focus; return it to the reader so the shortcuts keep working.
        if self.tabs.is_empty() {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn next_tab_action(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(1, cx);
    }

    fn prev_tab_action(&mut self, _: &PrevTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(-1, cx);
    }

    // ------------------------------------------------------- search & selection

    fn reset_search(&mut self) {
        self.search = SearchState::default();
    }

    /// Recompute hits for the active tab from whatever page text is available.
    /// Pages whose text has not been extracted yet are picked up later by
    /// `fold_search_page`.
    fn refresh_search(&mut self) {
        self.search.hits.clear();
        self.search.current = None;
        self.search.scanned.clear();
        self.search.scanned_query = self.search.query.clone();
        let Some(tab) = self.tabs.get(self.active) else {
            self.search.tab_id = 0;
            return;
        };
        self.search.tab_id = tab.id;
        if self.search.query.is_empty() {
            return;
        }
        let mut hits = Vec::new();
        let mut scanned = HashSet::new();
        for (page, text) in &tab.texts {
            for (start, end) in text.find(&self.search.query) {
                hits.push(SearchHit {
                    page: *page,
                    start,
                    end,
                });
            }
            scanned.insert(*page);
        }
        hits.sort_by_key(|hit| (hit.page, hit.start));
        self.search.scanned = scanned;
        self.search.hits = hits;
        if !self.search.hits.is_empty() {
            self.search.current = Some(0);
        }
    }

    /// Re-run the active search after the active tab changed.
    fn search_refresh_for_active(&mut self, jump: bool, cx: &mut Context<Self>) {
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
    fn scroll_to_hit(&mut self, hit: SearchHit, cx: &mut Context<Self>) {
        let width = self.viewport_w;
        let height = self.viewport_h;
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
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
        let l = layout(tab, width, height);
        let Some(&top) = l.tops.get(hit.page) else {
            return;
        };
        let y0 = top + rect[1] * l.scale;
        let y1 = top + rect[3] * l.scale;
        let current = tab.target;
        if y0 >= current + 24.0 && y1 <= current + height - PILL_CLEARANCE {
            return;
        }
        let max = (l.total + PILL_CLEARANCE - height).max(0.0);
        let desired = ((y0 + y1) * 0.5 - height * 0.5).clamp(0.0, max);
        tab.target = desired;
        self.scroll_tau = WHEEL_TAU;
        self.start_scrolling(cx);
    }

    /// Query text changed: refresh hits, jump to the first one, repaint.
    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.viewport_w = window.bounds().size.width.as_f32();
        self.viewport_h = canvas_height(window);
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

    fn search_open(&mut self, _: &SearchOpen, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let already_open = self.search.open;
        // Ctrl+F is an intent: bring the chrome back and restart its timers.
        self.chrome.hidden = None;
        self.chrome.scroll_started = None;
        self.chrome.last_scroll = None;
        self.chrome.left_at = None;
        self.last_tick.get_or_insert_with(Instant::now);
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

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.open && self.search.query.is_empty() {
            return;
        }
        self.reset_search();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn search_dismiss(&mut self, _: &SearchDismiss, window: &mut Window, cx: &mut Context<Self>) {
        self.close_search(window, cx);
    }

    fn search_next(&mut self, _: &SearchNext, _: &mut Window, cx: &mut Context<Self>) {
        self.search_step(1, cx);
    }

    fn search_prev(&mut self, _: &SearchPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.search_step(-1, cx);
    }

    fn search_step(&mut self, delta: isize, cx: &mut Context<Self>) {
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

    fn search_backspace(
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

    fn search_delete(&mut self, _: &SearchDelete, window: &mut Window, cx: &mut Context<Self>) {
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

    fn search_left(&mut self, _: &SearchLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = prev_char_boundary(&self.search.query, self.search.caret);
        cx.notify();
    }

    fn search_right(&mut self, _: &SearchRight, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = next_char_boundary(&self.search.query, self.search.caret);
        cx.notify();
    }

    fn search_home(&mut self, _: &SearchHome, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = 0;
        cx.notify();
    }

    fn search_end(&mut self, _: &SearchEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.search.select_all = false;
        self.search.caret = self.search.query.len();
        cx.notify();
    }

    fn search_select_all(&mut self, _: &SearchSelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if !self.search.query.is_empty() {
            self.search.select_all = true;
            cx.notify();
        }
    }

    fn search_copy(&mut self, _: &SearchCopy, _: &mut Window, cx: &mut Context<Self>) {
        if self.search.select_all && !self.search.query.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.search.query.clone()));
        }
    }

    fn search_paste(&mut self, _: &SearchPaste, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Typed characters arrive as key-down listeners: every keystroke the
    /// Search keymap does not claim is text.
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

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let Some(selection) = tab.selection else {
            return;
        };
        if selection.is_empty() {
            return;
        }
        let Some(text) = tab.texts.get(&selection.page) else {
            return;
        };
        let (start, end) = selection.range();
        let copied = text.text_range(start, end);
        if !copied.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(copied));
        }
    }

    /// Ctrl+A selects all extracted text on the page under the viewport centre.
    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let count = tab.doc.page_count();
        if count == 0 {
            return;
        }
        let page = tab.page.min(count - 1);
        let cells = tab.texts.get(&page).map(|text| text.cells.len());
        match cells {
            None => self.request_text(page, cx),
            Some(0) => {}
            Some(len) => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.selection = Some(Selection {
                        page,
                        anchor: 0,
                        focus: (len - 1) as u32,
                    });
                }
                self.selecting = false;
                cx.notify();
            }
        }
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

    /// Esc from the reader: closes search if it is open, otherwise clears the
    /// text selection.
    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.open {
            self.close_search(window, cx);
        } else {
            self.clear_selection(cx);
        }
    }

    fn toggle_night(&mut self, _: &ToggleNight, _: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        self.night = !self.night;
        // Caches are keyed by the night flag, so the current pages and
        // thumbnails re-render with the new treatment on the next frame and
        // toggling back is instant.
        self.persist_state();
        cx.notify();
    }

    // ------------------------------------------------------------------ rail

    fn toggle_rail(&mut self, _: &ToggleRail, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        self.rail_open = !self.rail_open;
        // The toggle is an intent: bring the chrome back for the duration and
        // restart the hide timers so it does not vanish under the action.
        self.chrome.hidden = None;
        self.chrome.scroll_started = None;
        self.chrome.last_scroll = None;
        self.chrome.left_at = None;
        self.last_tick.get_or_insert_with(Instant::now);

        if self.rail_open {
            let page = self.tabs[self.active].page;
            self.rail_selection = Some(page);
            self.rail_page = None;
            window.focus(&self.rail_focus, cx);
        } else {
            self.rail_selection = None;
            window.focus(&self.focus_handle, cx);
        }
        self.persist_state();
        cx.notify();
    }

    fn rail_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let count = tab.doc.page_count();
        if count == 0 {
            return;
        }
        let current = self.rail_selection.unwrap_or(tab.page);
        let next = (current as isize + delta).clamp(0, count as isize - 1) as usize;
        self.rail_selection = Some(next);
        let layout = rail_layout(&self.tabs[self.active]);
        self.reveal_index(next, &layout);
        // Arrow navigation is rail use, not reading: keep the chrome up.
        self.chrome.hidden = None;
        self.chrome.scroll_started = None;
        self.chrome.last_scroll = None;
        cx.notify();
    }

    fn rail_up(&mut self, _: &RailUp, _: &mut Window, cx: &mut Context<Self>) {
        self.rail_step(-1, cx);
    }

    fn rail_down(&mut self, _: &RailDown, _: &mut Window, cx: &mut Context<Self>) {
        self.rail_step(1, cx);
    }

    fn rail_activate(&mut self, _: &RailActivate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.rail_selection else {
            return;
        };
        self.scroll_to_page(index, window, cx);
        cx.notify();
    }

    fn rail_dismiss(&mut self, _: &RailDismiss, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}

impl Render for ReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(cx.window_appearance());
        self.advance_motion(window);

        let header = self.header(theme, window, cx);
        let canvas = self.canvas(theme, window, cx);
        let rail = self.rail_open.then(|| self.rail(theme, window, cx));

        div()
            .id("reader-root")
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
            .on_action(cx.listener(Self::toggle_rail))
            .on_action(cx.listener(Self::toggle_night))
            .on_action(cx.listener(Self::rail_up))
            .on_action(cx.listener(Self::rail_down))
            .on_action(cx.listener(Self::rail_activate))
            .on_action(cx.listener(Self::rail_dismiss))
            .on_action(cx.listener(Self::search_open))
            .on_action(cx.listener(Self::search_dismiss))
            .on_action(cx.listener(Self::search_next))
            .on_action(cx.listener(Self::search_prev))
            .on_action(cx.listener(Self::search_backspace))
            .on_action(cx.listener(Self::search_delete))
            .on_action(cx.listener(Self::search_left))
            .on_action(cx.listener(Self::search_right))
            .on_action(cx.listener(Self::search_home))
            .on_action(cx.listener(Self::search_end))
            .on_action(cx.listener(Self::search_select_all))
            .on_action(cx.listener(Self::search_copy))
            .on_action(cx.listener(Self::search_paste))
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::dismiss))
            .on_mouse_move(cx.listener(Self::on_pointer_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_scrollbar))
            .on_mouse_exit(cx.listener(Self::leave_window))
            .child(header)
            .child(canvas)
            .children(rail)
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
            .children(
                (self.search.open && !self.tabs.is_empty())
                    .then(|| self.search_bar(theme, window, cx)),
            )
    }
}

// ------------------------------------------------------------------ helpers

/// Height of the page viewport below the header, in CSS pixels.
fn canvas_height(window: &Window) -> f32 {
    (window.bounds().size.height.as_f32() - HEADER_HEIGHT).max(120.0)
}

/// Vertical metrics for one tab at one viewport size.
struct Layout {
    scale: f32,
    /// Distance from the top of the content to each page.
    tops: Vec<f32>,
    heights: Vec<f32>,
    total: f32,
}

/// Effective CSS pixels per PDF point for the current zoom mode.
fn page_scale(tab: &Tab, viewport_width: f32, viewport_height: f32) -> f32 {
    let available_w = (viewport_width - PAGE_GUTTER * 2.0).max(240.0);
    let fit_width = if tab.widest > 0.0 {
        available_w / tab.widest
    } else {
        1.0
    };

    let scale = match tab.zoom_mode {
        ZoomMode::FitWidth => fit_width,
        ZoomMode::FitPage => {
            let available_h = (viewport_height - PAGE_GUTTER * 2.0).max(160.0);
            let fit_height = if tab.tallest > 0.0 {
                available_h / tab.tallest
            } else {
                fit_width
            };
            fit_width.min(fit_height)
        }
        ZoomMode::Fixed => tab.zoom,
    };
    scale.clamp(MIN_SCALE, MAX_SCALE)
}

fn layout(tab: &Tab, viewport_width: f32, viewport_height: f32) -> Layout {
    let scale = page_scale(tab, viewport_width, viewport_height);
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

/// Index of the page containing content coordinate `y`; the last page is
/// sticky below the end of the document.
fn page_at(layout: &Layout, y: f32) -> usize {
    let count = layout.tops.len();
    if count == 0 {
        return 0;
    }
    layout
        .tops
        .partition_point(|&top| top <= y)
        .saturating_sub(1)
        .min(count - 1)
}

/// The scroll offset at the new scale that keeps the PDF point under
/// `anchor` (a canvas y, 0 at the top of the viewport) where it was. The
/// caller clamps the result to the new content bounds.
fn zoom_offset(before: &Layout, after: &Layout, offset: f32, anchor: f32) -> f32 {
    if before.tops.is_empty() || after.tops.is_empty() {
        return 0.0;
    }
    let point = offset + anchor;
    let page = page_at(before, point);
    let old_h = before.heights[page].max(0.001);
    let fraction = (point - before.tops[page]) / old_h;
    let new_top = after.tops.get(page).copied().unwrap_or(0.0);
    let new_h = after.heights.get(page).copied().unwrap_or(0.0);
    new_top + fraction * new_h - anchor
}

fn prune_cache(tab: &mut Tab) {
    if tab.cache.len() <= CACHE_LIMIT {
        return;
    }
    let current = tab.page;
    let mut keys: Vec<_> = tab.cache.keys().copied().collect();
    keys.sort_by_key(|(index, _, _)| index.abs_diff(current));
    for key in keys.into_iter().skip(CACHE_LIMIT) {
        tab.cache.remove(&key);
    }
}

/// Keep the rail's thumbnails near the page being read, so a long document
/// does not hold every page in memory.
fn prune_thumbs(tab: &mut Tab) {
    if tab.thumbs.len() <= THUMB_LIMIT {
        return;
    }
    let current = tab.page;
    let mut keys: Vec<_> = tab.thumbs.keys().copied().collect();
    keys.sort_by_key(|(index, _)| index.abs_diff(current));
    for key in keys.into_iter().skip(THUMB_LIMIT) {
        tab.thumbs.remove(&key);
    }
}

fn scrollbar_metrics(tab: &Tab) -> Option<ScrollMetrics> {
    let view = tab.view_height;
    let content = tab.content_height;
    let max = content - view;
    if max <= 1.0 || view <= 0.0 {
        return None;
    }

    let track_y = SCROLLBAR_INSET;
    let track_h = (view - SCROLLBAR_INSET * 2.0).max(1.0);
    let thumb_h = (view * view / content).clamp(SCROLLBAR_MIN_THUMB, track_h);
    let ratio = (tab.offset / max).clamp(0.0, 1.0);

    Some(ScrollMetrics {
        track_y,
        track_h,
        thumb_y: track_y + ratio * (track_h - thumb_h),
        thumb_h,
    })
}

/// The offset a drag implies, given the pointer position in canvas coordinates
/// and how far into the thumb it grabbed.
fn scrollbar_offset(tab: &Tab, pointer_y: f32, grab: f32) -> Option<f32> {
    let metrics = scrollbar_metrics(tab)?;
    let travel = metrics.track_h - metrics.thumb_h;
    if travel <= 0.0 {
        return None;
    }
    let ratio = ((pointer_y - grab - metrics.track_y) / travel).clamp(0.0, 1.0);
    Some(ratio * tab.max_offset())
}

fn scale_bucket(scale: f32) -> i32 {
    (scale * 100.0).round() as i32
}

/// Tabular figures, so a changing page count or zoom does not jitter.
fn tabular_numerals() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

/// Byte offset of the previous character boundary in `text`, clamped to `at`.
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

/// Byte offset of the next character boundary in `text`, clamped to its end.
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

/// Largest character boundary in `text` not past `at`.
fn floor_char_boundary(text: &str, at: usize) -> usize {
    let at = at.min(text.len());
    if text.is_char_boundary(at) {
        at
    } else {
        prev_char_boundary(text, at)
    }
}

/// Smallest bounding box `[x0, y0, x1, y1]` covering every rect.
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

/// The blinking-free text caret inside the search field.
fn caret_bar(theme: Theme) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(1.5))
        .h(px(15.0))
        .rounded(px(1.0))
        .bg(theme.accent)
}

/// Previous / next match button inside the search bar.
fn search_step_button(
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
        .size(px(24.0))
        .flex_none()
        .rounded_full()
        .text_size(px(14.0))
        .text_color(if enabled { theme.ink } else { theme.muted })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(move |style| style.bg(theme.hover))
                .on_click(on_click)
        })
        .child(label)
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

#[cfg(test)]
mod tests {
    use super::{Layout, PAGE_GAP, PAGE_GUTTER, page_at, zoom_offset};

    fn stacked(scale: f32, page_heights: &[f32]) -> Layout {
        let count = page_heights.len();
        let mut tops = Vec::with_capacity(count);
        let mut heights = Vec::with_capacity(count);
        let mut cursor = PAGE_GUTTER;
        for &height in page_heights {
            let height = height * scale;
            tops.push(cursor);
            heights.push(height);
            cursor += height + PAGE_GAP;
        }
        Layout {
            scale,
            tops,
            heights,
            total: cursor - PAGE_GAP + PAGE_GUTTER,
        }
    }

    #[test]
    fn cursor_zoom_keeps_the_same_pdf_point_under_the_pointer() {
        let before = stacked(1.0, &[800.0, 800.0]);
        let after = stacked(2.0, &[800.0, 800.0]);
        let offset = 120.0;
        let anchor = 300.0;
        let point = offset + anchor;
        let page = page_at(&before, point);
        let fraction = (point - before.tops[page]) / before.heights[page];

        let new_offset = zoom_offset(&before, &after, offset, anchor);
        let new_point = new_offset + anchor;
        let new_page = page_at(&after, new_point);
        let new_fraction = (new_point - after.tops[new_page]) / after.heights[new_page];

        assert_eq!((page, new_page), (0, 0));
        assert!((fraction - new_fraction).abs() < 1e-5);
    }

    #[test]
    fn cursor_zoom_works_on_a_later_page() {
        let before = stacked(1.0, &[800.0, 800.0, 800.0]);
        let after = stacked(1.5, &[800.0, 800.0, 800.0]);
        let offset = 1400.0;
        let anchor = 200.0;
        let point = offset + anchor;
        let page = page_at(&before, point);
        let fraction = (point - before.tops[page]) / before.heights[page];

        let new_offset = zoom_offset(&before, &after, offset, anchor);
        let new_point = new_offset + anchor;
        let new_page = page_at(&after, new_point);
        let new_fraction = (new_point - after.tops[new_page]) / after.heights[new_page];

        assert_eq!((page, new_page), (1, 1));
        assert!((fraction - new_fraction).abs() < 1e-5);
    }

    #[test]
    fn zooming_out_keeps_the_same_page_fraction() {
        let before = stacked(2.0, &[700.0, 700.0]);
        let after = stacked(1.0, &[700.0, 700.0]);
        let offset = 1700.0;
        let anchor = 500.0;
        let point = offset + anchor;
        let page = page_at(&before, point);
        let fraction = (point - before.tops[page]) / before.heights[page];

        let new_offset = zoom_offset(&before, &after, offset, anchor);
        let new_point = new_offset + anchor;
        let new_page = page_at(&after, new_point);
        let new_fraction = (new_point - after.tops[new_page]) / after.heights[new_page];

        assert_eq!((page, new_page), (1, 1));
        assert!((fraction - new_fraction).abs() < 1e-5);
    }

    #[test]
    fn page_at_clamps_before_and_after_the_stack() {
        let layout = stacked(1.0, &[800.0, 800.0]);
        assert_eq!(page_at(&layout, 0.0), 0);
        assert_eq!(page_at(&layout, 10_000.0), 1);
    }
}
