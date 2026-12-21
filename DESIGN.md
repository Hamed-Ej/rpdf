# rpdf — design system

The design brief for the v3 redesign, written down so the code has something
to be measured against. Where this file and the implementation disagree, the
implementation is the source of truth until this file is updated.

Current native captures show the [reader](docs/screenshot.png), [commands](docs/design/commands.png) and [theme preview](docs/design/theme-preview.png).

## 1. Direction

**Solid, layered chrome around the paper.** Graphite and Zinc use neutral
surfaces and a blue accent for selection and focus. Windowed focus
mode keeps the title bar and normal frame but removes the toolbar, sidebar,
floating status and scrollbar; presentation fullscreen removes every band of chrome
so only the page remains.

The frame has three structural bands, each with one job:

```
┌──────────────────────────────────────────────────────────────────────┐
│ [mark] rPDF   [ tab •  × ]  +                              −  □  ×    │ title bar, 38 px
├──────────────────────────────────────────────────────────────────────┤
│ [list] │ [ search… ] │           ‹ [page] / total ›     − [100% ⌄] + │ toolbar, 40 px
├────────┬─────────────────────────────────────────────────────────────┤
│ tiles  │                                                             │
│ ────── │                       page column                           │
│ thumbs │                                                             │
│        │                                                  scrollbar  │
└────────┴─────────────────────────────────────────────────────────────┘
```

## 2. Colour

All colours live in `src/theme.rs` as semantic tokens. The table below
documents the original warm palette, now called Ember Dark.

| Token | Dark | Role |
|---|---|---|
| `canvas` | `#0D0B09` | near-black backdrop behind the pages |
| `titlebar` | `#110F0D` | title bar; also the inset fill of the page and zoom fields |
| `toolbar` | `#17130F` | toolbar |
| `sidebar` | `#14110E` | sidebar |
| `statusbar` | `#15120F` | floating status |
| `surface` | `#221C17` | raised toolbar buttons, search field, inactive badges, tab hover |
| `surface_raised` | `#2D251E` | active tab chip, dropdown menus |
| `hover` / `pressed` | `#FFFFFF14` / `#FFFFFF24` | overlay states on any surface |
| `hairline` | `#30271F` | dividers, borders, thumbnail frames, menu borders |
| `ink` | `#F3ECE4` | primary text and icons (warm off-white) |
| `muted` | `#9C8F83` | secondary text, placeholders, disabled controls |
| `accent` | `#FF7A1A` | active tile, selected thumbnail border, badges, focus |
| `accent_text` | `#FFA45C` | accent text on dark surfaces and active menu items |
| `accent_dim` | `#3E2515` | fill of the active sidebar tile |
| `accent_ink` | `#1A0D02` | icon/text on `accent` |
| `accent_soft` | `#FF7A1A33` | active menu-row wash, text selection wash |
| `focus` | `#FF9A4D` | focused field borders |
| `selection` | `#FF7A1A59` | text-selection wash over page text |
| `search_hit` / `search_hit_current` | `#FFC85738` / `#FFC85780` | all search matches / current match |
| `search_accent` | `#FFC857` | outline around the current search match |
| `pdf_badge` | `#FF7A1A` | accent-coloured PDF badge in the tab chip |
| `danger` | `#F26D6D` | error text |
| `caption_close_hover` | `#E81123` | system close-button hover |

Settings stores a mode and two palettes. System follows Windows, defaulting
to Graphite in dark mode and Zinc in light mode. Existing named themes
keep their fixed appearance until the user selects System.

The window icon is painted in the palette's accent: the source mark in
`assets/icon.ico` is repainted with `accent` for the tile and `accent_ink` for
the book, so the taskbar/Alt-Tab icon turns blue for Tokyo Night, purple for
Catppuccin, and so on. `src/platform.rs` builds one icon per palette, caches it
and installs it with `WM_SETICON` whenever the resolved palette changes,
including when Windows itself flips light/dark under the System theme.

Page themes (`Normal`, `Dim`, `Dark`, `Sepia`) are applied to rendered page
and thumbnail rasters in `src/document.rs`, never to chrome.

