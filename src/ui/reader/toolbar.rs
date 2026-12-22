//! Main toolbar: sidebar toggle, inline search field, page navigation, zoom
//! controls, view actions and the secondary "more" menu. The left and right
//! groups share the free space so the page controls stay centred.

use std::rc::Rc;

use super::chrome::{BtnState, caret_bar, icon_button, raised_icon_button, with_tooltip};
use super::icons::Icon;
use super::*;

pub(super) const ZOOM_PRESETS: [u16; 8] = [50, 75, 100, 125, 150, 200, 300, 400];

type MenuHandler = dyn Fn(&mut ReaderView, &mut Window, &mut Context<ReaderView>);

impl ReaderView {
    pub(super) fn toolbar(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let window_w = window.bounds().size.width.as_f32();
        let lang = self.language;
        let compact = window_w < TOOLBAR_COMPACT_W;
        // Give the expanded search field room for its result controls before
        // allocating spare space symmetrically around the pager.
        let searching = self.search.open && !self.search.query.is_empty();
        let minimal = window_w < TOOLBAR_MINIMAL_W || (searching && window_w < 1020.0);
        let tight_search = searching && window_w < 860.0;
        let has_doc = !self.tabs.is_empty();
        let tab = self.tabs.get(self.active);
        let page = tab.map(|t| t.page).unwrap_or(0);
        let count = tab.map(|t| t.doc.page_count()).unwrap_or(0);
        let rail_open = self.rail_open && has_doc;

        let segments = self.highlight_segments();
        let has_selection = !segments.is_empty();
        let highlighted = self.segments_touch_highlight(&segments);
        let zoom = if has_doc {
            self.current_scale(window)
        } else {
            1.0
        };
        // ------------------------------------------------------------- left
        let mut left = div()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_2))
            .flex_1()
            .min_w(px(0.0))
            .child(with_tooltip(
                raised_icon_button(
                    "toggle-sidebar",
                    Icon::List,
                    if rail_open {
                        BtnState::Active
                    } else if has_doc {
                        BtnState::Idle
                    } else {
                        BtnState::Disabled
                    },
                    theme,
                    cx.listener(|this, _, window, cx| this.toggle_rail(&ToggleRail, window, cx)),
                ),
                if rail_open {
                    i18n::pick(lang, "Hide sidebar", "Ocultar barra lateral")
                } else {
                    i18n::pick(lang, "Show sidebar", "Mostrar barra lateral")
                },
                Some(self.shortcuts.hint(Shortcut::ToggleRail)),
                theme,
            ));
        if has_doc {
            left = left.child(toolbar_divider(theme));
            if self.search.open || !compact {
                left = left.child(self.search_bar(theme, window, cx));
            } else {
                left = left.child(with_tooltip(
                    icon_button(
                        "open-search",
                        Icon::Search,
                        BtnState::Idle,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.search_open(&SearchOpen, window, cx)
                        }),
                    ),
                    i18n::pick(lang, "Search in document", "Pesquisar no documento"),
                    Some(self.shortcuts.hint(Shortcut::SearchOpen)),
                    theme,
                ));
            }
        }

        // ----------------------------------------------------------- centre
        let centre = if has_doc {
            let can_prev = page > 0;
            let can_next = count > 0 && page + 1 < count;
            let total = if count == 0 {
                "—".to_string()
            } else {
                format!("/ {count}")
            };
            div()
                .flex()
                .items_center()
                .gap(px(theme::SPACE_2))
                .flex_none()
                .child(with_tooltip(
                    raised_icon_button(
                        "page-prev",
                        Icon::ChevronLeft,
                        if can_prev {
                            BtnState::Idle
                        } else {
                            BtnState::Disabled
                        },
                        theme,
                        cx.listener(|this, _, window, cx| this.prev_page(&PrevPage, window, cx)),
                    ),
                    i18n::pick(lang, "Previous page", "Página anterior"),
                    Some("Page Up".into()),
                    theme,
                ))
                .child(self.page_field(theme, window, cx))
                .child(
                    div()
                        .mx(px(theme::SPACE_2))
                        .flex_none()
                        .text_size(px(theme::TEXT_PAGE))
                        .font_features(tabular_numerals())
                        .text_color(theme.muted)
                        .child(total),
                )
                .child(with_tooltip(
                    raised_icon_button(
                        "page-next",
                        Icon::ChevronRight,
                        if can_next {
                            BtnState::Idle
                        } else {
                            BtnState::Disabled
                        },
                        theme,
                        cx.listener(|this, _, window, cx| this.next_page(&NextPage, window, cx)),
                    ),
                    i18n::pick(lang, "Next page", "Próxima página"),
                    Some("Page Down".into()),
                    theme,
                ))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        // ------------------------------------------------------------ right
        let mut right = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(theme::SPACE_3))
            .flex_1()
            .when(searching && window_w < 1180.0, |right| right.flex_none())
            .min_w(px(0.0));
        if has_doc {
            if !minimal {
                right = right
                    .child(with_tooltip(
                        raised_icon_button(
                            "zoom-out",
                            Icon::Minus,
                            BtnState::Idle,
                            theme,
                            cx.listener(|this, _, window, cx| this.zoom_out(&ZoomOut, window, cx)),
                        ),
                        i18n::pick(lang, "Zoom out", "Diminuir zoom"),
                        Some("Ctrl -".into()),
                        theme,
                    ))
                    .child(self.zoom_control(theme, zoom, cx))
                    .child(with_tooltip(
                        raised_icon_button(
                            "zoom-in",
                            Icon::Plus,
                            BtnState::Idle,
                            theme,
                            cx.listener(|this, _, window, cx| this.zoom_in(&ZoomIn, window, cx)),
                        ),
                        i18n::pick(lang, "Zoom in", "Aumentar zoom"),
                        Some("Ctrl +".into()),
                        theme,
                    ));
            } else if !tight_search {
                right = right.child(self.zoom_control(theme, zoom, cx));
            }
            if !tight_search && (!searching || window_w >= 1180.0) {
                right = right
                    .child(toolbar_divider(theme))
                    .child(self.highlight_control(theme, has_selection, highlighted, cx));
            }
            if !compact {
                right = right.child(super::chrome::commands_button(
                    theme,
                    lang,
                    self.shortcuts.hint(Shortcut::OpenPalette),
                    cx.listener(|this, _, window, cx| this.open_palette(&OpenPalette, window, cx)),
                ));
            }
            right = right.child(self.more_button(theme, cx));
        }

        div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::SPACE_2))
            .h(px(theme::TOOLBAR_H))
            .flex_none()
            .pl(px(14.0))
            .pr(px(theme::SPACE_2))
            .bg(theme.toolbar)
            .border_b_1()
            .border_color(theme.hairline)
            .child(left)
            .child(centre)
            .child(right)
            .into_any_element()
    }

    /// Highlighter split control: marker toggle plus a colour swatch that
    /// opens the highlighter colour dropdown.
    fn highlight_control(
        &self,
        theme: Theme,
        has_selection: bool,
        highlighted: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.highlight_menu;
        let color = self.highlight_color;
        let lang = self.language;
        let marker = with_tooltip(
            icon_button(
                "toggle-highlight",
                Icon::Highlighter,
                if highlighted {
                    BtnState::Active
                } else if has_selection {
                    BtnState::Idle
                } else {
                    BtnState::Disabled
                },
                theme,
                cx.listener(|this, _, _, cx| {
                    this.zoom_menu = false;
                    this.overflow_menu = false;
                    this.highlight_menu = false;
                    this.toggle_highlight(cx);
                }),
            ),
            if highlighted {
                i18n::pick(lang, "Remove highlight", "Remover destaque")
            } else {
                i18n::pick(lang, "Highlight selection", "Destacar seleção")
            },
            Some(self.shortcuts.hint(Shortcut::ToggleHighlight)),
            theme,
        );
        let trigger = div()
            .id("highlight-color")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(2.0))
            .h(px(theme::CONTROL_H))
            .w(px(34.0))
            .flex_none()
            .rounded(px(theme::RADIUS_CONTROL))
            .when(open, |this| this.bg(theme.accent_dim))
            .when(!open, |this| this.bg(theme.surface))
            .cursor_pointer()
            .hover(move |style| {
                style.bg(if open {
                    theme.accent_dim
                } else {
                    theme.surface_raised
                })
            })
            .active(move |style| style.bg(theme.pressed))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.highlight_menu = !this.highlight_menu;
                this.zoom_menu = false;
                this.overflow_menu = false;
                cx.notify();
            }))
            .child(
                div()
                    .size(px(14.0))
                    .flex_none()
                    .rounded(px(4.0))
                    .bg(theme::highlight_swatch(color))
                    .border_1()
                    .border_color(theme.hairline),
            )
            .child(Icon::element(Icon::ChevronDown, 10.0, theme.muted));
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_1))
            .flex_none()
            .child(marker)
            .child(with_tooltip(
                trigger,
                match lang {
                    Language::En => {
                        format!(
                            "Highlighter colour: {}",
                            i18n::highlight_color_label(color, lang)
                        )
                    }
                    Language::PtBr => {
                        format!(
                            "Cor do marca-texto: {}",
                            i18n::highlight_color_label(color, lang)
                        )
                    }
                },
                None,
                theme,
            ))
            .when(open, |this| {
                this.child(deferred(self.highlight_menu_el(theme, cx)).with_priority(20))
            })
            .into_any_element()
    }

    fn highlight_menu_el(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let fade = fade_in(
            self.highlight_menu_since,
            MENU_FADE_SECS,
            self.reduce_motion,
        );
        let lang = self.language;
        let mut menu = super::chrome::popover(theme)
            .absolute()
            .top(px(theme::CONTROL_H + theme::SPACE_2))
            .left_0()
            .mt(px(-6.0 * (1.0 - fade)))
            .opacity(fade)
            .w(px(184.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(theme::SPACE_1))
            .child(
                div()
                    .px(px(theme::SPACE_2))
                    .pt(px(theme::SPACE_1))
                    .pb(px(theme::SPACE_1))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme.muted)
                    .child(i18n::pick(lang, "Highlighter colour", "Cor do marca-texto")),
            );
        for color in HighlightColor::ALL {
            let active = color == self.highlight_color;
            menu = menu.child(
                div()
                    .id(format!("highlight-color-{}", color.slug()))
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .h(px(28.0))
                    .px(px(theme::SPACE_2))
                    .flex_none()
                    .rounded(px(6.0))
                    .text_size(px(theme::TEXT_LABEL))
                    .text_color(if active { theme.accent_text } else { theme.ink })
                    .when(active, |this| this.bg(theme.accent_soft))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_highlight_color(color, cx);
                    }))
                    .child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .rounded(px(5.0))
                            .bg(theme::highlight_swatch(color))
                            .border_1()
                            .border_color(theme.hairline),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(i18n::highlight_color_label(color, lang)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(10.0))
                            .flex_none()
                            .when(active, |this| {
                                this.child(div().size(px(4.0)).rounded_full().bg(theme.accent))
                            }),
                    ),
            );
        }
        menu.into_any_element()
    }

    fn page_field(&self, theme: Theme, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.tabs.get(self.active);
        let current = tab.map(|t| t.page).unwrap_or(0);
        let editing = self.pill_edit.is_some();

        div()
            .id("page-field")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(theme::SPACE_1))
            .h(px(theme::CONTROL_H))
            .w(px(64.0))
            .flex_none()
            .rounded(px(theme::RADIUS_CONTROL))
            .border_1()
            .border_color(if editing { theme.focus } else { theme.hairline })
            .bg(theme.titlebar)
            .text_size(px(theme::TEXT_PAGE))
            .font_features(tabular_numerals())
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.ink)
            .key_context("Pill")
            .track_focus(&self.pill_focus)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.overflow_menu = false;
                    this.zoom_menu = false;
                    this.highlight_menu = false;
                    let current = this.tabs.get(this.active).map(|t| t.page + 1).unwrap_or(1);
                    this.pill_edit = Some(current.to_string());
                    this.pill_fresh = true;
                    window.focus(&this.pill_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::pill_key_down))
            .when(editing, |this| {
                let text = self.pill_edit.clone().unwrap_or_default();
                this.child(caret_bar(theme))
                    .child(div().child(if text.is_empty() {
                        "—".to_string()
                    } else {
                        text
                    }))
            })
            .when(!editing, |this| {
                this.child(div().child(if tab.is_some() {
                    format!("{}", current + 1)
                } else {
                    "—".to_string()
                }))
            })
            .into_any_element()
    }

    /// Zoom percentage control: a dropdown of presets, fit modes and a custom
    /// entry. Clicking the label opens the menu; the typed field is still
    /// reachable from "Enter zoom…" and keeps its keyboard handling.
    fn zoom_control(&self, theme: Theme, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let editing = self.zoom_edit.is_some();
        let open = self.zoom_menu;
        let mut pill = div()
            .id("zoom-control")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(theme::SPACE_1))
            .h(px(theme::CONTROL_H))
            .w(px(88.0))
            .flex_none()
            .px(px(theme::SPACE_2))
            .rounded(px(theme::RADIUS_CONTROL))
            .border_1()
            .border_color(if editing || open {
                theme.focus
            } else {
                theme.hairline
            })
            .bg(theme.titlebar)
            .text_size(px(theme::TEXT_PAGE))
            .font_features(tabular_numerals())
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.ink)
            .key_context("Zoom")
            .track_focus(&self.zoom_focus)
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    if this.zoom_edit.is_some() {
                        window.focus(&this.zoom_focus, cx);
                        return;
                    }
                    this.zoom_menu = !this.zoom_menu;
                    this.highlight_menu = false;
                    this.overflow_menu = false;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::zoom_key_down));
        if editing {
            let text = self.zoom_edit.clone().unwrap_or_default();
            pill = pill
                .child(caret_bar(theme))
                .child(div().child(if text.is_empty() {
                    "—".to_string()
                } else {
                    format!("{text}%")
                }));
        } else {
            pill = pill
                .child(div().child(format!("{:.0}%", zoom * 100.0)))
                .child(Icon::element(Icon::ChevronDown, 12.0, theme.muted));
        }

        div()
            .relative()
            .flex_none()
            .child(pill)
            .when(open, |this| {
                this.child(deferred(self.zoom_menu_el(theme, zoom, cx)).with_priority(20))
            })
            .into_any_element()
    }

    fn zoom_menu_el(&self, theme: Theme, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.tabs.get(self.active);
        let fit_width = tab
            .map(|t| t.zoom_mode == ZoomMode::FitWidth)
            .unwrap_or(false);
        let fit_page = tab
            .map(|t| t.zoom_mode == ZoomMode::FitPage)
            .unwrap_or(false);
        let fixed = tab.map(|t| t.zoom_mode == ZoomMode::Fixed).unwrap_or(false);

        let item = |id: String,
                    label: &'static str,
                    active: bool,
                    theme: Theme,
                    handler: Rc<MenuHandler>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(theme::SPACE_2))
                .h(px(26.0))
                .px(px(theme::SPACE_2))
                .flex_none()
                .rounded(px(6.0))
                .text_size(px(theme::TEXT_LABEL))
                .text_color(if active { theme.accent_text } else { theme.ink })
                .when(active, |this| this.bg(theme.accent_soft))
                .cursor_pointer()
                .hover(move |style| style.bg(theme.hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    handler(this, window, cx);
                    this.zoom_menu = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(10.0))
                        .flex_none()
                        .when(active, |this| {
                            this.child(div().size(px(4.0)).rounded_full().bg(theme.accent))
                        }),
                )
                .child(div().flex_1().child(label))
        };

        let lang = self.language;
        let fade = fade_in(self.zoom_menu_since, MENU_FADE_SECS, self.reduce_motion);
        let mut menu = super::chrome::popover(theme)
            .absolute()
            .top(px(theme::CONTROL_H + theme::SPACE_2))
            .right_0()
            .mt(px(-6.0 * (1.0 - fade)))
            .opacity(fade)
            .w(px(188.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(theme::SPACE_1))
            .child(
                div()
                    .px(px(theme::SPACE_2))
                    .pt(px(theme::SPACE_1))
                    .pb(px(theme::SPACE_1))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme.muted)
                    .child(i18n::pick(lang, "Zoom", "Zoom")),
            );
        for percent in ZOOM_PRESETS {
            let scale = percent as f32 / 100.0;
            let active = fixed && (zoom - scale).abs() < 0.005;
            menu = menu.child(item(
                format!("zoom-preset-{percent}"),
                match percent {
                    50 => "50%",
                    75 => "75%",
                    100 => "100%",
                    125 => "125%",
                    150 => "150%",
                    200 => "200%",
                    300 => "300%",
                    _ => "400%",
                },
                active,
                theme,
                Rc::new(move |this, window, cx| {
                    this.set_zoom(ZoomMode::Fixed, scale, None, window, cx)
                }),
            ));
        }
        menu = menu
            .child(menu_divider(theme))
            .child(item(
                "zoom-fit-width".to_string(),
                i18n::pick(lang, "Fit width", "Ajustar à largura"),
                fit_width,
                theme,
                Rc::new(|this, window, cx| {
                    this.set_zoom(ZoomMode::FitWidth, 1.0, None, window, cx)
                }),
            ))
            .child(item(
                "zoom-fit-page".to_string(),
                i18n::pick(lang, "Fit page", "Ajustar à página"),
                fit_page,
                theme,
                Rc::new(|this, window, cx| this.set_zoom(ZoomMode::FitPage, 1.0, None, window, cx)),
            ))
            .child(menu_divider(theme))
            .child(item(
                "zoom-custom".to_string(),
                i18n::pick(lang, "Enter zoom…", "Definir zoom…"),
                false,
                theme,
                Rc::new(move |this, window, cx| {
                    this.zoom_edit = Some(format!("{:.0}", zoom * 100.0));
                    this.zoom_fresh = true;
                    window.focus(&this.zoom_focus, cx);
                    cx.notify();
                }),
            ));
        menu.into_any_element()
    }

    fn more_button(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let button = with_tooltip(
            icon_button(
                "more-actions",
                Icon::More,
                if self.overflow_menu {
                    BtnState::Active
                } else {
                    BtnState::Idle
                },
                theme,
                cx.listener(|this, _, _, cx| {
                    this.overflow_menu = !this.overflow_menu;
                    this.zoom_menu = false;
                    this.highlight_menu = false;
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            i18n::pick(self.language, "More actions", "Mais ações"),
            None,
            theme,
        );
        div()
            .relative()
            .flex_none()
            .child(button)
            .when(self.overflow_menu, |this| {
                this.child(deferred(self.more_menu_el(theme, cx)).with_priority(20))
            })
            .into_any_element()
    }

    fn more_menu_el(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let has_doc = !self.tabs.is_empty();
        let page = self.tabs.get(self.active).map(|t| t.page).unwrap_or(0);
        let bookmarked = has_doc && self.is_bookmarked(page);
        let highlighted = self.selection_highlighted();
        let mode = self
            .tabs
            .get(self.active)
            .map(|t| t.mode)
            .unwrap_or(ReadingMode::Normal);

        let item = |id: &'static str,
                    label: &'static str,
                    shortcut: Option<String>,
                    active: bool,
                    theme: Theme,
                    handler: Rc<MenuHandler>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(theme::SPACE_2))
                .h(px(24.0))
                .px(px(theme::SPACE_2))
                .flex_none()
                .rounded(px(6.0))
                .text_size(px(theme::TEXT_LABEL))
                .text_color(if active { theme.accent_text } else { theme.ink })
                .when(active, |this| this.bg(theme.accent_soft))
                .cursor_pointer()
                .hover(move |style| style.bg(theme.hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    handler(this, window, cx);
                    this.overflow_menu = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(10.0))
                        .flex_none()
                        .when(active, |this| {
                            this.child(div().size(px(4.0)).rounded_full().bg(theme.accent))
                        }),
                )
                .child(div().flex_1().child(label))
                .when_some(shortcut, |this, sc| {
                    this.child(super::chrome::kbd(sc, theme.muted))
                })
        };

        let lang = self.language;
        let fade = fade_in(self.overflow_since, MENU_FADE_SECS, self.reduce_motion);
        let mut menu = super::chrome::popover(theme)
            .absolute()
            .top(px(theme::CONTROL_H + theme::SPACE_2))
            .right_0()
            .mt(px(-6.0 * (1.0 - fade)))
            .opacity(fade)
            .w(px(242.0))
            .child(item(
                "more-commands",
                i18n::pick(lang, "Commands…", "Comandos…"),
                Some(self.shortcuts.hint(Shortcut::OpenPalette)),
                false,
                theme,
                Rc::new(|this, window, cx| this.open_palette(&OpenPalette, window, cx)),
            ))
            .child(menu_divider(theme))
            .flex()
            .flex_col()
            .gap(px(0.0))
            .p(px(theme::SPACE_1))
            .child(
                div()
                    .px(px(theme::SPACE_2))
                    .pt(px(theme::SPACE_1))
                    .pb(px(theme::SPACE_1))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme.muted)
                    .child(i18n::pick(lang, "Page theme", "Tema da página")),
            );
        for candidate in ReadingMode::ALL {
            let selected = candidate == mode;
            let label = i18n::reading_mode_label(candidate, lang);
            menu = menu.child(item(
                match candidate {
                    ReadingMode::Normal => "mode-normal",
                    ReadingMode::Dim => "mode-dim",
                    ReadingMode::Dark => "mode-dark",
                    ReadingMode::Sepia => "mode-sepia",
                },
                label,
                None,
                selected,
                theme,
                Rc::new(move |this, _, cx| this.set_mode(candidate, cx)),
            ));
        }
        menu = menu
            .child(menu_divider(theme))
            .child(item(
                "more-fit-width",
                i18n::pick(lang, "Fit width", "Ajustar à largura"),
                Some("Ctrl 0".into()),
                false,
                theme,
                Rc::new(|this, window, cx| this.fit_width_action(&FitWidthAction, window, cx)),
            ))
            .child(item(
                "more-fit-page",
                i18n::pick(lang, "Fit page", "Ajustar à página"),
                None,
                false,
                theme,
                Rc::new(|this, window, cx| this.fit_page_action(&FitPageAction, window, cx)),
            ))
            .child(item(
                "more-copy-page-text",
                i18n::pick(lang, "Copy page text", "Copiar texto da página"),
                None,
                false,
                theme,
                Rc::new(|this, _, cx| this.copy_page_text(cx)),
            ))
            .child(item(
                "more-bookmark",
                if bookmarked {
                    i18n::pick(lang, "Remove bookmark", "Remover favorito")
                } else {
                    i18n::pick(lang, "Bookmark this page", "Favoritar esta página")
                },
                Some(self.shortcuts.hint(Shortcut::ToggleBookmark)),
                false,
                theme,
                Rc::new(|this, _, cx| this.toggle_bookmark(cx)),
            ))
            .child(item(
                "more-highlight",
                if highlighted {
                    i18n::pick(lang, "Remove highlight", "Remover destaque")
                } else {
                    i18n::pick(lang, "Highlight selection", "Destacar seleção")
                },
                Some(self.shortcuts.hint(Shortcut::ToggleHighlight)),
                false,
                theme,
                Rc::new(|this, _, cx| this.toggle_highlight(cx)),
            ))
            .child(menu_divider(theme))
            .child(item(
                "more-focus",
                i18n::pick(lang, "Focus mode", "Modo foco"),
                Some(self.shortcuts.hint(Shortcut::ToggleFocusMode)),
                false,
                theme,
                Rc::new(|this, window, cx| this.toggle_focus_mode(&ToggleFocusMode, window, cx)),
            ))
            .child(item(
                "more-fullscreen",
                i18n::pick(lang, "Fullscreen", "Tela cheia"),
                Some(self.shortcuts.hint(Shortcut::ToggleFullscreen)),
                false,
                theme,
                Rc::new(|this, window, cx| this.toggle_fullscreen(&ToggleFullscreen, window, cx)),
            ))
            .child(item(
                "more-open",
                i18n::pick(lang, "Open PDF…", "Abrir PDF…"),
                Some(self.shortcuts.hint(Shortcut::OpenDocument)),
                false,
                theme,
                Rc::new(|this, window, cx| this.pick_file(window, cx)),
            ))
            .child(item(
                "more-close-tab",
                i18n::pick(lang, "Close tab", "Fechar aba"),
                Some(self.shortcuts.hint(Shortcut::CloseTab)),
                false,
                theme,
                Rc::new(|this, _, cx| this.close_tab(this.active, cx)),
            ))
            .child(menu_divider(theme))
            .child(item(
                "more-settings",
                i18n::pick(lang, "Settings…", "Configurações…"),
                None,
                false,
                theme,
                Rc::new(|this, _, cx| {
                    this.settings_open = true;
                    cx.notify();
                }),
            ));
        menu.into_any_element()
    }

    pub(super) fn copy_page_text(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let page = tab.page;
        let whole = |text: &PageText| text.text_range(0, text.cells.len().saturating_sub(1) as u32);
        let copied = match tab.texts.get(&page) {
            Some(text) => whole(text),
            None => match tab.doc.extract_text(page) {
                Ok(text) => whole(&text),
                Err(_) => return,
            },
        };
        if !copied.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(copied));
        }
    }
}

fn toolbar_divider(theme: Theme) -> AnyElement {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .flex_none()
        .mx(px(theme::SPACE_1))
        .bg(theme.hairline)
        .into_any_element()
}

fn menu_divider(theme: Theme) -> AnyElement {
    div()
        .h(px(1.0))
        .mx(px(theme::SPACE_2))
        .my(px(2.0))
        .flex_none()
        .bg(theme.hairline)
        .into_any_element()
}
