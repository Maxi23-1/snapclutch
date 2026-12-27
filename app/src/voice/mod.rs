//! Saving a clip by saying so. It only listens while the user has switched it on and a game runs, it
//! only knows the user's phrases, and nothing leaves the computer.

#[cfg(not(windows))]
#[path = "none.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub use system::is_supported;

use crate::{
    app::{self, App},
    record::Why,
    util::{aside, lock},
};
use snapclutch_core::{AudioRole, VoiceSettings};
use std::sync::Mutex;
use system::Listener;

/// What a listener was made for.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    settings: VoiceSettings,
    /// The microphone of the recording, or the one of the system.
    device: Option<String>,
}

#[derive(Default)]
pub struct Voice(Mutex<Option<(Wanted, Listener)>>);

impl App {
    /// Starts or stops listening, as the settings and the game say.
    pub fn refresh_voice(&self) {
        let settings = self.settings();
        let is_on = settings.voice.enabled && self.games.playing().is_some() && is_supported();
        let wanted = (is_on && !settings.voice.phrases.is_empty()).then(|| {
            let mut tracks = settings.record.audio.iter();
            Wanted {
                device: tracks
                    .find(|track| track.role == AudioRole::Mic)
                    .and_then(|track| track.device.clone()),
                settings: settings.voice.clone(),
            }
        });
        let mut current = lock(&self.voice.0);
        if current.as_ref().map(|(of, _)| of) == wanted.as_ref() {
            return;
        }
        *current = None;
        let Some(wanted) = wanted else {
            return;
        };
        let handle = self.handle.clone();
        let phrases = wanted.settings.phrases.clone();
        let heard = move |phrase: usize| {
            let (handle, seconds) = (handle.clone(), phrases[phrase].seconds);
            aside("voice clip", move || {
                app::with(&handle, |app| {
                    if let Err(error) = app.save_clip(seconds, Why::ByItself) {
                        eprintln!("said, but not saved: {error:?}");
                    }
                })
            });
        };
        let texts = wanted
            .settings
            .phrases
            .iter()
            .map(|phrase| phrase.text.clone());
        let listener = Listener::start(
            texts.collect(),
            wanted.settings.confidence,
            wanted.device.clone(),
            Box::new(heard),
        );
        *current = Some((wanted, listener));
    }

    pub fn stop_listening(&self) {
        lock(&self.voice.0).take();
    }
}
