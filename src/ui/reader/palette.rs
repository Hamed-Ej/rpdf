//! Searchable reader actions, open documents and outline destinations.
use super::icons::Icon;
use super::*;
const VISIBLE: usize = 8;

#[derive(Clone, Copy)]
enum Command {
    Run(fn(&mut ReaderView, &mut Window, &mut Context<ReaderView>)),
    Page(usize),
    Tab(usize),
    Mode(ReadingMode),
    Theme(ThemeKind),
    Appearance(theme::Appearance),
    Zoom(u16),
}

struct Entry {
    label: String,
    icon: Icon,
    hint: String,
    command: Command,
}

impl Entry {
    fn new(
        label: impl Into<String>,
        icon: Icon,
        hint: impl Into<String>,
        command: Command,
    ) -> Self {
        Self {
            label: label.into(),
            icon,
            hint: hint.into(),
            command,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Picker {
    #[default]
    Commands,
    Themes,
    Pages,
}

#[derive(Default)]
pub(super) struct Palette {
    picker: Picker,
    return_focus: Option<FocusHandle>,
    query: String,
    entries: Vec<Entry>,
    selected: usize,
    start: usize,
}

impl Palette {
    pub(super) fn preview(&self) -> Option<ThemeKind> {
        match self.entries.get(self.selected)?.command {
            Command::Theme(kind) => Some(kind),
            _ => None,
        }
    }

    fn step(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.entries.len().saturating_sub(1));
        self.start = self
            .start
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(VISIBLE));
    }
}

fn rank(label: &str, query: &str) -> Option<usize> {
    let label = label.to_lowercase();
    if label == query {
        Some(0)
    } else if label.starts_with(query) {
        Some(1)
    } else if label.contains(query) {
        Some(2)
    } else if query.split_whitespace().all(|word| label.contains(word)) {
        Some(3)
    } else {
        None
    }
}

fn page_number(query: &str, count: usize) -> Option<usize> {
    let n = query
        .strip_prefix("page ")
        .or_else(|| query.strip_prefix("página "))
        .or_else(|| query.strip_prefix("pagina "))
        .unwrap_or(query)
        .trim()
        .parse::<usize>()
        .ok()?;
    (1..=count).contains(&n).then(|| n - 1)
}

impl ReaderView {
    pub(super) fn open_palette(
        &mut self,
        _: &OpenPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_picker(Picker::Commands, window, cx);
    }

    pub(super) fn pick_theme(
        &mut self,
        _: &PickTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_picker(Picker::Themes, window, cx);
    }

    pub(super) fn jump_to_page(
        &mut self,
        _: &JumpToPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tabs.is_empty() {
            self.open_picker(Picker::Pages, window, cx);
        }
    }

    fn open_picker(&mut self, picker: Picker, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open || self.external_link.is_some() {
            return;
        }
        self.overflow_menu = false;
        self.highlight_menu = false;
        self.zoom_menu = false;
        self.palette = Some(Palette {
            picker,
            return_focus: window.focused(cx),
            ..Default::default()
        });
        window.focus(&self.focus_handle, cx);
        self.filter_commands(String::new());
        if picker == Picker::Themes {
            self.theme_anim = None;
            let current = self.themes.current(window.appearance());
            if let Some(p) = &mut self.palette
                && let Some(i) = p
                    .entries
                    .iter()
                    .position(|e| matches!(e.command,Command::Theme(k) if k==current))
            {
                p.step(i as isize);
            }
        }
        cx.notify();
    }

