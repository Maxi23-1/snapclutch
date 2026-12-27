//! Handing clips to other programs as files: through the clipboard, or by dragging them out.

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    util::{lock, Id},
    window::MAIN,
};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Puts files on the clipboard, to be pasted into a chat or a folder.
pub fn copy(files: &[PathBuf]) -> Result<()> {
    if files.is_empty() || !files.iter().all(|file| file.is_file()) {
        return Err(Kind::NotFound.into());
    }
    let mut clipboard = arboard::Clipboard::new().map_err(AppError::other)?;
    let copied = clipboard.set().file_list(files).map_err(AppError::other);
    // On Linux the program that copied has to stay around to hand it over.
    #[cfg(target_os = "linux")]
    std::mem::forget(clipboard);
    copied
}

/// Lets the system carry on a drag that left the window. Ends when the files are dropped. True if some
/// program took them.
pub async fn drag(handle: &AppHandle, ids: Vec<Id>) -> Result<bool> {
    let files = app::with(handle, |app: &App| app.clip_paths(&ids))?;
    let (done, dropped) = tokio::sync::oneshot::channel();
    let window = handle
        .get_webview_window(MAIN)
        .ok_or_else(AppError::not_found)?;
    handle.run_on_main_thread(move || {
        let done = std::sync::Mutex::new(Some(done));
        let finish = move |result: drag::DragResult, _| {
            if let Some(done) = lock(&done).take() {
                let _ = done.send(matches!(result, drag::DragResult::Dropped));
            }
        };
        let picture = drag::Image::Raw(include_bytes!("../icons/32x32.png").to_vec());
        #[cfg(target_os = "linux")]
        let Ok(window) = window.gtk_window() else {
            return;
        };
        // If it cannot start, `finish` is dropped, which ends the waiting below.
        let _ = drag::start_drag(
            &window,
            drag::DragItem::Files(files),
            picture,
            finish,
            drag::Options::default(),
        );
    })?;
    Ok(dropped.await.unwrap_or(false))
}
