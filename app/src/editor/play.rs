//! Playing the project. The sound is the clock: the window draws the pictures that belong to what is
//! being heard.

use crate::{
    app::{self, App},
    error::Result,
    util::{aside, lock},
};
use serde::Serialize;
use snapclutch_playback::{Engine, Play, Settings};
use snapclutch_studio::{Mixer, Region};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

const NAME: &str = "editor";
/// How often the window hears where the sound is.
const TELL_EVERY: Duration = Duration::from_millis(50);
/// Longest time until the first sound, for devices that sleep.
const STARTS_WITHIN: Duration = Duration::from_secs(2);
/// Short enough to feel immediate, long enough not to click.
const FADE: f32 = 0.03;

#[derive(Default)]
pub struct Player {
    /// Made for the first sound, because it holds a thread and a device.
    engine: Mutex<Option<Engine>>,
    playing: Mutex<Option<Playing>>,
}

#[derive(Clone, Copy)]
struct Playing {
    id: u64,
    at: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Playhead {
    playing: bool,
    at: f64,
}

/// Where to stand after the sound has ended by itself.
fn rest_at(last: f64, end: f64) -> f64 {
    // Farther away, it did not end but failed.
    if end - last < 0.5 {
        end
    } else {
        last
    }
}

impl Player {
    fn start(&self, play: Play, mixer: Mixer) -> u64 {
        let mut engine = lock(&self.engine);
        let engine = engine.get_or_insert_with(|| Engine::new(Settings::default(), |_| ()));
        engine.stop_sound(NAME, FADE);
        engine.play_stream(play, Box::new(mixer))
    }

    fn position(&self, id: u64) -> Option<f64> {
        let engine = lock(&self.engine);
        let now = engine.as_ref()?.now_playing();
        let sound = now.into_iter().find(|sound| sound.id == id)?;
        Some(f64::from(sound.position))
    }

    /// Gives the device back.
    pub fn rest(&self) {
        let engine = lock(&self.engine).take();
        drop(engine);
    }
}

impl App {
    pub fn play_project(&self, at: f64, region: Option<Region>) -> Result<()> {
        let open = self.editor.open()?;
        let length = open.project().length();
        let at = if at.is_finite() {
            at.clamp(0.0, length)
        } else {
            0.0
        };
        let play = Play {
            sound: NAME.to_owned(),
            path: PathBuf::new(),
            gain: 1.0,
            start: at as f32,
            looping: false,
            duration: Some(length as f32),
        };
        let player = &self.editor.player;
        let id = player.start(play, Mixer::new(open.live.clone(), at, region));
        *lock(&player.playing) = Some(Playing { id, at });
        self.tell_window("playhead", || Playhead { playing: true, at });
        let end = region.map_or(length, |region| region.to.min(length));
        let handle = self.handle.clone();
        aside("playhead", move || {
            let begun = Instant::now();
            let mut was_heard = false;
            loop {
                std::thread::sleep(TELL_EVERY);
                let goes_on = app::with(&handle, |app| {
                    app.follow_sound(id, end, was_heard || begun.elapsed() > STARTS_WITHIN)
                });
                match goes_on {
                    Some(heard) => was_heard |= heard,
                    None => return,
                }
            }
        });
        Ok(())
    }

    /// Tells the window where the sound is, and says whether it was heard. `None` once it is over.
    fn follow_sound(&self, id: u64, end: f64, should_be_there: bool) -> Option<bool> {
        let player = &self.editor.player;
        let position = player.position(id);
        let mut playing = lock(&player.playing);
        let current = playing.as_mut().filter(|playing| playing.id == id)?;
        match position {
            Some(at) => {
                current.at = at.min(end);
                let at = current.at;
                drop(playing);
                self.tell_window("playhead", || Playhead { playing: true, at });
                Some(true)
            }
            None if !should_be_there => Some(false),
            None => {
                let at = rest_at(current.at, end);
                *playing = None;
                drop(playing);
                self.tell_window("playhead", || Playhead { playing: false, at });
                None
            }
        }
    }

    pub fn stop_playing(&self) {
        let player = &self.editor.player;
        let Some(playing) = lock(&player.playing).take() else {
            return;
        };
        let at = player.position(playing.id).unwrap_or(playing.at);
        if let Some(engine) = &*lock(&player.engine) {
            engine.stop_sound(NAME, FADE);
        }
        self.tell_window("playhead", || Playhead { playing: false, at });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rests_at_the_end_unless_the_sound_failed() {
        assert_eq!(rest_at(9.8, 10.0), 10.0);
        assert_eq!(rest_at(10.4, 10.0), 10.0);
        assert_eq!(rest_at(3.0, 10.0), 3.0);
    }
}
