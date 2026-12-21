//! Overlays that are not part of the frame: the welcome/empty state, the
//! external-link confirmation dialog and the transient error banner.

use super::chrome::text_button;
use super::icons::Icon;
use super::*;

impl ReaderView {
    pub(super) fn empty_state(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.language;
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
                            .bg(theme.surface_raised)
                            .child(Icon::element(Icon::Book, 23.0, theme.ink)),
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
                            .text_size(px(theme::TEXT_LABEL))
                            .text_color(theme.muted)
                            .child(i18n::pick(
                                lang,
                                "Drop a PDF here to start reading.",
                                "Arraste um PDF aqui para começar a ler.",
                            )),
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
                    .child(i18n::pick(lang, "Open a PDF", "Abrir um PDF"))
                    .child(super::chrome::kbd(
                        self.shortcuts.hint(Shortcut::OpenDocument),
                        theme.accent_ink,
                    )),
            )
            .child(super::chrome::commands_button(
                theme,
                lang,
                self.shortcuts.hint(Shortcut::OpenPalette),
                cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)),
            ))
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
                    .child(i18n::pick(lang, "Settings", "Configurações")),
            )
            .into_any_element()
    }

    pub(super) fn apply_themes(
        &mut self,
        next: theme::ThemePreferences,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let appearance = window.appearance();
        let old = self.themes.current(appearance);
        let new = next.current(appearance);
        if old != new && !self.reduce_motion {
            let from = match self.theme_anim {
                Some(anim) => anim.from.blended(
                    anim.to,
                    ease_out_cubic(anim.started.elapsed().as_secs_f32() / THEME_ANIM_SECS),
                ),
                None => Theme::resolve(old),
            };
            self.theme_anim = Some(ThemeAnim {
                from,
                to: Theme::resolve(new),
                started: Instant::now(),
            });
        }
        self.themes = next;
        self.persist_state();
        cx.notify();
    }

    fn theme_choice(&self, kind: ThemeKind, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let active = self.themes.dark == kind || self.themes.light == kind;
        let preview = Theme::resolve(kind);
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
                let mut next = this.themes;
                next.select(kind);
                if next.mode != theme::Appearance::System {
                    next.mode = if kind.is_dark() {
                        theme::Appearance::Dark
                    } else {
                        theme::Appearance::Light
                    };
                }
                this.apply_themes(next, window, cx);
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
        if let Some(editor) = &self.shortcut_editor {
            return self.shortcut_dialog(editor, theme, cx);
        }
        if !self.settings_open {
            return div().into_any_element();
        }
        let fade = fade_in(self.settings_since, DIALOG_FADE_SECS, self.reduce_motion);
        let lang = self.language;
        use theme::Appearance;
        let mut modes = div()
            .flex()
            .gap(px(4.0))
            .bg(theme.surface)
            .rounded(px(theme::RADIUS_CONTROL))
            .p(px(3.0));
        for mode in [Appearance::System, Appearance::Dark, Appearance::Light] {
            let label = i18n::appearance_label(mode, lang);
            let active = self.themes.mode == mode;
            modes = modes.child(
                super::chrome::segment(label, active, theme)
                    .flex_1()
                    .h(px(28.0))
                    .text_size(px(theme::TEXT_LABEL))
                    .text_color(if active { theme.accent_text } else { theme.ink })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.apply_themes(
                            theme::ThemePreferences {
                                mode,
                                ..this.themes
                            },
                            window,
                            cx,
                        );
                    }))
                    .child(label),
            );
        }
        let mut languages = div()
            .flex()
            .gap(px(4.0))
            .bg(theme.surface)
            .rounded(px(theme::RADIUS_CONTROL))
            .p(px(3.0));
        for candidate in Language::ALL {
            let active = self.language == candidate;
            languages = languages.child(
                super::chrome::segment(format!("lang-{}", candidate.slug()), active, theme)
                    .flex_1()
                    .h(px(26.0))
                    .text_size(px(theme::TEXT_LABEL))
                    .text_color(if active { theme.accent_text } else { theme.ink })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.language = candidate;
                        this.saved_language = Some(candidate);
                        this.persist_state();
                        cx.notify();
                    }))
                    .child(candidate.label()),
            );
        }
        let mut families = div().flex().flex_col().gap(px(4.0));
        for (dark, light) in ThemeKind::PAIRS {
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
                                    .child(i18n::pick(lang, "Settings", "Configurações")),
                            )
                            .child(text_button(
                                "settings-shortcuts",
                                i18n::pick(lang, "Shortcuts", "Atalhos"),
                                theme,
                                cx.listener(|this, _, window, cx| this.edit_shortcuts(window, cx)),
                            ))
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
                    .child(modes)
                    .child(
                        div()
                            .flex()
                            .gap(px(theme::SPACE_2))
                            .text_size(px(theme::TEXT_LABEL))
                            .text_color(theme.muted)
                            .child(div().flex_1().pl(px(theme::SPACE_2)).child(i18n::pick(
                                lang,
                                "Dark theme",
                                "Tema escuro",
                            )))
                            .child(div().flex_1().pl(px(theme::SPACE_2)).child(i18n::pick(
                                lang,
                                "Light theme",
                                "Tema claro",
                            ))),
                    )
                    .child(families)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .border_t_1()
                            .border_color(theme.hairline)
                            .pt(px(theme::SPACE_2))
                            .child(
                                div()
                                    .pl(px(theme::SPACE_2))
                                    .text_size(px(theme::TEXT_LABEL))
                                    .text_color(theme.muted)
                                    .child(i18n::pick(lang, "Language", "Idioma")),
                            )
                            .child(languages),
                    )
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
                                            .child(i18n::update_status_label(
                                                &self.update_status,
                                                lang,
                                            )),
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
                                        i18n::pick(
                                            lang,
                                            "Check for updates",
                                            "Verificar atualizações",
                                        ),
                                        theme,
                                        cx.listener(|this, _, _, cx| this.check_updates(cx)),
                                    ))
                                },
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn external_link_dialog(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(url) = self.external_link.clone() else {
            return div().into_any_element();
        };
        let lang = self.language;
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
                            .child(i18n::pick(
                                lang,
                                "Open external link?",
                                "Abrir link externo?",
                            )),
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
                                text_button(
                                    "link-cancel",
                                    i18n::pick(lang, "Cancel", "Cancelar"),
                                    theme,
                                    |_, _, _| {},
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.external_link = None;
                                        cx.notify();
                                    },
                                )),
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
                                    .child(i18n::pick(lang, "Open link", "Abrir link")),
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
