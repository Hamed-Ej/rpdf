# rpdf — v2 design

The design brief that came out of the interview, written down so the code has
something to be measured against. Where this file and the code disagree, this
file is wrong until it is updated.

## 1. Direction

**Soft glass, quiet paper.** The document is the object; everything else is a
translucent layer hovering over it. Chrome is cool glass, the page is warm
paper, and a single indigo accent appears only where the reader is looking.

What v1 got wrong: it read as a scaffold (flat opaque bar, one floating pill,
default system type) and had no signature. v2 fixes identity through three
things — the material (glass), the typeface (**Geist**, bundled), and the
indigo accent — rather than through decoration.

## 2. Reading model

Continuous vertical scroll, fit-width by default. One tall column of pages with
a fixed gutter between them, like a well-set document. No pagination mode in v2.

### 2.1 Scrolling

Wheel and trackpad input feed a target offset that the viewport eases toward over
time, exponentially, with a 50 ms time constant for wheel notches and 28 ms for
precise trackpad deltas. Notches accumulate, so a flick of the wheel glides and
decays instead of stopping dead. Page jumps and (once built) thumbnail clicks use
the same easing, which keeps the reader oriented when the target is hundreds of
pixels away.

The ease runs on the display's own frame clock (`request_animation_frame`), and
its step is derived from elapsed time rather than a fixed fraction per frame, so
the motion feels identical at 60, 120 or 144 Hz and a dropped frame cannot
produce a jump.

Native scrolling is deliberately not used. The canvas clips its content and the
page column is translated by the offset, which gives the virtualizer an exact
number to work from and leaves room for chrome that fades independently. In
place of the native scrollbar there is an owned one: a 14 px hit strip on the
right edge holding a 5 px thumb that grows to 8 px and brightens on hover or
drag. Dragging is direct manipulation — the thumb stays under the pointer — while
clicking the track eases to that position on the same curve as a page jump. The
thumb never disappears entirely, so a mouse user always has something to grab.

## 2.2 Tabs

Every document opens in its own tab, and each tab owns its zoom, scroll position
and page cache — switching back is instant and costs no rasterization.

Tabs live in the header itself rather than a second row, so the reading area is
never reduced. With one document open the slot reads as a plain filename; from
two documents on it becomes a strip of 26 px chips (max 180 px, ellipsized,
close affordance on the right, active chip filled). `Ctrl+T`/`Ctrl+O` opens,
`Ctrl+W` closes, `Ctrl+Tab` cycles. The wordmark and the empty header area stay
draggable; the chips themselves are not, so clicks never move the window.

## 3. Layout

```
┌──────────────────────────────────────────────────────────────┐
│  rpdf ── filename.pdf        −  100%  +   Open       ─ □ ✕    │  header, 44px, glass
├────────┬─────────────────────────────────────────────────────┤
│ ▛▀▀▀▜  │                                                     │
│ ▙▄▄▄▟1 │                    ┌─────────────┐                  │
│ ▛▀▀▀▜  │                    │             │                  │
│ ▙▄▄▄▟2 │                    │    page     │                  │  canvas
│ ▛▀▀▀▜  │                    │             │                  │
│ ▙▄▄▄▟3 │                    └─────────────┘                  │
│        │                        ‹ 3 / 862 ›                  │  pill, floats
└────────┴─────────────────────────────────────────────────────┘
  rail, 180px, glass overlay — does not reflow the page
```

- The **header** is still the window's title bar: the left half is the drag
  area, the right end carries min/max/close.
- The **rail** overlays the canvas rather than pushing it, so opening it never
  re-lays-out the page you are reading.
- The **pill** sits 20 px above the bottom edge, centred, and is the only chrome
  that stays visible while reading.

## 4. Materials and colour

Glass = a translucent surface + 1 px hairline + a soft shadow, layered over the
document. Tokens carry alpha, so the same names work over a white page and over
the dark canvas.

| Token | Dark | Light |
|---|---|---|
| `canvas` | `#0E0E10` | `#F4F4F2` |
| `glass` | `#141418 / 72%` | `#FFFFFF / 76%` |
| `glass_strong` | `#1B1B21 / 88%` | `#FFFFFF / 92%` |
| `hairline` | `#FFFFFF / 9%` | `#000000 / 8%` |
| `ink` | `#F4F4F5` | `#18181B` |
| `muted` | `#8A8A93` | `#71717A` |
| `accent` | `#818CF8` | `#4F46E5` |
| `accent_soft` | `#818CF8 / 22%` | `#4F46E5 / 14%` |
| `skeleton` | `#1F1F23` | `#E9E9E7` |

Indigo is the only hue. It marks: the current page number, the active thumbnail,
the search hit, the text selection. Nothing else.

