//! Learns how hard new clips are to make smaller, before anybody asks. Then "Copy" has little left to do.
//!
//! It works on one clip at a time, at the lowest priority, and only while nothing else needs the computer: a game or an
//! export ends it at once, and what is left waits for the next quiet moment.

use crate::{
    app::{self, App},
    util::{lock, Id},
};
use snapclutch_core::{Clip, ClipKind};
use snapclutch_media::{
    fit::{analyse, remember, Analysis},
    Cancel, MediaError,
};
use std::{collections::VecDeque, path::PathBuf, sync::Mutex, time::Duration};

/// Whoever saves a clip often saves another one, or copies this one right away.
const QUIET_FIRST: Duration = Duration::from_secs(5);
/// Older ones are not worth it: they were not copied until now.
const MOST: usize = 12;

#[derive(Default)]
pub struct Forecasts(Mutex<State>);

#[derive(Default)]
struct State {
    /// The newest last.
    waiting: VecDeque<Id>,
    /// Ends the one that is being made. Set as long as there is a thread.
    working: Option<Cancel>,
}

impl State {
    fn add(&mut self, id: Id) {
        self.waiting.retain(|other| *other != id);
        self.waiting.push_back(id);
        if self.waiting.len() > MOST {
            self.waiting.pop_front();
        }
    }
}

impl App {
    pub fn forecast_file(&self, id: &str) -> PathBuf {
        self.paths
            .cache()
            .join("forecasts")
            .join(format!("{id}.json"))
    }

    /// Call for a clip that was just saved.
    pub fn forecast_later(&self, clip: &Clip) {
        let is_ours = matches!(clip.kind, ClipKind::Replay | ClipKind::Recording);
        let is_large = clip.bytes as f64 > f64::from(self.settings().export.target_mb) * 1e6;
        if is_ours && is_large {
            lock(&self.forecasts.0).add(clip.id.clone());
            self.go_on_forecasting();
        }
    }

    /// Call when something that kept the computer busy is over.
    pub fn go_on_forecasting(&self) {
        let cancel = Cancel::default();
        {
            let mut state = lock(&self.forecasts.0);
            if state.waiting.is_empty() || state.working.is_some() {
                return;
            }
            state.working = Some(cancel.clone());
        }
        let handle = self.handle.clone();
        crate::util::aside("forecast", move || {
            app::with(&handle, |app| {
                snapclutch_playback::work_quietly();
                std::thread::sleep(QUIET_FIRST);
                while let Some(id) = app.next_forecast(&cancel) {
                    app.forecast(&id, &cancel);
                }
                lock(&app.forecasts.0).working = None;
                if cancel.is_cancelled() {
                    // Somebody may have asked to go on before this one had ended.
                    app.go_on_forecasting();
                }
            });
        });
    }

    /// The computer is needed for something else now.
    pub fn stop_forecasting(&self) {
        if let Some(working) = &lock(&self.forecasts.0).working {
            working.cancel();
        }
    }

    fn next_forecast(&self, cancel: &Cancel) -> Option<Id> {
        let is_busy = self.games.playing().is_some() || self.jobs.is_busy();
        if cancel.is_cancelled() || is_busy {
            return None;
        }
        lock(&self.forecasts.0).waiting.pop_back()
    }

    fn forecast(&self, id: &str, cancel: &Cancel) {
        // It may have been deleted, and without FFmpeg there is nothing to do.
        let (Ok(clip), Ok(ffmpeg)) = (self.clip(id), self.ffmpeg()) else {
            return;
        };
        let file = self.forecast_file(id);
        if Analysis::load(&file, &clip.path).is_some() {
            return;
        }
        let begun = std::time::Instant::now();
        match analyse(&ffmpeg, &clip.path, cancel) {
            // It may also have been deleted in the meantime.
            Ok(analysis) if self.clip(id).is_ok() => {
                crate::timing::note(|| format!("forecast took {} ms", begun.elapsed().as_millis()));
                if let Err(error) = analysis.save(&file) {
                    eprintln!("could not keep a forecast: {error}");
                }
            }
            Ok(_) => {}
            Err(MediaError::Cancelled) => {
                let mut state = lock(&self.forecasts.0);
                if !state.waiting.iter().any(|other| other == id) {
                    state.waiting.push_back(id.to_owned());
                }
            }
            Err(error) => eprintln!("no forecast for a clip: {error}"),
        }
    }

    /// Call before a clip is fitted into a size.
    pub fn use_forecast(&self, clip: &Clip) {
        if let Some(analysis) = Analysis::load(&self.forecast_file(&clip.id), &clip.path) {
            remember(analysis);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_clips_are_kept() {
        let mut state = State::default();
        for id in 0..MOST + 3 {
            state.add(id.to_string());
        }
        assert_eq!(state.waiting.len(), MOST);
        assert_eq!(state.waiting.front().map(String::as_str), Some("3"));
        // One that comes again is not there twice.
        state.add("5".into());
        assert_eq!(state.waiting.len(), MOST);
        assert_eq!(state.waiting.back().map(String::as_str), Some("5"));
    }
}
