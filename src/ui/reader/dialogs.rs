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
                    .child(Icon::element(Icon::FolderOpen, 13.0, theme.accent_ink))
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
            .child(
                div()
                    .id("empty-settings")
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme.muted)
                    .cursor_pointer()
                    .hover(move |style| style.text_color(theme.ink))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_open = true;
                        cx.notify();
                    }))
                    .child("Settings"),
            )
            .into_any_element()
    }

    /// One selectable theme row in the settings dialog: radio dot, name and
    /// canvas/accent swatches previewing the candidate palette.
    fn theme_choice(&self, kind: ThemeKind, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let active = self.theme_kind == kind;
        let preview = Theme::resolve(kind, cx.window_appearance());
        div()
            .id(format!("theme-choice-{}", kind.slug()))
            .flex()
            .items_center()
            .gap(px(theme::SPACE_2))
            .h(px(32.0))
            .px(px(theme::SPACE_2))
            .flex_1()
            .min_w(px(0.0))
            .rounded(px(theme::RADIUS_CONTROL))
            .text_size(px(theme::TEXT_LABEL))
            .text_color(theme.ink)
            .cursor_pointer()
            .when(active, |this| this.bg(theme.accent_soft))
            .hover(move |style| style.bg(theme.hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.theme_kind != kind {
                    let appearance = window.appearance();
                    // Start from whatever is on screen now, even mid-fade.
                    let from = match this.theme_anim {
                        Some(anim) => anim.from.blended(
                            anim.to,
                            ease_out_cubic(anim.started.elapsed().as_secs_f32() / THEME_ANIM_SECS),
                        ),
                        None => Theme::resolve(this.theme_kind, appearance),
                    };
                    this.theme_anim = Some(ThemeAnim {
                        from,
                        to: Theme::resolve(kind, appearance),
                        started: Instant::now(),
                    });
                }
                this.theme_kind = kind;
                this.persist_state();
                cx.notify();
            }))
            .child(
                div()
                    .size(px(16.0))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(if active { theme.accent } else { theme.hairline })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(active, |this| {
                        this.child(div().size(px(8.0)).rounded_full().bg(theme.accent))
                    }),
            )
            .child(div().flex_1().min_w(px(0.0)).child(kind.label()))
            .child(
                div()
                    .size(px(12.0))
                    .flex_none()
                    .rounded_full()
                    .bg(preview.canvas)
                    .border_1()
                    .border_color(theme.hairline),
            )
            .child(
                div()
                    .size(px(12.0))
                    .flex_none()
                    .rounded_full()
                    .bg(preview.accent)
                    .border_1()
                    .border_color(theme.hairline),
            )
            .into_any_element()
    }

    pub(super) fn settings_dialog(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        if !self.settings_open {
            return div().into_any_element();
        }
        let fade = fade_in(self.settings_since, DIALOG_FADE_SECS, self.reduce_motion);
        let mut families = div().flex().flex_col().gap(px(4.0));
        for (dark, light) in [
            (ThemeKind::CatppuccinMocha, ThemeKind::CatppuccinLatte),
            (ThemeKind::NordDark, ThemeKind::NordLight),
            (ThemeKind::GruvboxDark, ThemeKind::GruvboxLight),
            (ThemeKind::SolarizedDark, ThemeKind::SolarizedLight),
            (ThemeKind::TokyoNight, ThemeKind::TokyoDay),
        ] {
            families = families.child(
                div()
                    .flex()
                    .gap(px(theme::SPACE_2))
                    .child(self.theme_choice(dark, theme, cx))
                    .child(self.theme_choice(light, theme, cx)),
            );
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(fade)
            .bg(rgba(0x00000066))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(460.0))
                    .mt(px(-8.0 * (1.0 - fade)))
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
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.ink)
                                    .child("Settings"),
                            )
                            .child(
                                div()
                                    .id("settings-close-x")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(24.0))
                                    .flex_none()
                                    .rounded(px(6.0))
                                    .text_color(theme.muted)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(theme.hover).text_color(theme.ink))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings_open = false;
                                        cx.notify();
                                    }))
                                    .child(Icon::element(
                                        Icon::Close,
                                        theme::ICON_SIZE_SMALL,
                                        theme.muted,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme.muted)
                            .child("App theme"),
                    )
                    .child(
                        div()
                            .flex()
                            .child(self.theme_choice(ThemeKind::System, theme, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(theme::SPACE_2))
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(theme::SPACE_2))
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .text_color(theme.muted)
                                    .child("Dark"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(theme::SPACE_2))
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .text_color(theme.muted)
                                    .child("Light"),
                            ),
                    )
                    .child(families)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .border_t_1()
                            .border_color(theme.hairline)
                            .pt(px(theme::SPACE_2))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .text_size(px(theme::TEXT_LABEL))
                                    .child(format!("rPDF v{}", update::VERSION))
                                    .child(
                                        div()
                                            .text_size(px(theme::TEXT_CAPTION))
                                            .text_color(theme.muted)
                                            .child(self.update_status.label()),
                                    ),
                            )
                            .when(
                                !matches!(
                                    self.update_status,
                                    UpdateStatus::Checking | UpdateStatus::Installed(_)
                                ),
                                |row| {
                                    row.child(text_button(
                                        "check-updates",
                                        "Check for updates",
                                        theme,
                                        cx.listener(|this, _, _, cx| this.check_updates(cx)),
                                    ))
                                },
                            ),
                    )
                    .child(div().flex().justify_end().child(
                        text_button("settings-close", "Close", theme, |_, _, _| {}).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings_open = false;
                                cx.notify();
                            }),
                        ),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn external_link_dialog(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(url) = self.external_link.clone() else {
            return div().into_any_element();
        };
        let fade = fade_in(self.link_since, DIALOG_FADE_SECS, self.reduce_motion);
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(fade)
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
                                text_button("link-cancel", "Cancel", theme, |_, _, _| {}).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.external_link = None;
                                        cx.notify();
                                    }),
                                ),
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
