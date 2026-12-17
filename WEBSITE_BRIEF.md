# rPDF — Website Brief & Handoff

> **For:** the website design / development agent  
> **Product:** rPDF v0.0.1 — a fast, minimal, native PDF reader for Windows  
> **Repository:** https://github.com/Hamed-Ej/rpdf  
> **Brief updated:** 2026-12-17

This document is the single source of truth for building a promotional website for rPDF. Everything below is verified against the current app, release assets, and public repository. If something is not written here or in the linked docs, do not invent it.

---

## 1. Quick Summary

| Field | Value |
| --- | --- |
| App name | **rPDF** (display as `rPDF`; `rpdf` lowercase only for the binary, package, URLs, and handles) |
| Version | `0.0.1` — first public release |
| Category | Native PDF reader for Windows |
| Platform | Windows 10 and Windows 11, 64-bit (`x64compatible`) |
| Price | Free and open source |
| License | MIT — Copyright (c) 2026 hamed |
| Primary language / stack | Rust 2024, GPUI 0.3, hayro |
| Repo | https://github.com/Hamed-Ej/rpdf |
| Release page | https://github.com/Hamed-Ej/rpdf/releases/tag/v0.0.1 |
| Latest release | https://github.com/Hamed-Ej/rpdf/releases/latest |
| Primary tagline | **A fast, minimal, native PDF reader for Windows — built in Rust.** |
| Secondary / hero headline | **A quiet place to read PDFs.** |
| Release publish date | 2026-12-17 (UTC) |
| Release binary size | ~22 MB (`rpdf.exe`, 22,631,424 bytes) |
| Installer size | ~8.1 MB (`rPDF-Setup-0.0.1.exe`, 8,132,585 bytes) |

### One-line pitch

> No WebView. No bundled Chromium. No system PDF libraries. Just a GPU-rendered native window and a pure-Rust PDF rasterizer.

### Short description (use for meta description / social cards)

> rPDF is a fast, minimal, native PDF reader for Windows, built in Rust with GPUI and hayro. Free and open source, with crisp tile-based rendering, smooth zoom, tabs, search, bookmarks, page themes, and focus mode.

### Longer description

> rPDF is a quiet, dark-first PDF reader built around a single focused window. It pairs a native GPU-accelerated interface with a pure-Rust PDF engine, so there is no embedded browser, Chromium, or system PDF dependency. Pages are rasterized lazily as crisp exact-scale tiles, zooming is smooth and pointer-anchored, and every reading control sits one shortcut away. Tabs, drag-and-drop opening, thumbnails, outline navigation, bookmarks, full-text search, text selection, page themes, focus mode, and fullscreen are all built in. rPDF is free, open source under the MIT license, and ships as a lightweight ~22 MB Windows executable.

---

## 2. What rPDF Is (and Isn't)

### What it is

