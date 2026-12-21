use super::*;

fn wheel_pixels(delta: ScrollDelta, shift: bool) -> (f32, f32) {
    let (x, y) = match delta {
        ScrollDelta::Pixels(d) => (d.x.as_f32(), d.y.as_f32()),
        ScrollDelta::Lines(d) => (d.x * WHEEL_LINE, d.y * WHEEL_LINE),
    };
    // Windows already maps Shift+wheel to X. Other backends may send Y.
    if shift && x == 0.0 { (y, 0.0) } else { (x, y) }
}

fn selection_scroll(pointer: f32, extent: f32, dt: f32) -> f32 {
    let edge = AUTO_SCROLL_EDGE.min(extent * 0.5);
    if edge <= 0.0 {
        return 0.0;
    }
    let distance = pointer - pointer.clamp(edge, extent - edge);
    (distance / edge).clamp(-1.5, 1.5) * AUTO_SCROLL_SPEED * dt
}

fn resized_column(old: &PageLayout, new: &PageLayout, page: usize, offset: f32) -> f32 {
    let (Some(before), Some(after)) = (old.page_rect(page), new.page_rect(page)) else {
        return 0.0;
    };
    let fraction = (offset + old.viewport_w * 0.5 - before.x) / before.width.max(1.0);
    (after.x + fraction * after.width - new.viewport_w * 0.5).clamp(0.0, new.max_x)
}

impl ReaderView {
    pub(super) fn scroll_to_page(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (width, height) = self.canvas_size(window);
        self.settle_zoom(width, height);
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let layout = tab.compute_layout(width, height);
        let Some(page) = layout.page_rect(index) else {
            return;
        };
        let max = (layout.total_h - height).max(0.0);
        let target = if tab.zoom_mode == ZoomMode::FitPage {
            page.top - (height - page.height) * 0.5
        } else {
            page.top
        };
        tab.page = index;
        tab.jump_to(target.clamp(0.0, max));
        self.start_scrolling(cx);
    }

    /// Jump to a page reached through an internal link or outline entry,
    /// remembering where the reader was so Back can return.
    pub(super) fn navigate_to(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.active;
        if let Some(tab) = self.tabs.get_mut(active) {
            let count = tab.doc.page_count();
            if count == 0 {
                return;
            }
            let index = index.min(count - 1);
            if index != tab.page {
                tab.back_stack.push((tab.page, tab.target));
            }
        }
        self.scroll_to_page(index, window, cx);
        cx.notify();
    }

    pub(super) fn go_back(&mut self, _: &GoBack, window: &mut Window, cx: &mut Context<Self>) {
        let (width, height) = self.canvas_size(window);
        self.settle_zoom(width, height);
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let Some((page, offset)) = tab.back_stack.pop() else {
            return;
        };
        tab.target = offset.clamp(0.0, tab.max_offset());
        tab.page = page.min(tab.doc.page_count().saturating_sub(1));
        self.scroll_tau = WHEEL_TAU;
        self.start_scrolling(cx);
        self.persist_state();
        cx.notify();
    }

    pub(super) fn current_scale(&self, window: &Window) -> f32 {
        let (width, height) = self.canvas_size(window);
        self.tabs
            .get(self.active)
            .map(|tab| tab.target_scale(width, height))
            .unwrap_or(1.0)
    }

    /// Change the zoom mode, or the explicit scale in `ZoomMode::Fixed`.
    ///
    /// `anchor` is a point in canvas coordinates that keeps showing the same
    /// PDF point after the zoom (pointer position for wheel zoom); `None`
    /// anchors at the viewport centre. The change eases over a short animation
    /// and retargets cleanly if another zoom arrives mid-flight.
    pub(super) fn set_zoom(
        &mut self,
        mode: ZoomMode,
        scale: f32,
        anchor: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let duration = if anchor.is_some() {
            WHEEL_ZOOM_ANIM_SECS
        } else {
            ZOOM_ANIM_SECS
        };
        self.set_zoom_with(mode, scale, anchor, duration, window, cx);
    }

    fn set_zoom_with(
        &mut self,
        mode: ZoomMode,
        scale: f32,
        anchor: Option<(f32, f32)>,
        duration: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (width, height) = self.canvas_size(window);
        let active = self.active;
        let reduce_motion = self.reduce_motion;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let requested = scale.clamp(MIN_SCALE, MAX_SCALE);
        if tab.zoom_mode == mode {
            match mode {
                ZoomMode::Fixed if (tab.zoom - requested).abs() < 0.000_2 => return,
                ZoomMode::FitWidth | ZoomMode::FitPage => return,
                ZoomMode::Fixed => {}
            }
        }
        // Start from the currently drawn scale/offset, even if a previous zoom
        // animation is still in flight, so repeated input retargets smoothly.
        let before = tab.compute_layout(width, height);
        let count = before.page_count();
        let offset = tab.offset;
        let offset_x = tab.offset_x;
        let anchor_x = anchor.map(|point| point.0).unwrap_or(width * 0.5);
        let anchor_y = anchor.map(|point| point.1).unwrap_or(height * 0.5);
        let anchor_y = anchor_y.clamp(0.0, height);
        let centre_page = before.page_at(offset + height * 0.5);

        let previous_mode = tab.zoom_mode;
        tab.zoom_mode = mode;
        if mode == ZoomMode::Fixed {
            tab.zoom = requested;
        }
        let target_scale = tab.target_scale(width, height);
        tab.zoom = target_scale;
        let after = tab.cached_layout(target_scale, width, height);

        let fit_page_transition =
            mode == ZoomMode::FitPage && previous_mode != ZoomMode::FitPage && count > 0;
        let (page, fx, fy, from_x, from_y, to_x, to_y) = if fit_page_transition {
            let page = centre_page.min(count - 1);
            let old = before.pages[page];
            (
                page,
                0.5,
                0.5,
                old.x + old.width * 0.5 - offset_x,
                old.top + old.height * 0.5 - offset,
                width * 0.5,
                height * 0.5,
            )
        } else if count > 0 {
            let point_y = offset + anchor_y;
            let page = before.page_at(point_y).min(count - 1);
            let old = before.pages[page];
            let fy = if old.height > 0.0 {
                (point_y - old.top) / old.height
            } else {
                0.0
            };
            let fx = if old.width > 0.0 {
                (offset_x + anchor_x - old.x) / old.width
            } else {
                0.5
            };
            (page, fx, fy, anchor_x, anchor_y, anchor_x, anchor_y)
        } else {
            (0, 0.5, 0.5, anchor_x, anchor_y, anchor_x, anchor_y)
        };

        let animate = !reduce_motion
            && duration > 0.0
            && count > 0
            && (target_scale - before.scale).abs() > 1e-5;
        if animate {
            tab.zoom_anim = Some(ZoomAnim {
                from: before.scale,
                to: target_scale,
                scale: before.scale,
                started: Instant::now(),
                duration,
                anchor_page: page,
                anchor_fx: fx,
                anchor_fy: fy,
                from_x,
                from_y,
                to_x,
                to_y,
            });
            tab.content_height = before.total_h;
            tab.view_height = height;
            tab.target = offset;
            tab.target_x = offset_x;
            tab.live_layout = Some(before);
        } else {
            tab.zoom_anim = None;
            let (target, target_x) = zoom_anchor_offsets(&after, page, fx, fy, to_x, to_y, height);
            tab.content_height = after.total_h;
            tab.view_height = height;
            tab.target = target;
            tab.offset = target;
            tab.target_x = target_x;
            tab.offset_x = target_x;
            if count > 0 {
                tab.page = after.page_at(target + height * 0.5);
            }
            tab.live_layout = Some(after);
        }

        self.scrolling = false;
        self.persist_state();
        cx.notify();
    }

