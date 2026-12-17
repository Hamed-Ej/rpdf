//! Root frame: composes the four structural bands of the application —
//!
//! 1. window title bar (app mark, document tabs, window controls),
//! 2. main toolbar (sidebar, search, bookmark · page navigation · zoom,
//!    view actions, more menu),
//! 3. sidebar + document viewport,
//! 4. bottom status bar (document, page, zoom, live state),
//!
//! plus the overlays layered above them.
//!
//! The frame is deliberately structural (opaque surfaces, hairlines between
//! bands): navigation never floats over or permanently covers the document.

use super::*;

impl Render for ReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(cx.window_appearance());
        self.reduce_motion = cx.reduce_motion();
        if self.window_bounds_subscription.is_none() {
            self.window_bounds_subscription =
                Some(cx.observe_window_bounds(window, |this, window, cx| {
                    let maximized = window.is_maximized();
                    if this.window_maximized != maximized {
                        this.window_maximized = maximized;
                        cx.notify();
                    }
                }));
        }
        self.window_maximized = window.is_maximized();
        self.advance_motion(window);

        // Drain evicted GPU textures on the window that owns them.
        for image in self.gpu_drops.drain(..) {
            let _ = window.drop_image(image);
        }
        for tab in &mut self.tabs {
            for image in tab.pending_drop.drain(..) {
                let _ = window.drop_image(image);
            }
        }

        // Focus mode stays a normal window and keeps the title bar (tabs,
        // drag region, window controls), while hiding the toolbar, sidebar,
        // status bar and scrollbar. Fullscreen hides every band.
        let titlebar = if self.fullscreen {
            None
        } else {
            Some(self.titlebar(theme, window, cx))
        };
        let toolbar = if self.fullscreen || self.focus_mode {
            None
        } else {
            Some(self.toolbar(theme, window, cx))
        };
        let sidebar = if self.fullscreen || self.focus_mode {
            None
        } else {
            self.sidebar(theme, window, cx)
        };
        let canvas = self.canvas(theme, window, cx);
        let statusbar = if self.fullscreen || self.focus_mode {
            None
        } else {
            Some(self.statusbar(theme, window, cx))
        };
        let resize_handle = if self.rail_visible() && !self.tabs.is_empty() {
            Some(self.resize_handle(theme, cx))
        } else {
            None
        };
        let banner = self.error_banner(theme, cx);
        let dialog = self.external_link_dialog(theme, cx);

        let body = div()
            .flex()
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .children(sidebar)
            .child(canvas)
            .children(resize_handle);

        let mut root = div()
            .id("reader-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.canvas)
            .text_color(theme.ink)
            .font_family(theme::FONT_FAMILY)
            .key_context("Rpdf")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::next_page))
            .on_action(cx.listener(Self::prev_page))
            .on_action(cx.listener(Self::first_page))
            .on_action(cx.listener(Self::last_page))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::reset_zoom))
            .on_action(cx.listener(Self::fit_width_action))
            .on_action(cx.listener(Self::fit_page_action))
            .on_action(cx.listener(Self::toggle_fullscreen))
            .on_action(cx.listener(Self::toggle_focus_mode))
            .on_action(cx.listener(Self::open_document))
            .on_action(cx.listener(Self::close_tab_action))
            .on_action(cx.listener(Self::next_tab_action))
            .on_action(cx.listener(Self::prev_tab_action))
            .on_action(cx.listener(Self::toggle_rail))
            .on_action(cx.listener(Self::toggle_night))
            .on_action(cx.listener(Self::toggle_bookmark_action))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::rail_up))
            .on_action(cx.listener(Self::rail_down))
            .on_action(cx.listener(Self::rail_activate))
            .on_action(cx.listener(Self::rail_dismiss))
            .on_action(cx.listener(Self::search_open))
            .on_action(cx.listener(Self::search_dismiss))
            .on_action(cx.listener(Self::search_next))
            .on_action(cx.listener(Self::search_prev))
            .on_action(cx.listener(Self::search_backspace))
            .on_action(cx.listener(Self::search_delete))
            .on_action(cx.listener(Self::search_left))
            .on_action(cx.listener(Self::search_right))
            .on_action(cx.listener(Self::search_home))
            .on_action(cx.listener(Self::search_end))
            .on_action(cx.listener(Self::search_select_all))
            .on_action(cx.listener(Self::search_copy))
            .on_action(cx.listener(Self::search_paste))
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::pill_backspace))
            .on_action(cx.listener(Self::pill_commit))
            .on_action(cx.listener(Self::pill_cancel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::root_mouse_down))
            .on_mouse_move(cx.listener(Self::on_pointer_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_drag))
            .on_mouse_exit(cx.listener(Self::leave_window))
            .on_drop(cx.listener(Self::drop_files));
        if let Some(titlebar) = titlebar {
            root = root.child(titlebar);
        }
        if let Some(toolbar) = toolbar {
            root = root.child(toolbar);
        }
        root = root.child(body);
        if let Some(statusbar) = statusbar {
            root = root.child(statusbar);
        }
        root.when(self.error.is_some(), |this| this.child(banner))
            .child(dialog)
    }
}
