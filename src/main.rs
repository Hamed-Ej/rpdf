#![recursion_limit = "4096"]
// Release builds are GUI apps: without this Windows attaches a console window
// when the executable is launched from Explorer or a shortcut.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod document;
mod i18n;
mod platform;
mod state;
mod text;
mod theme;
mod ui;
mod update;

fn main() {
    app::run();
}
