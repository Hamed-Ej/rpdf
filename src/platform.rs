//! Platform-specific window polish.
//!
//! On Windows 11 every top-level window is outlined with a 1px system border. On a
//! dark, edge-to-edge UI like this one that border reads as a bright seam around the
//! window, so we turn it off and let our own background run to the edge.

/// Hide the system window border of the app window.
///
/// Call once the window has been created. The window is looked up by title and then
/// verified to belong to this process, so a similarly named window can't be touched.
/// No-op everywhere but Windows.
#[cfg(windows)]
pub fn hide_window_border(title: &str) {
    use std::ptr;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};

    /// `DWMWA_COLOR_NONE`: draw no border at all.
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();

    unsafe {
        let hwnd: HWND = FindWindowW(ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return;
        }

        // Only ever touch our own windows.
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != GetCurrentProcessId() {
            return;
        }

        let color = DWMWA_COLOR_NONE;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &color as *const _ as *const _,
            size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn hide_window_border(_title: &str) {}
