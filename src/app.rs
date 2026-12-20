use std::borrow::Cow;
use std::path::PathBuf;

use gpui::*;

use crate::ui::reader::ReaderView;

/// The window title. The platform module finds our own window by this title to
/// apply the system-border and taskbar-icon tweaks.
pub const WINDOW_TITLE: &str = "rpdf";

/// Geist, bundled in `assets/fonts` so the chrome does not inherit the system UI
/// font. Registered before any window opens; `theme::FONT_FAMILY` names it.
fn register_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-SemiBold.ttf")),
    ];

    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("rpdf: could not register the bundled font: {err}");
    }
}

pub fn run() {
    // `rpdf a.pdf b.pdf` opens each document in its own tab.
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    gpui_platform::application()
        .with_assets(crate::ui::reader::RpdfAssets)
        .run(move |cx: &mut App| {
            register_fonts(cx);

            let bounds = Bounds::centered(None, size(px(1180.0), px(860.0)), cx);

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(720.0), px(520.0))),
                    // Acrylic behind the chrome; the canvas keeps it subtle.
                    window_background: WindowBackgroundAppearance::Blurred,
                    titlebar: Some(TitlebarOptions {
                        title: Some(WINDOW_TITLE.into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(move |cx| ReaderView::new(cx, initial_paths));
                    let focus = view.read(cx).focus_handle().clone();
                    window.focus(&focus, cx);
                    view
                },
            )
            .detach_and_log_err(cx);

            cx.activate(true);
            // The window exists now; drop the system outline around it.
            crate::platform::hide_window_border(WINDOW_TITLE);
        });
}