The window itself is **subtle acrylic** (`WindowBackgroundAppearance::Blurred`)
so the desktop tints the gutters at low strength, while the paper stays fully
opaque. If the platform refuses it, the app falls back to the solid canvas with
no visual difference in the page area — the glass chrome does the identity work.

## 5. Typography

Geist, bundled in `assets/fonts` (OFL, latin subset, weights 400/500/600).
Glyphs outside the subset fall back through the system font stack, so Persian
or CJK filenames still render.

| Role | Size | Weight | Notes |
|---|---|---|---|
| Wordmark | 13 | 600 | `rpdf`, tracked −0.01em |
| Filename | 12.5 | 400 | `muted`, truncated with a fade, never wraps |
| Control label | 12.5 | 500 | `ink`, hover raises to `glass_strong` |
| Page count / pill | 12 | 500 | tabular numerals, accent for the current page |
| Caption | 11 | 400 | rail page numbers, hints |

Numerals are tabular everywhere they change (`3 / 862`, `100%`) so nothing
jitters while scrolling.

## 6. Chrome behaviour

The header and rail **fade out** while reading and return on intent:

| Trigger | Result |
|---|---|
| Scroll starts | chrome fades out over 180 ms after 400 ms of scrolling |
| Scrolling stops | chrome returns after 900 ms idle |
| Pointer within 56 px of the top edge | chrome returns immediately |
| `Ctrl+O`, `Ctrl+F`, `Ctrl+B` | chrome returns for the duration of the action |
| Pointer leaves the window | chrome hides after 1.2 s |

Opacity transitions only — no sliding, no bounce. Hidden chrome must never
block clicks: when faded it is also `pointer-events: none` equivalent.

The pill is exempt: it stays, running from 88% opacity when the chrome is away
to full strength when it is out.

Two refinements the build needed:

- While the rail or the search bar has **keyboard focus** the chrome stays up —
  they are in use, not being read past. Scrolling the document (wheel over the
  page) returns focus to the reader, and auto-hide resumes.
- Opening or closing the rail (`Ctrl+B`, rail button) clears the scroll and
  leave timers, so the chrome does not vanish under the action that opened it.

## 7. Thumbnails rail

- 180 px wide, glass, overlaying the left edge; toggled with `Ctrl+B` or the
  three-bar rail button in the header (indigo when open).
- Thumbnails are 132 px wide, rendered lazily at the display's device scale so
  they stay crisp at 2×, one at a time so they never compete with the page the
  reader is on.
- Active page: indigo 2 px marker on the left edge + page number in `accent`.
- Click scrolls that page to the top; the rail does not close on selection.
- Wheel over the rail scrolls the rail, not the document; a 2 px position hint
  on the rail's right edge keeps a long list oriented.
- The rail follows the page being read once the document settles, but never
  chases a long eased jump and never fights a manual rail scroll.
- Keyboard: `Ctrl+B` focuses the rail, arrows move the selection, `Enter` jumps,
  `Esc` returns focus to the page.
- At most ~40 thumbnails are kept per tab, evicted by distance from the page
  being read.
- Empty state: no rail until a document is open.

## 8. Search

`Ctrl+F` opens a glass bar at the top-right of the canvas (over the page, not in
the header). Behaviour:

- Type → live results; the bar shows `4 / 27` with ‹ › steppers.
- `Enter` / `Shift+Enter` cycle hits; each hit scrolls into view and is tinted
  with `accent_soft`; the current hit gets a 2 px accent outline.
- `Esc` closes and clears the tint.
- Matching is case-insensitive by default, whole-word toggle deferred.
- Requires text extraction from hayro (see risks).

As built: a small `Device` in `text.rs` collects `hayro_interpret` glyph runs
into per-character cells (page points, top-left origin), collapses gaps into
synthetic spaces and orders cells into lines. One background extraction runs at
a time per tab: visible pages first, then the rest of the document while a
query is active; arriving pages fold into the open search incrementally, so a
long book starts showing hits immediately instead of rescanning on every page.
The query's whitespace matches any whitespace run, including line breaks, so a
phrase can wrap across lines. Hits on visible pages are painted over the page
card, current hit `border-2` `accent`; the bar's field supports the usual editing
keys (`←`/`→`, `Home`/`End`, `Backspace`/`Delete`, `Ctrl+A`, `Ctrl+C`/`Ctrl+V`).
Search is per-tab and recomputed when switching documents.

## 9. Selection and copy

Drag across text → selection painted with `accent_soft`; `Ctrl+C` copies the
selected text with line breaks preserved, `Ctrl+A` selects the page, `Esc`
clears. Double-click selects a word, triple-click a line. Selection is per page
in v2 (no cross-page drag).

