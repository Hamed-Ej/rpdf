//! Reader shortcuts. Keep navigation and editing keys scoped to their original contexts.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shortcut {
    OpenPalette,
    OpenDocument,
    CloseTab,
    SearchOpen,
    JumpToPage,
    ToggleRail,
    ToggleBookmark,
    ToggleHighlight,
    ToggleFocusMode,
    ToggleFullscreen,
    ToggleNight,
    PickTheme,
}

impl Shortcut {
    const ALL: [Self; 12] = [
        Self::OpenPalette,
        Self::OpenDocument,
        Self::CloseTab,
        Self::SearchOpen,
        Self::JumpToPage,
        Self::ToggleRail,
        Self::ToggleBookmark,
        Self::ToggleHighlight,
        Self::ToggleFocusMode,
        Self::ToggleFullscreen,
        Self::ToggleNight,
        Self::PickTheme,
    ];
    fn spec(self) -> (&'static str, &'static str) {
        match self {
            Self::OpenPalette => ("open-palette", "ctrl-k"),
            Self::OpenDocument => ("open-document", "ctrl-o"),
            Self::CloseTab => ("close-tab", "ctrl-w"),
            Self::SearchOpen => ("search-open", "ctrl-f"),
            Self::JumpToPage => ("jump-to-page", "ctrl-g"),
            Self::ToggleRail => ("toggle-rail", "ctrl-b"),
            Self::ToggleBookmark => ("toggle-bookmark", "ctrl-d"),
            Self::ToggleHighlight => ("toggle-highlight", "ctrl-shift-h"),
            Self::ToggleFocusMode => ("toggle-focus-mode", "ctrl-shift-f"),
            Self::ToggleFullscreen => ("toggle-fullscreen", "f11"),
            Self::ToggleNight => ("toggle-night", "ctrl-shift-d"),
            Self::PickTheme => ("pick-theme", "ctrl-shift-a"),
        }
    }
    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::OpenPalette => i18n::pick(lang, "Commands", "Comandos"),
            Self::OpenDocument => i18n::pick(lang, "Open PDF", "Abrir PDF"),
            Self::CloseTab => i18n::pick(lang, "Close tab", "Fechar aba"),
            Self::SearchOpen => i18n::pick(lang, "Find in document", "Pesquisar no documento"),
            Self::JumpToPage => i18n::pick(lang, "Go to page", "Ir para página"),
            Self::ToggleRail => i18n::pick(lang, "Toggle sidebar", "Alternar barra lateral"),
            Self::ToggleBookmark => i18n::pick(lang, "Toggle bookmark", "Alternar favorito"),
            Self::ToggleHighlight => i18n::pick(lang, "Toggle highlight", "Alternar destaque"),
            Self::ToggleFocusMode => i18n::pick(lang, "Focus mode", "Modo foco"),
            Self::ToggleFullscreen => i18n::pick(lang, "Fullscreen", "Tela cheia"),
            Self::ToggleNight => i18n::pick(lang, "Toggle dark pages", "Alternar páginas escuras"),
            Self::PickTheme => i18n::pick(lang, "Pick app theme", "Escolher tema do app"),
        }
    }
    fn action(self) -> Box<dyn Action> {
        match self {
            Self::OpenPalette => Box::new(OpenPalette),
            Self::OpenDocument => Box::new(OpenDocument),
            Self::CloseTab => Box::new(CloseTab),
            Self::SearchOpen => Box::new(SearchOpen),
            Self::JumpToPage => Box::new(JumpToPage),
            Self::ToggleRail => Box::new(ToggleRail),
            Self::ToggleBookmark => Box::new(ToggleBookmark),
            Self::ToggleHighlight => Box::new(ToggleHighlight),
            Self::ToggleFocusMode => Box::new(ToggleFocusMode),
            Self::ToggleFullscreen => Box::new(ToggleFullscreen),
            Self::ToggleNight => Box::new(ToggleNight),
            Self::PickTheme => Box::new(PickTheme),
        }
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    pub(super) overrides: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) recording: Option<Shortcut>,
    error: Option<AssignmentError>,
}

