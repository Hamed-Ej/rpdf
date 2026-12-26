//! Platform-specific window polish.
//!
//! On Windows 11 every top-level window is outlined with a 1px system border. On a
//! dark, edge-to-edge UI like this one that border reads as a bright seam around the
//! window, so we turn it off and let our own background run to the edge.
//!
//! The same module paints the taskbar/Alt-Tab icon in the active palette's
//! accent colour. GPUI registers one icon per window class at startup (the one
//! embedded in the executable), so the themed icon is installed with
//! `WM_SETICON` on the live window. It also matches the window's frame corners to
//! the chosen corner style.

use crate::theme::{CornerStyle, Theme};

/// Find the app window by title, verified to belong to this process.
#[cfg(windows)]
fn app_window(title: &str) -> Option<windows_sys::Win32::Foundation::HWND> {
    use std::ptr;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};

    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();

    unsafe {
        let hwnd: HWND = FindWindowW(ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return None;
        }

        // Only ever touch our own windows.
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid == GetCurrentProcessId()).then_some(hwnd)
    }
}

/// Hide the system window border of the app window.
///
/// Call once the window has been created. The window is looked up by title and then
/// verified to belong to this process, so a similarly named window can't be touched.
/// No-op everywhere but Windows.
#[cfg(windows)]
pub fn hide_window_border(title: &str) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};

    /// `DWMWA_COLOR_NONE`: draw no border at all.
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    let Some(hwnd) = app_window(title) else {
        return;
    };

    let color = DWMWA_COLOR_NONE;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &color as *const _ as *const _,
            size_of::<u32>() as u32,
        );
    }
}

/// Match the Windows 11 frame corners of the app window to the chosen corner style.
///
/// Rounded leaves the decision to Windows (the original behavior), Soft asks for the
/// small system radius and Square turns rounding off. Older Windows versions ignore
/// the attribute. Returns whether the window was found, so the call can be retried
/// on the next frame while the window is not up yet.
#[cfg(windows)]
pub fn set_window_corners(title: &str, style: CornerStyle) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWCP_ROUNDSMALL,
        DwmSetWindowAttribute,
    };

    let Some(hwnd) = app_window(title) else {
        return false;
    };

    let preference = match style {
        CornerStyle::Rounded => DWMWCP_DEFAULT,
        CornerStyle::Soft => DWMWCP_ROUNDSMALL,
        CornerStyle::Square => DWMWCP_DONOTROUND,
    };
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &preference as *const _ as *const _,
            size_of_val(&preference) as u32,
        );
    }
    true
}

/// Install the taskbar and Alt-Tab icon painted in the app theme's accent.
///
/// The tile takes `theme.accent` and the book glyph `theme.accent_ink`, so the
/// taskbar mark matches the title-bar mark of every palette (orange for the
/// built-in themes, blue for Tokyo Night, purple for Catppuccin, and so on).
/// Icons are cached per palette.
///
/// Returns whether the icon is now installed, so a failed lookup (the window not
/// being up yet) can be retried on the next frame.
#[cfg(windows)]
pub fn set_window_icon(title: &str, theme: Theme) -> bool {
    use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, ICON_SMALL2, SendMessageW, WM_SETICON,
    };

    let Some((big, small)) = icon_set(theme) else {
        return false;
    };
    let Some(hwnd) = app_window(title) else {
        return false;
    };

    unsafe {
        // `ICON_BIG` is the taskbar/Alt-Tab icon; the small ones cover the
        // title bar and window menu, which stay hidden behind our own chrome.
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, big as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, small as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL2 as WPARAM, small as LPARAM);
    }
    true
}

/// The cached `(big, small)` icon handles for one palette.
///
/// The handles are never destroyed: a window keeps using the HICON it was given,
/// and there are only a handful of palettes to keep for the process lifetime.
#[cfg(windows)]
fn icon_set(theme: Theme) -> Option<(isize, isize)> {
    use std::sync::{Mutex, OnceLock};

    type IconHandles = (isize, isize);
    type IconCache = Vec<((u32, u32), IconHandles)>;

    static CACHE: OnceLock<Mutex<IconCache>> = OnceLock::new();

    let key = theme.icon_key();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut cache = cache.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((_, icons)) = cache.iter().find(|(cached, _)| *cached == key) {
        return Some(*icons);
    }

    let (accent, ink) = theme.icon_colors();
    let icons = build_icon_set(include_bytes!("../assets/icon.ico"), accent, ink)?;
    cache.push((key, icons));
    Some(icons)
}

/// One entry in an `.ico` directory.
#[cfg(windows)]
struct IconEntry {
    width: u32,
    offset: usize,
    size: usize,
}