Highlights use their own six-colour marker palette — Yellow (`#F5C518`
swatch, default), Green, Blue, Pink, Purple and Orange — chosen from the
toolbar highlighter's colour dropdown and persisted as `highlight_color` in
`state.json`. Each mark stores the colour it was made with. On the page, the
wash is not a flat quad over the raster: `build_highlight_mask` derives an
ink-knockout mask from the toned tile pixels, giving paper and background
pixels the marker tint while glyph (and anti-aliased glyph-edge) pixels keep
alpha near zero. Text therefore sits untouched above the wash and stays crisp
and readable in Normal, Dim, Sepia and Dark page themes.

## 3. Typography

[Bundled Geist](assets/fonts) (OFL, weights 400/500/600) across the whole UI.
Glyphs outside the bundled subset fall back through the system stack so
Persian, Arabic or CJK filenames still render.

| Role | Token | Size | Weight |
|---|---|---|---|
| Wordmark | `TEXT_WORDMARK` | 14 | 600 |
| Tab title | `TEXT_TAB` | 12 | 500 |
| Toolbar label / menus | `TEXT_LABEL` | 12 | 500 |
| Page field, total, zoom | `TEXT_PAGE` | 12 | 500 |
| Tooltips, captions, shortcuts | `TEXT_CAPTION` | 10.5 | 400/500 |
| Sidebar rows and tiles | `TEXT_SIDEBAR` | 11.5 | 500 |
| Floating status | `TEXT_STATUS` | 12 | 400/500 |

Numerals that change while scrolling or zooming use tabular figures
(`tabular_numerals()`).

## 4. Geometry and spacing

Tokens in `src/theme.rs`:

| Token | Value | Use |
|---|---|---|
| `TITLEBAR_H` | 38 | title bar height |
| `TOOLBAR_H` | 40 | toolbar height |
| `CONTROL_H` / `CONTROL_W` | 30 / 34 | every toolbar button |
| `ICON_SIZE` | 17 | icons inside toolbar buttons |
| `ICON_SIZE_SMALL` | 12 | title bar marks and tab close |
| `RADIUS_CONTROL` | 6 | buttons, fields, pills, tabs |
| `RADIUS_PANEL` | 8 | dropdown menus |
| `RADIUS_PAGE` | 4 | page cards |
| `TAB_H` | 26 | document tab chip |
| `SIDEBAR_TILE_H` | 34 | sidebar mode tile |
| `SIDEBAR_MIN_W` / `SIDEBAR_MAX_W` / `SIDEBAR_DEFAULT_W` | 196 / 340 / 280 | resizable sidebar |
| `THUMB_W` / `THUMB_BADGE_H` | 132 / 22 | thumbnail and page badge |
| `SPACE_1…6` | 4, 8, 12, 16, 20, 24 | 4 px spacing grid |

Icons are a 24×24 stroke set in `assets/icons/`, embedded via `include_bytes!`
and served through the app's `AssetSource` (`RpdfAssets`). They are painted as
`svg().path(..)` with `currentColor`, so tinting follows the token colour and
paint-time asset data is cached by path instead of copied every frame.

## 5. Components

### 5.1 Title bar

- 12 px left inset, 4 px right inset, `titlebar` fill, 1 px bottom hairline.
- Accent-coloured rounded-square app mark (22 px) with a dark open-book glyph, then the
  **rPDF** wordmark. The same mark is embedded as the Windows application icon
  (`assets/icon.ico`) for Explorer, the taskbar, Alt-Tab and the window class.
- Document tabs are 26 px chips: file-type badge (accent-coloured PDF badge), filename
  (truncated with ellipsis, max 200 px), close `×`. The active chip uses
  `surface_raised` with `ink` text; inactive chips are transparent with `muted`
  text and a subtle hover. The tab strip scrolls horizontally when tabs
  overflow.
- `+` opens a new tab through the native file picker.
- Window caption buttons (minimise, maximise/restore, close, 38 px wide) sit
  at the right; the maximise button switches to the restore glyph while the
  window is maximised. The empty title bar area drags the window and
  double-clicks to maximise.
