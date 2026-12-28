//! How loud everything is right now, for the settings page. The system measures this anyway, so nothing
//! is recorded for it.

#[cfg(not(windows))]
#[path = "none.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub use system::programs;

use crate::{
    app::{self, App},
    util::{aside, lock},
    window,
};
use serde::Serialize;
use snapclutch_core::AudioRole;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};

/// Often enough for bars that move.
const LOOK_EVERY: Duration = Duration::from_millis(70);

/// A program that plays sound.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SoundProgram {
    pub program: String,
    pub name: String,
}

/// What to measure. Programs are file names in lower case.
#[derive(Clone, Debug, Default, PartialEq)]
struct Wanted {
    mic: Option<String>,
    game: Option<String>,
    app: Option<String>,
}

/// Peaks from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Peaks {
    game: f32,
    mic: f32,
    system: f32,
    app: f32,
}

impl Peaks {
    /// A program belongs to one track: the game, the chosen one, or everything else.
    #[cfg(any(windows, test))]
    fn add(&mut self, wanted: &Wanted, program: &str, peak: f32) {
        let is = |name: &Option<String>| name.as_deref() == Some(program);
        let role = if is(&wanted.game) {
            &mut self.game
        } else if is(&wanted.app) {
            &mut self.app
        } else {
            &mut self.system
        };
        *role = role.max(peak);
    }

    fn by_role(self) -> BTreeMap<&'static str, f32> {
        BTreeMap::from([
            ("game", self.game),
            ("mic", self.mic),
            ("system", self.system),
            ("app", self.app),
        ])
    }
}

/// Set to end the one who measures.
#[derive(Default)]
pub struct Levels(Mutex<Option<Arc<AtomicBool>>>);

impl App {
    pub fn watch_levels(&self, on: bool) {
        let mut current = lock(&self.levels.0);
        if on == current.is_some() {
            return;
        }
        if let Some(stop) = current.take() {
            stop.store(true, Relaxed);
        }
        if !on {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        *current = Some(stop.clone());
        let handle = self.handle.clone();
        aside("levels", move || {
            system::measure(
                || app::with(&handle, App::wanted_levels),
                |peaks| {
                    std::thread::sleep(LOOK_EVERY);
                    app::with(&handle, |app| app.tell_window("levels", || peaks.by_role()));
                    !stop.load(Relaxed) && window::is_open(&handle)
                },
            );
        });
    }

    fn wanted_levels(&self) -> Wanted {
        let record = self.settings().record;
        let track = |role| record.audio.iter().find(|track| track.role == role);
        let game = self.games.playing();
        let game = game.as_ref().and_then(|game| game.front.path.file_name());
        Wanted {
            mic: track(AudioRole::Mic).and_then(|track| track.device.clone()),
            game: game.map(|name| name.to_string_lossy().to_lowercase()),
            app: track(AudioRole::App)
                .and_then(|track| track.program.as_ref())
                .map(|name| name.to_lowercase()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_go_to_their_track() {
        let wanted = Wanted {
            game: Some("game.exe".into()),
            app: Some("discord.exe".into()),
            ..Wanted::default()
        };
        let mut peaks = Peaks::default();
        for (program, peak) in [
            ("game.exe", 0.5),
            ("game.exe", 0.2),
            ("a.exe", 0.1),
            ("b.exe", 0.3),
        ] {
            peaks.add(&wanted, program, peak);
        }
        peaks.add(&wanted, "discord.exe", 0.9);
        assert_eq!((peaks.game, peaks.system, peaks.app), (0.5, 0.3, 0.9));
        assert_eq!(peaks.by_role()["mic"], 0.0);
    }

    #[test]
    #[ignore = "needs a sound device"]
    fn the_system_measures() {
        println!("{:?}", programs());
        let mut looks = 0;
        system::measure(Wanted::default, |peaks| {
            std::thread::sleep(LOOK_EVERY);
            looks += 1;
            println!("{peaks:?}");
            looks < 20
        });
        assert_eq!(looks, 20);
    }
}
