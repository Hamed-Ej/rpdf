//! Reader frame and overlays.
use super::*;

impl ReaderView {
    /// Stamp entrance times when menus/dialogs open and when the active
    /// tab changes, so they can fade in instead of popping.
    fn track_transitions(&mut self) {
        let now = Instant::now();
        if self.zoom_menu && !self.prev_zoom_menu {
            self.zoom_menu_since = Some(now);
        }
        self.prev_zoom_menu = self.zoom_menu;
        if self.highlight_menu && !self.prev_highlight_menu {
            self.highlight_menu_since = Some(now);
        }
        self.prev_highlight_menu = self.highlight_menu;
        if self.overflow_menu && !self.prev_overflow_menu {
            self.overflow_since = Some(now);
        }
        self.prev_overflow_menu = self.overflow_menu;
        if self.settings_open && !self.prev_settings_open {
            self.settings_since = Some(now);
        }
        self.prev_settings_open = self.settings_open;
        let link_open = self.external_link.is_some();
        if link_open && !self.prev_link_open {
            self.link_since = Some(now);
        }
        self.prev_link_open = link_open;
        let tab_id = self.tabs.get(self.active).map(|tab| tab.id);
        if tab_id != self.prev_tab_id {
            self.tab_fade_since = Some(now);
            self.prev_tab_id = tab_id;
        }
    }
}

impl Render for ReaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reduce_motion = cx.reduce_motion();
        // An abandoned draft must not mask the live page or zoom value.
        if self.pill_edit.is_some() && !self.pill_focus.is_focused(window) {
            self.pill_edit = None;
            self.pill_fresh = false;
        }
        if self.zoom_edit.is_some() && !self.zoom_focus.is_focused(window) {
            self.zoom_edit = None;
            self.zoom_fresh = false;
        }
        self.track_transitions();
        let kind = self
            .palette
            .as_ref()
            .and_then(palette::Palette::preview)
            .unwrap_or_else(|| self.themes.current(cx.window_appearance()));
        let resolved = Theme::resolve(kind);
        // Keep the taskbar/Alt-Tab icon painted in the palette's accent.
        // The call reports success so a window that is not up yet is retried.
        let icon_key = resolved.icon_key();
        if self.icon_key != Some(icon_key)
            && crate::platform::set_window_icon(crate::app::WINDOW_TITLE, resolved)
        {
            self.icon_key = Some(icon_key);
        }
        if self.window_corners != Some(self.corner_style)
            && crate::platform::set_window_corners(crate::app::WINDOW_TITLE, self.corner_style)
        {
            self.window_corners = Some(self.corner_style);
        }
        let mut theme = match self.theme_anim {
            Some(anim) if !self.reduce_motion => {
                let t = anim.started.elapsed().as_secs_f32() / THEME_ANIM_SECS;
                if t >= 1.0 {
                    self.theme_anim = None;
                    resolved
                } else {
                    anim.from.blended(anim.to, ease_out_cubic(t))
                }
            }
            _ => {
                self.theme_anim = None;
                resolved
            }
        };
        theme.radii = self.corner_style;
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
        if self.appearance_subscription.is_none() {
            // System theme: repaint (and re-pick the icon) when Windows flips
            // between light and dark while the app is open.
            self.appearance_subscription =
                Some(cx.observe_window_appearance(window, |_, _, cx| cx.notify()));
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
        self.track_activity(cx);
        let statusbar = self.statusbar(theme);
        let resize_handle = if self.rail_visible() && !self.tabs.is_empty() {
            Some(self.resize_handle(theme, cx))
        } else {
            None
        };
        let banner = self.error_banner(theme, cx);
        let dialog = self.external_link_dialog(theme, cx);
        let settings = self.settings_dialog(theme, cx);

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
            .key_context(if self.shortcut_editor.is_some() {
                "ShortcutEditor"
            } else if self.palette.is_some() {
                "Commands"
            } else {
                "Rpdf"
            })
            .when(self.shortcut_editor.is_some(), |root| {
                root.on_key_down(cx.listener(Self::shortcut_key))
            })
            .on_action(cx.listener(Self::open_palette))
            .on_action(cx.listener(Self::pick_theme))
            .on_action(cx.listener(Self::jump_to_page))
            .when(self.palette.is_some(), |root| {
                root.on_key_down(cx.listener(Self::palette_key))
            })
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
            .on_action(cx.listener(Self::toggle_highlight_action))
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
            .child(settings)
            .children(self.command_palette(theme, cx))
    }
}