    fn filter_commands(&mut self, query: String) {
        let needle = query.trim().to_lowercase();
        let picker = self.palette.as_ref().map_or(Picker::Commands, |p| p.picker);
        let mut entries = match picker {
            Picker::Commands => self.commands(&needle),
            Picker::Themes => ThemeKind::PAIRS
                .into_iter()
                .flat_map(|(dark, light)| [dark, light])
                .map(|kind| {
                    Entry::new(
                        kind.label(),
                        Icon::Book,
                        if kind.is_dark() {
                            i18n::pick(self.language, "Dark", "Escuro")
                        } else {
                            i18n::pick(self.language, "Light", "Claro")
                        },
                        Command::Theme(kind),
                    )
                })
                .collect(),
            Picker::Pages => Vec::new(),
        };
        if !needle.is_empty() {
            entries.retain(|entry| rank(&entry.label, &needle).is_some());
            entries.sort_by_cached_key(|entry| rank(&entry.label, &needle));
        }
        if picker != Picker::Themes
            && let Some(tab) = self.tabs.get(self.active)
            && let Some(page) = page_number(&needle, tab.doc.page_count())
        {
            entries.insert(
                0,
                Entry::new(
                    match self.language {
                        Language::En => format!("Go to page {}", page + 1),
                        Language::PtBr => format!("Ir para página {}", page + 1),
                    },
                    Icon::Page,
                    "",
                    Command::Page(page),
                ),
            );
        }
        self.palette = Some(Palette {
            picker,
            return_focus: self.palette.take().and_then(|p| p.return_focus),
            query,
            entries,
            ..Default::default()
        });
    }