- With more than one tab, middle-click closes a tab.

### 5.2 Toolbar

40 px band with 14 px left padding and 8 px right padding. Left, centre and
right groups share free space (`flex_1`) so the pager stays centred in the
window; groups never wrap.

- **Left** contains the sidebar toggle and search. The right group contains
  zoom, the highlighter and its colour selector, Commands on wide screens,
  and More. Bookmarks are available from More or Ctrl+D.
- **Highlighter colour dropdown** (`deferred`, priority 20): header
  `Highlighter colour` and six 28 px rows (Yellow, Green, Blue, Pink, Purple,
  Orange) with a 16 px swatch, label and active accent dot/wash. Choosing a
  row sets the colour for new marks, persists it and closes the menu. An expanded
  search can hide this control on narrow screens.
  `Esc` or a click outside dismisses it.
- **Search field**: dark inset pill with magnifier, placeholder
  `Search in document...`, and while active: clear `×` button, previous/next
  hit steppers, and `n / m` count. Grows from 220 px to 320 px max when a query
  is present.
- **Centre** keeps previous, page number, total and next visible. Type a
  number in the page field and press Enter, or use Home and End to jump
  to the first and last pages.
- **Right** groups zoom controls and More. Fit modes remain available
  in both menus.
- **Zoom menu** (`deferred`, priority 20 so it paints above the canvas):
  header `Zoom`, presets 50/75/100/125/150/200/300/400 %, divider, Fit width,
  Fit page, divider, `Enter zoom…` (turns the zoom pill into an editable field
  with the same replace-on-first-digit behaviour).
- **More menu** (`deferred`, priority 20): page themes (Normal, Dim, Dark,
  Sepia with active dot/wash under the `Page theme` header), Fit width, Fit
  page, Copy page text, Bookmark this page / Remove bookmark, Highlight
  selection / Remove highlight, Focus mode, Fullscreen, Open PDF…, Close tab —
  with shortcut hints.
- **Responsive layout** collapses search and hides the bookmark on narrower
  windows. The zoom field remains available without its step buttons
  until an expanded search needs the space.
- **Commands** opens from More or `Ctrl+K`. Search by action, tab name,
  heading or page number. Arrow keys and the mouse wheel move the selection.
  Enter runs it. Escape cancels without dismissing an open document search.

Use `Ctrl+G` to jump to a page. `Ctrl+Shift+A` opens a live theme picker.
Arrow keys preview a theme. Enter saves it, and Escape restores the previous
appearance. System mode stays active when the choice matches the current
Windows appearance. Choosing the opposite appearance pins it.

### 5.3 Sidebar

280 px default, resizable 196-340 px in both directions by dragging the 8 px
handle centred on its right edge (an overlay above both sidebar and canvas, so
the full strip is grabbable); dragging updates width and reflow live from the
root pointer handler and persists on release. The page viewport reflows to fit
(fit-width page stays fitted) and clamps at the min/max width.

- **Sidebar tabs** use 34 px buttons with inline icons and labels. Below
  266 px or while the fourth Search tab is visible, icons use tooltips.
  Dragging the divider 24 px past the minimum collapses the sidebar.
- **Pages tab**: vertical thumbnail rail. Each thumbnail is 132 px wide with a
  2 px frame (rounded 8 px) — `accent` border when current/selected, `hairline`
  otherwise — and a centered page-number pill below it (min-width 28 px,
  22 px tall, full radius; current badge `accent_dim` with `accent_text` text, others
  `surface` with muted text). Clicking jumps to the page; the rail follows the
  current page and scrolls with its own eased scrollbar hint; keyboard
  `↑`/`↓` moves the selection and `Enter` jumps.
- **Outline tab**: document outline rows (28 px) from the PDF; clicking jumps
  to the destination.
- **Bookmarks tab**: saved page bookmarks (28 px rows) for the active
  document; clicking jumps, the bookmark command toggles the current
  page. Empty state explains how to add one.
