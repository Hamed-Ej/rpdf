//! Bottom status bar: document identity, page position, zoom level and an
//! optional live state indicator (rendering, search progress or page theme).

use super::icons::Icon;
use super::*;

impl ReaderView {
    pub(super) fn statusbar(
        &self,
        theme: Theme,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_doc = !self.tabs.is_empty();
        let tab = self.tabs.get(self.active);
        let filename = tab.map(|t| t.name.clone());
        let count = tab.map(|t| t.doc.page_count()).unwrap_or(0);
        let page = tab.map(|t| t.page).unwrap_or(0);
        let zoom = if has_doc {
            self.current_scale(window)
        } else {
            1.0
        };
        let rendering = tab.map(|t| t.in_flight.len()).unwrap_or(0);
        let mode = tab.map(|t| t.mode).unwrap_or(ReadingMode::Normal);
        let file_icon = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .text_color(theme.muted)
            .child(Icon::element(Icon::FileText, 14.0, theme.muted));

        let live = if self.search.open && !self.search.query.is_empty() {
            let scanning = self.search_config_matches() && self.search.scanned.len() < count;
            Some(if scanning {
                format!(
                    "Searching {}/{}",
                    self.search.scanned.len().min(count),
                    count
                )
            } else if self.search.hits.is_empty() {
                "No matches".to_string()
            } else {
                let cur = self.search.current.map(|i| i + 1).unwrap_or(0);
                format!("{} of {} matches", cur, self.search.hits.len())
            })
        } else if rendering > 0 {
            Some("Rendering…".to_string())
        } else {
            None
        };
        let state = match (live, mode == ReadingMode::Normal) {
            (Some(live), true) => Some(live),
            (Some(live), false) => Some(format!("{live} · {}", mode.label())),
            (None, true) => None,
            (None, false) => Some(mode.label().to_string()),
        };

        div()
            .flex()
            .items_center()
            .h(px(theme::STATUSBAR_H))
            .flex_none()
            .px(px(theme::SPACE_4))
            .gap(px(theme::SPACE_2))
            .bg(theme.statusbar)
            .border_t_1()
            .border_color(theme.hairline)
            .text_size(px(theme::TEXT_STATUS))
            .font_features(tabular_numerals())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .min_w(px(0.0))
                    .child(file_icon)
                    .child(
                        div()
                            .min_w(px(0.0))
                            .max_w(px(280.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if has_doc { theme.ink } else { theme.muted })
                            .child(
                                filename.unwrap_or_else(|| SharedString::new_static("No document")),
                            ),
                    ),
            )
            .child(status_divider(theme))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .flex_none()
                    .child(div().text_color(theme.muted).child("Page"))
                    .child(
                        div()
                            .text_color(theme.ink)
                            .font_weight(FontWeight::MEDIUM)
                            .child(if has_doc && count > 0 {
                                format!("{}", page + 1)
                            } else {
                                "—".to_string()
                            }),
                    )
                    .child(div().text_color(theme.muted).child("of"))
                    .child(
                        div()
                            .text_color(theme.ink)
                            .font_weight(FontWeight::MEDIUM)
                            .child(if has_doc && count > 0 {
                                count.to_string()
                            } else {
                                "—".to_string()
                            }),
                    ),
            )
            .child(status_divider(theme))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .flex_none()
                    .child(Icon::element(Icon::Zoom, 14.0, theme.muted))
                    .child(
                        div()
                            .text_color(theme.ink)
                            .font_weight(FontWeight::MEDIUM)
                            .child(if has_doc {
                                format!("{:.0}%", zoom * 100.0)
                            } else {
                                "—".to_string()
                            }),
                    ),
            )
            .child(div().flex_1())
            .when(
                matches!(self.update_status, UpdateStatus::Installed(_)),
                |bar| {
                    bar.child(
                        div()
                            .flex_none()
                            .text_color(theme.accent_text)
                            .child("Updated · reopen rPDF"),
                    )
                },
            )
            .when_some(state, |this, state| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::SPACE_2))
                        .flex_none()
                        .text_color(theme.muted)
                        .child(
                            div()
                                .size(px(5.0))
                                .flex_none()
                                .rounded_full()
                                .bg(theme.accent),
                        )
                        .child(state),
                )
            })
            .into_any_element()
    }
}

fn status_divider(theme: Theme) -> AnyElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .flex_none()
        .bg(theme.hairline)
        .into_any_element()
}