- A **native Windows desktop PDF reader** written in Rust.
- Built with **[GPUI](https://gpui.rs) 0.3**, Zed's GPU-accelerated UI framework, and **[hayro](https://github.com/LaurenzV/hayro)**, a pure-Rust PDF parser and rasterizer.
- A slim **~22 MB executable** — no WebView, no bundled browser, no system PDF libraries.
- A **local-first reading app**: opens PDFs from disk, remembers your session in `%APPDATA%\rpdf\state.json`, and requires no account or cloud service.
- **Free and open source** under the MIT License.

### What it is not (do not claim these)

- **Not macOS, Linux, mobile, or web** yet. Distribution is Windows 10/11 x64 only.
- **Not a PDF editor.** There are no annotation tools, form filling, page editing, signing, or redaction features.
- **Not OCR.** There is no image-to-text recognition.
- **No password-protected PDF support yet.** `Pdf::new_with_password` is listed as future work in `PLAN.md`.
- **No two-page/spread view yet** (planned).
- **No cloud sync, accounts, collaboration, or cross-device reading positions.** Persistence is local and per-machine.
- **No browser extension or mobile app.**
- Do not publish invented benchmarks, user counts, ratings, testimonials, awards, company logos, or claims like "renders every PDF ever made". Say "PDFs" or "everyday PDFs", not "all PDFs".
- Do not claim the installer is code-signed, virus-free, or verified-publisher unless that changes later; the brief records no such claim.
- The app is at **v0.0.1**, an early public release. Keep copy honest, confident, and understated rather than enterprise-heavy.

---

## 3. Target Audience & Positioning

### Primary audiences

1. **Windows users who want a lighter PDF reader** — people frustrated by slow, heavy, browser-based PDF apps.
2. **Developers and technical users** — Rust, GPUI, and minimal-software enthusiasts who care about native performance and craft.
3. **Design-conscious readers** — people who appreciate a calm, focused reading surface with a strong interface.

### Positioning

- **Quiet, precise, native** — the opposite of bloatware and browser wrappers.
- **Craft over clutter** — a small set of thoughtful features, designed as one coherent system.
- **Fast and local** — a compact native app that puts the document at the center.

### Messaging pillars

- **Native speed, no browser inside.**
- **Crisp rendering at any zoom.**
- **A complete reading workflow without the bloat.**
- **Free, open source, and built in Rust.**

---

## 4. Brand Identity & Visual System

The website should feel like the app: **warm, dark-first, precise, calm, and technical**. Think charcoal panels, fine hairlines, paper-cream type, and a single orange accent. Avoid generic SaaS gradients, purple/blue palettes, glassmorphism overload, stock photos, and fabricated app UI.

### App mark

- **SVG:** `assets/icon.svg` — 64×64 viewBox; orange rounded square (`#FF7A1A`, rx 14) with a dark open-book glyph (`#1A0D02`).
- **Windows ICO:** `assets/icon.ico` — multi-resolution Windows app icon (16–256 px).
- **Raw asset URLs:**
  - https://raw.githubusercontent.com/Hamed-Ej/rpdf/master/assets/icon.svg
  - https://raw.githubusercontent.com/Hamed-Ej/rpdf/master/assets/icon.ico
- Keep clearspace around the mark; do not recolor, rotate, stretch, or place it inside another badge. Use with the **rPDF** wordmark.

### Colour tokens

All app colours live in `src/theme.rs`. The dark palette is the primary website direction. Use these exact values.

#### Dark palette (primary)

| Role | Token | Hex |
| --- | --- | --- |
| Page background | `canvas` | `#0D0B09` |
| Title bar | `titlebar` | `#110F0D` |
| Toolbar | `toolbar` | `#17130F` |
| Sidebar | `sidebar` | `#14110E` |
| Status bar | `statusbar` | `#15120F` |
| Secondary surface | `surface` | `#221C17` |
| Raised surface | `surface_raised` | `#2D251E` |
| Hairline / border | `hairline` | `#30271F` |
| Primary text | `ink` | `#F3ECE4` |
| Muted text | `muted` | `#9C8F83` |
| Primary accent | `accent` | `#FF7A1A` |
| Accent text on dark | `accent_text` | `#FFA45C` |
| Deep accent wash | `accent_dim` | `#3E2515` |
| Text on accent | `accent_ink` | `#1A0D02` |
| Focus ring | `focus` | `#FF9A4D` |
| Search highlight | `search_accent` | `#FFC857` |
| Error / danger | `danger` | `#F26D6D` |
| Close hover | `caption_close_hover` | `#E81123` |

#### Light palette (optional, if the site offers a light mode)

| Role | Token | Hex |
| --- | --- | --- |
| Page background | `canvas` | `#F4F0EB` |
| Title bar | `titlebar` | `#FBF9F6` |
| Toolbar | `toolbar` | `#FFFFFF` |
| Sidebar | `sidebar` | `#F8F4EF` |
| Status bar | `statusbar` | `#FBF8F5` |
| Secondary surface | `surface` | `#F2ECE5` |
| Raised surface | `surface_raised` | `#ECE3D9` |
| Hairline / border | `hairline` | `#E4DAD0` |
| Primary text | `ink` | `#1F1812` |
| Muted text | `muted` | `#7F7165` |
| Primary accent | `accent` | `#F26B12` |
| Accent text | `accent_text` | `#C2410C` |
| Accent wash | `accent_dim` | `#FCE4D2` |
| Focus ring | `focus` | `#EA580C` |
| Search highlight | `search_accent` | `#B45309` |
| Error / danger | `danger` | `#DC2626` |

### Typography

- **Typeface:** **Geist** — weights 400 (Regular), 500 (Medium), 600 (SemiBold). Bundled in `assets/fonts/` with the SIL Open Font License (`assets/fonts/OFL.txt`).
- Use Geist across the site. Self-host from the repo (or an official Geist distribution) for consistent rendering; include the OFL license.
- Suggested hierarchy:
  - Display / hero: Geist 600, large (56–72 px desktop), tight tracking, `#F3ECE4`.
  - Section headings: Geist 600, 32–44 px.
  - Card titles / labels: Geist 500–600, 16–20 px.
  - Body: Geist 400, 16–18 px, `#F3ECE4` or `#9C8F83` for secondary copy.
  - Captions / labels: Geist 500, 12–13 px, slightly tracked uppercase or sentence case.
- Monospace for shortcuts and hashes: system monospace stack (`ui-monospace`, `Cascadia Code`, `Consolas`). Geist Mono is **not** bundled in the repo.

### Geometry & spacing

- Spacing grid: `4, 8, 12, 16, 20, 24 px` (8-point grid with 4 px half-step).
- Radii: controls `9 px`, panels/menus `10 px`, page cards `4 px`. Website cards may use 10–16 px radius, but keep the app's restrained feel.
- Borders: 1 px hairlines (`#30271F`) and subtle surface layering; avoid heavy drop shadows.
- Palette discipline: **one accent hue only** — warm orange. Do not introduce secondary purple/blue/teal categories.

### Suggested website CSS variables

```css
:root {
  --bg: #0D0B09;
  --bg-titlebar: #110F0D;
  --bg-toolbar: #17130F;
  --bg-sidebar: #14110E;
  --surface: #221C17;
  --surface-raised: #2D251E;
  --border: #30271F;
  --text: #F3ECE4;
  --text-muted: #9C8F83;
  --accent: #FF7A1A;
  --accent-text: #FFA45C;
  --accent-dim: #3E2515;
  --on-accent: #1A0D02;
  --focus: #FF9A4D;
  --highlight: #FFC857;
  --danger: #F26D6D;
  --radius-control: 9px;
  --radius-panel: 10px;
  --radius-page: 4px;
  --font-sans: "Geist", ui-sans-serif, system-ui, sans-serif;
  --font-mono: ui-monospace, "Cascadia Code", Consolas, monospace;
}
```

### Website aesthetic direction

- **Primary theme:** dark warm-charcoal canvas, near-black panels, cream text, orange accent.
- **Hero:** put the real app screenshot front and center in a subtle rounded frame with a faint orange glow behind it and a 1 px hairline. Do not cover the app UI.
- **Texture:** optional very subtle grain/dot grid or soft radial glow in `#FF7A1A` at low opacity. Keep it restrained.
- **Motion:** subtle 120–180 ms ease transitions (matching the app), gentle scroll reveals, smooth hover states. Always respect `prefers-reduced-motion` (the app itself supports reduced motion).
- **Avoid:** glassmorphism everywhere, rainbow gradients, generic purple SaaS look, stock photography, fake UI screenshots, animated 3D blobs, fake testimonials/logos.
- **Copy tone:** quiet, confident, clear, technical but human. Short sentences. No hype.

---

## 5. Available Assets

| Asset | Path | Notes |
| --- | --- | --- |
| App icon (SVG) | `assets/icon.svg` | 64×64 viewBox; use for nav, footer, favicons |
| App icon (ICO) | `assets/icon.ico` | Multi-resolution Windows icon, 16–256 px |
| Real app screenshot | `docs/screenshot.png` | **1360×850**; actual current release build in dark theme showing the QOI spec PDF, toolbar, tabs, Pages sidebar, and status bar |
| Design reference mock | `docs/design/rpdf-redesign.png` | 1672×941 **old design mock** for layout reference only — it shows outdated purple accents and an old "Ready" status. Do **not** present it as the current app. |
| App icon set | `assets/icons/*.svg` | 24×24 stroke icons (`book`, `bookmark`, `grid`, `list`, `search`, `zoom`, `fit-page`, `fit-width`, `focus`, `fullscreen`, `page`, `more`, etc.). Stroke uses `currentColor`; can be reused in feature cards for consistency. |
| Fonts | `assets/fonts/Geist-*.ttf`, `OFL.txt` | Geist 400/500/600; include OFL licence if redistributed |
| Release notes | `docs/releases/v0.0.1.md` | Source for the release highlight copy |

### Raw asset URLs (for a separate website repo)

- Icon SVG: https://raw.githubusercontent.com/Hamed-Ej/rpdf/master/assets/icon.svg
- Icon ICO: https://raw.githubusercontent.com/Hamed-Ej/rpdf/master/assets/icon.ico
- Screenshot PNG: https://raw.githubusercontent.com/Hamed-Ej/rpdf/master/docs/screenshot.png
- Repository docs: https://github.com/Hamed-Ej/rpdf

### Screenshot usage

- Use `docs/screenshot.png` as the hero image or primary product visual. It shows the real v0.0.1 UI in the dark theme.
- Preserve its aspect ratio (1360:850). At small mobile widths, consider a horizontally scrollable screenshot, a zoomed crop of the toolbar/sidebar, or a lightbox rather than shrinking it until unreadable.
- For additional visuals, you may create **crops/annotated callouts of the real screenshot** (for example: title bar/tabs, toolbar/pager, sidebar thumbnails, page canvas). Do not fabricate screenshots or use the outdated mock as the current UI.
- The screenshot displays the open-source QOI image format specification as demo content; it is safe to show the screenshot as-is.

---

## 6. Current Release Facts

### Release v0.0.1

- **Title:** rPDF v0.0.1
- **Tag:** `v0.0.1`
- **Published:** 2026-12-17
- **Release page:** https://github.com/Hamed-Ej/rpdf/releases/tag/v0.0.1
- **Latest release link:** https://github.com/Hamed-Ej/rpdf/releases/latest

### Download assets

| Asset | Direct URL | Size | SHA-256 |
| --- | --- | --- | --- |
| Windows installer | https://github.com/Hamed-Ej/rpdf/releases/download/v0.0.1/rPDF-Setup-0.0.1.exe | 8,132,585 bytes (~8.1 MB) | `e2dc14b3906c6d1b9a0730ace58e2c59c5f332eaa2d179929550a06176c23461` |
| Standalone executable | https://github.com/Hamed-Ej/rpdf/releases/download/v0.0.1/rpdf.exe | 22,631,424 bytes (~22.6 MB) | `efed89d49caffcbfcedcbda81ec285edd8f27da5d6de1d744ee1e5837079779a` |
| Checksums file | https://github.com/Hamed-Ej/rpdf/releases/download/v0.0.1/SHA256SUMS.txt | 164 bytes | — |

The installer is the primary download CTA. The standalone executable is a secondary option. Link the checksums file for users who verify downloads.

### Recommended download URLs for buttons

- Primary CTA: `https://github.com/Hamed-Ej/rpdf/releases/download/v0.0.1/rPDF-Setup-0.0.1.exe`
- Secondary "All releases / checksums": `https://github.com/Hamed-Ej/rpdf/releases/latest`
- If the site dynamically targets future releases, use the GitHub API:
  `https://api.github.com/repos/Hamed-Ej/rpdf/releases/latest`
  and select the asset whose name matches `rPDF-Setup-*.exe`. Unauthenticated GitHub API requests are rate-limited (60/hour/IP), so cache the result or treat it as progressive enhancement with the direct v0.0.1 link as fallback.

### Installer behaviour

- Per-user install to `%LOCALAPPDATA%\Programs\rPDF` — **no administrator prompt required**.
- Adds a **Start Menu** shortcut and an optional **Desktop** shortcut.
- Registers `rpdf.exe` under Windows App Paths.
- Includes a standard uninstaller under **Settings → Apps**.
- Release build is a Windows GUI-subsystem executable — no console window opens.

### Requirements

- Windows 10 or Windows 11, 64-bit.
- No additional runtime is required to run rPDF.
- Building from source (not needed on the marketing site except a GitHub link): Rust stable, either MSVC or GNU toolchain, .NET 10 runtime for the bundled `fxc` shim, Inno Setup 6 for packaging.

---

## 7. Feature Inventory & Verified Copy

Use these as the canonical features. Short descriptions are written for website cards but stay faithful to the app.

### Core features

1. **Truly native interface**
   - Built on GPUI 0.3, rendered by the GPU. No WebView, no bundled Chromium, no system PDF libraries.
   - Card copy: *“A native, GPU-rendered workspace instead of a browser inside an app.”*

2. **Pure-Rust PDF engine**
   - Uses hayro for parsing and rasterization.
   - Card copy: *“A pure-Rust PDF parser and rasterizer, with no native PDF library dependency.”*

3. **Crisp exact-scale rendering**
   - Pages render as tiles at the exact effective scale (`layout.scale × DPR`) and are drawn at native pixel size once zoom settles. No blurry stretch.
   - Card copy: *“Pages are rasterized as exact-scale tiles, so text stays sharp at every zoom level.”*

4. **Smooth, anchored zoom**
   - Animated zoom transitions (~160 ms normal, ~100 ms for `Ctrl+wheel`), geometric ease, pointer/centre anchor preserved, retargets mid-gesture. Respects reduced motion.
   - Fit width (default), Fit page, presets 50/75/100/125/150/200/300/400%, `Ctrl+=` / `Ctrl+-`, `Ctrl+0`, and custom zoom entry.
   - Card copy: *“Zoom eases between scales while keeping your place on the page. Scroll-wheel zoom anchors right at the pointer.”*

5. **Tabs and drag-and-drop**
   - Open multiple PDFs in tabs; drag one or more PDFs from Explorer onto the window; pass files on the command line (`rpdf a.pdf b.pdf`).
   - Each tab keeps its own document, page, zoom/fit mode, scroll position, search state, and bookmarks view.
   - Middle-click closes a tab; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle tabs.
   - Card copy: *“Open files from the picker, the command line, or straight onto the window. Each PDF gets its own tab and its own reading state.”*

6. **Pages / Outline / Bookmarks / Search sidebar**
   - Icon-over-label tiles for **Pages**, **Outline**, **Bookmarks**, and **Search** (while searching). Resizable 196–340 px, persisted width, keyboard navigable.
   - Page thumbnail rail with orange selection frame and page-number badge; clicking jumps to the page.
   - Outline jumps to document destinations; bookmarks support `Ctrl+D`; Search lists result cards while a search is active.
   - Card copy: *“Thumbnails, outline, bookmarks, and search results in one resizable rail that stays out of the way.”*

7. **Full-text search**
   - Inline search in the toolbar with live results built lazily in the background. Amber highlights all matches; the current hit gets a stronger highlight and golden outline. `Ctrl+F` opens/focuses search, `Enter` / `Shift+Enter` step through hits, `Esc` closes and clears highlights.
   - Card copy: *“Find text instantly with live results, clear search highlights, and a dedicated results list.”*

8. **Selection and copy**
   - Drag, double-click, or triple-click to select page text; live highlight repaints while dragging; `Ctrl+C` copies plain text; `Ctrl+A` selects all text on the current page; toolbar copy-page-text button and More menu item.
   - Card copy: *“Select text naturally — drag, double-click, or triple-click — and copy plain text with a single shortcut.”*

9. **Page themes**
   - **Normal, Dim, Dark, Sepia** applied to pages and thumbnails, never to the app chrome. Cycle with `Ctrl+Shift+D` or pick from the More menu; active theme shown in the status bar.
   - Card copy: *“Switch between Normal, Dim, Dark, and Sepia page themes for comfortable reading day or night.”*

10. **Focus mode and presentation fullscreen**
    - **Focus mode** (`Ctrl+Shift+F`): windowed distraction-free view; hides toolbar, sidebar, status bar, and scrollbar while keeping the title bar and normal window frame. `Esc` exits.
    - **Fullscreen** (`F11`): hides all chrome, leaving only the page column. `Esc` exits. Focus mode and fullscreen are distinct and cannot be combined.
    - Card copy: *“Focus mode strips away the chrome but keeps your window; presentation fullscreen leaves nothing but the page.”*

11. **Keyboard-first navigation**
    - Pager, page field, first/previous/next/last, sidebar navigation, search, zoom, bookmark, theme, sidebar toggle, focus, fullscreen, copy, select-all.
    - Card copy: *“Every reading control has a shortcut, from page jumps and zoom to themes and focus mode.”*

12. **Remembers your place**
    - Local state in `%APPDATA%\rpdf\state.json`: last document, page, zoom/fit mode, page theme, sidebar open state, sidebar width/mode, and document bookmarks.
    - Card copy: *“Reopens your last document, page, zoom, theme, sidebar layout, and bookmarks.”*

13. **Windows-native finishing**
    - Custom application icon embedded in the executable for Explorer, taskbar, Alt-Tab, and the window class.
    - No console window in release builds.
    - Per-user installer with Start Menu shortcut, optional desktop shortcut, App Paths registration, and uninstaller.
    - Card copy: *“A proper Windows app: custom icon, quiet launch, no console, and a clean per-user install.”*

14. **Links**
    - Internal PDF links jump within the document (`Alt+←` returns to the previous page after a link jump).
    - External links open a confirmation dialog showing the URL before opening.

15. **Polished responsive toolbar**
    - At window widths below 1160 px the toolbar compacts; below 880 px it becomes minimal, keeping the pager, sidebar/search, and More controls accessible.

### Performance claims (verified in code and README)

- **Off the UI thread, on demand.** Pages render as exact-scale tiles on persistent worker pools; each worker keeps rasterizer glyph resources warm across jobs; results arrive in coalesced batches under one UI update.
- **Cheap frames.** Cached page layouts, sidebar geometry, and shared chrome strings; idle-frame tile scheduling is skipped; SVG icons come from an embedded asset source; persistence writes only on settle/release.
- **Bounded memory.** Bounded LRU caches for base rasters and GPU textures; lazy text extraction; full-document search text trimmed back to the local reading window when search closes; closed tabs release textures immediately.
- **Fast pixel work.** Per-mode pixel conversion with LUTs for Dim/Dark, direct premultiplied-RGBA-to-BGRA swizzles, cached light bases reused across themes, and no image encode/decode round trip from hayro.
- **Small release binary.** Thin LTO and symbol stripping keep the Windows executable around **22 MB**.

Use these as the basis for a "Built for speed" section. Do not add fake numbers like "10× faster" or "0.2s startup".

---

## 8. Keyboard Shortcuts Reference

Include a searchable/filterable shortcuts section or a compact cheatsheet on the site. Exact list from the README:

| Key | Action |
| --- | --- |
| `Ctrl+O`, `Ctrl+T`, `+` button | Open a PDF in a new tab |
| `Ctrl+W` | Close the current tab |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next / previous tab |
| `←` / `→`, `↑` / `↓` | Previous / next page |
| `Page Up`, `Page Down`, `Home`, `End` | Previous / next / first / last page |
| `Ctrl+=`, `Ctrl+-` | Zoom in / out (15% steps, eased animation) |
| `Ctrl+wheel` | Zoom anchored at the pointer |
| `Ctrl+0` | Fit width |
| Zoom dropdown | Presets 50–400%, Fit width, Fit page, Enter zoom… |
| Wheel | Smooth scroll (eased, trackpads included) |
| Scrollbar drag / track click | Scrub the document directly |
| `Ctrl+B` | Open / close the sidebar (and focus it) |
| `Ctrl+D` | Toggle a bookmark on the current page |
| `Ctrl+Shift+D` | Cycle the page theme (Normal → Dim → Dark → Sepia) |
| `Ctrl+Shift+F` | Toggle windowed focus mode |
| `F11` | Toggle presentation fullscreen |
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

The page field accepts a number and jumps on `Enter` (the first digit replaces the shown page). `Enter zoom…` in the zoom dropdown accepts a custom percentage the same way.

---

## 9. Recommended Website Structure

A **single-page landing site** is the right format. Suggested section order:

1. **Sticky top navigation**
   - rPDF icon + wordmark (left).
   - Links: Features · Performance · Shortcuts · Download · GitHub.
   - Primary button: **Download** (scroll to download section or direct installer).
   - Transparent/dark nav with hairline bottom border; subtle background blur only if it stays readable.

2. **Release announcement strip (optional)**
   - `rPDF v0.0.1 is out` → link to release notes.

3. **Hero**
   - Badge: `v0.0.1 · Windows 10/11 x64 · MIT`
   - H1: **A quiet place to read PDFs.**
   - Subhead: *rPDF is a fast, minimal, native PDF reader for Windows — built in Rust with GPUI and hayro. No WebView. No bundled Chromium. No system PDF libraries.*
   - CTAs: **Download for Windows** (primary, installer) and **View on GitHub** (secondary).
   - Microcopy: `Free & open source · MIT · ~8.1 MB installer · ~22 MB executable`
   - Visual: the real screenshot `docs/screenshot.png` in a premium device-less window frame with soft orange radial glow.

4. **Stat / trust strip**
   - `~22 MB` release executable
   - `100% native` GPU-rendered UI
   - `0` WebViews or bundled browsers
   - `MIT` free and open source
   - Keep these factual; no user counts or ratings.

5. **Problem → solution**
   - Headline option: **PDF readers shouldn't feel like browsers.**
   - Copy: *Most PDF readers ship a browser inside an app. rPDF takes the opposite approach: a native GPU-rendered interface and a pure-Rust PDF rasterizer, in a release binary around 22 MB.*
   - Optional visual: simple two-column comparison — "Typical Electron PDF app" (heavy runtime, web engine, browser process) vs "rPDF" (native Rust, GPU-rendered, pure-Rust PDF engine). Avoid naming or disparaging specific competitor products.

6. **Feature grid**
   - 6–9 cards max, each with icon from `assets/icons/` or a simple custom line icon, title, and one or two sentences from Section 7.
   - Suggested cards: Truly native, Crisp exact-scale rendering, Smooth anchored zoom, Tabs & drag-and-drop, Sidebar (Pages/Outline/Bookmarks/Search), Search & copy, Page themes, Focus & fullscreen, Keyboard-first.

7. **Feature deep dives (2–3 alternating image/text sections)**
   - **Paper at the center** — screenshot/detail crop; copy about themes, focus mode, fullscreen, calm chrome.
   - **Sharp at every scale** — copy about tile-based exact-scale rendering and smooth anchored zoom.
   - **Everything within reach** — copy about the sidebar, search highlights, selection/copy, keyboard-first controls.
   - Reuse cropped portions of `docs/screenshot.png`; label any callouts with palette colours.

8. **Performance / architecture section**
   - Headline: **Small, fast, and engineered to stay that way.**
   - Copy from Section 7 performance bullets, presented as a 2-column checklist or 4 small cards.
   - Include tech stack chips: **Rust 2024**, **GPUI 0.3**, **hayro**, **Geist**, **Inno Setup 6**, linking to https://gpui.rs and https://github.com/LaurenzV/hayro.

9. **Keyboard shortcuts section**
   - A clean table or filterable cheatsheet; maybe group by Reading / Zoom / Sidebar / Search / Selection.
   - Include a callout: *“Built for the keyboard. Everything is one shortcut away.”*

10. **Download / Install section** (id=`download`)
    - Headline: **Read something quietly.**
    - Primary CTA: **Download rPDF-Setup-0.0.1.exe** (8.1 MB) → direct installer URL.
    - Secondary links: **Standalone rpdf.exe** (22.6 MB), **SHA256SUMS.txt**, **Release notes**.
    - System requirements: Windows 10 or 11, 64-bit.
    - Steps: Run installer → installs per-user to `%LOCALAPPDATA%\Programs\rPDF` (no admin prompt) → Start Menu shortcut, optional desktop shortcut → uninstall from Settings → Apps.
    - Optional checksum block with the two SHA-256 values from Section 6 and a short PowerShell verification snippet.
    - Small open-source note: MIT license, source on GitHub; no account required.

11. **Open source / community**
    - Link to GitHub repo, issue tracker (`https://github.com/Hamed-Ej/rpdf/issues`), releases, README, DESIGN.md.
    - `MIT licensed · Built with Rust · Contributions and feedback welcome.`

12. **Footer**
    - Icon + **rPDF** wordmark, one-line description.
    - Columns: Product (Features, Download, Shortcuts), Project (GitHub, Releases, Issues, License), Resources (README, Design system, Release notes).
    - Copyright: `© 2026 hamed · rPDF is released under the MIT License.`

---

## 10. Ready-to-Use Copy Bank

### Hero headline options

1. **A quiet place to read PDFs.** (recommended; matches the app's empty state)
2. **PDF reading, at native speed.**
3. **The PDF reader that gets out of the way.**
4. **Built in Rust. Rendered on the GPU. Made for reading.**

### Hero subhead

> rPDF is a fast, minimal, native PDF reader for Windows — built in Rust with GPUI and hayro. No WebView. No bundled Chromium. No system PDF libraries. Just a GPU-rendered window and a pure-Rust rasterizer.

### CTA labels

- Primary: **Download for Windows**
- Primary alternate: **Download rPDF v0.0.1**
- Secondary: **View on GitHub**
- Secondary alternate: **Read the release notes**
- Download section: **Download rPDF-Setup-0.0.1.exe** · `8.1 MB`

### Feature card copy

| Title | Copy |
| --- | --- |
| **Truly native** | A GPU-rendered workspace built on GPUI — no WebView, no bundled Chromium, no system PDF libraries. |
| **Sharp at every scale** | Pages rasterize as exact-scale tiles, so text stays crisp at every zoom level. |
| **Smooth, anchored zoom** | Zoom eases between scales while keeping your place. Wheel zoom anchors at the pointer. Presets from 50% to 400%, fit width, fit page, or custom entry. |
| **Tabs & drag-and-drop** | Open PDFs from the picker, the command line, or drop them straight onto the window. Each tab keeps its own page, zoom, and search state. |
| **A sidebar for the whole document** | Pages, Outline, Bookmarks, and Search in one resizable rail. Thumbnails frame the current page in orange and jump on click. |
| **Search & copy** | Full-text search with live results and amber highlights. Drag, double-click, or triple-click to select text and copy it as plain text. |
| **Four page themes** | Normal, Dim, Dark, and Sepia for the page and thumbnails — the interface stays consistent. |
| **Focus & fullscreen** | Windowed focus mode hides the chrome but keeps the title bar. Presentation fullscreen leaves only the page. |
| **Keyboard-first** | Navigate, zoom, search, bookmark, toggle the sidebar, and switch themes without reaching for the mouse. |
| **Remembers your place** | Reopens your last document, page, zoom, theme, sidebar layout, and bookmarks. |
| **Windows-native** | Custom app icon, quiet GUI launch, per-user install, Start Menu shortcut, and a standard uninstaller. |

### Problem/solution section copy

**Headline:** PDF readers shouldn't feel like browsers.

**Body:** Most PDF readers today ship a browser inside an app. rPDF takes the opposite approach: a native GPU-rendered interface and a pure-Rust PDF rasterizer, in a release executable around 22 MB. It opens PDFs from disk, stays out of the way, and puts the page first.

### Performance section copy

**Headline:** Small, fast, and engineered to stay that way.

- **Off the UI thread, on demand.** Pages render as exact-scale tiles on persistent worker pools; finished tiles arrive in coalesced batches.
- **Cheap frames.** Cached layouts, shared strings, embedded icons, and idle-frame skipping keep chrome work small.
- **Bounded memory.** LRU caches, lazy text extraction, trimmed search indexes, and immediate texture release when a tab closes.
- **Fast pixel work.** Page themes derive from cached light pixels with lookup tables and direct BGRA swizzles.
- **Small release binary.** Thin LTO and symbol stripping keep the Windows executable around 22 MB.

### Download section copy

**Headline:** Download rPDF v0.0.1

**Body:** A fast, minimal, native PDF reader for Windows 10 and 11. Free and open source under the MIT License.

**Primary button:** Download installer · `rPDF-Setup-0.0.1.exe` · `8.1 MB`

**Secondary:** Standalone executable · `rpdf.exe` · `22.6 MB`  
**Tertiary links:** SHA-256 checksums · Release notes

**Install notes:**
- Installs per-user to `%LOCALAPPDATA%\Programs\rPDF` — no administrator prompt required.
- Adds a Start Menu shortcut and an optional Desktop shortcut.
- Registers `rpdf.exe` under Windows App Paths.
- Uninstall any time from **Settings → Apps**.

### Footer blurb

> rPDF is a fast, minimal, native PDF reader for Windows, built in Rust with GPUI and hayro. Free and open source under the MIT License.

---

## 11. SEO, Social & Metadata

### Page title

`rPDF — A fast, minimal, native PDF reader for Windows`

### Meta description

`rPDF is a fast, minimal, native PDF reader for Windows built in Rust with GPUI and hayro. Free and open source, with crisp tile-based rendering, smooth zoom, tabs, search, bookmarks, page themes, and focus mode.`

### Social preview

- Suggested `og:title`: `rPDF — A quiet place to read PDFs.`
- Suggested `og:description`: `A fast, minimal, native PDF reader for Windows. Built in Rust with GPUI and hayro. Free and open source.`
- Suggested `og:image`: 1200×630 PNG; compose the dark palette, rPDF icon + wordmark, a short tagline, and the app screenshot. Host at a stable URL such as `/og-image.png` on the site.
- `twitter:card`: `summary_large_image`
- `theme-color`: `#0D0B09`

### Suggested `<head>` essentials

```html
<title>rPDF — A fast, minimal, native PDF reader for Windows</title>
<meta name="description" content="rPDF is a fast, minimal, native PDF reader for Windows built in Rust with GPUI and hayro. Free and open source." />
<meta name="theme-color" content="#0D0B09" />
<meta property="og:type" content="website" />
<meta property="og:title" content="rPDF — A quiet place to read PDFs." />
<meta property="og:description" content="A fast, minimal, native PDF reader for Windows. Built in Rust with GPUI and hayro. Free and open source." />
<meta property="og:image" content="/og-image.png" />
<meta name="twitter:card" content="summary_large_image" />
<link rel="icon" href="/favicon.ico" sizes="any" />
<link rel="icon" href="/icon.svg" type="image/svg+xml" />
```

### Suggested JSON-LD

```json
{
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  "name": "rPDF",
  "description": "A fast, minimal, native PDF reader for Windows, built in Rust with GPUI and hayro.",
  "operatingSystem": "Windows 10, Windows 11",
  "applicationCategory": "UtilitiesApplication",
  "softwareVersion": "0.0.1",
  "license": "https://github.com/Hamed-Ej/rpdf/blob/master/LICENSE",
  "downloadUrl": "https://github.com/Hamed-Ej/rpdf/releases/download/v0.0.1/rPDF-Setup-0.0.1.exe",
  "codeRepository": "https://github.com/Hamed-Ej/rpdf",
  "offers": {
    "@type": "Offer",
    "price": "0",
    "priceCurrency": "USD"
  }
}
```

---

## 12. Technical Recommendations for the Website Agent

- **Preferred approach:** a fast static marketing site (Astro, Vite + vanilla/TypeScript, Next.js static export, or plain HTML/CSS/JS). No backend is required.
- **No website exists in the rPDF repo yet.** Create the site in the directory or separate repo the user specifies; do not mix website build tooling into the Rust app's `Cargo.toml` unless requested.
- **Deployment:** GitHub Pages, Cloudflare Pages, Vercel, or Netlify all work. Ensure all download links are absolute GitHub URLs so the site can be hosted anywhere.
- **Images:** optimize `docs/screenshot.png` (currently 158 KB) and serve responsive sizes/WebP/AVIF if your pipeline supports it; keep a PNG fallback. Do not upscale the screenshot beyond 1360 px wide.
- **Fonts:** self-host Geist 400/500/600 from `assets/fonts` (include `OFL.txt`), or use official Geist files. Use `font-display: swap`.
- **Accessibility:** semantic landmarks (`header`, `main`, `section`, `footer`), one `h1`, visible focus styles (`#FF9A4D`), keyboard-operable nav/shortcut filter, descriptive alt text, and `prefers-reduced-motion` handling. Aim for WCAG AA contrast; use `--accent-text` (`#FFA45C`) for small orange text on dark surfaces rather than pure accent if needed.
- **Alt text for the hero screenshot:** `"rPDF reading a PDF in its dark theme, with the toolbar, tab bar, page thumbnail sidebar, and status bar visible."`
- **Performance:** keep the landing page lightweight — a marketing site for a minimal app should not itself be bloated. Avoid heavy animation libraries, autoplaying video, or large JS bundles.
- **Version handling:** hardcoding `v0.0.1` and its asset URLs is acceptable for launch. If fetching the latest release from GitHub, cache it and fall back to the hardcoded values. Keep the displayed version and file sizes accurate.
- **Analytics:** optional and privacy-friendly only; do not add invasive trackers or consent-heavy third-party scripts unless the user asks.
- **Responsive behaviour:**
  - Desktop (≥1200 px): full two-column hero or centered hero with large screenshot, 3-column feature grid.
  - Tablet (768–1199 px): stack hero copy above screenshot, 2-column feature grid.
  - Mobile (<768 px): single column, large tap targets, collapsible/scrollable shortcut table, screenshot in horizontal scroll or zoomed crop.

---

## 13. Accuracy Checklist (Mandatory)

Before shipping the site, verify:

- [ ] App name is written **rPDF** in visible copy; binary/package/URL references use `rpdf`.
- [ ] Version shown is `v0.0.1` (or dynamically matches the latest GitHub release).
- [ ] Download buttons point to working release asset URLs from Section 6.
- [ ] File sizes and checksums (if shown) match Section 6.
- [ ] Only **Windows 10/11 x64** is claimed as supported.
- [ ] No claims of editing, annotations, form filling, OCR, cloud sync, password-protected PDFs, two-page spread, macOS/Linux/mobile support, or code signing.
- [ ] No invented benchmarks, user counts, ratings, awards, or testimonials.
- [ ] Screenshot is the real `docs/screenshot.png`, not the old design mock.
- [ ] Geist font is licensed correctly with OFL included.
- [ ] MIT license and copyright (`© 2026 hamed`) are present in the footer.
- [ ] Links checked: repo, releases, latest release, issues, README, LICENSE, DESIGN.md, release notes.
- [ ] Mobile, tablet, and desktop layouts verified; no horizontal overflow; hero screenshot legible.
- [ ] Keyboard navigation, focus states, contrast, alt text, and reduced-motion behaviour verified.
- [ ] No console errors; page loads fast; OG image and favicon exist.

---

## 14. Source Files to Read Before Building

- `README.md` — features, install, shortcuts, performance, tech stack
- `DESIGN.md` — full app design system, tokens, geometry, component behaviour
- `PLAN.md` — milestone history and roadmap (useful for future feature claims)
- `docs/releases/v0.0.1.md` — release notes used on GitHub
- `src/theme.rs` — exact dark and light colour tokens
- `assets/icon.svg`, `assets/icon.ico`, `docs/screenshot.png` — brand assets
- `LICENSE`, `assets/fonts/OFL.txt` — legal text for redistribution

### Useful public links

- Repository: https://github.com/Hamed-Ej/rpdf
- README: https://github.com/Hamed-Ej/rpdf#readme
- Releases: https://github.com/Hamed-Ej/rpdf/releases
- Latest release: https://github.com/Hamed-Ej/rpdf/releases/latest
- v0.0.1 release: https://github.com/Hamed-Ej/rpdf/releases/tag/v0.0.1
- Issues: https://github.com/Hamed-Ej/rpdf/issues
- Actions: https://github.com/Hamed-Ej/rpdf/actions
- MIT License: https://github.com/Hamed-Ej/rpdf/blob/master/LICENSE
- Design system: https://github.com/Hamed-Ej/rpdf/blob/master/DESIGN.md
- Release notes v0.0.1: https://github.com/Hamed-Ej/rpdf/blob/master/docs/releases/v0.0.1.md
- CI badge SVG: https://github.com/Hamed-Ej/rpdf/actions/workflows/ci.yml/badge.svg
- Release workflow badge SVG: https://github.com/Hamed-Ej/rpdf/actions/workflows/release.yml/badge.svg
- GPUI: https://gpui.rs
- hayro: https://github.com/LaurenzV/hayro
- Inno Setup: https://jrsoftware.org/isinfo.php

---

## 15. Updating the Brief for Future Releases

When a new rPDF version ships:

1. Update the version, release date, asset names, URLs, file sizes, and SHA-256 values in Sections 1 and 6.
2. Re-check feature and limitation lists against `README.md`, `DESIGN.md`, `PLAN.md`, and the release notes for that tag.
3. Update the structured data (`softwareVersion`, `downloadUrl`) and any hardcoded download button links.
4. Refresh `docs/screenshot.png` only from a real build of the app.
5. Re-run the Section 13 accuracy checklist before publishing.