- **Search tab**: result cards (56 px, rounded, padded; meta line `Page n` +
  two snippet lines with ellipsis), hover/active wash, click selects the hit
  and scrolls it into view. Empty/no-result states show status text.
- Scrollable lists show a slim custom scrollbar on hover.

### 5.4 Canvas and pages

Canvas fills the remaining space with `canvas` colour. Pages are drawn as a
single centred column with a 32 px gutter (`PAGE_GUTTER`) and 16 px page gaps (`PAGE_GAP`) between
them; each page card has a `page_border` hairline and small radius. Rendering
is fully lazy: visible pages only, background rasterizer threads, and bounded
base/image caches. Tiles are keyed and rasterized at the exact effective scale
(`layout.scale * DPR`, quantized only to millionths for the cache key) and
drawn at their native pixel size with no tile overlap stretch, so texels map
1:1 to device pixels after zoom settles (the old raster is shown scaled during
the short zoom animation and debounce, then replaced by exact tiles). Zoom
transitions ease the page scale and scroll anchor over 160 ms (100 ms for
`Ctrl+wheel`, retargeting cleanly while input continues); fit-page transitions
also glide the active page to the centre. While the new scale renders, the
complete previous cached raster is layered beneath incoming exact tiles (with
a 1 px overlap on resampled frames) so tile boundaries and grid changes never
flash the page background. The custom scrollbar lives on the
right edge (14 px hit strip, 5→8 px thumb, eased hover fade). Search hits are
painted in amber (current hit stronger with an accent outline); text selection
uses `selection`; links underline/get pointer cursor on hover and open an
external-link confirmation dialog or jump internally (with `Alt+←` back).

### 5.5 Floating status

A 28 px pill at the bottom right shows page and zoom for 2.5 seconds
after opening, switching tabs, scrolling or zooming. Search progress gives
way to the result count while the query remains open. Non-default page
themes and update notices stay visible. The pill reserves no layout space.

### 5.6 Overlays and empty state

- Dropdown menus and tooltips paint above chrome via `deferred` with high
  z-priority; menus are dismissed by clicking elsewhere or choosing an item.
- External links open a modal dialog showing the URL with Open / Cancel.
- The empty state combines a monochrome book mark with Open a PDF,
  Commands and Settings. Drop a file anywhere on the canvas to open it.
- **Focus mode** is a windowed distraction-free view: the title bar (tabs,
  drag region, window controls) stays, while the toolbar, sidebar, floating status
  and scrollbar hide and the page uses the remaining window at full width
  (height = window minus title bar). `Ctrl+Shift+F`, the command palette
  and the More menu toggle it; `Esc` exits. It is distinct from OS fullscreen
  and cannot be combined with it (entering fullscreen leaves focus mode).
- **Fullscreen** hides the title bar, toolbar, sidebar, floating status and
  scrollbar, leaving the page column alone on the `canvas` surface; `F11` or
  the More menu toggles it and `Esc` exits.

## 6. Behaviour notes

- **Zoom**: fit-width by default, fit-page and fixed scales via the zoom menu
  or `Ctrl+=` / `Ctrl+-` / `Ctrl+0`; `Ctrl+wheel` anchors at the pointer.
  Every zoom change animates (160 ms ease-out, 100 ms for wheel; geometric
  scale interpolation with a fixed pointer/centre anchor, retargeted from the
  current frame when input repeats). Tile rasterization waits until the
  transition settles, then re-rasterizes at the exact effective scale so text
  stays crisp rather than blurred by zoom-bucket resampling. Resizing keeps fit
  modes fitted.
- **Sidebar resize**: dragging the centre-edge strip works both directions,
  live, clamped to 196-340 px, and saves the width on release.
- **Selection**: dragging over page text updates the highlight on every mouse
  move (no release delay); copying puts plain text on the clipboard.
