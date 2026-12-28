//! Recordings that a crash or a power cut ended. The files play up to the last seconds, but nobody put them
//! into the library. A note next to the library says which one was being written.

use crate::{
    app::App,
    error::{Kind, Result},
    store,
    util::{lock, now_ms},
};
use serde::{Deserialize, Serialize};
use snapclutch_core::{AudioTrackConfig, ClipKind};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Note {
    path: PathBuf,
    title: String,
    game: Option<String>,
    created: u64,
    audio: Vec<AudioTrackConfig>,
}

impl App {
    fn recording_note(&self) -> PathBuf {
        self.paths.root.join("recording.json")
    }

    /// Call when a full recording begins.
    pub(super) fn note_recording(
        &self,
        path: &Path,
        title: String,
        game: Option<String>,
        audio: &[AudioTrackConfig],
    ) {
        let note = Note {
            path: path.to_owned(),
            title,
            game,
            created: now_ms(),
            audio: audio.to_vec(),
        };
        if let Err(error) = store::save(&self.recording_note(), &note) {
            eprintln!("a crash would lose sight of this recording: {error}");
        }
    }

    /// Call when it is in the library, or was never made.
    pub(super) fn drop_recording_note(&self) {
        let _ = fs::remove_file(self.recording_note());
        // The one before it is a backup of something that is over.
        let _ = fs::remove_file(self.recording_note().with_extension("json.bak"));
    }

    /// Puts the recording of a run that ended badly into the library. Without the tools it waits for them,
    /// because an unfinished file does not say by itself how long it is.
    pub fn rescue_recording(&self) -> Result<()> {
        // Reading the file takes a while, and whoever comes meanwhile would not find it in the library yet. The note is
        // gone when it is their turn.
        let _one = lock(&self.recorder.rescuing);
        if !self.recording_note().exists() {
            return Ok(());
        }
        let note: Note = store::load(&self.recording_note());
        if self.recorder.is_unfinished(&note.path) {
            // It is being recorded right now.
            return Ok(());
        }
        if note.path.is_file() && !self.knows_file(&note.path)? {
            let made = self.adopt(&note.path, |clip| {
                clip.kind = ClipKind::Recording;
                clip.title = note.title;
                clip.game = note.game;
                clip.created = note.created;
                let names: Vec<String> =
                    clip.tracks.iter().map(|track| track.name.clone()).collect();
                clip.tracks = super::save::tracks(&names, &note.audio);
            });
            match made {
                Err(error) if error.kind == Kind::NeedsTools => return Err(error),
                Err(error) => eprintln!("a recording could not be rescued: {error:?}"),
                Ok(clip) => eprintln!("rescued a recording of {:.0} s", clip.duration),
            }
        }
        self.drop_recording_note();
        Ok(())
    }
}
