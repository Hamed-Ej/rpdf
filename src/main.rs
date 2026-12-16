#![recursion_limit = "4096"]

mod app;
mod document;
mod platform;
mod state;
mod text;
mod theme;
mod ui;

fn main() {
    app::run();
}
