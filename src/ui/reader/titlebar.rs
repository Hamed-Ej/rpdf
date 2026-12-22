//! Window title bar: the app mark, the document tab strip, the new-tab
//! button and the native window controls. The whole band is the drag region
//! except for the interactive chips and caption buttons.

use std::time::Duration;

use super::chrome::{with_tooltip, with_tooltip_delay};
use super::icons::Icon;
use super::*;

impl ReaderView {
    pub(super) fn titlebar(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let window_w = window.bounds().size.width.as_f32();
        // The strip sizes to its chips but is capped so the drag region and
        // the caption buttons always keep their room. Beyond the cap it
        // scrolls horizontally.
        let strip_max = (window_w * 0.42).clamp(220.0, 760.0);

        let app_mark = div()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_2))
            .flex_none()
            .h_full()
            .pl(px(theme::SPACE_3))
            .pr(px(theme::SPACE_1))
            .window_control_area(WindowControlArea::Drag)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(22.0))
                    .flex_none()
                    .rounded(px(6.0))
                    .bg(theme.accent)
                    .child(Icon::element(Icon::Book, 13.0, theme.accent_ink)),
            )
            .child(
                div()
                    .text_size(px(theme::TEXT_WORDMARK))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.ink)
                    .child("rPDF"),
            );

        let mut strip = div()
            .id("tab-strip")
            .flex()
            .items_center()
            .gap(px(theme::SPACE_1))
            .h_full()
            .flex_none()
            .max_w(px(strip_max))
            .min_w(px(0.0))
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        for index in 0..self.tabs.len() {
            strip = strip.child(self.tab_chip(index, theme, cx));
        }
        let new_tab = with_tooltip(
            div()
                .id("new-tab")
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .flex_none()
                .rounded(px(6.0))
                .text_color(theme.muted)
                .cursor_pointer()
                .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
                .active(move |style| style.bg(theme.pressed))
                .child(Icon::element(
                    Icon::Plus,
                    theme::ICON_SIZE_SMALL,
                    theme.muted,
                )),
            i18n::pick(self.language, "Open a PDF", "Abrir um PDF"),
            Some(self.shortcuts.hint(Shortcut::OpenDocument)),
            theme,
        )
        .on_click(cx.listener(|this, _, window, cx| this.pick_file(window, cx)));
        strip = strip.child(new_tab);

        div()
            .flex()
            .items_center()
            .h(px(theme::TITLEBAR_H))
            .flex_none()
            .bg(theme.titlebar)
            .border_b_1()
            .border_color(theme.hairline)
            .child(app_mark)
            .child(div().w(px(theme::SPACE_2)).flex_none())
            .child(strip)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(self.window_controls(theme, window))
            .into_any_element()
    }

    fn tab_chip(&self, index: usize, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tabs.get(index) else {
            return div().into_any_element();
        };
        let selected = index == self.active;
        let name = tab.name.clone();
        let full_path = tab.path_display.clone();
        let hovered = self.hovered_tab == Some(index);

        let badge = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
            .flex_none()
            .rounded(px(4.0))
            .bg(theme.pdf_badge)
            .child(Icon::element(Icon::FileText, 11.0, theme.accent_ink));

        let mut close = div()
            .id(("tab-close", index))
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .flex_none()
            .rounded(px(4.0))
            .text_color(theme.muted)
            .opacity(if selected || hovered { 1.0 } else { 0.0 })
            .child(Icon::element(Icon::Close, 11.0, theme.muted));
        if selected || hovered {
            close = close
                .cursor_pointer()
                .hover(move |style| style.bg(theme.pressed).text_color(theme.ink))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_tab(index, cx);
                    }),
                );
        }

        let chip = div()
            .id(("tab", index))
            .flex()
            .items_center()
            .gap(px(theme::SPACE_2))
            .h(px(theme::TAB_H))
            .pl(px(theme::SPACE_2))
            .pr(px(theme::SPACE_1))
            .max_w(px(200.0))
            .flex_none()
            .rounded(px(7.0))
            .text_size(px(theme::TEXT_TAB))
            .font_weight(if selected {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(if selected { theme.ink } else { theme.muted })
            .when(selected, |this| this.bg(theme.surface_raised))
            .cursor_pointer()
            .hover(move |style| {
                if selected {
                    style
                } else {
                    style.bg(theme.hover).text_color(theme.ink)
                }
            })
            .on_hover(cx.listener(
                move |this, hovered: &bool, _: &mut Window, cx: &mut Context<Self>| {
                    let next = hovered.then_some(index);
                    if this.hovered_tab != next {
                        this.hovered_tab = next;
                        cx.notify();
                    }
                },
            ))
            .on_click(cx.listener(move |this, _, _, cx| this.select_tab(index, cx)))
            .child(badge)
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .child(name),
            )
            .child(close);

        with_tooltip(chip, full_path, None, theme).into_any_element()
    }

    fn window_controls(&self, theme: Theme, window: &Window) -> AnyElement {
        let lang = self.language;
        let (max_icon, max_label) = if window.is_maximized() {
            (Icon::Restore, i18n::pick(lang, "Restore", "Restaurar"))
        } else {
            (Icon::Maximize, i18n::pick(lang, "Maximize", "Maximizar"))
        };
        div()
            .flex()
            .items_center()
            .h_full()
            .flex_none()
            .child(caption_button(
                "win-min",
                Icon::Minimize,
                WindowControlArea::Min,
                i18n::pick(lang, "Minimize", "Minimizar"),
                theme,
            ))
            .child(caption_button(
                "win-max",
                max_icon,
                WindowControlArea::Max,
                max_label,
                theme,
            ))
            .child(caption_button(
                "win-close",
                Icon::Close,
                WindowControlArea::Close,
                i18n::pick(lang, "Close", "Fechar"),
                theme,
            ))
            .into_any_element()
    }
}

/// Window caption button: 38 px wide, full title-bar height, registered as
/// the platform window-control area so clicks/min/max/close behave natively.
fn caption_button(
    id: &'static str,
    icon: Icon,
    area: WindowControlArea,
    label: &'static str,
    theme: Theme,
) -> AnyElement {
    let is_close = matches!(area, WindowControlArea::Close);
    let el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(38.0))
        .h_full()
        .flex_none()
        .text_color(theme.muted)
        .window_control_area(area)
        .hover(move |style| {
            if is_close {
                style
                    .bg(theme.caption_close_hover)
                    .text_color(rgb(0xffffff))
            } else {
                style.bg(theme.hover).text_color(theme.ink)
            }
        })
        .child(Icon::element(icon, 12.0, theme.muted));
    with_tooltip_delay(el, label, theme, Duration::from_millis(0)).into_any_element()
}
