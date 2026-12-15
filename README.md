<img src="assets/icon.svg" width="64" height="64" alt="">

# rpdf

A minimal, modern PDF reader in Rust, built with [GPUI](https://gpui.rs) and [hayro](https://github.com/LaurenzV/hayro).

No WebView, no bundled Chromium, no system PDF libraries — just a native GPU-rendered window and a pure-Rust PDF rasterizer.

## Status

A native PDF reader: opens PDFs in tabs, renders pages continuously with lazy background rasterization, fit-width zoom, keyboard navigation, a frameless window whose header is the title bar, and light/dark palettes that follow the OS.

Stage B adds the reading chrome: the glass header and thumbnail rail fade away
while you read and return on intent, and the rail renders page thumbnails
lazily to scrub a long document.

Stage C adds cursor-anchored `Ctrl+wheel` zoom, fit-width / fit-page / 100%
cycling on the zoom percentage, and last-document persistence in
`%APPDATA%\rpdf\state.json` (page, zoom mode, rail and night switch).

Stage D adds text search and selection: `Ctrl+F` opens a live search bar over
the canvas, hits are tinted and the current one outlined, drag or click to
select text on a page, and `Ctrl+C` copies it with line breaks preserved. Text
is extracted lazily in the background from hayro glyph runs, so a long book
starts reporting hits while later pages are still being indexed.

Stage E adds night reading: the header moon or `Ctrl+Shift+D` dims and warms
rendered pages and thumbnails (channel scales 0.60 / 0.55 / 0.46) while leaving
the chrome untouched; the choice is saved with the last document.

The v2 direction — soft glass chrome, bundled Geist, thumbnails rail, search,
selection, night reading — is specified in [DESIGN.md](DESIGN.md); the longer
roadmap lives in [PLAN.md](PLAN.md).

## Run

```powershell
cargo run                      # or: cargo run -- path/to/file.pdf
```

Then press `Ctrl+O` (or click **Open**) and pick a PDF. Every document opens in
its own tab; `cargo run -- a.pdf b.pdf` opens both at launch.

> **Windows builds.** This project builds with either the MSVC or the GNU Rust
> toolchain. On machines without the Visual C++ build tools, install the MinGW
> toolchain (`x86_64-pc-windows-gnu`) with rustup and a GCC in `PATH` — no admin
> rights required. `rust-toolchain.toml` pins the stable channel, so `cargo` picks
> up whichever toolchain rustup defaults to.
>
> GPUI's D3D11 renderer also compiles HLSL at build time with the Windows SDK's
> `fxc.exe`, and the SDK is a multi-gigabyte, admin-only install. `tools/bin/fxc.exe`
> is a small shim that drives the shader compiler Windows already ships, and
> `.cargo/config.toml` points `GPUI_FXC_PATH` at it, so no SDK is needed. Rebuild
> the shim with `tools/setup.ps1` (needs the .NET SDK 10+) if it ever goes stale.

### Shortcuts

| Key | Action |
|---|---|
| `Ctrl+O`, `Ctrl+T` | Open a PDF in a new tab |
| `Ctrl+W` | Close the current tab |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next / previous tab |
| `←` / `→`, `↑` / `↓` | Previous / next page |
| `Ctrl+=`, `Ctrl+-` | Zoom in / out (15% steps) |
| `Ctrl+wheel` | Zoom anchored at the pointer |
| Click the zoom percentage | Cycle fit-width → fit-page → 100% |
| `Ctrl+0` | Fit width |
| Wheel | Smooth scroll (eased, trackpads included) |
| Scrollbar drag | Scrub the document directly |
| Scrollbar track click | Jump to that position, animated |
| `Ctrl+B` | Open / close the thumbnails rail (and focus it) |
| `Ctrl+Shift+D` | Toggle night reading (or click the moon in the header) |
| `↑` / `↓` in the rail | Move the thumbnail selection |
| `Enter` in the rail | Jump to the selected page |
| `Esc` in the rail | Return focus to the page |
| `Ctrl+F` | Open / focus search |
| `Enter`, `Shift+Enter` | Next / previous search hit (also `↑` / `↓`) |
| `Esc` in search | Close search and clear highlights |
| Drag on a page | Select text |
| Double / triple click | Select a word / line |
| `Ctrl+C` | Copy the selection |
| `Ctrl+A` | Select all text on the current page |
| `Esc` in the reader | Clear the selection (or close search) |
| Move to the top edge | Bring the hidden header and rail back |

## Stack

- [GPUI](https://gpui.rs) — Zed's GPU-accelerated UI framework (`gpui` 0.3, `gpui_platform` 0.3)
- [hayro](https://github.com/LaurenzV/hayro) — pure-Rust PDF parser and rasterizer
- [Geist](https://vercel.com/font) — bundled UI typeface (OFL, `assets/fonts`)

## Layout

```
src/
├── main.rs        entry point
├── app.rs         window setup
├── platform.rs    Windows window polish (no system outline)
├── state.rs       last-document persistence (%APPDATA%\rpdf\state.json)
├── theme.rs       light/dark palette
├── document.rs    PDF open, background page rendering, night tint
├── text.rs        glyph-run text extraction, search index, selection model
└── ui/reader.rs   reader view, layout, actions

assets/
└── fonts/         Geist 400/500/600 + OFL licence
tools/
├── setup.ps1      rebuilds the fxc shim
└── fxc-shim/      `fxc.exe` replacement for machines without the Windows SDK
```
