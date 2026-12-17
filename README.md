<img src="assets/icon.svg" width="64" height="64" alt="">

# rpdf

A minimal, modern PDF reader in Rust, built with [GPUI](https://gpui.rs) and [hayro](https://github.com/LaurenzV/hayro).

No WebView, no bundled Chromium, no system PDF libraries — just a native GPU-rendered window and a pure-Rust PDF rasterizer.

![rPDF redesign](docs/design/rpdf-redesign.png)

## Status

A native, dark-first PDF reader built around a single quiet window:

- **Title bar** — app mark and wordmark, document tabs with a PDF badge, `+` to open another file, and native caption buttons.
- **Toolbar** - sidebar toggle, inline search field, page bookmark, centred page pager, zoom controls with a preset dropdown, copy-page-text, fit-width / fit-page, focus mode, fullscreen and a **More** menu.
- **Sidebar** - icon-over-label tiles for **Pages**, **Outline** and **Bookmarks** (plus **Search** while a search is active). The thumbnail rail selects with an orange frame and page badge; the sidebar is keyboard navigable, resizable in both directions (196-340 px, live reflow, persisted) by dragging its right edge.
- **Canvas** - continuous vertical scrolling with lazy background rasterization, smooth animated cursor-anchored zoom (shortcuts, presets, fit modes and `Ctrl+wheel`), tile-based rendering at the exact effective scale (1:1 device pixels for crisp text), text selection and copy, search highlights, page links and page themes (Normal, Dim, Dark, Sepia).
- **Focus mode** - a windowed distraction-free view that hides the toolbar, sidebar, status bar and scrollbar while keeping the title bar and normal window frame; toggle with `Ctrl+Shift+F`, the toolbar button or the More menu, and exit with `Esc`.
- **Status bar** - filename, page position, zoom, live render/search state while active, and the current page theme when not Normal.

The interface follows a dark-first orange-on-black system with a matching warm light palette when the OS is in light mode. Everything is driven by tokens in [`src/theme.rs`](src/theme.rs); no mock controls or hard-coded chrome.

## Performance

- **Off the UI thread, on demand.** Pages render as exact-scale tiles on persistent worker pools; each worker keeps its rasterizer glyph resources warm across jobs, and results arrive in coalesced batches under one UI update.
- **Cheap frames.** Page layout, sidebar thumbnail geometry and chrome strings are cached and shared (`Arc`/`SharedString`), the tile scheduler skips idle frames, SVG icons come from an embedded asset source, and state is written only when navigation or zoom settles.
- **Bounded memory.** Base rasters and GPU textures use bounded LRU caches; extracted text is lazy, full-document search text is trimmed back to the local reading window when search closes, and closed tabs release their textures immediately.
- **Fast pixel work.** Page themes convert from cached light pixels with dedicated per-mode loops, lookup tables for Dim/Dark, and direct BGRA swizzles; rasterizer output is copied once from hayro with no image encode/decode round trip.
- **Small release binary.** Thin LTO and symbol stripping keep the Windows release executable compact (~22 MB).

## Run

```powershell
cargo run                      # or: cargo run -- path/to/file.pdf
```

Press `Ctrl+O` (or click **Open a PDF** / `+` in the title bar) and pick a PDF, or drag one or more PDFs from the file manager onto the window. Every document opens in its own tab; `cargo run -- a.pdf b.pdf` opens both at launch.

> **Windows builds.** This project builds with either the MSVC or the GNU Rust
> toolchain. On machines without the Visual C++ build tools, install the MinGW
> toolchain (`x86_64-pc-windows-gnu`) with rustup and a GCC in `PATH` — no admin
> rights required. `rust-toolchain.toml` pins the stable channel, so `cargo` picks
> up whichever toolchain rustup defaults to.
>
> GPUI's D3D11 renderer also compiles HLSL at build time with the Windows SDK's
> `fxc.exe`, and the SDK is a multi-gigabyte, admin-only install. `tools/bin/fxc.exe`
> is a small shim that drives the shader compiler Windows already ships, and
> `.cargo/config.toml` points `GPUI_FXC_PATH` at it, so no SDK is needed. The
> prebuilt shim needs the .NET 10 runtime; rebuild it with `tools/setup.ps1`
> (needs the .NET SDK 10+) if it ever goes stale, or export `GPUI_FXC_PATH` to
> your own `fxc.exe`.

## Install

Build the Windows installer (requires [Inno Setup 6](https://jrsoftware.org/isinfo.php);
set `ISCC_PATH` if `ISCC.exe` is not on `PATH` or in a standard install location):

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

This produces `dist\rPDF-Setup-0.0.1.exe`. It installs per-user into
`%LOCALAPPDATA%\Programs\rPDF`, adds a Start Menu shortcut, an optional desktop
shortcut, and an uninstaller in Windows Settings → Apps.

### Shortcuts

| Key | Action |
|---|---|
| `Ctrl+O`, `Ctrl+T`, `+` button | Open a PDF in a new tab |
| `Ctrl+W` | Close the current tab |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next / previous tab |
| `←` / `→`, `↑` / `↓` | Previous / next page |
| `Page Up`, `Page Down`, `Home`, `End` | Previous / next / first / last page |
| `Ctrl+=`, `Ctrl+-` | Zoom in / out (15% steps, eased animation) |
| `Ctrl+wheel` | Zoom anchored at the pointer (eased, retargets while scrolling) |
| `Ctrl+0` | Fit width |
| Zoom dropdown | Presets 50–400%, Fit width, Fit page, Enter zoom… |
| Wheel | Smooth scroll (eased, trackpads included) |
| Scrollbar drag / track click | Scrub the document directly |
| `Ctrl+B` | Open / close the sidebar (and focus it) |
| `Ctrl+D` | Toggle a bookmark on the current page |
| `Ctrl+Shift+D` | Cycle the page theme (Normal → Dim → Dark → Sepia) |
| `Ctrl+Shift+F` | Toggle windowed focus mode (chrome hidden, title bar kept) |
| `F11` | Toggle presentation fullscreen (all chrome hidden) |
| `Alt+←` | Return to the page before a link jump |
| `↑` / `↓` in the sidebar | Move the page selection |
| `Enter` in the sidebar | Jump to the selected page |
| `Esc` in the sidebar | Return focus to the page |
| `Ctrl+F` | Open / focus inline search |
| `Enter`, `Shift+Enter` (or `↑` / `↓`) in search | Next / previous hit |
| `Esc` in search | Close search and clear highlights |
| Drag / double / triple click on a page | Select text |
| `Ctrl+C` | Copy the selection |
| `Ctrl+A` | Select all text on the current page |
| `Esc` in the reader | Exit fullscreen or focus mode, close search, or clear the selection |

The page field accepts a number and jumps on `Enter` (first digit replaces the
shown page). `Enter zoom…` in the zoom dropdown accepts a custom percentage the
same way.

## Stack

- [GPUI](https://gpui.rs) — Zed's GPU-accelerated UI framework (`gpui` 0.3, `gpui_platform` 0.3)
- [hayro](https://github.com/LaurenzV/hayro) — pure-Rust PDF parser and rasterizer
- [Geist](https://vercel.com/font) — bundled UI typeface (OFL, `assets/fonts`)

## Layout

```
build.rs                 embeds the Windows application icon resource
src/
├── main.rs              entry point
├── app.rs               window setup and font registration
├── platform.rs          Windows window polish (no system outline)
├── state.rs             last-document persistence (%APPDATA%\rpdf\state.json)
├── theme.rs             design tokens + dark/light palettes
├── document.rs          PDF open, background page/tile/thumbnail rendering, page themes
├── text.rs              glyph-run text extraction, search index, selection model
└── ui/
    ├── mod.rs
    ├── layout.rs        page geometry, viewport and chrome measurements
    └── reader/
        ├── mod.rs       ReaderView state, actions, render entry
        ├── render.rs    frame composition and overlays
        ├── titlebar.rs  window title bar, tabs, window controls
        ├── toolbar.rs   toolbar, zoom dropdown, More menu
        ├── sidebar.rs   Pages/Outline/Bookmarks/Search panels, resize handle
        ├── statusbar.rs bottom status bar
        ├── canvas.rs    page virtualizer, rendering, scrollbar, links
        ├── search.rs    inline search field and hit index
        ├── dialogs.rs   external-link and error dialogs
        ├── input.rs     keyboard handlers and field editing
        ├── chrome.rs    shared buttons, tooltips, focus helpers
        └── icons.rs     embedded SVG icon set

assets/
├── fonts/               Geist 400/500/600 + OFL licence
├── icon.svg             application mark (orange rounded square + book)
├── icon.ico             multi-resolution Windows app icon
├── icon.rc              Windows icon resource script
└── icons/               24 px SVG icon set (stroke follows currentColor)
docs/design/
└── rpdf-redesign.png    reference mock
installer/
└── rpdf.iss             Inno Setup installer script
tools/
├── bin/fxc.exe          prebuilt shader-compiler shim
├── setup.ps1            rebuilds the fxc shim
├── build-installer.ps1  builds release + dist\rPDF-Setup-0.0.1.exe
└── fxc-shim/            `fxc.exe` replacement for machines without the Windows SDK
sample.pdf               five-page demo document used by the tests
```

## License

MIT — see [`LICENSE`](LICENSE).
