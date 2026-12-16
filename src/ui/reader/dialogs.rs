//! Overlays that are not part of the frame: the welcome/empty state, the
//! external-link confirmation dialog and the transient error banner.

use super::chrome::text_button;
use super::icons::Icon;
use super::*;

impl ReaderView {
    pub(super) fn empty_state(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme::SPACE_5))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(theme::SPACE_3))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(44.0))
                            .rounded(px(12.0))
                            .bg(theme.accent)
                            .shadow_lg()
                            .child(Icon::element(Icon::Book, 22.0, theme.accent_ink)),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.ink)
                            .child("rPDF"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(theme::SPACE_1))
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_LABEL))
                                    .text_color(theme.muted)
                                    .child("A quiet place to read PDFs."),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .text_color(theme.muted)
                                    .child("Drop a PDF here, or open one from disk."),
                            ),
                    ),
            )
            .child(
                div()
                    .id("empty-open")
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .h(px(theme::CONTROL_H))
                    .px(px(theme::SPACE_3))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme.accent)
                    .text_size(px(theme::TEXT_LABEL))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.accent_ink)
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.92))
                    .active(|style| style.opacity(0.85))
                    .on_click(cx.listener(|this, _, window, cx| this.pick_file(window, cx)))
                    .child(Icon::element(
                        Icon::FolderOpen,
                        13.0,
                        theme.accent_ink,
                    ))
                    .child("Open a PDF")
                    .child(
                        div()
                            .rounded(px(5.0))
                            .bg(theme.accent_soft)
                            .px(px(6.0))
                            .py(px(2.0))
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme.accent_ink)
                            .opacity(0.8)
                            .child("Ctrl O"),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn external_link_dialog(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(url) = self.external_link.clone() else {
            return div().into_any_element();
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000080))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .w(px(400.0))
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_3))
                    .p(px(theme::SPACE_4))
                    .rounded(px(theme::RADIUS_PANEL))
                    .bg(theme.surface_raised)
                    .border_1()
                    .border_color(theme.hairline)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(theme::TEXT_LABEL))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.ink)
                            .child("Open external link?"),
                    )
                    .child(
                        div()
                            .px(px(theme::SPACE_3))
                            .py(px(theme::SPACE_2))
                            .rounded(px(theme::RADIUS_CONTROL))
                            .bg(theme.sidebar)
                            .border_1()
                            .border_color(theme.hairline)
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(url.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(theme::SPACE_2))
                            .child(
                                text_button("link-cancel", "Cancel", theme, |_, _, _| {})
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.external_link = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("link-open")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(theme::CONTROL_H))
                                    .px(px(theme::SPACE_4))
                                    .rounded(px(theme::RADIUS_CONTROL))
                                    .bg(theme.accent)
                                    .text_size(px(theme::TEXT_LABEL))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent_ink)
                                    .cursor_pointer()
                                    .hover(|style| style.opacity(0.92))
                                    .on_click(cx.listener({
                                        let url = url.clone();
                                        move |this, _, _, cx| {
                                            cx.open_url(&url);
                                            this.external_link = None;
                                            cx.notify();
                                        }
                                    }))
                                    .child("Open link"),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn error_banner(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(error) = self.error.clone() else {
            return div().into_any_element();
        };
        div()
            .absolute()
            .top(px(self.chrome_top() + theme::SPACE_3))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .max_w(px(560.0))
                    .px(px(theme::SPACE_3))
                    .py(px(theme::SPACE_2))
                    .rounded(px(theme::RADIUS_PANEL))
                    .bg(theme.surface_raised)
                    .border_1()
                    .border_color(theme.hairline)
                    .shadow_lg()
                    .text_size(px(theme::TEXT_LABEL))
                    .text_color(theme.danger)
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(error),
                    )
                    .child(
                        div()
                            .id("error-dismiss")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(18.0))
                            .flex_none()
                            .rounded(px(4.0))
                            .text_color(theme.muted)
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.error = None;
                                cx.notify();
                            }))
                            .child(Icon::element(
                                Icon::Close,
                                theme::ICON_SIZE_SMALL,
                                theme.muted,
                            )),
                    ),
            )
            .into_any_element()
    }
}