    fn commands(&self, needle: &str) -> Vec<Entry> {
        let lang = self.language;
        let mut entries = Vec::new();

        entries.push(Entry::new(
            i18n::pick(lang, "Open PDF", "Abrir PDF"),
            Icon::FolderOpen,
            self.shortcuts.hint(Shortcut::OpenDocument),
            Command::Run(|r, w, cx| r.pick_file(w, cx)),
        ));

        entries.push(Entry::new(
            i18n::pick(lang, "Keyboard shortcuts", "Atalhos de teclado"),
            Icon::More,
            "",
            Command::Run(|r, w, cx| r.edit_shortcuts(w, cx)),
        ));
        entries.push(Entry::new(
            i18n::pick(
                lang,
                "Settings and app themes",
                "Configurações e temas do app",
            ),
            Icon::More,
            "",
            Command::Run(|r, _, _| r.settings_open = true),
        ));

        if let Some(tab) = self.tabs.get(self.active) {
            entries.push(Entry::new(
                i18n::pick(lang, "Find in document", "Pesquisar no documento"),
                Icon::Search,
                self.shortcuts.hint(Shortcut::SearchOpen),
                Command::Run(|r, w, cx| r.search_open(&SearchOpen, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Fit width", "Ajustar à largura"),
                Icon::FitWidth,
                "Ctrl 0",
                Command::Run(|r, w, cx| r.fit_width_action(&FitWidthAction, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Fit page", "Ajustar à página"),
                Icon::FitPage,
                "",
                Command::Run(|r, w, cx| r.fit_page_action(&FitPageAction, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Toggle focus mode", "Alternar modo foco"),
                Icon::Focus,
                self.shortcuts.hint(Shortcut::ToggleFocusMode),
                Command::Run(|r, w, cx| r.toggle_focus_mode(&ToggleFocusMode, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Toggle fullscreen", "Alternar tela cheia"),
                Icon::Fullscreen,
                self.shortcuts.hint(Shortcut::ToggleFullscreen),
                Command::Run(|r, w, cx| r.toggle_fullscreen(&ToggleFullscreen, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Copy page text", "Copiar texto da página"),
                Icon::FileText,
                "",
                Command::Run(|r, _, cx| r.copy_page_text(cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "First page", "Primeira página"),
                Icon::ChevronFirst,
                "Home",
                Command::Run(|r, w, cx| r.first_page(&FirstPage, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Last page", "Última página"),
                Icon::ChevronLast,
                "End",
                Command::Run(|r, w, cx| r.last_page(&LastPage, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Zoom in", "Aumentar zoom"),
                Icon::Zoom,
                "Ctrl +",
                Command::Run(|r, w, cx| r.zoom_in(&ZoomIn, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Zoom out", "Diminuir zoom"),
                Icon::Minus,
                "Ctrl -",
                Command::Run(|r, w, cx| r.zoom_out(&ZoomOut, w, cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Toggle bookmark", "Alternar favorito"),
                Icon::Bookmark,
                self.shortcuts.hint(Shortcut::ToggleBookmark),
                Command::Run(|r, _, cx| r.toggle_bookmark(cx)),
            ));

            entries.push(Entry::new(
                i18n::pick(lang, "Go back", "Voltar"),
                Icon::ChevronLeft,
                "Alt Left",
                Command::Run(|r, w, cx| r.go_back(&GoBack, w, cx)),
            ));

            if !self.focus_mode && !self.fullscreen {
                entries.push(Entry::new(
                    i18n::pick(lang, "Toggle sidebar", "Alternar barra lateral"),
                    Icon::List,
                    self.shortcuts.hint(Shortcut::ToggleRail),
                    Command::Run(|r, w, cx| r.toggle_rail(&ToggleRail, w, cx)),
                ));
            }
            entries.push(Entry::new(
                i18n::pick(lang, "Go to page", "Ir para página"),
                Icon::Page,
                self.shortcuts.hint(Shortcut::JumpToPage),
                Command::Run(|r, w, cx| r.jump_to_page(&JumpToPage, w, cx)),
            ));
            entries.push(Entry::new(
                i18n::pick(lang, "Close tab", "Fechar aba"),
                Icon::Close,
                self.shortcuts.hint(Shortcut::CloseTab),
                Command::Run(|r, _, cx| r.close_tab(r.active, cx)),
            ));
            entries.push(Entry::new(
                i18n::pick(lang, "Toggle highlight", "Alternar destaque"),
                Icon::Highlighter,
                self.shortcuts.hint(Shortcut::ToggleHighlight),
                Command::Run(|r, _, cx| r.toggle_highlight(cx)),
            ));
            for percent in super::toolbar::ZOOM_PRESETS {
                entries.push(Entry::new(
                    match lang {
                        Language::En => format!("Zoom to {percent}%"),
                        Language::PtBr => format!("Zoom em {percent}%"),
                    },
                    Icon::Zoom,
                    "",
                    Command::Zoom(percent),
                ));
            }
            for bookmark in self.active_bookmarks() {
                if (1..=tab.doc.page_count()).contains(&bookmark.page) {
                    entries.push(Entry::new(
                        match lang {
                            Language::En => format!("Bookmark · Page {}", bookmark.page),
                            Language::PtBr => format!("Favorito · Página {}", bookmark.page),
                        },
                        Icon::Bookmark,
                        "",
                        Command::Page(bookmark.page - 1),
                    ));
                }
            }
            for mode in ReadingMode::ALL {
                entries.push(Entry::new(
                    match lang {
                        Language::En => {
                            format!("Page theme · {}", i18n::reading_mode_label(mode, lang))
                        }
                        Language::PtBr => {
                            format!("Tema da página · {}", i18n::reading_mode_label(mode, lang))
                        }
                    },
                    Icon::Page,
                    "",
                    Command::Mode(mode),
                ));
            }
            for (i, other) in self.tabs.iter().enumerate() {
                if i != self.active {
                    entries.push(Entry::new(
                        other.name.to_string(),
                        Icon::FileText,
                        i18n::pick(lang, "Switch tab", "Trocar aba"),
                        Command::Tab(i),
                    ));
                }
            }
            if !needle.is_empty() {
                for heading in tab.doc.outline() {
                    if let Some(page) = heading.page
                        && rank(&heading.title, needle).is_some()
                    {
                        entries.push(Entry::new(
                            heading.title.to_string(),
                            Icon::List,
                            match lang {
                                Language::En => format!("Page {}", page + 1),
                                Language::PtBr => format!("Página {}", page + 1),
                            },
                            Command::Page(page),
                        ));
                    }
                }
            }
        }
        entries.push(Entry::new(
            i18n::pick(lang, "Pick app theme", "Escolher tema do app"),
            Icon::Book,
            self.shortcuts.hint(Shortcut::PickTheme),
            Command::Run(|r, w, cx| r.pick_theme(&PickTheme, w, cx)),
        ));
        for mode in [
            theme::Appearance::System,
            theme::Appearance::Light,
            theme::Appearance::Dark,
        ] {
            let label = i18n::appearance_label(mode, lang);
            entries.push(Entry::new(
                match lang {
                    Language::En => format!("Appearance · {label}"),
                    Language::PtBr => format!("Aparência · {label}"),
                },
                Icon::Book,
                "",
                Command::Appearance(mode),
            ));
        }
        entries
    }

    fn cancel_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.palette.take().and_then(|p| p.return_focus) {
            window.focus(&focus, cx);
        }
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        match command {
            Command::Run(action) => action(self, window, cx),
            Command::Page(page) => self.navigate_to(page, window, cx),
            Command::Tab(index) => self.select_tab(index, cx),
            Command::Mode(mode) => self.set_mode(mode, cx),
            Command::Zoom(percent) => self.set_zoom(
                ZoomMode::Fixed,
                f32::from(percent) / 100.0,
                None,
                window,
                cx,
            ),
            Command::Appearance(mode) => self.apply_themes(
                theme::ThemePreferences {
                    mode,
                    ..self.themes
                },
                window,
                cx,
            ),
            Command::Theme(kind) => {
                let mut next = self.themes;
                next.select(kind);
                if next.current(window.appearance()) != kind {
                    next.mode = if kind.is_dark() {
                        theme::Appearance::Dark
                    } else {
                        theme::Appearance::Light
                    };
                }
                self.themes = next;
                self.persist_state();
            }
        }
        cx.notify();
    }

    pub(super) fn palette_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.palette.as_mut() else {
            return;
        };
        cx.stop_propagation();
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" => self.cancel_palette(window, cx),
            _ if self.shortcuts.matches(Shortcut::OpenPalette, key) => {
                self.cancel_palette(window, cx)
            }
            "up" => p.step(-1),
            "down" => p.step(1),
            "pageup" => p.step(-(VISIBLE as isize)),
            "pagedown" => p.step(VISIBLE as isize),
            "enter" => {
                if let Some(entry) = p.entries.get(p.selected) {
                    let command = entry.command;
                    self.run_command(command, window, cx);
                }
            }
            _ => {
                let mut query = p.query.clone();
                if key.key == "backspace" {
                    query.pop();
                } else if key.modifiers.control && key.key == "v" {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        query.extend(text.chars().filter(|c| !c.is_control()).take(128));
                    }
                } else if !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.platform
                    && let Some(text) = &key.key_char
                {
                    query.extend(text.chars().filter(|c| !c.is_control()));
                }
                if query != p.query {
                    self.filter_commands(query);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn command_palette(&self, t: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let lang = self.language;
        let prompt = match p.picker {
            Picker::Themes => i18n::pick(lang, "Preview an app theme", "Visualizar um tema do app"),
            Picker::Pages => i18n::pick(lang, "Enter a page number", "Digite o número da página"),
            Picker::Commands => i18n::pick(
                lang,
                "Search commands, tabs, headings or page number",
                "Buscar comandos, abas, tópicos ou número da página",
            ),
        };
        let mut list = div().flex().flex_col().p(px(6.0)).gap(px(2.0));
        for (i, entry) in p.entries.iter().enumerate().skip(p.start).take(VISIBLE) {
            let active = i == p.selected;
            let command = entry.command;
            list = list.child(
                div()
                    .id(("command", i))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .cursor_pointer()
                    .when(active, |d| d.bg(t.accent_dim).text_color(t.accent_text))
                    .when(!active, |d| d.hover(move |s| s.bg(t.hover)))
                    .on_click(cx.listener(move |r, _, w, cx| r.run_command(command, w, cx)))
                    .child(
                        entry
                            .icon
                            .element(16.0, if active { t.accent_text } else { t.muted }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .child(entry.label.clone()),
                    )
                    .when(!entry.hint.is_empty(), |row| {
                        row.child(super::chrome::kbd(entry.hint.clone(), t.muted))
                    }),
            );
        }
        if p.entries.is_empty() {
            list = list.child(div().p(px(14.0)).text_color(t.muted).child(
                if p.picker == Picker::Pages {
                    let count = self.tabs[self.active].doc.page_count();
                    match lang {
                        Language::En => format!("Pages 1–{count}"),
                        Language::PtBr => format!("Páginas 1–{count}"),
                    }
                } else {
                    i18n::pick(lang, "No matches", "Sem resultados").to_string()
                },
            ));
        }
        let panel = super::chrome::popover(t)
            .w(px(500.0))
            .bg(t.toolbar)
            .text_size(px(13.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(46.0))
                    .gap(px(10.0))
                    .px(px(16.0))
                    .border_b_1()
                    .border_color(t.hairline)
                    .child(Icon::Search.element(17.0, t.muted))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w(px(0.0))
                            .when(!p.query.is_empty(), |d| {
                                d.child(div().min_w(px(0.0)).truncate().child(p.query.clone()))
                            })
                            .child(super::chrome::caret_bar(t))
                            .when(p.query.is_empty(), |d| {
                                d.child(div().text_color(t.muted).child(prompt))
                            }),
                    )
                    .child(super::chrome::kbd("Esc", t.muted)),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .border_t_1()
                    .border_color(t.hairline)
                    .px(px(16.0))
                    .py(px(9.0))
                    .text_color(t.muted)
                    .text_size(px(11.0))
                    .child(i18n::pick(
                        lang,
                        "↑ ↓  Navigate      Enter  Run",
                        "↑ ↓  Navegar      Enter  Executar",
                    ))
                    .child(format!(
                        "{} / {}",
                        (p.selected + 1).min(p.entries.len()),
                        p.entries.len()
                    )),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(72.0))
                .bg(rgba(0x00000066))
                .occlude()
                .on_scroll(cx.listener(|r, e: &ScrollEvent, _, cx| {
                    let dy = match e.delta {
                        ScrollDelta::Lines(v) => v.y,
                        ScrollDelta::Pixels(v) => v.y.as_f32(),
                    };
                    if let Some(p) = &mut r.palette
                        && dy != 0.0
                    {
                        p.step(if dy > 0.0 { -1 } else { 1 });
                        cx.notify();
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|r, _, window, cx| {
                        r.cancel_palette(window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Entry, Icon, Palette, page_number, rank};

    #[test]
    fn exact_and_prefix_matches_rank_first() {
        assert_eq!(rank("Fit page", "fit page"), Some(0));
        assert!(rank("Fit width", "fit") < rank("Page fit", "fit"));
        assert_eq!(rank("Toggle focus mode", "mode focus"), Some(3));
        assert_eq!(rank("Fit width", "bookmark"), None);
    }

    #[test]
    fn page_targets_are_one_based_and_bounded() {
        assert_eq!(page_number("page 3", 3), Some(2));
        assert_eq!(page_number("1", 3), Some(0));
        for invalid in ["0", "4", "page", "-1"] {
            assert_eq!(page_number(invalid, 3), None);
        }
    }
    #[test]
    fn selection_stays_visible() {
        let mut p = Palette::default();
        p.step(1);
        assert_eq!(p.selected, 0);
        p.entries = (0..20)
            .map(|i| Entry::new("page", Icon::Page, "", Command::Page(i)))
            .collect();
        p.step(25);
        assert_eq!((p.selected, p.start), (19, 12));
        p.step(-15);
        assert_eq!((p.selected, p.start), (4, 4));
    }
}