- **Highlights**: `Ctrl+Shift+H`, the toolbar marker or More → Highlight
  selection marks the selected text (or the word under a plain click, or each
  page segment of a multi-page selection) in the highlighter colour currently
  chosen in the colour dropdown. Pressing it again on highlighted text removes
  every highlight it touches. Highlights are derived from the already-extracted
  text cells and painted as ink-knockout masks over the page raster, so adding
  or removing one is instant, touches no tiles, never edits the PDF and leaves
  the glyphs themselves unwashed above the marker colour. Masks are cached per
  tile/mode/colour and dropped on change; colours follow the active theme
  (dark page themes use a lighter wash alpha). Marks are stored per document
  in app state like bookmarks.
- **Scroll**: eased wheel/trackpad scrolling driven by animation frames; page
  jumps and thumbnail clicks use the same easing.
- **Tabs**: each tab owns its document, page, zoom mode, scroll position, text
  cache, search state and bookmarks view; opening a file appends a tab.
- **Search**: live per-document index built lazily in the background, results
  grow incrementally; `Ctrl+F` opens and focuses the inline field; `Esc`
  closes and clears highlights; the sidebar Search tab lists results.
- **Persistence**: `%APPDATA%\rpdf\state.json` stores the last document path,
  page, zoom/fit mode, page theme, rail open state, sidebar width, active
  sidebar mode, user bookmarks, user highlights and the selected highlighter
  colour.
- **Motion**: 120–180 ms ease for hover/focus/wash changes, eased scroll/rail
  motion and eased zoom transitions; respect `cx.reduce_motion()` (snaps zoom
  and eased scrolling to their targets).

## 7. Status

| Area | State |
|---|---|
| Design tokens + dark/light palettes | built |
| Title bar (tabs, badges, window controls) | built |
| Toolbar, inline search, zoom menu, More menu | built |
| Sidebar tiles, thumbnails, outline, bookmarks, search results | built |
| Floating status, dialogs, error banner, empty state | built |
| Responsive compact/minimal toolbar | built |
| Fullscreen presentation mode (`F11` / toolbar / `Esc`) | built |
| Windowed focus mode (`Ctrl+Shift+F` / toolbar / More / `Esc`) | built |
| Crisp exact-scale tiling, smooth animated zoom, live two-way sidebar resize | built |
| Text search, selection, highlights, links, page themes, bookmarks, persistence | built |
| Resource/CPU optimization pass (cached layout/assets, LUT pixel themes, lazy text, coalesced tile results) | built |
| Tests (`cargo test`) | see `PLAN.md` |

## 8. Performance architecture

- **Rendering:** one persistent `vello_cpu::Resources` per tile worker keeps glyph/atlas caches warm between jobs. Tiles and thumbnails go straight from the pixmap's premultiplied RGBA bytes into GPUI's BGRA texture path without an intermediate image encode/decode. Worker results are drained in bursts (`try_recv`) and installed under a single UI update/notification.
- **Scheduling:** the active tab caches its page layout (`Arc<PageLayout>`) and sidebar geometry (`Arc<RailLayout>`); tile scheduling hashes the inputs into a `ScheduleKey` and becomes a no-op on idle frames. The wanted set is compared before touching the worker pool. Thumbnail and outline views iterate only their binary-searched visible range.
- **Pixel themes:** Normal is a straight BGRA swizzle, Dim uses an exact 8-bit lookup table, Dark uses linear/sRGB lookup tables (within one output level of the reference curve), and Sepia uses the same weighted-luma curve. All derive from the cached light base, so only one rasterization per page/scale is needed per theme change.
- **Text:** folded search indexes are built lazily on first search per page; ordinary extraction only collects positioned cells. Queries are normalized once, matching avoids per-cell allocations, and background prefetch avoids repainting off-screen pages. Closing search trims cached text back to a local window plus any selected pages.
- **UI hot paths:** icon SVGs are embedded through GPUI's `AssetSource` and kept as static `SharedString` paths; tab filenames/paths, outline titles, tabular font features and rail geometry are cached; persistence compares snapshots and runs on settle/release rather than every frame; pointer hit-testing shares one layout/page lookup across links and selection. Evicted GPU textures are dropped on the owning window.
- **Binary:** release builds use thin LTO and strip PE symbols, keeping the Windows executable around 22 MB with no runtime assets except bundled fonts/icons embedded at build time.
