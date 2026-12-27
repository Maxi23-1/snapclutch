//! Handing clips to other programs as files: through the clipboard, or by dragging them out.

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    names,
    util::{lock, Id},
    window::MAIN,
};
use snapclutch_core::Clip;
use snapclutch_media::{Cancel, Cut, Output};
use std::{fs, path::PathBuf};
use tauri::{AppHandle, Manager};

/// Larger clips are handed over as they are, because writing them again would take too long.
const LARGEST_TO_MIX: u64 = 3_000_000_000;

impl App {
    /// The files behind some clips. A clip has a sound for each source, and most players and chats only play
    /// the first. So these have one sound with everything in it, unless the `raw` files are wanted.
    pub fn files_to_share(&self, ids: &[Id], raw: bool) -> Result<Vec<PathBuf>> {
        let paths = self.clip_paths(ids)?;
        if raw {
            return Ok(paths);
        }
        let mut files = Vec::new();
        for id in ids {
            let clip = self.clip(id)?;
            files.push(self.mixed(&clip).unwrap_or_else(|error| {
                // Better one sound than no clip at all.
                eprintln!("could not mix the sounds: {error:?}");
                clip.path
            }));
        }
        Ok(files)
    }

    fn mixed(&self, clip: &Clip) -> Result<PathBuf> {
        if clip.tracks.len() < 2 || clip.bytes > LARGEST_TO_MIX {
            return Ok(clip.path.clone());
        }
        let name = names::safe(&clip.title);
        let name = if name.is_empty() { "Clip" } else { &name };
        let folder = self.paths.shared().join(&clip.id);
        let file = folder.join(format!("{name}.mp4"));
        let ffmpeg = self.ffmpeg()?;
        self.once(&format!("mixed-{}", clip.id), &file, || {
            fs::create_dir_all(&folder)?;
            let info = snapclutch_media::probe(&ffmpeg, &clip.path)?;
            // The usual output keeps the pictures as they are, so this takes a moment only.
            let output = Output {
                codec: clip.codec,
                ..Output::default()
            };
            let cut = Cut::whole(&clip.path, &info);
            let cancel = Cancel::default();
            snapclutch_media::trim(&ffmpeg, &cut, &output, &file, &cancel, &mut |_| ())?;
            Ok(())
        })?;
        Ok(file)
    }
}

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
pub async fn drag(handle: &AppHandle, files: Vec<PathBuf>) -> Result<bool> {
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
