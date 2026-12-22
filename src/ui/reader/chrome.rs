//! Shared chrome controls: icon buttons, raised toolbar buttons, labelled
//! buttons, tooltips, the text caret and search steppers. Every control in the
//! frame is built here so hover, pressed, active, disabled and focused states
//! stay identical across the title bar, toolbar, sidebar and status bar.

use std::time::Duration;

use gpui::prelude::{FluentBuilder, InteractiveElement};
use gpui::*;

use super::icons::Icon;
use crate::theme::{self, Theme};

/// A tiny view used as the body of a GPUI tooltip.
pub struct TipView {
    label: SharedString,
    shortcut: Option<SharedString>,
    theme: Theme,
}

impl Render for TipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        div()
            .flex()
            .items_center()
            .gap(px(theme::SPACE_3))
            .px(px(theme::SPACE_2))
            .py(px(4.0))
            .rounded(px(theme.radii.control()))
            .bg(theme.surface_raised)
            .border_1()
            .border_color(theme.hairline)
            .shadow_md()
            .text_size(px(theme::TEXT_CAPTION))
            .child(div().text_color(theme.ink).child(self.label.clone()))
            .when_some(self.shortcut.clone(), |this, shortcut| {
                this.child(kbd(shortcut, theme.muted, theme.radii))
            })
    }
}

/// Attach a styled tooltip showing `label` (and an optional shortcut hint).
pub fn with_tooltip(
    element: Stateful<Div>,
    label: impl Into<SharedString>,
    shortcut: Option<String>,
    theme: Theme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let shortcut: Option<SharedString> = shortcut.map(SharedString::from);
    element.tooltip(move |_window, cx| {
        let view = cx.new(|_| TipView {
            label: label.clone(),
            shortcut: shortcut.clone(),
            theme,
        });
        view.into()
    })
}

/// Tooltip variant with an explicit show delay for window-caption buttons.
pub fn with_tooltip_delay(
    element: Stateful<Div>,
    label: impl Into<SharedString>,
    theme: Theme,
    delay: Duration,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    element
        .tooltip(move |_window, cx| {
            let view = cx.new(|_| TipView {
                label: label.clone(),
                shortcut: None,
                theme,
            });
            view.into()
        })
        .tooltip_show_delay(delay)
}

/// Visual state of a chrome button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnState {
    /// Enabled, at rest.
    Idle,
    /// Enabled and toggled on (fit mode active, bookmarked, …).
    Active,
    /// Not available; rendered muted without hover or click wiring.
    Disabled,
}

#[derive(Clone, Copy)]
enum ButtonVariant {
    Ghost,
    Surface,
}

fn icon_button_impl(
    id: ElementId,
    icon: Icon,
    state: BtnState,
    variant: ButtonVariant,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let raised = matches!(variant, ButtonVariant::Surface);
    let active = state == BtnState::Active;
    let enabled = state != BtnState::Disabled;
    let color = match (active, enabled) {
        (true, _) if raised => theme.ink,
        (true, _) => theme.accent_text,
        (false, true) => theme.ink,
        (false, false) => theme.muted,
    };
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(theme::CONTROL_W))
        .h(px(theme::CONTROL_H))
        .flex_none()
        .rounded(px(theme.radii.control()))
        .text_color(color)
        .child(Icon::element(icon, theme::ICON_SIZE, color));
    if active {
        el = el.bg(if raised {
            theme.surface_raised
        } else {
            theme.accent_dim
        });
    } else if raised && enabled {
        el = el.bg(theme.surface);
    }
    if enabled {
        let hover_bg = if active {
            if raised {
                theme.surface_raised
            } else {
                theme.accent_dim
            }
        } else if raised {
            theme.surface_raised
        } else {
            theme.hover
        };
        let press_bg = if active {
            theme.accent_dim
        } else {
            theme.pressed
        };
        el = el
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .active(move |style| style.bg(press_bg))
            .on_click(on_click);
    } else {
        el = el.opacity(0.5);
    }
    el
}

/// Build an icon-only button with consistent hover/pressed/active styling.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    state: BtnState,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    icon_button_impl(
        id.into(),
        icon,
        state,
        ButtonVariant::Ghost,
        theme,
        on_click,
    )
}

/// Icon-only toolbar button with a secondary surface at rest, matching the
/// raised controls in the reference toolbar.
pub fn raised_icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    state: BtnState,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    icon_button_impl(
        id.into(),
        icon,
        state,
        ButtonVariant::Surface,
        theme,
        on_click,
    )
}

/// Build a text button (used for dialogs and empty states).
pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme::SPACE_2))
        .h(px(theme::CONTROL_H))
        .px(px(theme::SPACE_3))
        .flex_none()
        .rounded(px(theme.radii.control()))
        .text_size(px(theme::TEXT_LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.ink)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.hover))
        .active(move |style| style.bg(theme.pressed))
        .on_click(on_click)
        .child(div().whitespace_nowrap().child(label.into()))
}

/// The thin text caret shown inside the search field and the page/zoom fields.
pub fn caret_bar(theme: Theme) -> AnyElement {
    div()
        .flex_none()
        .w(px(1.5))
        .h(px(14.0))
        .rounded(px(theme.radii.scale(1.0)))
        .bg(theme.accent)
        .into_any_element()
}

/// Previous / next match button inside the search field. Step controls are
/// compact so a query, options, count and steppers all fit in the bar.
pub fn step_button(
    id: &'static str,
    icon: Icon,
    enabled: bool,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let color = if enabled { theme.ink } else { theme.muted };
    let el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .flex_none()
        .rounded(px(theme.radii.control()))
        .text_color(color)
        .child(Icon::element(icon, 14.0, color));
    if enabled {
        el.cursor_pointer()
            .hover(move |style| style.bg(theme.hover))
            .active(move |style| style.bg(theme.pressed))
            .on_click(on_click)
    } else {
        el.opacity(0.45)
    }
}

pub(super) fn kbd(label: impl Into<SharedString>, ink: Rgba, radii: theme::CornerStyle) -> Div {
    let label: SharedString = label.into();
    div()
        .flex_none()
        .rounded(px(radii.small()))
        .border_1()
        .border_color(Rgba { a: 0.28, ..ink })
        .px(px(5.0))
        .py(px(1.0))
        .text_size(px(theme::TEXT_CAPTION))
        .font_features(super::tabular_numerals())
        .text_color(ink)
        .child(label)
}

pub(super) fn commands_button(
    theme: Theme,
    shortcut: String,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("commands-button")
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(theme::CONTROL_H))
        .px(px(8.0))
        .rounded(px(theme.radii.control()))
        .text_size(px(theme::TEXT_LABEL))
        .text_color(theme.ink)
        .cursor_pointer()
        .hover(move |s| s.bg(theme.hover))
        .active(move |s| s.bg(theme.pressed))
        .on_click(click)
        .child("Commands")
        .child(kbd(shortcut, theme.muted, theme.radii))
}

pub(super) fn popover(theme: Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(theme.radii.panel()))
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.hairline)
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(super) fn segment(id: impl Into<ElementId>, active: bool, theme: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(0.0))
        .rounded(px(theme.radii.control()))
        .cursor_pointer()
        .when(active, |d| d.bg(theme.accent_dim))
        .when(!active, |d| d.hover(move |s| s.bg(theme.hover)))
}
