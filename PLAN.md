# rpdf — Project Plan

A minimal, modern, native PDF reader written in Rust with [GPUI](https://gpui.rs) and [hayro](https://github.com/LaurenzV/hayro).

---

## Reader redesign

The 38 px tab bar and 40 px toolbar reserve 78 px above the document.
The floating status indicator reserves no space. Use Ctrl+K for commands,
Ctrl+G for page jumps and Ctrl+Shift+A for theme previews. Settings stores
a light and dark palette independently. Escape cancels a preview.

## 1. Vision

**One job: make reading PDFs feel calm.**

- The page is the hero; chrome is a quiet, solid workspace around it.
- Opaque layered surfaces, one orange accent on warm near-black, no gradients, no glassmorphism, no clutter.
- Instant startup, smooth scrolling and zooming, crisp text at every zoom level.
- Keyboard-first (arrows, `Home`/`End`, `Ctrl+O`, `Ctrl+W`, `Ctrl+F`, zoom shortcuts), mouse-friendly.
- Zero runtime dependencies: no WebView, no bundled Chromium, no system Poppler/PDFium.

### Non-goals

- Editing, annotating, form filling, signing, OCR.
- Cloud sync, accounts, plugin/scripting.

---

## 2. Stack and key decisions

| Concern | Choice | Why |
|---|---|---|
| UI framework | `gpui = "0.3"` + `gpui_platform = "0.3"` | GPU-accelerated, native Windows/macOS/Linux, flexbox + utility styling, strong async story. |
| PDF parsing + rasterization | `hayro = "0.10"` | Pure Rust, no native libraries, read-only, actively maintained. |
| Images into GPUI | `hayro` → RGBA/PNG → `RenderImage` / `gpui::Image` | Pages, tiles and thumbnails are rasterized off-thread and cached with bounded budgets. |
| Serialization | `serde` + `serde_json` | Last-document and bookmark persistence in `%APPDATA%\rpdf\state.json`. |
| Windows polish | `windows-sys` | Custom title bar integration (caption buttons, borderless frame, `fxc` shim build). |

### Alternatives considered

- **pdfium-render** — best fidelity/feature set, but ships/loads a large C++ `pdfium` binary per platform. Keep as a fallback if hayro has a blocking rendering gap.
- **mupdf-rs** — excellent quality, but AGPL / heavy build.
- **pdf.js in a WebView** — not native, defeats the purpose.

### Known hayro limitations to design around

- CPU-only rasterization → render pages off the UI thread, lazily, with bounded caches.
- Malformed/expensive PDFs can be slow or panic-prone → render in background tasks, surface errors as a dismissible banner, never unwrap on PDF input.
- Some fonts or scanned pages have no extractable Unicode text → search and selection skip them silently.

---

## 3. Architecture

```
src/
├── main.rs              entry point
├── app.rs               window creation, focus, app-level setup, font registration
├── platform.rs          Windows window polish (border/outline, caption integration)
├── theme.rs             design tokens + dark/light palettes
├── state.rs             SavedState persistence, bookmarks, sidebar/rail settings
├── document.rs          Document: open, sizes, outline, links, text extraction, exact-scale tile/thumbnail rendering, page themes
├── text.rs              glyph-run text extraction, search index, selection/copy helpers
└── ui/
    ├── mod.rs
    ├── layout.rs        PageLayout, viewport/chrome measurements, fit helpers
    └── reader/
        ├── mod.rs       ReaderView state, tabs, actions, keybindings, virtualization state
        ├── render.rs    frame composition + overlays/actions wiring
        ├── titlebar.rs  title bar, document tabs, window caption controls
        ├── toolbar.rs   toolbar layout, pager, zoom menu, More menu, copy page text
        ├── sidebar.rs   Pages/Outline/Bookmarks/Search panels, tiles, resize drag
        ├── statusbar.rs floating status
        ├── palette.rs   commands, page jumps and theme previews
        ├── canvas.rs    page virtualizer, lazy render scheduling, scrollbar, links, selection paint
        ├── search.rs    inline search field, hit cycling, background text scanning
        ├── dialogs.rs   external-link dialog, error banner
        ├── input.rs     keyboard handlers, page/zoom field editing, action handlers
        ├── chrome.rs    shared buttons/icon buttons, tooltips, caret helpers
        └── icons.rs     embedded SVG icon set
```

### Data flow

1. **Open** (`Ctrl+O`, `+`, More → Open PDF…, empty-state button, CLI args, drag-drop) → file picker or path → `Document::open` → new tab appended.
2. Each tab owns its `Document`, page index, zoom mode, scroll/animation state, page image cache, text cache, search index and selection. Tabs share one rendering pool. The previous tab keeps up to 16 MiB of requested images for quick switching. Older tabs release their images and render again on demand.
3. `render()` composes title bar, toolbar, sidebar + canvas, floating status and overlays. `layout::PageLayout` computes page positions from cached page sizes, viewport size and zoom/fit mode.
4. Visible pages are requested via background tasks at the exact effective raster scale (`layout.scale * DPR`, quantized only to millionths for the cache key; `tile_grid` for large zoom, thumbnails at low resolution); results fold into the tab's cache in coalesced bursts and trigger one `cx.notify()` per batch. Tiles are drawn at native pixel size (no scale-bucket resampling or overlap stretch), so text stays crisp. Evicted GPU textures are drained on the owning window. Idle frames skip scheduling via a cached schedule key, and the wanted set is compared before locking the worker pool.
5. Text extraction is lazy and incremental (`PageText` cells); search, selection, copy and outlines build on it. Folded search indexes are built on first search, search queries are normalized once, off-screen prefetch does not wake the UI unnecessarily, and closing search trims far-away cached page text.
6. Input: GPUI actions dispatch from key context (`Rpdf`, `Rail`, `Search`, `Pill`, `Zoom`); scroll/zoom animation ticks run on the display frame clock.

### Key invariants

- **Never render on the UI thread.** Document rasterization only runs in background tasks.
- **Animated zoom with exact-scale tiling**: zoom changes ease visual scale and anchored scroll over 160 ms (100 ms for `Ctrl+wheel`) and retarget from the current frame on repeated input; tile rasterization pauses during the transition, then a 120 ms debounce settles before re-rasterizing at `layout.scale * DPR`. Textures map 1:1 to device pixels while the complete previous cached raster shows scaled beneath incoming exact tiles, so grid changes never expose the page background; previously rendered scales stay cached until LRU eviction.
- **Bounded caches** with a 96 MiB active image budget. Normal images double as the source for other reading modes.
- **Errors are values** (`anyhow::Result`), shown as a dismissible banner rather than panics.
- **All chrome styling derives from `theme.rs` tokens.**

---

## 4. Design system summary

See [DESIGN.md](DESIGN.md) for the full system and native screenshots.

- **Ember Dark surfaces**: canvas `#0D0B09`, titlebar `#110F0D`, toolbar `#17130F`, sidebar `#14110E`, statusbar `#15120F`, surface `#221C17`, surface_raised `#2D251E`, hairline `#30271F`.
- **Ember ink/accent**: ink `#F3ECE4`, muted `#9C8F83`, accent `#FF7A1A`, accent_text `#FFA45C`, accent_dim `#3E2515`, focus `#FF9A4D`, pdf_badge `#FF7A1A`.
- Ember Light complements Ember Dark. Graphite and Zinc are the System defaults.
- **Typography**: bundled Geist (400/500/600), 14 px wordmark, 12 px labels/controls, 10.5 px captions, 12 px status; tabular numerals for changing values.
- **Geometry** uses a 38 px title bar, 40 px toolbar, 34 × 30 px controls, 17 px icons, 6 px control radii and 8 px panel radii. The 280 px sidebar resizes from 196 to 340 px.
- **Responsive toolbar** collapses search to an icon, then removes zoom steppers and secondary actions as space decreases.
- **Focus mode**: `Ctrl+Shift+F` / commands / More toggles a windowed distraction-free view (title bar kept; toolbar, sidebar, floating status and scrollbar hidden); `Esc` exits.
- **Fullscreen**: `F11` / More toggles true presentation fullscreen hiding all chrome and the scrollbar; `Esc` restores the window.
- **Page themes**: Normal, Dim, Dark, Sepia applied to page and thumbnail rasters only (section renamed from "Reading mode" to keep it distinct from focus mode).
- **Motion**: eased scroll/rail motion and eased zoom transitions (ease-out cubic, geometric scale interpolation, pointer/centre anchor); hover/focus washes 120–180 ms; `reduce_motion` snaps transitions.
- **Text & selection**: visible pages extract first, nearby pages prefetch in the background (all pages while searching); selection drags repaint live on every pointer move.

---

## 5. Milestones

### M0 — Foundation — done
- [x] Cargo project, toolchain, `.gitignore`, `fxc` shim for machines without the Windows SDK.
- [x] Frameless window with custom title bar and caption controls; system outline disabled.
- [x] `Document` API: open, metadata, outline, links, page sizes, tile/thumbnails, text extraction.
- [x] `ReaderView` with file dialog, empty state, error banner, continuous fit-width layout, lazy rendering, bounded caches.

### M1 — Single-window reader — done
- [x] CLI path arguments and drag-and-drop.
- [x] Keyboard navigation: arrows, PageUp/PageDown, Home/End.
- [x] Eased smooth scrolling and custom scrollbar (drag + track click).
- [x] Fit-width / fit-page modes, resize reflow, zoom presets and custom percentage, animated zoom transitions.
- [x] Text selection (drag, double/triple click), `Ctrl+A`, `Ctrl+C`, `Esc`.

### M2 — Sidebar & navigation — done
- [x] Thumbnail rail with active-page frame and badges; follows current page.
- [x] Outline panel from the PDF, click to jump.
- [x] User bookmarks (`Ctrl+D` / commands / More menu, Bookmarks panel, persisted).
- [x] Resizable sidebar (196–340), mode tiles Pages/Outline/Bookmarks/Search, keyboard rail selection.
- [x] Links (internal jumps with `Alt+←` back, external-link confirmation dialog).
- [x] Presentation fullscreen (`F11` / commands / More menu, `Esc` to exit).

### M3 — Reading features — done
- [x] Text search (`Ctrl+F`) inline with live results, hit steppers, highlights, sidebar results, `Esc` to close.
- [x] Page themes (Normal/Dim/Dark/Sepia), persisted, with legacy night-switch migration.
- [x] Tabs: open in new tab, close, cycle, per-tab state, overflow scrolling.
- [x] Persistence of last document, page, zoom/fit, rail, sidebar geometry/tab, mode and bookmarks.

### M4 — v3 redesign — done
- [x] Dark-first design system tokens, Geist typography, embedded 24 px SVG icon set.
- [x] Title bar with app mark, tab chips + PDF badge, `+`, native caption controls.
- [x] Toolbar redesign: centred pager, page field with replace-on-type, zoom dropdown, inline search, raised/plain buttons, More menu, tooltips, responsive compact/minimal layouts.
- [x] Sidebar redesign: mode tiles, thumbnail frames/badges, outline/bookmarks/search rows, resize handle.
- [x] Status bar, dialogs, error banner, empty state redesign.
- [x] Cleanup: modular `ui/reader/*` files, dead code removed, warning-free build.

### M4.5 — Refinement after user testing — done
- [x] Smaller chrome: shrunk title bar, toolbar, sidebar, floating status, controls, icons, type and spacing.
- [x] Live text selection: drag highlight repaints on every pointer move without delay.
- [x] Presentation fullscreen: true fullscreen canvas with all chrome and scrollbar hidden; `Esc` / `F11` restore.
- [x] Orange-on-black palette with a warm cream/orange light palette.
- [x] Lazy text extraction: visible pages first, nearby pages prefetched (all pages while searching).
- [x] Cached-layout hit testing and cached layout reuse in canvas/search.
- [x] Docs kept in sync (`README.md`, `DESIGN.md`, `PLAN.md`); warning-free clippy/tests/build.

### M4.6 — Post-testing refinement — done
- [x] Crisp page rendering: tiles keyed and rasterized at exact effective scale (`layout.scale * DPR`) and drawn at native size without tile-overlap stretch.
- [x] Sidebar resize fixed: bidirectional live drag, overlay handle above canvas/sidebar, clamped 196–340 px, persisted on release.
- [x] Windowed focus reading mode (`Ctrl+Shift+F` / commands / More, `Esc` exits): hides toolbar, sidebar, floating status and scrollbar while keeping the title bar and normal window; distinct from presentation fullscreen.
- [x] Page-theme naming clarified (`Page theme` menu header, docs synced) and shortcut hints documented.

### M4.7 — Smooth zoom polish — done
- [x] Animated zoom transitions for shortcuts, presets, fit modes and `Ctrl+wheel`: geometric scale ease, pointer/centre anchor preserved, retargeted mid-gesture, fit-page glides to centre.
- [x] Raster debounce paused during zoom motion and started after settle; frame clock drives animation frames; `reduce_motion` snaps immediately.
- [x] Whole previous-scale raster backdrop under exact tiles with 1 px overlap on resampled frames, preventing white strips/seams while tile grids change.

### M4.8 - Performance and resource optimization - done
- [x] Per-mode pixel conversion with LUTs for Dim/Dark and direct premultiplied-RGBA-to-BGRA swizzle; cached light bases reused across page themes; persistent `Resources` per tile worker.
- [x] Coalesced tile-result bursts into one UI update; compare wanted sets before locking the pool; idle frames skip tile scheduling entirely.
- [x] Shared cached page layouts, rail layouts and binary-searched visible ranges; cached tab names/paths, outline titles and font features; embedded SVG assets via `AssetSource`.
- [x] Lazy search index construction, single-pass query normalization, allocation-free cell folding, search-scan notification throttling, and text cache trimming after search closes.
- [x] Persistence only on settle/release with snapshot equality; shared pointer hit-testing layout lookup; evicted textures dropped once on the owning window.
- [x] Release profile strips PE symbols and uses thin LTO; docs synchronized; clippy/tests/build verified.

### M5 - Finish
- [x] Custom application icon embedded in the Windows executable (Explorer, taskbar, Alt-Tab and window class).
- [x] Release packaging: per-user Inno Setup installer with Start Menu shortcut, optional desktop shortcut, App Paths entry and uninstaller.
- [x] GitHub Actions CI and tag-driven release pipeline publishing the installer, standalone executable, checksums and release notes.
- [ ] Password-protected PDFs (`Pdf::new_with_password`).
- [ ] Presentation/two-page spreads and per-document tab restore.
- [ ] Accessibility pass (roles/labels on controls, focus rings).
- [ ] Benchmark suite and p95 frame-time tracking on a 50 MB / 1,000-page corpus.

---

## 6. Resolved issues

- **`cargo test` build stall / stack overflow on Windows.** The test module in
  `src/ui/reader/mod.rs` used `use super::*;`, which pulled GPUI's overlapping
  glob imports into the test harness and made rustc's test build pathologically
  slow (and overflow the default stack). Importing only the items the test
  needs fixed both: `cargo test` now builds in seconds on the default stack and
  needs no `RUST_MIN_STACK` workaround.

## 7. Commands

```powershell
cargo run            # launch the reader (dev)
cargo build          # warning-free debug build
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1  # dist\rPDF-Setup-0.0.1.exe
```