    /// Finish any in-flight zoom animation immediately at its target scale and
    /// position. Used before direct scroll/page changes so they never fight
    /// the zoom transition.
    pub(super) fn settle_zoom(&mut self, width: f32, height: f32) {
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        let Some(anim) = tab.zoom_anim.take() else {
            return;
        };
        let layout = tab.target_layout(width, height);
        let (offset, offset_x) = zoom_anchor_offsets(
            &layout,
            anim.anchor_page,
            anim.anchor_fx,
            anim.anchor_fy,
            anim.to_x,
            anim.to_y,
            height,
        );
        tab.offset = offset;
        tab.target = offset;
        tab.offset_x = offset_x;
        tab.target_x = offset_x;
        tab.content_height = layout.total_h;
        tab.view_height = height;
        tab.zoom = layout.scale;
        if layout.page_count() > 0 {
            tab.page = layout.page_at(offset + height * 0.5);
        }
        tab.live_layout = Some(layout);
    }

    fn zoom_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let factor = match event.delta {
            ScrollDelta::Lines(lines) => ZOOM_STEP.powf(lines.y),
            ScrollDelta::Pixels(delta) => (delta.y.as_f32() * WHEEL_ZOOM_SENSITIVITY).exp(),
        };
        if !factor.is_finite() || (factor - 1.0).abs() < 1e-6 {
            return;
        }
        self.zoom_by_factor(factor, event.position, window, cx);
    }

    /// Trackpad pinch-to-zoom: `delta` is the relative scale change since the
    /// previous gesture event (0.1 = zoom in 10%), and `position` the pinch
    /// centre in window coordinates.
    pub(super) fn on_pinch(
        &mut self,
        event: &PinchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.phase == TouchPhase::Ended {
            return;
        }
        let factor = 1.0 + event.delta;
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        self.zoom_by_factor(factor, event.position, window, cx);
        cx.stop_propagation();
    }

    /// Zoom by a relative `factor` around a window-coordinate `position`.
    /// Compounds against the target scale, not the lagging animated frame,
    /// so continuous gestures respond at full speed.
    fn zoom_by_factor(
        &mut self,
        factor: f32,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (width, height) = self.canvas_size(window);
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let current = tab.target_scale(width, height);
        let next = (current * factor).clamp(MIN_SCALE, MAX_SCALE);
        if (next - current).abs() < 0.000_2 {
            return;
        }
        // Pointer position in canvas coordinates: remove the header and the
        // sidebar's width when it is open.
        let rail_w = self.rail_effective_width();
        let pointer_x = (position.x.as_f32() - rail_w).clamp(0.0, width);
        let pointer_y = (position.y.as_f32() - self.chrome_top()).clamp(0.0, height);
        self.set_zoom(
            ZoomMode::Fixed,
            next,
            Some((pointer_x, pointer_y)),
            window,
            cx,
        );
    }

    fn scroll_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        let (width, height) = (self.viewport_w, self.viewport_h);
        self.settle_zoom(width, height);
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return;
        };
        if let Some(layout) = &tab.live_layout {
            tab.target_x = (tab.target_x - dx).clamp(0.0, layout.max_x);
        }
        tab.target = (tab.target - dy).clamp(0.0, tab.max_offset());
        self.start_scrolling(cx);
    }

    pub(super) fn on_wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rail_visible() && self.rail_focus.is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
        if event.modifiers.secondary(cx) {
            self.zoom_wheel(event, window, cx);
            cx.stop_propagation();
            return;
        }
        let (dx, dy) = wheel_pixels(event.delta, event.modifiers.shift);
        self.scroll_tau = if event.delta.precise() {
            TRACKPAD_TAU
        } else {
            WHEEL_TAU
        };
        self.scroll_by(dx, dy, cx);
        cx.stop_propagation();
    }

    pub(super) fn start_scrolling(&mut self, cx: &mut Context<Self>) {
        if !self.scrolling {
            self.last_tick = Some(Instant::now());
        }
        self.scrolling = true;
        cx.notify();
    }

    /// One frame of reader motion: viewport ease, selection auto-scroll and
    /// scrollbar fade. Paced by animation frames.
    pub(super) fn advance_motion(&mut self, window: &mut Window) {
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|tick| (now - tick).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.000_5, MAX_FRAME_SECS);
        self.last_tick = Some(now);

        // Drag positions are window-relative, while scrolling uses canvas edges.
        if self.selecting
            && let Some((x, y)) = self.drag_pointer
        {
            let dx = selection_scroll(x - self.rail_effective_width(), self.viewport_w, dt);
            let dy = selection_scroll(y - self.chrome_top(), self.viewport_h, dt);
            if let Some(tab) = self.tabs.get_mut(self.active) {
                let before = (tab.target_x, tab.target);
                if let Some(layout) = &tab.live_layout {
                    tab.target_x = (tab.target_x + dx).clamp(0.0, layout.max_x);
                }
                tab.target = (tab.target + dy).clamp(0.0, tab.max_offset());
                if before != (tab.target_x, tab.target) {
                    self.scrolling = true;
                }
            }
        }

        let (canvas_w, canvas_h) = self.canvas_size(window);
        let mut animating = self.step_zoom(now, canvas_w, canvas_h);
        if self.scrolling {
            animating |= self.step_scroll(dt);
            if self.selecting {
                self.refresh_drag_focus();
            }
        }
        if self.rail_scrolling {
            animating |= self.step_rail(dt);
        }

        let target = if self.scrolling || self.scrollbar.hovered || self.scrollbar.grab.is_some() {
            1.0
        } else {
            0.0
        };
        let lit = self.scrollbar.lit;
        if (target - lit).abs() > 0.004 {
            if self.reduce_motion {
                self.scrollbar.lit = target;
            } else {
                self.scrollbar.lit = lit + (target - lit) * (1.0 - (-dt / FADE_TAU).exp());
            }
            animating = true;
        } else {
            self.scrollbar.lit = target;
        }

        if self
            .tabs
            .get(self.active)
            .is_some_and(|tab| tab.zoom_deadline.is_some())
        {
            animating = true;
        }

        if let Some(anim) = self.rail_anim {
            if anim.started.elapsed().as_secs_f32() >= anim.dur {
                self.rail_anim = None;
            } else {
                animating = true;
            }
        }

        // Keep the frame loop alive while entrance fades or the theme
        // cross-fade are still running.
        if self.theme_anim.is_some()
            || fade_active(self.zoom_menu_since, MENU_FADE_SECS)
            || fade_active(self.highlight_menu_since, MENU_FADE_SECS)
            || fade_active(self.overflow_since, MENU_FADE_SECS)
            || fade_active(self.settings_since, DIALOG_FADE_SECS)
            || fade_active(self.link_since, DIALOG_FADE_SECS)
            || fade_active(self.tab_fade_since, TAB_FADE_SECS)
        {
            animating = true;
        }

        if animating {
            window.request_animation_frame();
        } else {
            self.last_tick = None;
        }
    }

    /// Advance the active zoom transition one frame at `now`. Returns whether
    /// another frame is needed.
    fn step_zoom(&mut self, now: Instant, width: f32, height: f32) -> bool {
        let active = self.active;
        let snap = self.reduce_motion;
        let finished = {
            let Some(tab) = self.tabs.get_mut(active) else {
                return false;
            };
            let Some(anim) = tab.zoom_anim.as_mut() else {
                return false;
            };
            let t = if anim.duration <= 0.0 {
                1.0
            } else {
                ((now - anim.started).as_secs_f32() / anim.duration).clamp(0.0, 1.0)
            };
            let done = snap || t >= 1.0;
            let eased = if done { 1.0 } else { ease_out_cubic(t) };
            anim.apply_eased(eased);
            let scale = anim.scale;
            let page = anim.anchor_page;
            let fx = anim.anchor_fx;
            let fy = anim.anchor_fy;
            let anchor_x = anim.from_x + (anim.to_x - anim.from_x) * eased;
            let anchor_y = anim.from_y + (anim.to_y - anim.from_y) * eased;

            let layout = tab.cached_layout(scale, width, height);
            let (offset, offset_x) =
                zoom_anchor_offsets(&layout, page, fx, fy, anchor_x, anchor_y, height);
            tab.offset = offset;
            tab.target = offset;
            tab.offset_x = offset_x;
            tab.target_x = offset_x;
            tab.content_height = layout.total_h;
            tab.view_height = height;
            if layout.page_count() > 0 {
                tab.page = layout.page_at(offset + height * 0.5);
            }
            tab.live_layout = Some(layout);
            if done {
                tab.zoom_anim = None;
                tab.zoom = tab.target_scale(width, height);
            }
            done
        };
        if finished {
            self.persist_state();
        }
        !finished
    }

    fn step_scroll(&mut self, dt: f32) -> bool {
        let active = self.active;
        let snap = self.reduce_motion;
        let settled = {
            let Some(tab) = self.tabs.get_mut(active) else {
                self.scrolling = false;
                return false;
            };
            let remaining = tab.target - tab.offset;
            let remaining_x = tab.target_x - tab.offset_x;
            if remaining.abs().max(remaining_x.abs()) < MIN_STEP || snap {
                tab.offset_x = tab.target_x;
                tab.offset = tab.target;
                true
            } else {
                let ease = 1.0 - (-dt / self.scroll_tau).exp();
                tab.offset += remaining * ease;
                tab.offset_x += remaining_x * ease;
                false
            }
        };
        if settled {
            self.scrolling = false;
            self.persist_state();
        }
        !settled
    }

    fn step_rail(&mut self, dt: f32) -> bool {
        let remaining = self.rail_target - self.rail_offset;
        if remaining.abs() < MIN_STEP || self.reduce_motion {
            self.rail_offset = self.rail_target;
            self.rail_scrolling = false;
            return false;
        }
        self.rail_offset += remaining * (1.0 - (-dt / self.scroll_tau).exp());
        true
    }

    pub(super) fn next_page(&mut self, _: &NextPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.page + 1 < tab.doc.page_count() {
            self.scroll_to_page(tab.page + 1, window, cx);
            cx.notify();
        }
    }

    pub(super) fn prev_page(&mut self, _: &PrevPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.page > 0 {
            self.scroll_to_page(tab.page - 1, window, cx);
            cx.notify();
        }
    }

    pub(super) fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        let scale = self.current_scale(window) * ZOOM_STEP;
        self.set_zoom(ZoomMode::Fixed, scale, None, window, cx);
    }

    pub(super) fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        let scale = self.current_scale(window) / ZOOM_STEP;
        self.set_zoom(ZoomMode::Fixed, scale, None, window, cx);
    }

    pub(super) fn reset_zoom(
        &mut self,
        _: &ResetZoom,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_zoom(ZoomMode::FitWidth, 1.0, None, window, cx);
    }

    pub(super) fn open_document(
        &mut self,
        _: &OpenDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_file(window, cx);
    }

    pub(super) fn close_tab_action(
        &mut self,
        _: &CloseTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_tab(self.active, cx);
        if self.tabs.is_empty() {
            window.focus(&self.focus_handle, cx);
        }
    }

    pub(super) fn next_tab_action(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(1, cx);
    }

    pub(super) fn prev_tab_action(&mut self, _: &PrevTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(-1, cx);
    }

    fn schedule_key(&self, active: usize, layout: &PageLayout, dpr_now: u16) -> ScheduleKey {
        let tab = &self.tabs[active];
        ScheduleKey {
            tab_id: tab.id,
            scale_bits: layout.scale.to_bits(),
            viewport_w_bits: layout.viewport_w.to_bits(),
            viewport_h_bits: layout.viewport_h.to_bits(),
            offset_bits: tab.offset.to_bits(),
            offset_x_bits: tab.offset_x.to_bits(),
            dpr_milli: dpr_now,
            mode: tab.mode,
            animating_zoom: tab.zoom_anim.is_some(),
            rail_pages: self.rail_visible() && self.sidebar_tab == SidebarTab::Pages,
            rail_offset_bits: self.rail_offset.to_bits(),
            rail_view_bits: self.rail_view.to_bits(),
            tile_scale_bits: tab.tile_scale.to_bits(),
            tile_dpr: tab.tile_dpr,
        }
    }

    /// Build the wanted set for the active tab (visible tiles, one-tile margin,
    /// neighbour pages, then visible thumbnails) and queue missing work.
    fn schedule_tiles(&mut self, active: usize, layout: &PageLayout, dpr: f32) {
        let dpr_now = dpr_milli(dpr);
        let key = self.schedule_key(active, layout, dpr_now);
        let pending_deadline = self.tabs[active].zoom_deadline.is_some();
        if !pending_deadline && self.schedule_key == Some(key) {
            return;
        }
        let mode = self.tabs[active].mode;
        let rail_pages = self.rail_visible() && self.sidebar_tab == SidebarTab::Pages;
        let rail_offset = self.rail_offset;
        let rail_view = if self.rail_view > 0.0 {
            self.rail_view
        } else {
            layout.viewport_h
        };
        let mut wanted = HashSet::new();
        let mut requests: Vec<(u8, RenderKind, ReadingMode)> = Vec::new();

        let tab = &mut self.tabs[active];
        let target_scale = layout.scale;
        let target_out = out_scale_micros(target_scale * (f32::from(dpr_now) / 1000.0));
        if tab.tile_dpr == 0 {
            tab.tile_scale = target_scale;
            tab.tile_dpr = dpr_now;
            tab.zoom_deadline = None;
        } else if tab.tile_dpr != dpr_now {
            // DPR changed (window moved to another display): rasterize at the
            // new device-pixel scale right away.
            tab.tile_dpr = dpr_now;
            tab.tile_scale = target_scale;
            tab.zoom_deadline = None;
            tab.invalidate_queue();
        } else if tab.tile_scale <= 0.0 {
            tab.tile_scale = target_scale;
            tab.zoom_deadline = None;
        } else {
            let current_out = out_scale_micros(tab.tile_scale * (f32::from(tab.tile_dpr) / 1000.0));
            if tab.zoom_anim.is_some() {
                // Keep the old raster for the whole transition; the debounce
                // starts once the visual scale has settled.
                tab.zoom_deadline = None;
            } else if current_out == target_out {
                tab.zoom_deadline = None;
            } else {
                let now = Instant::now();
                match tab.zoom_deadline {
                    None => tab.zoom_deadline = Some(now + ZOOM_DEBOUNCE),
                    Some(deadline) if now >= deadline => {
                        tab.tile_scale = target_scale;
                        tab.zoom_deadline = None;
                        tab.invalidate_queue();
                    }
                    Some(_) => {}
                }
            }
        }

        let out_micros = out_scale_micros(tab.tile_scale * (f32::from(tab.tile_dpr) / 1000.0));
        let out_scale = out_scale_from_micros(out_micros);
        let vp_w = layout.viewport_w;
        let vp_h = layout.viewport_h;
        let tile_css = (TILE_SIZE as f32 / out_scale) * layout.scale;
        let margin = tile_css;
        let view_x0 = tab.offset_x;
        let view_x1 = tab.offset_x + vp_w;
        let view_y0 = tab.offset;
        let view_y1 = tab.offset + vp_h;
        let exp_x0 = view_x0 - margin;
        let exp_x1 = view_x1 + margin;
        let exp_y0 = view_y0 - margin;
        let exp_y1 = view_y1 + margin;
        let count = layout.page_count();
        let vis = layout.visible_range(view_y0, vp_h);
        let exp = layout.pages_in_y(exp_y0, exp_y1);
        let start = exp.start.saturating_sub(1).min(vis.start);
        let end = exp.end.max((vis.end + 1).min(count)).min(count).max(start);

        for page_index in start..end {
            let Some(page) = layout.page_rect(page_index) else {
                continue;
            };
            let in_visible_pages = page_index >= vis.start && page_index < vis.end;
            let in_expanded = page_index >= exp.start && page_index < exp.end;
            let (bx0, bx1, by0, by1) = if in_expanded {
                (exp_x0, exp_x1, exp_y0, exp_y1)
            } else {
                (exp_x0, exp_x1, exp_y0 - margin, exp_y1 + margin)
            };
            let rx0 = bx0.max(page.x);
            let rx1 = bx1.min(page.x + page.width);
            let ry0 = by0.max(page.top);
            let ry1 = by1.min(page.top + page.height);
            if rx1 <= rx0 || ry1 <= ry0 || tile_css <= 0.0 {
                continue;
            }
            let (cols, rows) = tab.doc.tile_grid(page_index, out_scale);
            let cols_i = i64::from(cols);
            let rows_i = i64::from(rows);
            if cols_i <= 0 || rows_i <= 0 {
                continue;
            }
            let tx0 = (((rx0 - page.x) / tile_css).floor() as i64).clamp(0, cols_i - 1) as u16;
            let tx1 = ((((rx1 - page.x) / tile_css).ceil() as i64) - 1).clamp(0, cols_i - 1) as u16;
            let ty0 = (((ry0 - page.top) / tile_css).floor() as i64).clamp(0, rows_i - 1) as u16;
            let ty1 =
                ((((ry1 - page.top) / tile_css).ceil() as i64) - 1).clamp(0, rows_i - 1) as u16;
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let tile_x0 = page.x + f32::from(tx) * tile_css;
                    let tile_y0 = page.top + f32::from(ty) * tile_css;
                    let tile_x1 = (tile_x0 + tile_css).min(page.x + page.width);
                    let tile_y1 = (tile_y0 + tile_css).min(page.top + page.height);
                    let intersects_view = tile_x1 > view_x0
                        && tile_x0 < view_x1
                        && tile_y1 > view_y0
                        && tile_y0 < view_y1;
                    let priority = if in_visible_pages {
                        if intersects_view { 0 } else { 1 }
                    } else if in_expanded {
                        1
                    } else {
                        2
                    };
                    let key = TileKey {
                        page: page_index as u32,
                        out_scale_micros: out_micros,
                        tile: (tx, ty),
                    };
                    let kind = RenderKind::Tile(key);
                    let identity = (kind, mode);
                    wanted.insert(identity);
                    if tab.has_image(kind, mode)
                        || tab.in_flight.contains(&identity)
                        || tab.failed.contains(&identity)
                    {
                        continue;
                    }
                    requests.push((priority, kind, mode));
                }
            }
        }

        if rail_pages {
            let rl = tab.rail.clone();
            if !rl.tops.is_empty() {
                let view_top = rail_offset;
                let view_bottom = rail_offset + rail_view;
                let first = rl
                    .tops
                    .partition_point(|&top| top < view_top)
                    .saturating_sub(1);
                let last =
                    (rl.tops.partition_point(|&top| top <= view_bottom) + 1).min(rl.tops.len());
                let width_px = (THUMB_W * dpr.max(1.0))
                    .round()
                    .clamp(16.0, f32::from(u16::MAX)) as u16;
                for page_index in first..last {
                    let kind = RenderKind::Thumb(ThumbKey {
                        page: page_index as u32,
                        width_px,
                    });
                    let identity = (kind, mode);
                    wanted.insert(identity);
                    if tab.has_image(kind, mode)
                        || tab.in_flight.contains(&identity)
                        || tab.failed.contains(&identity)
                    {
                        continue;
                    }
                    requests.push((3, kind, mode));
                }
            }
        }

        requests.sort_by_key(|(priority, _, _)| *priority);
        tab.apply_wanted(wanted, requests);
        self.schedule_key = Some(self.schedule_key(active, layout, dpr_now));
    }

    fn scrollbar_hover(&mut self, hovered: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.scrollbar.hovered != *hovered {
            self.scrollbar.hovered = *hovered;
            cx.notify();
        }
    }

    fn scrollbar_pointer(&self, axis: ScrollAxis, position: Point<Pixels>) -> f32 {
        match axis {
            ScrollAxis::Horizontal => position.x.as_f32() - self.rail_effective_width(),
            ScrollAxis::Vertical => position.y.as_f32() - self.chrome_top(),
        }
    }

    fn scrollbar_press(
        &mut self,
        axis: ScrollAxis,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.settle_zoom(self.viewport_w, self.viewport_h);
        let Some(metrics) = self.tabs.get(self.active).and_then(|tab| axis.metrics(tab)) else {
            return;
        };
        let pointer = self.scrollbar_pointer(axis, event.position);
        let inside = pointer - metrics.thumb_start;
        let grab = if (0.0..=metrics.thumb_len).contains(&inside) {
            inside
        } else {
            metrics.thumb_len * 0.5
        };
        self.scrollbar.grab = Some((axis, grab));
        self.move_scrollbar(axis, metrics.offset(pointer, grab), cx);
    }

    fn move_scrollbar(&mut self, axis: ScrollAxis, offset: f32, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[self.active];
        match axis {
            ScrollAxis::Horizontal => tab.offset_x = offset,
            ScrollAxis::Vertical => tab.offset = offset,
        }
        tab.target = tab.offset;
        tab.target_x = tab.offset_x;
        self.scrolling = false;
        cx.notify();
    }

    pub(super) fn scrollbar_drag(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((axis, grab)) = self.scrollbar.grab else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.scrollbar.grab = None;
            cx.notify();
            return;
        }
        self.settle_zoom(self.viewport_w, self.viewport_h);
        let Some(metrics) = self.tabs.get(self.active).and_then(|tab| axis.metrics(tab)) else {
            return;
        };
        let pointer = self.scrollbar_pointer(axis, event.position);
        self.move_scrollbar(axis, metrics.offset(pointer, grab), cx);
    }

    fn scrollbar(&self, axis: ScrollAxis, theme: Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.get(self.active)?;
        let metrics = axis.metrics(tab)?;
        let lit = self.scrollbar.lit;
        let width = SCROLLBAR_THUMB_W + (SCROLLBAR_THUMB_W_ACTIVE - SCROLLBAR_THUMB_W) * lit;
        let opacity = SCROLLBAR_REST_OPACITY + (1.0 - SCROLLBAR_REST_OPACITY) * lit;
        let inset = px((SCROLLBAR_HIT_W - width) * 0.5);
        let start = px(metrics.thumb_start);
        let len = px(metrics.thumb_len);
        let track = div().absolute().bottom_0();
        let thumb = div()
            .absolute()
            .rounded_full()
            .bg(theme.muted)
            .opacity(opacity);
        let (track, thumb) = match axis {
            ScrollAxis::Vertical => (
                track
                    .id("scrollbar")
                    .top_0()
                    .right_0()
                    .w(px(SCROLLBAR_HIT_W)),
                thumb.top(start).left(inset).w(px(width)).h(len),
            ),
            ScrollAxis::Horizontal => (
                track
                    .id("horizontal-scrollbar")
                    .left_0()
                    .right(px(if tab.max_offset() > 1.0 {
                        SCROLLBAR_HIT_W
                    } else {
                        0.0
                    }))
                    .h(px(SCROLLBAR_HIT_W)),
                thumb.left(start).top(inset).h(px(width)).w(len),
            ),
        };
        Some(
            track
                .on_hover(cx.listener(Self::scrollbar_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event, _, cx| {
                        this.scrollbar_press(axis, event, cx);
                    }),
                )
                .child(thumb)
                .into_any_element(),
        )
    }

    pub(super) fn canvas(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (width, height) = self.canvas_size(window);
        self.viewport_w = width;
        self.viewport_h = height;

        if self.tabs.is_empty() {
            return div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .child(self.empty_state(theme, cx))
                .into_any_element();
        }

        let active = self.active;
        let dpr = window.scale_factor();
        let layout = {
            let tab = &mut self.tabs[active];
            let animating_zoom = tab.zoom_anim.is_some();
            let layout = tab.compute_layout(width, height);
            if let Some(index) = tab.pending_restore.take() {
                let index = index.min(layout.page_count().saturating_sub(1));
                if let Some(page) = layout.page_rect(index) {
                    let max = (layout.total_h - height).max(0.0);
                    let target = if tab.zoom_mode == ZoomMode::FitPage {
                        page.top - (height - page.height) * 0.5
                    } else {
                        page.top
                    };
                    tab.page = index;
                    tab.offset = target.clamp(0.0, max);
                    tab.target = tab.offset;
                    tab.offset_x = 0.0;
                    tab.target_x = 0.0;
                }
            } else if let Some(old) = tab.live_layout.take() {
                let viewport_changed =
                    (old.viewport_w - width).abs() > 0.01 || (old.viewport_h - height).abs() > 0.01;
                let scale_changed = (old.scale - layout.scale).abs() > 1e-4;
                let changed = viewport_changed || (scale_changed && !animating_zoom);
                if changed {
                    let old_centre = tab.offset + old.viewport_h * 0.5;
                    let page = old.page_at(old_centre);
                    let old_page = old.page_rect(page).or_else(|| old.pages.last().copied());
                    let new_page = layout
                        .page_rect(page)
                        .or_else(|| layout.pages.last().copied());
                    if let (Some(op), Some(np)) = (old_page, new_page) {
                        let fy = (old_centre - op.top) / op.height.max(1.0);
                        tab.offset = np.top + fy * np.height - height * 0.5;
                        tab.target = tab.offset;
                        tab.offset_x = resized_column(&old, &layout, page, tab.offset_x);
                        tab.target_x = tab.offset_x;
                    }
                }
            }
            let max = (layout.total_h - height).max(0.0);
            tab.target = tab.target.clamp(0.0, max);
            tab.offset = tab.offset.clamp(0.0, max);
            tab.target_x = tab.target_x.clamp(0.0, layout.max_x);
            tab.offset_x = tab.offset_x.clamp(0.0, layout.max_x);
            tab.view_height = height;
            tab.content_height = layout.total_h;
            tab.zoom = tab.target_scale(width, height);
            tab.live_layout = Some(layout.clone());
            if layout.page_count() > 0 {
                tab.page = layout.page_at(tab.offset + height * 0.5);
            }
            layout
        };

        self.schedule_tiles(active, &layout, dpr);
        // Keep frames coming while a zoom transition runs or the raster
        // debounce waits to settle.
        if self.tabs[active].zoom_anim.is_some() || self.tabs[active].zoom_deadline.is_some() {
            window.request_animation_frame();
        }

        let visible = layout.visible_range(self.tabs[active].offset, height);
        if !visible.is_empty() {
            self.request_texts(visible.start, visible.end - 1, cx);
        }

        // Snapshot the small amount of per-page data needed while the tab's
        // image cache is touched mutably for LRU bookkeeping.
        let tab_id = self.tabs[active].id;
        let mode = self.tabs[active].mode;
        let selection = self.tabs[active].selection;
        let offset = self.tabs[active].offset;
        let offset_x = self.tabs[active].offset_x;
        let tile_out_micros = out_scale_micros(
            self.tabs[active].tile_scale * (f32::from(self.tabs[active].tile_dpr) / 1000.0),
        );
        let doc = self.tabs[active].doc.clone();
        let search_here = self.search.open
            && self.search.tab_id == tab_id
            && !self.search.query.is_empty()
            && self.search_config_matches();
        let current_hit = self.search.current;
        // Hits are sorted by page, so only the visible slice is scanned and
        // bucketed by its page offset instead of hashing every hit each frame.
        let visible_len = visible.len();
        let mut hits_by_page: Vec<Vec<(usize, SearchHit)>> = if search_here {
            vec![Vec::new(); visible_len]
        } else {
            Vec::new()
        };
        if search_here {
            let hits = &self.search.hits;
            let start = hits.partition_point(|hit| hit.page < visible.start);
            let end = hits.partition_point(|hit| hit.page < visible.end);
            for (hit_index, hit) in hits[start..end].iter().enumerate() {
                hits_by_page[hit.page - visible.start].push((start + hit_index, *hit));
            }
        }
        let texts: Vec<Option<Arc<PageText>>> = visible
            .clone()
            .map(|index| self.tabs[active].texts.get(&index).cloned())
            .collect();
        // Highlights for the active document, bucketed by 0-based page, so
        // the page loop only touches the visible ones.
        let highlights_by_page: HashMap<usize, Vec<(u32, u32, HighlightColor)>> = {
            let path = self.tabs[active].path_display.as_str();
            let mut map: HashMap<usize, Vec<(u32, u32, HighlightColor)>> = HashMap::new();
            for highlight in &self.highlights {
                if highlight.path == path {
                    map.entry(highlight.page.saturating_sub(1))
                        .or_default()
                        .push((highlight.start, highlight.end, highlight.color));
                }
            }
            map
        };
        let highlight_rev = self.highlight_rev;

        let out_scale = out_scale_from_micros(tile_out_micros);
        let tile_step_css = if out_scale > 0.0 {
            (TILE_SIZE as f32 / out_scale) * layout.scale
        } else {
            768.0
        };
        let draw_x0 = offset_x - tile_step_css;
        let draw_x1 = offset_x + layout.viewport_w + tile_step_css;
        let draw_y0 = offset - tile_step_css;
        let draw_y1 = offset + height + tile_step_css;

        // Pages fade in on document/tab switch; tile placeholders pulse
        // gently while their raster is still being produced.
        let page_fade = fade_in(self.tab_fade_since, TAB_FADE_SECS, self.reduce_motion);
        let skeleton_pulse = if self.reduce_motion {
            1.0
        } else {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f32())
                .unwrap_or(0.0);
            0.72 + 0.28 * (secs * 5.0).sin()
        };
        let mut any_missing = false;
        let mut pages: Vec<AnyElement> = Vec::with_capacity(visible_len);
        let mut fallback_scales: Option<HashMap<usize, u32>> = None;
        for (page_slot, index) in visible.clone().enumerate() {
            let Some(page) = layout.page_rect(index) else {
                continue;
            };
            let card_left = page.x - offset_x;
            let card_top = page.top - offset;

            let text = texts.get(page_slot).and_then(|text| text.as_deref());
            // Highlight line rects for this page, grouped by mark colour so
            // each tile gets one ink-preserving mask per colour it contains.
            let highlight_rects: Vec<(HighlightColor, Vec<[f32; 4]>)> =
                match (text, highlights_by_page.get(&index)) {
                    (Some(text), Some(ranges)) => {
                        let mut groups: Vec<(HighlightColor, Vec<[f32; 4]>)> = Vec::new();
                        for &(start, end, color) in ranges {
                            let rects = text.range_rects(start, end);
                            if rects.is_empty() {
                                continue;
                            }
                            if let Some((_, existing)) =
                                groups.iter_mut().find(|(candidate, _)| *candidate == color)
                            {
                                existing.extend(rects);
                            } else {
                                groups.push((color, rects));
                            }
                        }
                        groups
                    }
                    _ => Vec::new(),
                };

            let (cols, rows) = doc.tile_grid(index, out_scale);
            let rx0 = draw_x0.max(page.x);
            let rx1 = draw_x1.min(page.x + page.width);
            let ry0 = draw_y0.max(page.top);
            let ry1 = draw_y1.min(page.top + page.height);
            let mut exact_elements: Vec<AnyElement> = Vec::new();
            let mut missing: Vec<TileKey> = Vec::new();
            if rx1 > rx0 && ry1 > ry0 && tile_step_css > 0.0 && cols > 0 && rows > 0 {
                let cols_i = i64::from(cols);
                let rows_i = i64::from(rows);
                let tx0 =
                    (((rx0 - page.x) / tile_step_css).floor() as i64).clamp(0, cols_i - 1) as u16;
                let tx1 = ((((rx1 - page.x) / tile_step_css).ceil() as i64) - 1)
                    .clamp(0, cols_i - 1) as u16;
                let ty0 =
                    (((ry0 - page.top) / tile_step_css).floor() as i64).clamp(0, rows_i - 1) as u16;
                let ty1 = ((((ry1 - page.top) / tile_step_css).ceil() as i64) - 1)
                    .clamp(0, rows_i - 1) as u16;
                for ty in ty0..=ty1 {
                    for tx in tx0..=tx1 {
                        let key = TileKey {
                            page: index as u32,
                            out_scale_micros: tile_out_micros,
                            tile: (tx, ty),
                        };
                        let kind = RenderKind::Tile(key);
                        let exact = self.tabs[active].touch_image(kind, mode);
                        match exact {
                            Some(image) => {
                                let Some((left, top, tile_w, tile_h)) =
                                    tile_geometry(&doc, index, &layout, key, dpr)
                                else {
                                    continue;
                                };
                                exact_elements.extend(tile_layers(
                                    &mut self.tabs[active],
                                    key,
                                    image,
                                    TileRect {
                                        left,
                                        top,
                                        width: tile_w,
                                        height: tile_h,
                                    },
                                    mode,
                                    highlight_rev,
                                    &highlight_rects,
                                ));
                            }
                            None => missing.push(key),
                        }
                    }
                }
            }
            let mut tile_elements: Vec<AnyElement> = Vec::new();
            if !missing.is_empty() {
                any_missing = true;
                // Placeholder for any tile still rendering; the previous
                // scale's raster (when cached) is layered over it so the page
                // stays whole instead of flashing the card background.
                for key in &missing {
                    if let Some((left, top, tile_w, tile_h)) =
                        tile_geometry(&doc, index, &layout, *key, dpr)
                    {
                        tile_elements.push(
                            div()
                                .absolute()
                                .left(px(left))
                                .top(px(top))
                                .w(px(tile_w + 1.0))
                                .h(px(tile_h + 1.0))
                                .opacity(skeleton_pulse)
                                .bg(theme.skeleton)
                                .into_any_element(),
                        );
                    }
                }
                let fallback = fallback_scales
                    .get_or_insert_with(|| {
                        self.tabs[active].fallback_tile_scales(tile_out_micros, mode)
                    })
                    .get(&index)
                    .copied();
                if let Some(fb_micros) = fallback {
                    let fb_out = out_scale_from_micros(fb_micros);
                    let fb_step = if fb_out > 0.0 {
                        (TILE_SIZE as f32 / fb_out) * layout.scale
                    } else {
                        0.0
                    };
                    let (fb_cols, fb_rows) = doc.tile_grid(index, fb_out);
                    let fb_draw_x0 = offset_x - fb_step;
                    let fb_draw_x1 = offset_x + layout.viewport_w + fb_step;
                    let fb_draw_y0 = offset - fb_step;
                    let fb_draw_y1 = offset + height + fb_step;
                    let frx0 = fb_draw_x0.max(page.x);
                    let frx1 = fb_draw_x1.min(page.x + page.width);
                    let fry0 = fb_draw_y0.max(page.top);
                    let fry1 = fb_draw_y1.min(page.top + page.height);
                    if fb_step > 0.0 && fb_cols > 0 && fb_rows > 0 && frx1 > frx0 && fry1 > fry0 {
                        let cols_i = i64::from(fb_cols);
                        let rows_i = i64::from(fb_rows);
                        let tx0 = (((frx0 - page.x) / fb_step).floor() as i64).clamp(0, cols_i - 1)
                            as u16;
                        let tx1 = ((((frx1 - page.x) / fb_step).ceil() as i64) - 1)
                            .clamp(0, cols_i - 1) as u16;
                        let ty0 = (((fry0 - page.top) / fb_step).floor() as i64)
                            .clamp(0, rows_i - 1) as u16;
                        let ty1 = ((((fry1 - page.top) / fb_step).ceil() as i64) - 1)
                            .clamp(0, rows_i - 1) as u16;
                        for ty in ty0..=ty1 {
                            for tx in tx0..=tx1 {
                                let key = TileKey {
                                    page: index as u32,
                                    out_scale_micros: fb_micros,
                                    tile: (tx, ty),
                                };
                                let kind = RenderKind::Tile(key);
                                let Some(image) = self.tabs[active].touch_image(kind, mode) else {
                                    continue;
                                };
                                let Some((left, top, tile_w, tile_h)) =
                                    tile_geometry(&doc, index, &layout, key, dpr)
                                else {
                                    continue;
                                };
                                tile_elements.extend(tile_layers(
                                    &mut self.tabs[active],
                                    key,
                                    image,
                                    TileRect {
                                        left,
                                        top,
                                        width: tile_w,
                                        height: tile_h,
                                    },
                                    mode,
                                    highlight_rev,
                                    &highlight_rects,
                                ));
                            }
                        }
                    }
                }
                tile_elements.extend(exact_elements);
            } else {
                tile_elements = exact_elements;
            }

            let mut overlay: Vec<AnyElement> = Vec::new();
            if let Some(text) = text
                && let Some(hits) = hits_by_page.get(page_slot)
            {
                for (hit_index, hit) in hits {
                    let is_current = current_hit == Some(*hit_index);
                    let color = if is_current {
                        theme.search_hit_current
                    } else {
                        theme.search_hit
                    };
                    let border = is_current.then_some(theme.search_accent);
                    for rect in text.range_rects(hit.start, hit.end) {
                        if let Some(quad) = rect_quad(rect, layout.scale, color, border, 1.5) {
                            overlay.push(quad);
                        }
                    }
                }
            }
            if let Some(selection) = selection
                && let Some(text) = text
                && let Some((start, end)) =
                    selection_range_on_page(selection, index, text.cells.len())
            {
                for rect in text.range_rects(start, end) {
                    if let Some(quad) = rect_quad(rect, layout.scale, theme.selection, None, 0.0) {
                        overlay.push(quad);
                    }
                }
            }
            if let Some((link_page, link_index)) = self.hover_link
                && link_page == index
                && let Some(link) = doc.links(index).get(link_index)
                && let Some(quad) = rect_quad(
                    link.rect,
                    layout.scale,
                    theme.accent_soft,
                    Some(theme.accent),
                    1.0,
                )
            {
                overlay.push(quad);
            }

            pages.push(
                div()
                    .absolute()
                    .left(px(card_left))
                    .top(px(card_top))
                    .w(px(page.width))
                    .h(px(page.height))
                    .rounded(px(theme::RADIUS_PAGE))
                    .overflow_hidden()
                    .bg(theme.paper)
                    .border_1()
                    .border_color(theme.page_border)
                    .shadow_lg()
                    .children(tile_elements)
                    .children(overlay)
                    .into_any_element(),
            );
        }

        if any_missing {
            // Keep frames coming so the skeleton pulse animates.
            window.request_animation_frame();
        }

        let indicators = [ScrollAxis::Vertical, ScrollAxis::Horizontal]
            .into_iter()
            .filter(|_| !self.fullscreen && !self.focus_mode)
            .filter_map(|axis| self.scrollbar(axis, theme, cx));

        div()
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_hidden()
            .bg(theme.canvas)
            .child(
                div()
                    .id("page-canvas")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_hidden()
                    .opacity(page_fade)
                    .cursor(self.hover_cursor)
                    .on_scroll(cx.listener(Self::on_wheel))
                    .on_pinch(cx.listener(Self::on_pinch))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_canvas_mouse_down))
                    .children(pages),
            )
            .children(indicators)
            .into_any_element()
    }
}

