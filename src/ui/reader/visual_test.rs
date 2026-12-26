//! Opt-in checks against the native renderer, independent of desktop input.
use super::*;

impl ReaderView {
    pub(crate) fn run_visual_test(window: &Window, cx: &Context<Self>) {
        cx.spawn_in(window, async move |view, cx| {
            if let Err(error) = capture_reader(view, cx).await {
                eprintln!("Visual test failed: {error:#}");
                std::process::exit(1);
            }
            cx.update(|_, app| app.quit()).ok();
        })
        .detach();
    }
}

async fn capture_reader(
    view: WeakEntity<ReaderView>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/visual-tests");
    std::fs::create_dir_all(&output)?;
    let mut before_pan = 0.0;
    for name in [
        "reader",
        "zoom",
        "pan",
        "idle",
        "sidebar",
        "search",
        "compact",
        "commands",
        "dismissed",
        "filter",
        "status",
        "more",
        "settings",
        "square-settings",
        "soft-settings",
        "shortcuts",
        "record",
        "conflict",
        "overwritten",
        "assigned",
        "old-binding",
        "new-binding",
        "rebound",
        "jump",
        "jump-input",
        "page-three",
        "theme-picker",
        "theme-preview",
        "cancelled",
        "light-picker",
        "light",
        "wide",
        "medium",
        "narrow",
        "second-tab",
        "third-tab",
        "restored-tab",
        "empty",
        "empty-commands",
    ] {
        if name == "idle" {
            cx.background_executor()
                .timer(Duration::from_millis(2700))
                .await;
        }
        // Allow the GPU tiles, search extraction and animations to settle.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let ready = view.update_in(cx, |reader, _, _| {
                name.starts_with("empty")
                    || reader.tabs.get(reader.active).is_some_and(|tab| {
                        !tab.images.is_empty()
                            && tab.in_flight.is_empty()
                            && tab.zoom_anim.is_none()
                            && tab.zoom_deadline.is_none()
                            && !reader.scrolling
                            && !reader.rail_scrolling
                            && reader.rail_anim.is_none()
                            && (!reader.search.open || !reader.search.hits.is_empty())
                    })
            })?;
            if ready {
                break;
            }
            anyhow::ensure!(Instant::now() < deadline, "{name} never settled");
        }
        let frame = cx.update(|window, _| window.render_to_image())??;
        frame.save(output.join(format!("{name}.png")))?;
        println!("Captured {name} ({} x {})", frame.width(), frame.height());
        let keys: &[&str] = match name {
            "compact" | "dismissed" => &["ctrl-k"],
            "commands" => &["escape"],
            "filter" => &["t", "h", "e", "m", "e", "down", "down", "enter"],
            "settings" => &["escape", "ctrl-k", "s", "q", "u", "a", "r", "e", "enter"],
            "square-settings" => &["escape", "ctrl-k", "s", "o", "f", "t", "enter"],
            "soft-settings" => &[
                "escape", "ctrl-k", "r", "o", "u", "n", "d", "e", "d", "enter",
            ],
            "record" => &["ctrl-f"],
            "conflict" => &["enter"],
            "overwritten" => &["ctrl-p"],
            "assigned" | "rebound" => &["escape"],
            "old-binding" => &["ctrl-k"],
            "new-binding" => &["ctrl-p"],
            "jump" => &["ctrl-g"],
            "jump-input" => &["3", "enter"],
            "page-three" | "cancelled" => &["ctrl-shift-a"],
            "theme-picker" => &["down"],
            "theme-preview" => &["escape"],
            "light-picker" => &["z", "i", "n", "c", "enter"],
            "empty" => &["ctrl-k"],
            _ => &[],
        };
        for key in keys {
            let stroke = Keystroke::parse(key)?;
            cx.update(|window, app| window.dispatch_keystroke(stroke, app))?;
        }
        view.update_in(cx, |reader, window, cx| -> anyhow::Result<()> {
            match name {
                "reader" => reader.set_zoom(ZoomMode::Fixed, 2.5, None, window, cx),
                "zoom" => {
                    before_pan = reader.tabs[0].offset_x;
                    reader.on_wheel(
                        &ScrollEvent {
                            delta: ScrollDelta::Lines(point(-4.0, 0.0)),
                            ..Default::default()
                        },
                        window,
                        cx,
                    );
                }
                "pan" => anyhow::ensure!(
                    reader.statusbar(Theme::dark()).is_some(),
                    "No floating position after pan"
                ),
                "idle" => {
                    anyhow::ensure!(
                        reader.statusbar(Theme::dark()).is_none(),
                        "Idle status stayed visible"
                    );
                    anyhow::ensure!(
                        reader.tabs[0].offset_x > before_pan,
                        "horizontal pan failed"
                    );
                    reader.reset_zoom(&ResetZoom, window, cx);
                    if !reader.rail_open {
                        reader.toggle_rail(&ToggleRail, window, cx);
                    }
                }
                "sidebar" => {
                    anyhow::ensure!(reader.rail_visible(), "sidebar did not open");
                    reader.search_open(&SearchOpen, window, cx);
                    reader.search.query = "Sample".into();
                    reader.search.caret = reader.search.query.len();
                    reader.search_refresh_for_active(true, cx);
                    reader.set_sidebar_tab(SidebarTab::Search, cx);
                }
                "search" => {
                    anyhow::ensure!(
                        reader.statusbar(Theme::dark()).is_some(),
                        "Completed search lost its status"
                    );
                    window.resize(size(px(720.0), px(520.0)));
                }
                "compact" | "dismissed" => {
                    anyhow::ensure!(reader.palette.is_some(), "Ctrl+K did not open commands")
                }
                "commands" => {
                    anyhow::ensure!(
                        reader.palette.is_none()
                            && reader.search.open
                            && reader.search_focus.is_focused(window),
                        "Escape leaked into search"
                    );
                    reader.close_search(window, cx);
                }
                "filter" => anyhow::ensure!(
                    reader.palette.is_none() && reader.tabs[0].mode == ReadingMode::Dim,
                    "palette filtering or navigation failed"
                ),
                "status" => {
                    reader.overflow_menu = true;
                    cx.notify();
                }
                "more" => {
                    reader.overflow_menu = false;
                    reader.settings_open = true;
                    cx.notify();
                }
                "settings" | "square-settings" | "soft-settings" => {
                    let expected = match name {
                        "settings" => theme::CornerStyle::Square,
                        "square-settings" => theme::CornerStyle::Soft,
                        _ => theme::CornerStyle::Rounded,
                    };
                    anyhow::ensure!(
                        reader.palette.is_none()
                            && reader.snapshot_state().corner_style == expected,
                        "Corner command did not select {expected:?}"
                    );
                    if expected == theme::CornerStyle::Rounded {
                        reader.edit_shortcuts(window, cx);
                    } else {
                        reader.settings_open = true;
                        cx.notify();
                    }
                }
                "shortcuts" => {
                    reader.shortcut_editor.as_mut().unwrap().recording =
                        Some(Shortcut::OpenPalette);
                    cx.notify();
                }
                "record" => anyhow::ensure!(
                    reader.shortcut_editor.as_ref().unwrap().recording.is_some()
                        && !reader.search.open,
                    "Conflicting shortcut leaked into search"
                ),
                "conflict" => {
                    let saved = reader.snapshot_state();
                    reader.shortcuts = shortcuts::Bindings::load(&saved.shortcuts, cx);
                    anyhow::ensure!(
                        reader.shortcuts.hint(Shortcut::OpenPalette) == "Ctrl F"
                            && reader.shortcuts.hint(Shortcut::SearchOpen) == "Ctrl K",
                        "Overwrite failed"
                    );
                    reader.shortcut_editor.as_mut().unwrap().recording =
                        Some(Shortcut::OpenPalette);
                    cx.notify();
                }
                "overwritten" => {
                    let json = serde_json::to_string(&reader.snapshot_state())?;
                    let saved: SavedState = serde_json::from_str(&json)?;
                    reader.shortcuts = shortcuts::Bindings::load(&saved.shortcuts, cx);
                    anyhow::ensure!(
                        reader.shortcuts.hint(Shortcut::OpenPalette) == "Ctrl P",
                        "Shortcut did not persist"
                    );
                }
                "old-binding" => {
                    anyhow::ensure!(
                        reader.palette.is_none() && reader.search.open,
                        "Displaced Find shortcut was not reassigned"
                    );
                    reader.close_search(window, cx);
                }
                "new-binding" => {
                    anyhow::ensure!(reader.palette.is_some(), "New shortcut not active")
                }
                "rebound" => reader.shortcuts = shortcuts::Bindings::load(&Default::default(), cx),
                "jump" => anyhow::ensure!(reader.palette.is_some(), "Ctrl+G failed"),
                "page-three" => anyhow::ensure!(reader.tabs[0].page == 2, "Page jump failed"),
                "theme-picker" => anyhow::ensure!(
                    reader
                        .palette
                        .as_ref()
                        .and_then(palette::Palette::preview)
                        .is_some_and(|kind| kind != reader.themes.current(window.appearance())),
                    "Preview did not change"
                ),
                "theme-preview" => anyhow::ensure!(
                    reader.palette.is_none() && reader.themes.is_default(),
                    "Cancelled theme was saved"
                ),
                "light-picker" => anyhow::ensure!(
                    reader.palette.is_none()
                        && reader.themes.current(window.appearance()) == ThemeKind::Zinc,
                    "Theme selection failed"
                ),
                "light" => window.resize(size(px(1600.0), px(830.0))),
                "wide" => window.resize(size(px(1100.0), px(720.0))),
                "medium" => window.resize(size(px(800.0), px(600.0))),
                "narrow" | "second-tab" => {
                    let doc = Document::open(reader.tabs[0].doc.path().to_owned())?;
                    let id = reader.next_id;
                    reader.next_id += 1;
                    reader.tabs.push(Tab::new(id, doc));
                    reader.select_tab(reader.tabs.len() - 1, cx);
                }
                "third-tab" => {
                    anyhow::ensure!(reader.tabs[0].images.is_empty(), "cold tab retained images");
                    anyhow::ensure!(
                        reader.tabs[1].image_bytes <= WARM_TAB_BYTES,
                        "warm cache exceeded budget"
                    );
                    reader.close_tab(2, cx);
                    reader.close_tab(1, cx);
                }
                "restored-tab" => {
                    anyhow::ensure!(reader.tabs[0].page == 2, "lost tab position");
                    reader.close_tab(0, cx);
                    anyhow::ensure!(reader.pool.is_none(), "pool retained after last close");
                }
                "empty" => anyhow::ensure!(reader.palette.is_some(), "Empty commands failed"),
                _ => {}
            }
            Ok(())
        })??;
    }
    Ok(())
}
