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
        "reader", "zoom", "pan", "sidebar", "search", "compact", "settings",
    ] {
        // Allow the GPU tiles, search extraction and animations to settle.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let ready = view.update_in(cx, |reader, _, _| {
                reader.tabs.first().is_some_and(|tab| {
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
                "pan" => {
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
                "search" => window.resize(size(px(720.0), px(520.0))),
                "compact" => {
                    reader.close_search(window, cx);
                    reader.settings_open = true;
                    cx.notify();
                }
                _ => {}
            }
            Ok(())
        })??;
    }
    Ok(())
}