/// Convert a page-space rect (display points) into an absolutely positioned
/// overlay quad on the page card.
fn rect_quad(
    rect: [f32; 4],
    scale: f32,
    color: Rgba,
    border: Option<Rgba>,
    border_width: f32,
) -> Option<AnyElement> {
    let left = rect[0] * scale;
    let top = rect[1] * scale;
    let width = (rect[2] - rect[0]) * scale;
    let height = (rect[3] - rect[1]) * scale;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let mut el = div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .rounded(px(1.5))
        .bg(color);
    if let Some(border) = border {
        el = el.border_1().border_color(border);
        let _ = border_width;
    }
    Some(el.into_any_element())
}

fn tile_image_element(
    image: Arc<RenderImage>,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
) -> AnyElement {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .child(img(image).w(px(width)).h(px(height)))
        .into_any_element()
}

/// Placement of one tile inside its page card, in page-card CSS pixels.
struct TileRect {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

/// One rendered tile followed by its ink-preserving highlighter masks (one
/// per mark colour present on the tile), all at the same page-card geometry.
fn tile_layers(
    tab: &mut Tab,
    key: TileKey,
    image: Arc<RenderImage>,
    rect: TileRect,
    mode: ReadingMode,
    revision: u64,
    highlight_rects: &[(HighlightColor, Vec<[f32; 4]>)],
) -> Vec<AnyElement> {
    let TileRect {
        left,
        top,
        width,
        height,
    } = rect;
    let mut out = Vec::new();
    let size = image.size(0);
    let src_w = size.width.0.max(0) as u32;
    let src_h = size.height.0.max(0) as u32;
    out.push(tile_image_element(image.clone(), left, top, width, height));
    if highlight_rects.is_empty() || src_w == 0 || src_h == 0 {
        return out;
    }
    let out_scale = key.out_scale();
    if out_scale <= 0.0 {
        return out;
    }
    let origin_x = f32::from(key.tile.0) * TILE_SIZE as f32;
    let origin_y = f32::from(key.tile.1) * TILE_SIZE as f32;
    let sw = src_w as f32;
    let sh = src_h as f32;
    let sx = width / sw;
    let sy = height / sh;
    for (color, page_rects) in highlight_rects {
        let mut local: Vec<[u32; 4]> = Vec::with_capacity(page_rects.len());
        for rect in page_rects {
            let x0 = (rect[0] * out_scale - origin_x).floor().clamp(0.0, sw) as u32;
            let x1 = (rect[2] * out_scale - origin_x).ceil().clamp(0.0, sw) as u32;
            let y0 = (rect[1] * out_scale - origin_y).floor().clamp(0.0, sh) as u32;
            let y1 = (rect[3] * out_scale - origin_y).ceil().clamp(0.0, sh) as u32;
            if x1 > x0 && y1 > y0 {
                local.push([x0, y0, x1, y1]);
            }
        }
        if local.is_empty() {
            continue;
        }
        if let Some(mask) = tab.highlight_mask(key, mode, *color, revision, &local) {
            let ml = left + mask.x as f32 * sx;
            let mt = top + mask.y as f32 * sy;
            let mw = mask.width as f32 * sx;
            let mh = mask.height as f32 * sy;
            out.push(tile_image_element(mask.image, ml, mt, mw, mh));
        }
    }
    out
}

/// Position and size of a tile inside its page card, in page-card CSS pixels.
fn tile_geometry(
    doc: &Document,
    page_index: usize,
    layout: &PageLayout,
    key: TileKey,
    dpr: f32,
) -> Option<(f32, f32, f32, f32)> {
    let (pw, ph) = doc.page_size(page_index)?;
    let out_scale = key.out_scale();
    if out_scale <= 0.0 {
        return None;
    }
    let full_w = (pw * out_scale).ceil().max(1.0) as u32;
    let full_h = (ph * out_scale).ceil().max(1.0) as u32;
    let x0 = u32::from(key.tile.0) * TILE_SIZE;
    let y0 = u32::from(key.tile.1) * TILE_SIZE;
    let width_px = full_w.saturating_sub(x0).min(TILE_SIZE);
    let height_px = full_h.saturating_sub(y0).min(TILE_SIZE);
    if width_px == 0 || height_px == 0 {
        return None;
    }
    let left = (x0 as f32 / out_scale) * layout.scale;
    let top = (y0 as f32 / out_scale) * layout.scale;
    let mut width = (width_px as f32 / out_scale) * layout.scale;
    let mut height = (height_px as f32 / out_scale) * layout.scale;
    // A cached raster drawn at a different (animated/fallback) scale is
    // resampled anyway; overlap neighbours by a CSS pixel so fractional
    // rounding cannot leave hairline seams of the page background. Exact
    // tiles keep their native size so settled pages stay crisp.
    if (out_scale - layout.scale * dpr).abs() > 1e-3 {
        width += 1.0;
        height += 1.0;
    }
    Some((left, top, width, height))
}

#[cfg(test)]
mod scroll_tests {
    use super::{
        AUTO_SCROLL_SPEED, PageLayout, SCROLLBAR_HIT_W, ScrollMetrics, WHEEL_LINE, resized_column,
        selection_scroll, wheel_pixels,
    };
    use gpui::{Point, ScrollDelta, px};

