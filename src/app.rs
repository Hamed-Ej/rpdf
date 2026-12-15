use std::path::PathBuf;

use gpui::*;

use crate::ui::reader::ReaderView;

pub fn run() {
    // `rpdf path/to/file.pdf` opens a document on launch.
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1180.0), px(860.0)), cx);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("rpdf".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(move |cx| ReaderView::new(cx, initial_path));
                let focus = view.read(cx).focus_handle().clone();
                window.focus(&focus, cx);
                view
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
        // The window exists now; drop the system outline around it.
        crate::platform::hide_window_border("rpdf");
    });
}