#[derive(Debug, Clone, Copy)]
enum AssignmentError {
    Invalid,
    Reserved,
    Conflict(Shortcut),
}

impl Bindings {
    fn install(&self, cx: &mut App) {
        let context = std::rc::Rc::new(KeyBindingContextPredicate::parse("Rpdf").unwrap());
        let bindings = Shortcut::ALL.map(|item| {
            KeyBinding::load(
                self.key(item),
                item.action(),
                Some(context.clone()),
                false,
                None,
                cx,
            )
            .expect("validated shortcut")
        });
        // ReaderView owns the application's only keymap.
        cx.clear_key_bindings();
        cx.bind_keys(bindings);
        cx.bind_keys([
            KeyBinding::new("ctrl-t", OpenDocument, Some("Rpdf")),
            KeyBinding::new("ctrl-tab", NextTab, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-tab", PrevTab, Some("Rpdf")),
            KeyBinding::new("right", NextPage, Some("Rpdf")),
            KeyBinding::new("down", NextPage, Some("Rpdf")),
            KeyBinding::new("left", PrevPage, Some("Rpdf")),
            KeyBinding::new("up", PrevPage, Some("Rpdf")),
            KeyBinding::new("pagedown", NextPage, Some("Rpdf")),
            KeyBinding::new("pageup", PrevPage, Some("Rpdf")),
            KeyBinding::new("home", FirstPage, Some("Rpdf")),
            KeyBinding::new("end", LastPage, Some("Rpdf")),
            KeyBinding::new("ctrl-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl-+", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl-shift-=", ZoomIn, Some("Rpdf")),
            KeyBinding::new("ctrl--", ZoomOut, Some("Rpdf")),
            KeyBinding::new("ctrl-0", ResetZoom, Some("Rpdf")),
            KeyBinding::new("alt-left", GoBack, Some("Rpdf")),
            KeyBinding::new("ctrl-c", CopySelection, Some("Rpdf")),
            KeyBinding::new("ctrl-a", SelectAll, Some("Rpdf")),
            KeyBinding::new("escape", Dismiss, Some("Rpdf")),
            KeyBinding::new("up", RailUp, Some("Rail")),
            KeyBinding::new("down", RailDown, Some("Rail")),
            KeyBinding::new("enter", RailActivate, Some("Rail")),
            KeyBinding::new("escape", RailDismiss, Some("Rail")),
            KeyBinding::new("escape", SearchDismiss, Some("Search")),
            KeyBinding::new("enter", SearchNext, Some("Search")),
            KeyBinding::new("shift-enter", SearchPrev, Some("Search")),
            KeyBinding::new("up", SearchPrev, Some("Search")),
            KeyBinding::new("down", SearchNext, Some("Search")),
            KeyBinding::new("left", SearchLeft, Some("Search")),
            KeyBinding::new("right", SearchRight, Some("Search")),
            KeyBinding::new("home", SearchHome, Some("Search")),
            KeyBinding::new("end", SearchEnd, Some("Search")),
            KeyBinding::new("backspace", SearchBackspace, Some("Search")),
            KeyBinding::new("delete", SearchDelete, Some("Search")),
            KeyBinding::new("ctrl-a", SearchSelectAll, Some("Search")),
            KeyBinding::new("ctrl-c", SearchCopy, Some("Search")),
            KeyBinding::new("ctrl-v", SearchPaste, Some("Search")),
            KeyBinding::new("backspace", PillBackspace, Some("Pill")),
            KeyBinding::new("enter", PillCommit, Some("Pill")),
            KeyBinding::new("escape", PillCancel, Some("Pill")),
        ]);
    }

    fn key(&self, item: Shortcut) -> &str {
        let (id, default) = item.spec();
        self.overrides.get(id).map_or(default, String::as_str)
    }

    pub(super) fn hint(&self, item: Shortcut) -> String {
        self.key(item)
            .split('-')
            .map(|part| match part {
                "ctrl" => "Ctrl".into(),
                "shift" => "Shift".into(),
                "alt" => "Alt".into(),
                _ => part.to_ascii_uppercase(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(super) fn matches(&self, item: Shortcut, key: &Keystroke) -> bool {
        chord(key).as_deref() == Some(self.key(item))
    }

    pub(super) fn load(saved: &BTreeMap<String, String>, cx: &mut App) -> Self {
        let mut result = Self::default();
        for item in Shortcut::ALL {
            let (id, default) = item.spec();
            if let Some(raw) = saved.get(id)
                && let Ok(stroke) = Keystroke::parse_with_os(raw, cx.platform_info().os)
                && let Some(key) = chord(&stroke)
                && key != default
                && !reserved(&key)
            {
                result.overrides.insert(id.into(), key);
            }
        }
        // A stale file can contain duplicate bindings or a missing half of a swap.
        while let Some(item) = Shortcut::ALL.into_iter().find(|&item| {
            result.overrides.contains_key(item.spec().0)
                && result.conflict(item, result.key(item)).is_some()
        }) {
            result.overrides.remove(item.spec().0);
        }
        result.install(cx);
        result
    }

    fn conflict(&self, item: Shortcut, key: &str) -> Option<Shortcut> {
        Shortcut::ALL
            .into_iter()
            .find(|&other| item != other && self.key(other) == key)
    }

    fn assign(&mut self, item: Shortcut, key: String) -> Result<(), AssignmentError> {
        if reserved(&key) {
            return Err(AssignmentError::Reserved);
        }
        if let Some(other) = self.conflict(item, &key) {
            return Err(AssignmentError::Conflict(other));
        }
        self.store(item, key);
        Ok(())
    }

    fn swap(&mut self, item: Shortcut, other: Shortcut) {
        let previous = self.key(item).to_owned();
        self.store(item, self.key(other).to_owned());
        self.store(other, previous);
    }

    fn store(&mut self, item: Shortcut, key: String) {
        let (id, default) = item.spec();
        if key == default {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.into(), key);
        }
    }
}

fn reserved(key: &str) -> bool {
    matches!(
        key,
        "ctrl-a"
            | "ctrl-c"
            | "ctrl-v"
            | "ctrl-x"
            | "ctrl-z"
            | "ctrl-y"
            | "ctrl-t"
            | "ctrl-0"
            | "alt-f4"
    )
}

// Do not let ordinary typing, AltGr or navigation keys trigger a reader action.
fn chord(stroke: &Keystroke) -> Option<String> {
    let m = stroke.modifiers;
    let key = stroke.key.to_ascii_lowercase();
    let function = matches!(
        key.as_str(),
        "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12"
    );
    let letter_or_digit = key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric();
    if m.platform
        || m.function
        || (m.control && m.alt)
        || !(function || (letter_or_digit && (m.control || m.alt)))
    {
        return None;
    }
    let prefix = if m.control {
        "ctrl-"
    } else if m.alt {
        "alt-"
    } else {
        ""
    };
    Some(format!(
        "{prefix}{}{key}",
        if m.shift { "shift-" } else { "" }
    ))
}

impl ReaderView {
    pub(super) fn edit_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcut_editor = Some(Editor::default());
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn save_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.shortcuts.install(cx);
        self.persist_state();
        self.shortcut_editor = Some(Editor::default());
        cx.notify();
    }

    fn set_shortcut(&mut self, item: Shortcut, key: String, cx: &mut Context<Self>) {
        match self.shortcuts.assign(item, key) {
            Ok(()) => self.save_shortcuts(cx),
            Err(error) => {
                self.shortcut_editor = Some(Editor {
                    recording: Some(item),
                    error: Some(error),
                });
                cx.notify();
            }
        }
    }

    fn overwrite_shortcut(&mut self, cx: &mut Context<Self>) {
        if let Some(Editor {
            recording: Some(item),
            error: Some(AssignmentError::Conflict(other)),
        }) = &self.shortcut_editor
        {
            self.shortcuts.swap(*item, *other);
            self.save_shortcuts(cx);
        }
    }

    pub(super) fn shortcut_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.shortcut_editor else {
            return;
        };
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        if event.keystroke.key == "escape" {
            self.shortcut_editor = editor.recording.map(|_| Editor::default());
        } else if event.keystroke.key == "enter"
            && matches!(editor.error, Some(AssignmentError::Conflict(_)))
        {
            self.overwrite_shortcut(cx);
        } else if let Some(item) = editor.recording {
            if let Some(key) = chord(&event.keystroke) {
                self.set_shortcut(item, key, cx);
            } else {
                editor.error = Some(AssignmentError::Invalid);
            }
        }
        cx.notify();
    }

    pub(super) fn shortcut_dialog(
        &self,
        editor: &Editor,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::chrome::{kbd, popover, text_button};
        let lang = self.language;
        let mut rows = div().flex().flex_col().gap(px(1.0));
        for item in Shortcut::ALL {
            let (id, default) = item.spec();
            let label = item.label(lang);
            let recording = editor.recording == Some(item);
            let changed = self.shortcuts.key(item) != default;
            let hint = if recording {
                i18n::pick(lang, "Press keys…", "Pressione as teclas…").into()
            } else {
                self.shortcuts.hint(item)
            };
            let row = div()
                .flex()
                .items_center()
                .h(px(28.0))
                .gap(px(6.0))
                .child(
                    div()
                        .id(id)
                        .flex()
                        .flex_1()
                        .items_center()
                        .h_full()
                        .px(px(8.0))
                        .rounded(px(theme::RADIUS_CONTROL))
                        .cursor_pointer()
                        .when(recording, |d| {
                            d.bg(t.accent_dim).border_1().border_color(t.focus)
                        })
                        .when(!recording, |d| d.hover(move |s| s.bg(t.hover)))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            r.shortcut_editor = Some(Editor {
                                recording: (!recording).then_some(item),
                                error: None,
                            });
                            cx.notify();
                        }))
                        .child(div().flex_1().child(label))
                        .child(kbd(
                            hint,
                            if recording || changed {
                                t.accent_text
                            } else {
                                t.ink
                            },
                        )),
                )
                .child(div().w(px(48.0)).when(changed, |d| {
                    d.child(
                        div()
                            .id(format!("reset-{id}"))
                            .text_color(t.accent_text)
                            .cursor_pointer()
                            .on_click(cx.listener(move |r, _, _, cx| {
                                r.set_shortcut(item, default.into(), cx)
                            }))
                            .child(i18n::pick(lang, "Reset", "Redefinir")),
                    )
                }));
            rows = rows.child(row);
        }
        let help = match (editor.recording, editor.error) {
            (Some(item), Some(AssignmentError::Conflict(other))) => {
                let line = |action: Shortcut, key: Shortcut| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(action.label(lang))
                        .child(kbd(self.shortcuts.hint(key), t.ink))
                };
                div()
                    .flex()
                    .items_center()
                    .p(px(8.0))
                    .gap(px(8.0))
                    .bg(t.surface)
                    .rounded(px(theme::RADIUS_CONTROL))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(div().text_color(t.muted).child(i18n::pick(
                                lang,
                                "Shortcut in use. Swap these bindings?",
                                "Atalho em uso. Trocar essas combinações?",
                            )))
                            .child(line(item, other))
                            .child(line(other, item)),
                    )
                    .child(
                        div()
                            .id("overwrite-shortcut")
                            .rounded(px(theme::RADIUS_CONTROL))
                            .cursor_pointer()
                            .bg(t.accent)
                            .text_color(t.accent_ink)
                            .hover(|style| style.opacity(0.9))
                            .px(px(10.0))
                            .py(px(6.0))
                            .on_click(cx.listener(|r, _, _, cx| r.overwrite_shortcut(cx)))
                            .child(i18n::pick(lang, "Overwrite", "Substituir")),
                    )
                    .child(text_button(
                        "cancel-overwrite",
                        i18n::pick(lang, "Cancel", "Cancelar"),
                        t,
                        cx.listener(|r, _, _, cx| {
                            r.shortcut_editor = Some(Editor::default());
                            cx.notify();
                        }),
                    ))
            }
            (_, error) => div()
                .text_color(if error.is_some() { t.danger } else { t.muted })
                .child(match error {
                    Some(AssignmentError::Reserved) => i18n::pick(
                        lang,
                        "This shortcut is reserved for editing or navigation.",
                        "Este atalho é reservado para edição ou navegação.",
                    ),
                    Some(AssignmentError::Invalid) => i18n::pick(
                        lang,
                        "Use Ctrl or Alt with a letter or digit, or press F1–F12.",
                        "Use Ctrl ou Alt com uma letra ou número, ou pressione F1–F12.",
                    ),
                    _ if editor.recording.is_some() => i18n::pick(
                        lang,
                        "Press a new shortcut, or Esc to cancel.",
                        "Pressione um novo atalho ou Esc para cancelar.",
                    ),
                    _ => i18n::pick(
                        lang,
                        "Click a row, then press Ctrl or Alt with a letter or digit, or F1–F12.",
                        "Clique em uma linha e pressione Ctrl ou Alt com uma letra ou número, ou F1–F12.",
                    ),
                }),
        };
        let panel = popover(t)
            .w(px(490.0))
            .p(px(12.0))
            .gap(px(8.0))
            .text_size(px(theme::TEXT_LABEL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::pick(lang, "Keyboard shortcuts", "Atalhos de teclado")),
                    )
                    .when(!self.shortcuts.overrides.is_empty(), |d| {
                        d.child(text_button(
                            "reset-shortcuts",
                            i18n::pick(lang, "Reset all", "Redefinir tudo"),
                            t,
                            cx.listener(|r, _, _, cx| {
                                r.shortcuts = Bindings::default();
                                r.save_shortcuts(cx);
                            }),
                        ))
                    })
                    .child(text_button(
                        "done-shortcuts",
                        i18n::pick(lang, "Done", "Concluído"),
                        t,
                        cx.listener(|r, _, _, cx| {
                            r.shortcut_editor = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(help)
            .child(rows);
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(rgba(0x00000066))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|r, _, _, cx| {
                    r.shortcut_editor = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Bindings, Shortcut, chord, reserved};
    use gpui::Keystroke;
    #[test]
    fn overwrite_exchanges_bindings_and_is_reversible() {
        let mut b = Bindings::default();
        let (a, c) = (Shortcut::SearchOpen, Shortcut::OpenPalette);
        b.swap(a, c);
        assert_eq!(b.key(a), "ctrl-k");
        assert_eq!(b.key(c), "ctrl-f");
        b.swap(a, c);
        assert!(b.overrides.is_empty());
    }

    #[test]
    fn defaults_are_unique_and_recordable() {
        let bindings = Bindings::default();
        for item in Shortcut::ALL {
            let key = item.spec().1;
            assert_eq!(chord(&Keystroke::parse(key).unwrap()).as_deref(), Some(key));
            assert!(!reserved(key));
            assert!(bindings.conflict(item, key).is_none());
        }
    }
    #[test]
    fn recording_preserves_text_and_navigation() {
        for key in ["a", "tab", "escape", "enter", "up", "shift-a", "ctrl-alt-p"] {
            assert!(chord(&Keystroke::parse(key).unwrap()).is_none(), "{key}");
        }
        let mut bindings = Bindings::default();
        for key in ["ctrl-c", "ctrl-t", "ctrl-v", "alt-f4", "ctrl-f"] {
            assert!(bindings.assign(Shortcut::OpenPalette, key.into()).is_err());
        }
        assert!(bindings.overrides.is_empty());
    }
    #[test]
    fn changing_and_restoring_releases_previous_key() {
        let mut b = Bindings::default();
        b.assign(Shortcut::OpenPalette, "ctrl-p".into()).unwrap();
        assert_eq!(b.hint(Shortcut::OpenPalette), "Ctrl P");
        b.assign(Shortcut::JumpToPage, "ctrl-k".into()).unwrap();
        assert!(b.assign(Shortcut::OpenPalette, "ctrl-k".into()).is_err());
        b.assign(Shortcut::JumpToPage, "ctrl-g".into()).unwrap();
        b.assign(Shortcut::OpenPalette, "ctrl-k".into()).unwrap();
        assert!(b.overrides.is_empty());
    }
}