    #[test]
    fn selection_scroll_uses_both_canvas_edges_and_caps_speed() {
        assert_eq!(selection_scroll(200.0, 400.0, 1.0), 0.0);
        assert_eq!(selection_scroll(0.0, 400.0, 1.0), -AUTO_SCROLL_SPEED);
        assert_eq!(selection_scroll(400.0, 400.0, 1.0), AUTO_SCROLL_SPEED);
        assert_eq!(selection_scroll(900.0, 400.0, 1.0), 1.5 * AUTO_SCROLL_SPEED);
        assert_eq!(selection_scroll(10.0, 20.0, 1.0), 0.0);
    }

    #[test]
    fn wheel_preserves_both_axes_and_maps_shift_once() {
        let lines = |x, y| ScrollDelta::Lines(Point { x, y });
        assert_eq!(wheel_pixels(lines(-1.0, 0.0), true), (-WHEEL_LINE, 0.0));
        assert_eq!(wheel_pixels(lines(0.0, -1.0), true), (-WHEEL_LINE, 0.0));
        assert_eq!(wheel_pixels(lines(0.0, 1.0), false), (0.0, WHEEL_LINE));
        let diagonal = ScrollDelta::Pixels(Point {
            x: px(-10.5),
            y: px(3.5),
        });
        assert_eq!(wheel_pixels(diagonal, false), (-10.5, 3.5));
    }

    #[test]
    fn scrollbar_drag_round_trips_and_clamps_at_both_edges() {
        let bar = ScrollMetrics::new(800.0, 1200.0, 300.0, SCROLLBAR_HIT_W).unwrap();
        let grab = bar.thumb_len * 0.3;
        assert!((bar.offset(bar.thumb_start + grab, grab) - 300.0).abs() < 0.001);
        assert_eq!(bar.offset(-30.0, grab), 0.0);
        assert_eq!(bar.offset(900.0, grab), 1200.0);
        assert!(ScrollMetrics::new(800.0, 0.0, 0.0, 0.0).is_none());
        assert!(ScrollMetrics::new(32.0, 500.0, 0.0, 0.0).is_none());
    }

    #[test]
    fn resizing_preserves_the_column_at_the_viewport_centre() {
        let layout = |width| PageLayout::compute(&[(1200.0, 800.0)], 1.0, width, 600.0);
        let wide = layout(900.0);
        let narrow = layout(600.0);
        let x = resized_column(&wide, &narrow, 0, 100.0);
        assert!((x - 250.0).abs() < 0.001);
        assert_eq!(resized_column(&narrow, &layout(1500.0), 0, x), 0.0);
    }
}
