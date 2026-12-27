//! News for the window, which are skipped while there is none.

use crate::{app::App, window};
use serde::Serialize;
use tauri::{Emitter, Manager};

impl App {
    pub fn tell_window<T: Serialize + Clone>(&self, event: &str, payload: impl FnOnce() -> T) {
        if window::is_open(&self.handle) {
            // Fails only while the window is closing.
            let _ = self.handle.emit_to(window::MAIN, event, payload());
        }
    }

    pub fn is_window_in_front(&self) -> bool {
        let window = self.handle.get_webview_window(window::MAIN);
        window.is_some_and(|window| {
            window.is_focused().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
        })
    }
}
