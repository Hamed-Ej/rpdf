# rpdf — Project Plan

A minimal, modern, native PDF reader written in Rust with [GPUI](https://gpui.rs) and [hayro](https://github.com/LaurenzV/hayro).

---

## 1. Vision

**One job: make reading PDFs feel calm.**

- The page is the hero. Chrome is a thin header and a floating pill that stay out of the way.
- Monochrome surfaces, one accent colour, no gradients, no glassmorphism, no clutter.
- Instant startup, 60 fps scrolling and zooming, crisp text at every zoom level.
- Keyboard-first (arrows, `Ctrl+O`, `Ctrl+=` / `Ctrl+-` / `Ctrl+0`), mouse-friendly.
- Zero runtime dependencies: no WebView, no bundled Chromium, no system Poppler/PDFium.

### Non-goals (v1)

- Editing, annotating, form filling, signing, OCR.
- Cloud sync, accounts, tabs/workspaces.
- Plugins or scripting.

---

## 2. Stack and key decisions

| Concern | Choice | Why |
|---|---|---|
| UI framework | `gpui = "0.3"` + `gpui_platform = "0.3"` | GPU-accelerated, native Windows/macOS/Linux, flexbox + Tailwind-like styling, strong async story. Note: 0.3 uses `gpui_platform::application()`; `Application::new()` from the older docs no longer exists. |
| PDF parsing + rasterization | `hayro = "0.10"` | Pure Rust, no native libraries, read-only, actively maintained, 1,500+ PDF regression suite, CPU rendering is trivially parallelised across pages. |
| Errors | `anyhow = "1"` | Application-level error reporting; library-style typed errors can come later if needed. |
| Images into GPUI | `hayro` → PNG → `gpui::Image::from_bytes(ImageFormat::Png, …)` | Simplest correct path for v1. Later: hand raw pixmaps to `RenderImage` (via the `image` crate's `Frame`) to skip PNG encode/decode. |

### Alternatives considered

- **pdfium-render** — best fidelity/feature set (text extraction, selection), but ships/loads a large C++ `pdfium` binary per platform and complicates packaging. Keep as a fallback if hayro has a blocking rendering gap.
- **mupdf-rs** — excellent quality, but AGPL / heavy build.
- **pdf.js in a WebView** — not native, defeats the purpose.

### Known hayro limitations to design around

- No text layer/coordinates exposed yet → search and text selection are scheduled after the rendering core (see M4), using `pdf-extract` for text and later hayro's interpreter hooks for geometry.
- CPU-only and single-threaded per page → render pages off the UI thread, one task per page, lazily and with a small cache.
- Malformed/expensive PDFs can be slow or panic-prone → render in background tasks only, surface errors as a dismissible banner, never unwrap on PDF input.

---

## 3. Architecture

```
src/
├── main.rs            entry point
├── app.rs             window creation, focus, app-level setup
├── theme.rs           palette (light/dark, follows system appearance)
├── document.rs        Document: open, metadata, page sizes, render_page(scale)
└── ui/
    ├── mod.rs
    └── reader.rs      ReaderView: state, layout, virtualization, actions, rendering
```

### Data flow

1. `OpenDocument` (button or `Ctrl+O`, later drag-and-drop and CLI arg) → `cx.prompt_for_paths` (GPUI's native dialog; no `rfd` needed) → `Document::open`.
2. `Document` is wrapped in `Arc` and stored on `ReaderView`; it is `Send + Sync`, so clones move into background tasks.
3. `render()` computes a layout (`page_scale`, per-page tops/heights) from `viewport width - gutters`, the user's `zoom`, and cached page sizes (PDF points).
4. Visible pages (`scroll offset` + viewport ± 1 page) are requested via `cx.background_executor().spawn(...)`. Each task creates its own hayro `RenderCache` (it is `!Sync`), rasters the page at `css_scale × device_scale_factor`, encodes PNG, and returns.
5. Results are inserted into `cache: HashMap<(page, scale_bucket), RenderedPage>` on the foreground, then `cx.notify()`.
6. Virtualized canvas: only visible pages are real children; spacers above/below preserve exact scroll geometry, so a 1,000-page document has the same DOM cost as a 3-page one.

### Key invariants

- **Never render on the UI thread.** `Document::render_page` is only ever called inside a background task.
- **Scale bucketing** (1/100th of a CSS px per pt) prevents re-rasterizing on sub-pixel scroll changes; zoom changes produce new cache keys, keeping the previous zoom instant to return to.
- **Cache is bounded** (`CACHE_LIMIT = 24` pages, cleared when exceeded). Future: LRU keyed by distance from the current page + memory budget.
- **No `cx.notify()` inside `render`.** Derived state (`current` page) is updated silently; side effects are limited to spawning idempotent background tasks.
- **Errors are values**: `anyhow::Result` from document/render code; shown as a banner in the UI.

---

## 4. Design system

**Palette (light)** — canvas `#F4F4F2`, paper `#FFFFFF`, ink `#18181B`, muted `#71717A`, hairline `#E4E4E7`, accent `#4F46E5`.

**Palette (dark)** — canvas `#0E0E10`, paper `#FFFFFF`, ink `#F4F4F5`, muted `#8A8A93`, hairline `#27272A`, accent `#818CF8`.

- Appearance follows the OS (`WindowAppearance`); no in-app theme toggle in v1.
- **Typography**: system UI font; 12 px labels, 13 px controls, medium/semibold weights only for emphasis. No display headings inside chrome — the document title is secondary.
- **Layout**: 48 px header that doubles as the window title bar (wordmark · hairline · filename on the left, draggable; zoom − / % / + and Open, then the window controls on the right), canvas with 48 px side gutters and 24 px between pages, page card with 3 px radius and soft shadow, bottom-center floating pill (`‹ 1 / 3 ›`).
- **Controls**: flat, 28 px tall, hover = `surface_hover`, no borders except on the pill. Disabled controls render muted with no hover.
- **Motion** (M5): subtle fade/slide on the pill when idle, fast 120–160 ms ease on hover/focus, no decorative animation.
- **Empty state**: "Nothing open" + "Drop a PDF here, or open one from disk" + a single dark `Open PDF` pill button.

---

## 5. Milestones

### M0 — Foundation (done in this scaffold)
- [x] Cargo project, toolchain, `.gitignore`, release profile.
- [x] Dependencies fetched and a compiling app window.
- [x] `Document` API: open, file name, page count, page sizes, `render_page(scale)`.
- [x] `ReaderView` with open dialog, fit-width continuous layout, lazy render, page cache, zoom, prev/next, pill, empty state, error banner.
- [x] Frameless window: the header is the title bar (`window_control_area` for drag/min/max/close), system outline disabled in `platform.rs`.
- [x] Skills installed (`gpui-*` from `cnwzhu/gpui-skills`).

### M1 — Solid single-window reader
- [ ] Drag-and-drop files (GPUI `on_drop::<ExternalPaths>`), CLI path argument, reopen last file.
- [ ] Open-in-system / recent files (GPUI `add_recent_document`).
- [ ] Measure canvas width via `canvas`/bounds observer instead of `window.bounds()` so the page never jumps on resize.
- [ ] Keyboard: PageUp/PageDown, Home/End, `j`/`k`, `Space`/`Shift+Space`; `Esc` closes overlays.
- [ ] Cancel stale render tasks when the document changes or zoom moves on (task handle / generation counter).
- [ ] Memory-bounded LRU cache (distance-from-current eviction) + prefetch next/previous pages while idle.
- [ ] Render raw RGBA → `RenderImage` path to remove the PNG encode/decode round-trip.

### M2 — Zoom & navigation polish
- [ ] Zoom presets (50–400%), fit-width / fit-page toggle, `Ctrl+wheel` zoom anchored at the cursor, pinch gesture on trackpads.
- [ ] Smooth scroll for page jumps; scroll position preserved per zoom level (anchor page + fraction).
- [ ] Outline/bookmarks sidebar (`hayro-syntax` document outline) with collapsible sections and active-section highlight.
- [ ] Thumbnail sidebar for fast page scrubbing, rendered lazily at low resolution.
- [ ] Password-protected PDFs: prompt + `Pdf::new_with_password`.

### M3 — Performance & robustness
- [ ] Benchmark suite: time-to-first-page on a 50 MB / 1,000-page corpus; track p95 scroll frame time.
- [ ] Tile-based rendering for very high zoom (only the visible region at 1:1 device pixels).
- [ ] Fuzz/soak test with malformed PDFs; ensure no panics escape background tasks.
- [ ] Linux (X11/Wayland) and macOS builds in CI; Windows as the primary dev platform.

### M4 — Reading features
- [ ] Text search (`Ctrl+F`): extract text per page (start with `pdf-extract` or hayro interpreter text hooks), result list, jump-to-match, highlight overlay once glyph geometry is available from hayro.
- [ ] Text selection + copy with positioned text runs.
- [ ] Links (internal `GoTo`, external URLs → `cx.open_url`).
- [ ] Presentation / two-page spread mode; reading progress indicator in the pill.

### M5 — Finish
- [ ] Idle-fading pill, subtle hover motion, reduced-motion respect (`cx.reduce_motion()`).
- [ ] Persist window size, last file, per-document zoom/page (small JSON in app data dir).
- [ ] Custom app icon, title, installer/bundle for Windows (and later macOS/Linux).
- [ ] Accessibility pass (roles/labels on controls, focus rings), README with screenshots.

---

## 6. Risks & mitigations

| Risk | Mitigation |
|---|---|
| GPUI is pre-1.0; API churn between 0.3.x minors | Pin minor (`0.3`), keep GPUI usage concentrated in `ui/` + `app.rs`, cover behaviour with non-UI tests for `document.rs`. |
| hayro rendering gaps (CMYK blend, knockout groups, exotic fonts) | Accept for v1; keep `Document::render_page` behind our own API so a pdfium backend can be swapped in later without touching the UI. |
| Large pages at high zoom → huge allocations | Clamp scale (currently 8 px/pt) and cap raster dimensions; move to visible-region tiles at high zoom. |
| Memory growth from cached PNGs | Fixed cache limit now; LRU + byte budget in M1/M3. |
| UI-thread stalls | All parsing/rendering/encoding on `background_executor`; UI thread only does layout + element building. |
| Slow first build (GPUI is large) | Dev profile optimizes dependencies only; incremental rebuilds of our crate stay fast. |
| GPUI's D3D11 renderer needs `fxc.exe` from the Windows SDK at build time | `tools/fxc-shim` reimplements the handful of `fxc` flags GPUI uses on top of `d3dcompiler_47.dll`; `tools/setup.ps1` builds it once and points `GPUI_FXC_PATH` at it. Machines that do have the SDK need neither. |

---

## 7. Commands

```powershell
cargo run            # launch the reader (dev)
cargo build --release
cargo check          # fast feedback
cargo clippy --all-targets
cargo test
```

---

## 8. Related skills

Installed in `~/.config/opencode/skills`:

| Skill | Use for |
|---|---|
| `gpui-init` | Project scaffolding conventions |
| `gpui-fundamentals` | Contexts, entities, elements, render lifecycle |
| `gpui-entities` | State, subscriptions, borrow rules |
| `gpui-elements` | Composing element trees, custom components |
| `gpui-styling` | Flexbox, colours, spacing, responsive UI |
| `gpui-actions` | Actions, keybindings, event handling |
| `gpui-async` | Background render tasks, concurrency |
| `gpui-patterns` | Modals, lists, forms, overlays |
| `gpui-testing` | Testing GPUI views and async behaviour |
| `gpui-troubleshooting` | Borrow-checker and runtime errors |
| `gpui-code-quality` | Idioms, error handling, review checklist |
| `pdf` (pre-existing) | PDF tooling knowledge (forms, extraction, reference) |
| `frontend-design`, `theme-factory` (pre-existing) | Visual design direction and palette work |
