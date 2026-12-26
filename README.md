<div align="center">

<img src="assets/icon.svg" width="88" height="88" alt="rPDF icon">

# rPDF

**A fast, minimal, native PDF reader for Windows — built in Rust.**

[![CI](https://github.com/Hamed-Ej/rpdf/actions/workflows/ci.yml/badge.svg)](https://github.com/Hamed-Ej/rpdf/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Hamed-Ej/rpdf?style=flat-square&color=FC7A1A&label=release)](https://github.com/Hamed-Ej/rpdf/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2B-0078D6?style=flat-square&logo=windows&logoColor=white)](#installation)
[![Rust](https://img.shields.io/badge/Rust-2024-000000?style=flat-square&logo=rust&logoColor=white)](#tech-stack)
[![GPUI](https://img.shields.io/badge/UI-GPUI-FC7A1A?style=flat-square)](https://gpui.rs)
[![License](https://img.shields.io/badge/license-MIT-2EA44F?style=flat-square)](LICENSE)

No WebView. No bundled Chromium. No system PDF libraries.<br>
Just a GPU-rendered native window and a pure-Rust PDF rasterizer.

</div>

![rPDF with the Graphite theme, compact toolbar and page thumbnails](docs/screenshot.png)

## Overview

rPDF opens each PDF in its own tab. Press **Ctrl+K** to find a command, switch documents, or jump to a heading. Press **Ctrl+Shift+A** to preview a theme on the page you’re reading.

| Find a command | Preview a theme |
| --- | --- |
| ![Command palette over the reader](docs/design/commands.png) | ![Live theme preview](docs/design/theme-preview.png) |

- **Pure native rendering** — GPU-accelerated UI via [GPUI](https://gpui.rs), with pages rasterized by [hayro](https://github.com/LaurenzV/hayro).
- **Crisp at any zoom** — tile-based rendering at the exact effective scale for sharp text at 1:1 device pixels.
- **Fast and lightweight** — lazy background rasterization, bounded caches, and a compact release binary (~22 MB).
- **Thoughtful details** — tabs, highlights, search, bookmarks, outline navigation, community themes, page themes, focus mode, fullscreen, and drag-and-drop.

## Features

- **Title bar** — app mark and wordmark, document tabs with PDF badges, `+` to open another file, and native caption buttons. The taskbar/Alt-Tab icon is repainted in the active palette's accent.
- **Toolbar** - Sidebar, search and highlight controls, a centred pager, zoom and More. Open More for fit modes, page themes, copy page text, focus mode and fullscreen.
- **Commands** - Press `Ctrl+K` or choose More → Commands. Type an action, tab name, outline heading or page number. Use ↑ and ↓ to choose, Enter to run and Esc to cancel.
- **Highlights** — mark the selection (or the word under a click, or each page segment of a multi-page selection) with `Ctrl+Shift+H`, the toolbar marker, or the More menu; press again to remove. Colours are Yellow, Green, Blue, Pink, Purple, and Orange, stored per mark and persisted with the app state. The wash is rendered as an ink-knockout mask over the page raster, so text stays crisp and readable in every page theme.
- **Themes** — **Settings** offers System plus named palettes (Catppuccin Mocha/Latte, Nord Dark/Light, Gruvbox Dark/Light, Solarized Dark/Light, Tokyo Night/Day) with a smooth cross-fade. The window/taskbar icon follows the active palette, including OS light/dark switches under System.
- **Sidebar** - Switch between Pages, Outline, Bookmarks and active search results. Drag the divider to resize, or drag 24 px past the minimum to collapse. Press `Ctrl+B` to reopen it.
- **Canvas** — continuous vertical scrolling and horizontal panning, lazy background rasterization, smooth cursor-anchored zoom (keyboard shortcuts, presets, fit modes, and `Ctrl+wheel`), text selection and copy, search highlights, page links, user highlights, and page themes (**Normal**, **Dim**, **Dark**, **Sepia**).
- **Focus mode** — a windowed distraction-free view that hides the toolbar, sidebar, floating status, and scrollbar while keeping the title bar and window frame. Toggle with `Ctrl+Shift+F`, the command palette, or the More menu; exit with `Esc`.
- **Floating status** shows page and zoom for 2.5 seconds after navigation, plus active search results, rendering progress, non-default page themes and update notices.
- **Multi-tab workflow** — open multiple PDFs in tabs, drag files onto the window, or pass paths on the command line.
- **Persistent state** — remembers the last document and window state, bookmarks, highlights, and theme in `%APPDATA%\rpdf\state.json`.

In Settings, choose **System** to follow Windows with separate dark and light themes. Graphite and Zinc are the defaults. Choose Ember for the original warm colours. Select **Dark** or **Light** to pin one appearance.

Choose **Rounded**, **Soft** or **Square** in **Settings → Corners**. You can also press **Ctrl+K** and type `corners`. rPDF remembers your choice across restarts and theme changes.

## Installation

### Option 1 — Windows Installer

Download **`rPDF-Setup-0.0.5.exe`** from the [latest release](https://github.com/Hamed-Ej/rpdf/releases/latest) and run it.

- Installs per-user to `%LOCALAPPDATA%\Programs\rPDF` — no administrator prompt required.
- Adds a **Start Menu** shortcut and an optional **Desktop** shortcut.
- Registers `rpdf.exe` in Windows App Paths.
- Includes an uninstaller under **Settings → Apps**.

### Automatic updates

Windows x64 release builds check [GitHub Releases](https://github.com/Hamed-Ej/rpdf/releases)
on launch and every six hours while open. **Settings → Check for updates**
starts a check immediately. When a newer stable version is available, rPDF
downloads the executable in the background, checks its size and SHA-256 digest
against GitHub's release metadata, and replaces the executable in place.
Open documents stay open. The new version runs the next time you launch rPDF.

Updates require the Windows system copy of `curl.exe`, a writable app folder,
and space for the download. The previous executable is kept beside the new
one with a `.rpdf-previous` suffix. Failed checks
retry at the next scheduled check. Debug and visual-test builds only check
when requested and never replace themselves. Versions shipped before the
updater was added need a one-time upgrade to a build that includes it.

For maintainers, publish a stable `vMAJOR.MINOR.PATCH` tag with the matching
Cargo version and the `rpdf.exe` release asset. The release workflow already
publishes that asset. On Windows, `cargo test update::tests -- --include-ignored`
also tests replacement of a running fixture and verifies a real release
download without executing it.

### Option 2 — Build from Source

**Prerequisites**

- Windows 10 or 11
- [Rust](https://rustup.rs) stable (`rustup`), with either the MSVC or GNU toolchain
- [.NET 10 runtime](https://dotnet.microsoft.com/download) for the bundled `fxc` shim

```powershell
# Run directly from source
cargo run
cargo run -- path/to/file.pdf

# Build an optimized release executable
cargo build --release
```

The release binary is written to `target\release\rpdf.exe`.

### Visual smoke test

Run `cargo run --features visual-tests -- --visual-test` on Windows. The reader
opens the bundled sample in a separate window, exercises zoom, horizontal
scrolling, the sidebar, search, resizing and settings, then exits. The test
ignores saved reader settings and leaves them unchanged.

Inspect the captured PNGs in `target/visual-tests`. Compare `zoom.png` with
`pan.png` for sideways movement and check `compact.png` for clipped controls.
GPUI captures the rendered application scene directly. Native dialogs, OS
window decorations and physical mouse or keyboard delivery are outside this test.

To package the installer yourself, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

This produces `dist\rPDF-Setup-0.0.5.exe`. If `ISCC.exe` is not on `PATH` or in a standard install location, set `ISCC_PATH`.

### Automated releases

- **CI** runs on every push and pull request: formatting, Clippy with warnings denied, tests, and a release build.
- **Release** runs when a `v*` tag is pushed (or manually via **Actions → Release**). It validates the tag against `Cargo.toml`, builds the executable and installer, generates `SHA256SUMS.txt`, and publishes a GitHub Release with the installer, standalone executable, checksums, and release notes from `docs/releases/<tag>.md`.

To cut a release, update the version in `Cargo.toml`, add `docs/releases/vX.Y.Z.md`, commit, then tag and push:

```powershell
git tag v0.0.5
git push origin v0.0.5
```

> **Windows build notes**
>
> The project builds with either the MSVC or GNU Rust toolchain. On machines without the Visual C++ build tools, install the MinGW toolchain (`x86_64-pc-windows-gnu`) with `rustup` and make sure a GCC toolchain is in `PATH` — no administrator rights required. `rust-toolchain.toml` pins the stable channel.
>
> GPUI's D3D11 renderer compiles HLSL at build time with the Windows SDK's `fxc.exe`, but the SDK is a multi-gigabyte, admin-only install. `tools/bin/fxc.exe` is a small shim that drives the shader compiler Windows already ships, and `.cargo/config.toml` points `GPUI_FXC_PATH` at it. The prebuilt shim requires the .NET 10 runtime; rebuild it with `tools/setup.ps1` (requires the .NET SDK 10+) if it ever goes stale, or export `GPUI_FXC_PATH` to your own `fxc.exe`.

## Usage

Press `Ctrl+O` — or click **Open a PDF** / `+` in the title bar — and choose a PDF, or drag one or more PDFs from File Explorer onto the window. Every document opens in its own tab, and `rpdf a.pdf b.pdf` opens both at launch.

The page field accepts a number and jumps on `Enter` (the first digit replaces the shown page). **Enter zoom…** in the zoom dropdown accepts a custom percentage the same way.

### Keyboard shortcuts

Open **Settings → Shortcuts** or search Commands for **Keyboard shortcuts**.
Click an action and press Ctrl or Alt with a letter or digit, optionally with Shift,
or choose F1–F12. If another action uses that shortcut, review the proposed
swap and click **Overwrite** or press Enter. Esc cancels without changing either
binding. Other changes apply immediately. Reset
restores a single action and Reset all restores the defaults. Editing and
navigation shortcuts stay fixed. The table lists the defaults.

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
| Shift+wheel, sideways swipe, or drag the bottom scrollbar | Pan horizontally when the page is wider than the viewport |
| Scrollbar drag / track click | Scrub the document directly |
| `Ctrl+G` | Jump to a page |
| `Ctrl+Shift+A` | Preview themes with the arrow keys, then Enter to save or Esc to cancel |
| `Ctrl+K` | Search commands, tabs, headings or pages |
| `Ctrl+B` | Open / close the sidebar (and focus it) |
| `Ctrl+D` | Toggle a bookmark on the current page |
| `Ctrl+Shift+D` | Cycle the page theme (Normal → Dim → Dark → Sepia) |
| `Ctrl+Shift+H` | Highlight the selection / word, or remove its highlight |
| `Ctrl+Shift+F` | Toggle windowed focus mode (chrome hidden, title bar kept) |
| `F11` | Toggle presentation fullscreen (all chrome hidden) |
| `Alt+←` | Return to the page before a link jump |
| `↑` / `↓` in the sidebar | Select a page, outline entry, bookmark, or search result |
| `Enter` in the sidebar | Jump to the selected sidebar item |
| `Esc` in the sidebar | Return focus to the page |
| `Ctrl+F` | Open / focus inline search |
| `Enter`, `Shift+Enter` (or `↑` / `↓`) in search | Next / previous hit |
| `Esc` in search | Close search and clear highlights |
| Drag / double / triple click on a page | Select text |
| `Ctrl+C` | Copy the selection |
| `Ctrl+A` | Select all text on the current page |
| `Esc` in the reader | Exit fullscreen or focus mode, close search, or clear the selection |

## Performance

- **Off the UI thread, on demand.** Pages render as exact-scale tiles on a single worker pool shared across tabs; each worker keeps its rasterizer glyph resources warm across jobs, and results arrive in coalesced batches under a single UI update.
- **Cheap frames.** Page layout, sidebar thumbnail geometry, and chrome strings are cached and shared (`Arc` / `SharedString`), the tile scheduler skips idle frames, SVG icons come from an embedded asset source, and state is written only when navigation or zoom settles.
- **Bounded memory.** Normal images double as the source for page themes. The active tab has a 96 MiB image budget and the previous tab keeps up to 16 MiB. Older tabs release their images. Extracted text is lazy, full-document search text is trimmed back to the local reading window when search closes, and closed tabs release their textures immediately.
- **Fast pixel work.** Page themes convert from cached light pixels with dedicated per-mode loops, lookup tables for Dim/Dark, and direct BGRA swizzles; rasterizer output is copied once from hayro with no image encode/decode round trip.
- **Small release binary.** Thin LTO and symbol stripping keep the Windows release executable compact (~22 MB).

## Tech Stack

| Component | Choice |
|---|---|
| UI framework | [GPUI](https://gpui.rs) 0.3 — Zed's GPU-accelerated UI framework |
| PDF engine | [hayro](https://github.com/LaurenzV/hayro) — pure-Rust PDF parser and rasterizer |
| Typeface | [Geist](https://vercel.com/font) — bundled UI font (OFL, `assets/fonts`) |
| Packaging | [Inno Setup 6](https://jrsoftware.org/isinfo.php) — per-user Windows installer |

## Project Structure

```text
.github/workflows/
├── ci.yml               formatting, Clippy, tests and release build
└── release.yml          tag-driven installer build and GitHub Release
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
        ├── statusbar.rs floating status
        ├── palette.rs   command search and navigation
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
docs/
├── screenshot.png       application screenshot used in this README
├── releases/
│   ├── v0.0.1.md        release notes for v0.0.1
│   ├── v0.0.2.md        release notes for v0.0.2
│   ├── v0.0.3.md        release notes for v0.0.3
│   ├── v0.0.4.md        release notes for v0.0.4
│   └── v0.0.5.md        release notes for v0.0.5
└── design/
    ├── commands.png     command palette
    ├── theme-preview.png  theme picker
    └── rpdf-redesign.png  reference mock
installer/
└── rpdf.iss             Inno Setup installer script
tools/
├── bin/fxc.exe          prebuilt shader-compiler shim
├── setup.ps1            rebuilds the fxc shim
├── build-installer.ps1  builds release + dist\rPDF-Setup-0.0.5.exe
└── fxc-shim/            `fxc.exe` replacement for machines without the Windows SDK
sample.pdf               five-page demo document used by the tests
```

## Documentation

- [`DESIGN.md`](DESIGN.md) — design system, palettes, typography, and component specs
- [`PLAN.md`](PLAN.md) — milestone history and implementation roadmap
- [`LICENSE`](LICENSE) — MIT licence

## License

Released under the [MIT License](LICENSE).