As built: the selection is an inclusive pair of cell indices (anchor and
focus) on one page, so dragging past the page edge clamps to the nearest line
and character instead of jumping pages. Highlight boxes come from the same
cell rectangles as search hits (`range_rects`, one box per touched line
segment). Copying preserves line breaks and trims trailing spaces; clicking off
text clears the selection. Each tab keeps its own selection.

## 10. Zoom

- `Ctrl+=` / `Ctrl+-` step 15%; `Ctrl+0` back to fit-width.
- `Ctrl+wheel` zooms anchored at the cursor: the PDF point under the pointer
  stays under the pointer. Notches use the same 15% step as the keyboard;
  precise trackpad deltas zoom proportionally.
- Header shows the effective percentage (100% = one CSS pixel per PDF point);
  a click on it cycles fit-width → fit-page → 100%. Fit-page fits the tallest
  page in the viewport and centres the page that was being read.
- Fit-width and fit-page are modes, not one-off scales: resizing the window
  keeps the page fitted. Stepping or wheeling switches to an explicit scale,
  and `Ctrl+0` returns to fit-width.
- Rendering stays lazy: only the visible pages re-rasterize at the new scale.

## 11. Night reading

One toggle (header moon icon, `Ctrl+Shift+D`) with **dim + warm**: page
luminance multiplied to ~55%, hue shifted slightly warm, images included. Chrome
is unaffected. Implemented as a raster post-process in `document.rs`, so the
cached PNG already carries the treatment (toggling invalidates the cache).

As built: channel scales are 0.60 red, 0.55 green and 0.46 blue, turning white
paper into warm `#998C75` (about 55% luminance) while leaving black text black
and alpha untouched, so embedded cover art and photos stay recognisable. Page
and thumbnail caches are keyed by the night flag rather than purged: toggling
mid-render never races a stale result into the wrong theme, toggling back is
instant, and old entries are evicted by the existing distance-based limits.

## 12. Persistence

`%APPDATA%\rpdf\state.json`, written whenever the persisted state changes
(document, page, zoom, rail or night) and again on a graceful quit:

```json
{ "path": "C:\\...\\book.pdf", "page": 8, "zoom": 1.0, "night": false, "rail": false }
```

`page` is 1-based, like the pill. `zoom` is the effective CSS pixels per PDF
point when the reader is at an explicit scale, and the `fit` key is omitted.
In fit-width or fit-page mode the file also carries `"fit": "width"` or
`"fit": "page"` so the mode is restored at the current window size rather
than frozen at an old pixel scale. Writing goes through a temporary file so
a crash mid-write cannot truncate the state.

Restoring: the app reopens that file at that page and zoom mode, with the rail
and night switch as they were. Explicit files on the command line take
priority over the saved session. If the saved file is gone, the empty state
appears silently. Last document only — no recents list in v2, no tabs.

## 13. Build order

| Stage | Scope | Done when | Status |
|---|---|---|---|
| **A. Visual system** | glass tokens, Geist applied everywhere, header + pill restyled, accent, acrylic backdrop, motion constants | every screen looks finished at 1× and 125% DPI | built |
| **B. Chrome + rail** | auto-hide behaviour, glass header, thumbnails rail, `Ctrl+B`, keyboard flow | scrolling hides chrome; rail scrubs a 862-page book smoothly | built |
| **C. Zoom + state** | cursor-anchored zoom, fit-width/fit-page cycle, `state.json` | reopening restores page + zoom; wheel zoom holds the cursor anchored | built |
| **D. Search + selection** | text extraction, search bar, hit cycling, selection, copy | `Ctrl+F` finds a phrase in the C book and copies a paragraph | built |
| **E. Night reading** | dim+warm post-process, toggle, persistence | cover art stays recognisable in night mode | built |

## 14. Risks

- **Text extraction (D).** Resolved: `hayro_interpret::Device::show_glyph_run`
  exposes positioned glyphs, enough for cells, search and selection without a
  second parser. Known limits: ligatures and multi-codepoint glyphs expand in
  place, Type 3 fonts use a heuristic advance, and text without a Unicode
  mapping (some scanned or subset PDFs) extracts nothing and is skipped
  silently by search and selection.
- **Acrylic backdrop.** Needs Windows 11 build 22621+; the build machine is
  26100. Must degrade cleanly on older builds.
- **Thumbnail memory.** 862 pages × ~34 KB PNG at 0.18 scale is ~29 MB if all
  thumbnails are kept; the rail must evict by distance from the viewport, and
  hold at most ~40.
- **Auto-hide discoverability.** A hidden header hides Open/zoom. Mitigation:
  the pill stays, and `Ctrl+O` / `Ctrl+F` always work.
