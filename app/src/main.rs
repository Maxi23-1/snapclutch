#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod cli;
mod clock;
mod commands;
mod detectors;
mod downloads;
mod editor;
mod error;
mod events;
mod exports;
mod forecast;
mod games;
mod hardware;
mod hotkeys;
mod images;
mod jobs;
mod leave;
mod leftovers;
mod levels;
mod library;
mod names;
mod notice;
mod paths;
mod recommend;
mod record;
mod screenshots;
mod settings;
mod share;
mod snap;
mod store;
mod timing;
mod tools;
mod tray;
mod trouble;
mod updates;
mod util;
mod voice;
mod window;

fn main() {
    timing::begin();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    app::run(cli::Request::parse(&arguments));
}
