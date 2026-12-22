//! Contextual status floats above the viewport without changing page fit.
use super::*;

const HOLD: Duration = Duration::from_millis(2500);

#[derive(PartialEq)]
struct Position {
    tab: u64,
    page: usize,
    x: f32,
    y: f32,
    zoom: f32,
    rendering: bool,
}

#[derive(Default)]
pub(super) struct Activity {
    position: Option<Position>,
    until: Option<Instant>,
}

impl ReaderView {
    // Compare the laid-out viewport so cached pages and keyboard jumps count
    // as activity even when no raster work survives to the next frame.
    pub(super) fn track_activity(&mut self, cx: &mut Context<Self>) {
        let position = self.tabs.get(self.active).map(|tab| Position {
            tab: tab.id,
            page: tab.page,
            x: tab.offset_x,
            y: tab.offset,
            zoom: tab.zoom,
            rendering: !tab.in_flight.is_empty(),
        });
        if self.status.position == position {
            return;
        }
        self.status.position = position;
        if self.status.position.is_none() {
            return;
        }
        // One outstanding timer. Scrolling only extends its deadline.
        if self.status.until.replace(Instant::now() + HOLD).is_some() {
            return;
        }
        cx.spawn(async move |view, cx| {
            let mut delay = HOLD;
            loop {
                cx.background_executor().timer(delay).await;
                let next = view.update(cx, |reader, cx| {
                    let remaining = reader.status.until?.checked_duration_since(Instant::now());
                    if remaining.is_none() {
                        reader.status.until = None;
                        cx.notify();
                    }
                    remaining
                });
                let Ok(Some(remaining)) = next else {
                    break;
                };
                delay = remaining;
            }
        })
        .detach();
    }

    pub(super) fn statusbar(&self, theme: Theme) -> Option<AnyElement> {
        if self.fullscreen || self.focus_mode || self.overflow_menu || self.zoom_menu {
            return None;
        }
        let tab = self.tabs.get(self.active);
        let count = tab.map_or(0, |t| t.doc.page_count());
        let mut parts = Vec::new();
        if matches!(self.update_status, UpdateStatus::Installed(_)) {
            parts.push("Updated · reopen rPDF".to_string());
        }
        if self.search.open && !self.search.query.is_empty() {
            let hits = self.search.hits.len();
            parts.push(
                if !self.search_config_matches() || self.search.scanned.len() < count {
                    format!(
                        "Searching {}/{}",
                        self.search.scanned.len().min(count),
                        count
                    )
                } else if hits == 0 {
                    "No matches".to_string()
                } else if let Some(current) = self.search.current {
                    format!("Match {} of {hits}", current + 1)
                } else {
                    format!("{hits} matches")
                },
            );
        } else if let Some(tab) = tab
            && count > 0
        {
            if self.status.until.is_some() {
                parts.push(format!(
                    "Page {} of {count} · {:.0}%",
                    tab.page + 1,
                    tab.zoom * 100.0
                ));
            }
            if !tab.in_flight.is_empty() {
                parts.push("Rendering…".to_string());
            }
        }
        if let Some(tab) = tab
            && tab.mode != ReadingMode::Normal
        {
            parts.push(format!("{} pages", tab.mode.label()));
        }
        if parts.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .bottom(px(14.0))
                .right(px(18.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .h(px(28.0))
                .rounded(px(theme.radii.pill(14.0)))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.statusbar)
                .text_size(px(theme::TEXT_STATUS))
                .text_color(theme.ink)
                .font_features(tabular_numerals())
                .child(div().size(px(5.0)).rounded_full().bg(theme.accent))
                .child(parts.join(" · "))
                .into_any_element(),
        )
    }
}
