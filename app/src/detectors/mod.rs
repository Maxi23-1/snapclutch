//! Saves a clip by itself when a game reports something worth keeping.
//!
//! Only games that tell this officially, on this computer and to anybody who asks. The memory and the
//! files of a game are never read. Nothing here runs unless the user chose events for the game.

mod counter_strike;
mod http;
mod league;

use crate::{
    app::{self, App},
    record::Why,
    util::{is_safe_id, lock, new_id},
};
use std::{
    fs, io,
    path::PathBuf,
    sync::{
        mpsc::{channel, RecvTimeoutError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// What follows an event belongs to the clip too.
const AFTER: Duration = Duration::from_secs(6);
/// Events this close to each other end up in one clip.
const LONGEST: Duration = Duration::from_secs(25);
/// Seconds of the clip before the first event.
const BEFORE: u32 = 14;

/// Reads what one game says about itself.
trait Detector: Send + Sync {
    /// Id of the game.
    fn game(&self) -> &'static str;
    /// Events it can report, by the name that the window has a text for.
    fn events(&self) -> &'static [&'static str];
    /// Sets the game up to be watched, or takes that back.
    fn prepare(&self, _: &Setup, _on: bool) -> io::Result<()> {
        Ok(())
    }
    /// Tells `report` about everything until `stop` is set.
    fn watch(&self, setup: &Setup, stop: &Stop, report: &dyn Fn(&'static str));
    /// Makes [`Self::watch`] return soon, if it cannot look at `stop` while it waits.
    fn wake(&self) {}
}

fn detectors() -> [Arc<dyn Detector>; 2] {
    [
        Arc::new(counter_strike::CounterStrike),
        Arc::new(league::League),
    ]
}

fn detector_of(game: &str) -> Option<Arc<dyn Detector>> {
    detectors()
        .into_iter()
        .find(|detector| detector.game() == game)
}

/// What a detector may need to know.
#[derive(Clone, Debug)]
struct Setup {
    program: PathBuf,
    /// Only we and the game know it.
    key: String,
}

/// Events that a game can report.
pub fn offers(game: &str) -> Vec<&'static str> {
    detector_of(game).map_or_else(Vec::new, |detector| detector.events().to_vec())
}

/// Told when it is time to end.
#[derive(Clone, Default)]
struct Stop(Arc<std::sync::atomic::AtomicBool>);

impl Stop {
    fn is_set(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// True if it is time to end.
    fn wait(&self, time: Duration) -> bool {
        const STEP: Duration = Duration::from_millis(200);
        let end = Instant::now() + time;
        while !self.is_set() && Instant::now() < end {
            std::thread::sleep(STEP.min(end.saturating_duration_since(Instant::now())));
        }
        self.is_set()
    }
}

struct Watching {
    game: String,
    events: Vec<String>,
    stop: Stop,
    detector: Arc<dyn Detector>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop
            .0
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.detector.wake();
    }
}

#[derive(Default)]
pub struct Detectors(Mutex<Option<Watching>>);

impl App {
    /// Watches the game that runs, if the user chose events for it.
    pub fn refresh_detectors(&self) {
        let game = self.games.playing().map(|game| game.id);
        let events = game.as_ref().and_then(|game| self.games.profile(game));
        let events = events.map_or_else(Vec::new, |profile| profile.events);
        let mut current = lock(&self.detectors.0);
        let is_same = current
            .as_ref()
            .is_some_and(|now| Some(&now.game) == game.as_ref() && now.events == events);
        if is_same {
            return;
        }
        *current = None;
        let Some(game) = game.filter(|_| !events.is_empty()) else {
            return;
        };
        let Some(detector) = detector_of(&game) else {
            return;
        };
        let setup = self.event_setup(&game);
        let stop = Stop::default();
        let (reports, inbox) = channel::<&'static str>();
        {
            let (detector, stop, events) = (detector.clone(), stop.clone(), events.clone());
            crate::util::aside("events", move || {
                detector.watch(&setup, &stop, &|event| {
                    if events.iter().any(|wanted| wanted == event) {
                        let _ = reports.send(event);
                    }
                });
            });
        }
        let handle = self.handle.clone();
        crate::util::aside("event clips", move || {
            while let Ok(first) = inbox.recv() {
                app::with(&handle, |app| app.mark_event(first));
                let begun = Instant::now();
                // Waits for the end of the action, not only of the first event.
                let mut quiet = begun + AFTER;
                loop {
                    let wait = quiet.min(begun + LONGEST);
                    match inbox.recv_timeout(wait.saturating_duration_since(Instant::now())) {
                        Ok(event) => {
                            app::with(&handle, |app| app.mark_event(event));
                            quiet = Instant::now() + AFTER;
                        }
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                let seconds = BEFORE + begun.elapsed().as_secs() as u32;
                app::with(&handle, |app| {
                    if let Err(error) = app.save_clip(Some(seconds), Why::ByItself) {
                        eprintln!("an event was not saved: {error:?}");
                    }
                });
            }
        });
        *current = Some(Watching {
            game,
            events,
            stop,
            detector,
        });
    }

    fn event_setup(&self, game: &str) -> Setup {
        let file = self.paths.root.join("events.key");
        let known = fs::read_to_string(&file).ok();
        let key = known.filter(|key| is_safe_id(key)).unwrap_or_else(|| {
            let key = new_id();
            let _ = fs::write(&file, &key);
            key
        });
        Setup {
            program: self.games.program_of(game).unwrap_or_default(),
            key,
        }
    }

    /// Call when the user chose other events for a game. Some games have to be told before they start.
    pub fn prepare_events(&self, game: &str, on: bool) {
        if let Some(detector) = detector_of(game) {
            if let Err(error) = detector.prepare(&self.event_setup(game), on) {
                eprintln!("events of {game}: {error}");
            }
        }
    }

    fn mark_event(&self, event: &str) {
        // Without a replay there is nothing to mark, and the clip will say so.
        let _ = self.mark_moment(event);
    }

    pub fn stop_detectors(&self) {
        lock(&self.detectors.0).take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::id_of;

    #[test]
    fn detectors_belong_to_games_of_the_list() {
        for (detector, name) in detectors()
            .iter()
            .zip(["Counter-Strike 2", "League of Legends"])
        {
            assert_eq!(detector.game(), id_of(name));
            assert_eq!(offers(detector.game()), detector.events());
        }
        assert!(offers("portal-2").is_empty());
    }
}