/// Turn the source `.ico` into `(big, small)` HICONs painted for one palette.
///
/// The biggest entry feeds `ICON_BIG`; the entry nearest 32px feeds the small
/// slots, where Windows scales it down to the current DPI.
#[cfg(windows)]
fn build_icon_set(ico: &[u8], accent: [u8; 3], ink: [u8; 3]) -> Option<(isize, isize)> {
    let entries = icon_entries(ico)?;
    let biggest = entries.iter().max_by_key(|entry| entry.width)?;
    let small = entries
        .iter()
        .min_by_key(|entry| entry.width.abs_diff(32))
        .unwrap_or(biggest);

    let big = create_icon(ico, biggest, accent, ink)?;
    let small = create_icon(ico, small, accent, ink).unwrap_or(big);
    Some((big, small))
}

#[cfg(windows)]
fn icon_entries(ico: &[u8]) -> Option<Vec<IconEntry>> {
    let count = u16::from_le_bytes([*ico.get(4)?, *ico.get(5)?]) as usize;
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let base = 6 + index * 16;
        let width = *ico.get(base)? as u32;
        let size = u32::from_le_bytes(ico.get(base + 8..base + 12)?.try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(ico.get(base + 12..base + 16)?.try_into().ok()?) as usize;
        entries.push(IconEntry {
            // A zero width byte encodes the 256px entry.
            width: if width == 0 { 256 } else { width },
            offset,
            size,
        });
    }
    Some(entries)
}

#[cfg(windows)]
fn create_icon(ico: &[u8], entry: &IconEntry, accent: [u8; 3], ink: [u8; 3]) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};

    /// `MAKEINTRESOURCE(3)`: the icon format version understood since Windows 95.
    const ICON_VERSION: u32 = 0x0003_0000;

    let data = ico.get(entry.offset..entry.offset + entry.size)?;
    let source = image::load_from_memory(data).ok()?.into_rgba8();
    let tinted = tint(&source, accent, ink);
    let resource = icon_resource(&tinted);

    let handle = unsafe {
        CreateIconFromResourceEx(
            resource.as_ptr(),
            resource.len() as u32,
            1,
            ICON_VERSION,
            tinted.width() as i32,
            tinted.height() as i32,
            LR_DEFAULTCOLOR,
        )
    };
    (!handle.is_null()).then_some(handle as isize)
}

/// The colours of the source mark in `assets/icon.ico`: an orange tile with a
/// near-black book glyph. Every pixel is a blend of the two, so the green
/// channel recovers the glyph coverage and the mark can be repainted in any
/// palette without redrawing the artwork.
#[cfg(windows)]
const SOURCE_TILE: [u8; 3] = [255, 122, 26];
#[cfg(windows)]
const SOURCE_GLYPH: [u8; 3] = [26, 13, 2];

#[cfg(windows)]
fn tint(source: &image::RgbaImage, accent: [u8; 3], ink: [u8; 3]) -> image::RgbaImage {
    let span = f32::from(SOURCE_TILE[1] - SOURCE_GLYPH[1]);
    let mut out = image::RgbaImage::new(source.width(), source.height());
    for (dst, src) in out.pixels_mut().zip(source.pixels()) {
        let coverage = ((f32::from(SOURCE_TILE[1]) - f32::from(src[1])) / span).clamp(0.0, 1.0);
        let mix = |from: u8, to: u8| {
            (f32::from(from) + (f32::from(to) - f32::from(from)) * coverage).round() as u8
        };
        *dst = image::Rgba([
            mix(accent[0], ink[0]),
            mix(accent[1], ink[1]),
            mix(accent[2], ink[2]),
            src[3],
        ]);
    }
    out
}

/// Wrap an RGBA image in the `RT_ICON` layout `CreateIconFromResourceEx`
/// expects: a BITMAPINFOHEADER, the 32-bit BGRA pixels bottom-up, then a 1-bit
/// AND mask (all zero; the alpha channel does the masking).
#[cfg(windows)]
fn icon_resource(image: &image::RgbaImage) -> Vec<u8> {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let mask_row = width.div_ceil(32) * 4;

    let mut out = Vec::with_capacity(40 + width * height * 4 + mask_row * height);
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((height * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((width * height * 4) as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&[0u8; 16]); // pixels per metre, palette, important colours

    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = image.get_pixel(x as u32, y as u32).0;
            out.extend_from_slice(&[b, g, r, a]);
        }
    }

    out.resize(out.len() + mask_row * height, 0);
    out
}

#[cfg(not(windows))]
pub fn hide_window_border(_title: &str) {}

#[cfg(not(windows))]
pub fn set_window_icon(_title: &str, _theme: Theme) -> bool {
    true
}

#[cfg(not(windows))]
pub fn set_window_corners(_title: &str, _style: CornerStyle) -> bool {
    true
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The embedded source icon must decode and repaint for every palette.
    #[test]
    fn theme_icons_decode() {
        for theme in [Theme::dark(), Theme::light()] {
            let (accent, ink) = theme.icon_colors();
            assert!(build_icon_set(include_bytes!("../assets/icon.ico"), accent, ink).is_some());
        }
    }
}
