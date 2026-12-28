//! A part of the screen as a video. It has a recorder of its own, so the replay of a game goes on next to it.
//!
//! The thread that shows the bar also owns the recording: whoever wants it to end only says so, and the thread does it.

use super::{
    plan,
    state::{Full, State},
    Session,
};
use crate::{
    app::{self, App},
    error::{Kind, Result},
    util::lock,
    window,
};
use snapclutch_capture::CaptureEvent;
use snapclutch_core::{AudioRole, CaptureStats, Clip, Hardware};
use snapclutch_snip::{Look, Part, Press, Rect, Status};
use std::{
    cell::Cell,
    fs,
    sync::Arc,
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Why a recording is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum End {
    Asked,
    /// Nobody asked for it, as when the disk is full.
    Cut,
    /// The user does not want to keep it.
    Dropped,
}

#[derive(Clone)]
pub(super) struct Region {
    /// None of these until it really records.
    pub session: Option<Session>,
    pub full: Option<Full>,
    mic: bool,
    sound: bool,
    end: Option<End>,
}

/// A video that is in the library.
pub struct Video {
    pub clip: Clip,
    pub was_cut: bool,
}

impl State {
    /// What writes a file from start to end right now: a part of the screen, or what the replay is of.
    pub(super) fn recording(&self) -> Option<&Session> {
        match &self.region {
            Some(region) => region.session.as_ref(),
            None => self.full.as_ref().and(self.running.as_ref()),
        }
    }

    pub(super) fn stats(&self) -> Option<CaptureStats> {
        let stats = |session: &Session| session.recorder.stats();
        let running = self.running.as_ref().map(stats);
        let Some(region) = &self.region else {
            return running;
        };
        let own = region.session.as_ref().map(stats);
        match (running, own) {
            (Some(running), Some(own)) => Some(CaptureStats {
                recording: own.recording,
                paused: own.paused,
                ..running
            }),
            (running, own) => running.or(own),
        }
    }
}

impl App {
    /// Shows the frame and the bar, and records until somebody ends it. `None` if nothing is kept.
    pub fn record_part(&self, part: &Part, look: &Look) -> Result<Option<Video>> {
        let settings = self.settings();
        let is_on = |role| {
            let tracks = &plan::record_settings(&settings, None).audio;
            let track = tracks.iter().find(|track| track.role == role);
            track.is_none_or(|track| track.enabled)
        };
        {
            let mut state = lock(&self.recorder.state);
            if state.region.is_some() || state.wants_full || state.full.is_some() {
                return Err(Kind::Unsupported.into());
            }
            state.region = Some(Region {
                session: None,
                full: None,
                mic: is_on(AudioRole::Mic) && !state.muted,
                sound: is_on(AudioRole::System),
                end: None,
            });
        }
        self.announce_recording();

        let starting: Cell<Option<JoinHandle<Result<()>>>> = Cell::new(None);
        let press = |press| match press {
            Press::Start(area) => starting.set(self.begin_region_aside(part.clone(), area)),
            Press::Stop => self.end_region(End::Asked),
            Press::Cancel => self.end_region(End::Dropped),
            Press::Pause => self.act_aside(|app| {
                let paused = app.full_recording().is_some_and(|(_, paused)| paused);
                if let Err(error) = app.pause_recording(!paused) {
                    eprintln!("could not pause: {error:?}");
                }
            }),
            Press::Microphone => self.switch_region_sound(AudioRole::Mic),
            Press::Sound => self.switch_region_sound(AudioRole::System),
        };
        let countdown = Duration::from_secs(settings.screenshots.countdown.into());
        let shown = snapclutch_snip::panel(look, part, countdown, &|| self.region_status(), &press);
        let started = starting.take().map(JoinHandle::join);
        let result = match (shown, started) {
            (Err(error), None) => Err(error.into()),
            // The user changed their mind during the count down.
            (Ok(()), None) => Ok(None),
            (_, Some(Ok(Ok(())))) => self.finish_region(),
            (_, Some(Ok(Err(error)))) => Err(error),
            (_, Some(Err(_))) => Err(Kind::Other.into()),
        };
        // This also gives back what the recorder holds.
        let ended = lock(&self.recorder.state).region.take();
        drop(ended);
        #[cfg(windows)]
        if !window::is_open(&self.handle) {
            window::trim_memory();
        }
        self.announce_recording();
        result
    }

    fn region_status(&self) -> Option<Status> {
        let state = lock(&self.recorder.state);
        let region = state.region.as_ref()?;
        if region.end.is_some() {
            return None;
        }
        let stats = region
            .session
            .as_ref()
            .map(|session| session.recorder.stats());
        let stats = stats.unwrap_or_default();
        Some(Status {
            time: stats.recording.unwrap_or_default().into(),
            paused: stats.paused,
            microphone: region.mic,
            sound: region.sound,
        })
    }

    fn act_aside(&self, act: impl FnOnce(&App) + Send + 'static) {
        let handle = self.handle.clone();
        crate::util::aside("region", move || app::with(&handle, act));
    }

    fn begin_region_aside(&self, part: Part, area: Rect) -> Option<JoinHandle<Result<()>>> {
        let handle = self.handle.clone();
        let thread = std::thread::Builder::new().name("region".into());
        let begin = move || {
            app::with(&handle, |app| {
                let begun = app.begin_region(&part, area);
                if begun.is_err() {
                    app.end_region(End::Dropped);
                }
                begun
            })
        };
        let begun = thread.spawn(begin);
        if begun.is_err() {
            self.end_region(End::Dropped);
        }
        begun.ok()
    }

    fn begin_region(&self, part: &Part, area: Rect) -> Result<()> {
        lock(&self.recorder.state).asked = Some(Instant::now());
        let game = self.games.playing();
        let usual = self.wish(game.as_ref(), None, true);
        let wish = plan::part(usual.ok_or(Kind::NothingRecorded)?, part, area);
        let handle = self.handle.clone();
        let on_event = move |event| match event {
            CaptureEvent::Warning(what) => eprintln!("recorder of a part: {what}"),
            CaptureEvent::Sound { name, problem, .. } => {
                eprintln!("sound of {name} in a part: {problem:?}")
            }
            CaptureEvent::RecordingEnded(why) => {
                eprintln!("the recording of a part ended: {why}");
                app::with(&handle, |app| app.end_region(End::Cut));
            }
            CaptureEvent::Stopped(error) => {
                eprintln!("the recorder of a part stopped: {error}");
                app::with(&handle, |app| app.end_region(End::Cut));
            }
        };
        let recorder = snapclutch_capture::start(wish.config.clone(), Box::new(on_event))?;
        let session = Session {
            recorder: Arc::from(recorder),
            wish,
            since: Instant::now(),
            hardware: Hardware::default(),
        };
        let (mic, sound) = {
            let mut state = lock(&self.recorder.state);
            let region = state.region.as_mut().ok_or(Kind::NothingRecorded)?;
            region.session = Some(session.clone());
            (region.mic, region.sound)
        };
        session.recorder.mute(AudioRole::Mic, !mic);
        session.recorder.mute(AudioRole::System, !sound);
        let full = self.begin_file(&session)?;
        if let Some(region) = &mut lock(&self.recorder.state).region {
            region.full = Some(full);
        }
        self.note_first_picture();
        self.announce_recording();
        Ok(())
    }

    /// The first reason counts.
    pub(super) fn end_region(&self, end: End) {
        if let Some(region) = &mut lock(&self.recorder.state).region {
            region.end.get_or_insert(end);
        }
        snapclutch_snip::refresh_panel();
    }

    /// For the key that starts and ends recordings, and for when the app ends. False if there is none to end.
    pub fn end_part(&self) -> bool {
        let has_begun = {
            let state = lock(&self.recorder.state);
            state.region.as_ref().map(|region| region.full.is_some())
        };
        match has_begun {
            None => return false,
            Some(true) => self.end_region(End::Asked),
            Some(false) => self.end_region(End::Dropped),
        }
        true
    }

    fn switch_region_sound(&self, role: AudioRole) {
        let is_on = {
            let state = lock(&self.recorder.state);
            let region = state.region.as_ref();
            region.is_some_and(|region| match role {
                AudioRole::Mic => region.mic,
                _ => region.sound,
            })
        };
        self.set_region_sound(role, !is_on);
    }

    /// Only for the part of the screen. The replay keeps what it has.
    pub(super) fn set_region_sound(&self, role: AudioRole, on: bool) {
        let session = {
            let mut state = lock(&self.recorder.state);
            let Some(region) = &mut state.region else {
                return;
            };
            match role {
                AudioRole::Mic => region.mic = on,
                _ => region.sound = on,
            }
            region.session.clone()
        };
        if let Some(session) = session {
            session.recorder.mute(role, !on);
        }
        snapclutch_snip::refresh_panel();
    }

    fn finish_region(&self) -> Result<Option<Video>> {
        let region = lock(&self.recorder.state).region.clone();
        let Some(Region {
            session: Some(session),
            full: Some(full),
            end,
            ..
        }) = region
        else {
            return Err(Kind::NothingRecorded.into());
        };
        let result = if end == Some(End::Dropped) {
            // It has to let go of the file first.
            let _ = session.recorder.stop_recording();
            fs::remove_file(&full.path)
                .map_err(Into::into)
                .map(|()| None)
        } else {
            self.keep_full(&session, &full).map(|clip| {
                Some(Video {
                    clip,
                    was_cut: end == Some(End::Cut),
                })
            })
        };
        if result.is_ok() {
            self.drop_recording_note();
        }
        self.path_is_finished(&full.path);
        result
    }
}
