//! Turns the recorder on and off. One thread does this, and it sleeps until something changes: a game,
//! a setting, a key, or the recorder itself.

mod plan;
mod region;
mod rescue;
mod save;
mod slow;

pub use plan::{record_settings, Wish};
pub use region::Video;
pub use save::Why;

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    games::Playing,
    notice::Notice,
    util::{lock, Id},
    window,
};
use plan::{Situation, Step};
use region::Region;
use serde::Serialize;
use snapclutch_capture::{CaptureError, CaptureEvent, Recorder};
use snapclutch_core::{AudioRole, CaptureStats, Marker, RecordMode};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tauri::AppHandle;

/// Somebody may still be moving a slider.
const SETTLE: Duration = Duration::from_millis(900);
/// How long to wait before trying again after a failure. After the last one it takes a change.
const RETRIES: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(4),
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
];
/// The app does not end while a clip is being written, unless that takes longer than this.
const LONGEST_SAVE: Duration = Duration::from_secs(90);
/// A recorder that ran for this long had no trouble starting.
const STEADY: Duration = Duration::from_secs(30);

enum Message {
    /// Something changed. Look at it after this time, or later if more changes arrive.
    Look(Duration),
    /// From the recorder of a session.
    Event(u64, CaptureEvent),
    Quit,
}

#[derive(Default)]
pub struct Control {
    state: Mutex<State>,
    messages: Mutex<Option<Sender<Message>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Default)]
struct State {
    /// The user switched the replay on or off, against what the mode would do.
    switch: Option<bool>,
    muted: bool,
    running: Option<Session>,
    session: u64,
    problem: Option<AppError>,
    /// A full recording was asked for.
    wants_full: bool,
    /// When that was.
    asked: Option<Instant>,
    full: Option<Full>,
    /// A part of the screen that is recorded next to all this.
    region: Option<Region>,
    /// Moments that the user or a game marked.
    marks: Vec<(Instant, String)>,
    /// Files that are being written, which are not clips yet.
    unfinished: HashSet<PathBuf>,
    /// Clips that are being written right now.
    saves: usize,
}

#[derive(Clone)]
struct Session {
    recorder: Arc<dyn Recorder>,
    wish: Wish,
    since: Instant,
}

/// A recording from start to end, next to the replay.
#[derive(Clone)]
struct Full {
    path: PathBuf,
    game: Option<Id>,
    /// What was marked in it, by its place in the file.
    marks: Vec<Marker>,
}

/// `Recording` of the window.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInfo {
    active: bool,
    problem: Option<AppError>,
    game: Option<GameName>,
    target: Option<&'static str>,
    mic_muted: bool,
    stats: Option<CaptureStats>,
}

#[derive(Clone, Debug, Serialize)]
struct GameName {
    id: Id,
    name: String,
}

impl Control {
    fn send(&self, message: Message) {
        if let Some(messages) = &*lock(&self.messages) {
            let _ = messages.send(message);
        }
    }

    pub fn is_running(&self) -> bool {
        lock(&self.state).running.is_some()
    }

    /// Whether there is something that a clip can be saved from.
    pub fn has_replay(&self) -> bool {
        self.session()
            .is_some_and(|session| session.wish.has_replay())
    }

    fn session(&self) -> Option<Session> {
        lock(&self.state).running.clone()
    }

    /// The mode was changed, so it decides again.
    pub fn forget_switch(&self) {
        lock(&self.state).switch = None;
    }

    /// Whether a file is still being written.
    pub fn is_unfinished(&self, path: &std::path::Path) -> bool {
        lock(&self.state).unfinished.contains(path)
    }
}

impl App {
    pub fn start_recorder(&self) {
        let (messages, inbox) = channel();
        *lock(&self.recorder.messages) = Some(messages);
        let handle = self.handle.clone();
        let thread = std::thread::Builder::new().name("recorder".into());
        let thread = thread.spawn(move || serve(&handle, &inbox));
        *lock(&self.recorder.thread) = thread.ok();
        self.look_at_recording();
    }

    /// Ends a full recording properly and waits for it, and for clips that are still being written.
    pub fn stop_recorder(&self) {
        let begun = Instant::now();
        self.end_part();
        let is_busy = || {
            let state = lock(&self.recorder.state);
            state.saves > 0 || state.region.is_some()
        };
        while is_busy() && begun.elapsed() < LONGEST_SAVE {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.recorder.send(Message::Quit);
        lock(&self.recorder.messages).take();
        if let Some(thread) = lock(&self.recorder.thread).take() {
            let _ = thread.join();
        }
    }

    pub fn look_at_recording(&self) {
        self.recorder.send(Message::Look(Duration::ZERO));
    }

    pub fn look_at_recording_later(&self) {
        self.recorder.send(Message::Look(SETTLE));
    }

    pub fn recording(&self) -> RecordingInfo {
        let state = lock(&self.recorder.state);
        let running = state.running.as_ref();
        let game = running
            .and_then(|session| session.wish.game.clone())
            .or_else(|| self.games.playing().map(|game| (game.id, game.name)));
        RecordingInfo {
            active: running.is_some_and(|session| session.wish.has_replay()),
            problem: state.problem.clone(),
            game: game.map(|(id, name)| GameName { id, name }),
            target: match running {
                _ if state.region.is_some() => Some("region"),
                Some(session) if session.wish.is_of_screen() => Some("screen"),
                Some(_) => Some("game"),
                None => None,
            },
            mic_muted: state.muted,
            stats: state.stats(),
        }
    }

    pub fn capture_stats(&self) -> Option<CaptureStats> {
        lock(&self.recorder.state).stats()
    }

    fn announce_recording(&self) {
        self.tell_window("recording", || self.recording());
        self.refresh_tray();
    }

    /// The replay runs, or will as soon as there is a game.
    pub fn is_replay_on(&self) -> bool {
        let by_itself = self.settings().mode != RecordMode::Manual;
        lock(&self.recorder.state).switch.unwrap_or(by_itself)
    }

    fn switch_replay(&self, switch: Option<bool>) {
        {
            let mut state = lock(&self.recorder.state);
            state.switch = switch;
            state.problem = None;
        }
        self.look_at_recording();
    }

    /// Switched on without a game, it records the screen.
    pub fn set_replay(&self, on: bool) {
        let by_itself = match self.settings().mode {
            RecordMode::Games => self.games.playing().is_some(),
            RecordMode::Always => true,
            RecordMode::Manual => false,
        };
        let is_default = if on {
            by_itself
        } else {
            self.settings().mode == RecordMode::Manual
        };
        self.switch_replay((!is_default).then_some(on));
    }

    /// For the key and the tray. Switched on again, it waits for a game if that is the mode.
    pub fn toggle_replay(&self) {
        let waits = self.settings().mode == RecordMode::Games && self.games.playing().is_none();
        if self.is_replay_on() {
            self.set_replay(false);
        } else if waits {
            self.switch_replay(None);
        } else {
            self.set_replay(true);
        }
    }

    pub fn mute_mic(&self, muted: bool) {
        let session = {
            let mut state = lock(&self.recorder.state);
            state.muted = muted;
            state.running.clone()
        };
        if let Some(session) = session {
            session.recorder.mute(AudioRole::Mic, muted);
        }
        self.set_region_sound(AudioRole::Mic, !muted);
        self.announce_recording();
    }

    pub fn is_full_recording(&self) -> bool {
        let state = lock(&self.recorder.state);
        state.full.is_some() || state.region.is_some()
    }

    /// What is being recorded, by its name.
    pub fn recorded_name(&self) -> Option<String> {
        let session = {
            let state = lock(&self.recorder.state);
            state.recording().or(state.running.as_ref()).cloned()
        }?;
        let game = session.wish.game.map(|(_, name)| name);
        Some(game.unwrap_or_else(|| self.word("screen")))
    }

    pub fn is_mic_muted(&self) -> bool {
        lock(&self.recorder.state).muted
    }

    /// How much of a recording by hand is in its file, in seconds, and whether it waits. `None` without one.
    pub fn full_recording(&self) -> Option<(f64, bool)> {
        let state = lock(&self.recorder.state);
        let stats = state.recording()?.recorder.stats();
        Some((stats.recording?.into(), stats.paused))
    }

    /// Marks this moment for the next clip, and for the recording that runs.
    pub fn mark_moment(&self, label: &str) -> Result<()> {
        let now = Instant::now();
        // The recorder knows the place in the file, without the pauses.
        let place = self.full_recording();
        let mut state = lock(&self.recorder.state);
        if state.running.is_none() && place.is_none() {
            return Err(Kind::NothingRecorded.into());
        }
        let running = state.running.as_ref();
        if running.is_some_and(|session| session.wish.has_replay()) {
            state.marks.push((now, label.to_owned()));
        }
        let state = &mut *state;
        let full = match &mut state.region {
            Some(region) => &mut region.full,
            None => &mut state.full,
        };
        if let (Some(full), Some((at, _))) = (full, place) {
            full.marks.push(Marker {
                at,
                label: label.to_owned(),
                ..Marker::default()
            });
        }
        Ok(())
    }

    /// Lets the recording wait, or go on. What happens meanwhile is not in it.
    pub fn pause_recording(&self, paused: bool) -> Result<()> {
        let (session, has_bar) = {
            let state = lock(&self.recorder.state);
            (state.recording().cloned(), state.region.is_some())
        };
        let session = session.ok_or(Kind::NothingRecorded)?;
        if session.recorder.stats().paused == paused {
            return Ok(());
        }
        session.recorder.pause_recording(paused)?;
        self.announce_recording();
        if has_bar {
            snapclutch_snip::refresh_panel();
            return Ok(());
        }
        let length = self.full_recording().map_or(0.0, |(length, _)| length);
        self.give_notice(if paused {
            Notice::RecordingPaused(length)
        } else {
            Notice::RecordingResumed(length)
        });
        Ok(())
    }

    /// Starts or ends a full recording. The replay goes on in both cases.
    pub fn toggle_full_recording(&self) -> Result<()> {
        if self.end_part() {
            return Ok(());
        }
        let was_on = {
            let mut state = lock(&self.recorder.state);
            let was_on = state.wants_full;
            state.wants_full = !was_on;
            state.asked = Some(Instant::now());
            was_on
        };
        let result = if was_on {
            self.finish_full(false)
        } else if self.recorder.is_running() {
            self.begin_full()
        } else {
            Ok(())
        };
        // Without a recorder there will be one now, and one that is not needed any more goes.
        self.look_at_recording();
        result
    }

    fn begin_full(&self) -> Result<()> {
        let Some(session) = self.recorder.session() else {
            return Err(Kind::NothingRecorded.into());
        };
        let begun = self.begin_file(&session);
        {
            let mut state = lock(&self.recorder.state);
            state.wants_full = begun.is_ok();
            state.full = Some(begun?);
        }
        self.note_first_picture();
        self.announce_recording();
        self.give_notice(Notice::RecordingStarted);
        Ok(())
    }

    fn begin_file(&self, session: &Session) -> Result<Full> {
        let path = self.new_clip_path(session.wish.game.as_ref(), "mp4")?;
        if let Err(error) = session.recorder.start_recording(&path) {
            self.path_is_finished(&path);
            return Err(error.into());
        }
        let game = session.wish.game.as_ref();
        let title = self.title_for(game);
        let audio = &session.wish.config.audio;
        self.note_recording(&path, title, game.map(|(id, _)| id.clone()), audio);
        Ok(Full {
            path,
            game: game.map(|(id, _)| id.clone()),
            marks: Vec::new(),
        })
    }

    /// Says how long after the key there was something in the file, if somebody measures.
    fn note_first_picture(&self) {
        if !crate::timing::is_on() {
            return;
        }
        let asked = lock(&self.recorder.state).asked;
        let handle = self.handle.clone();
        crate::util::aside("measuring", move || {
            let has_begun = || {
                app::with(&handle, |app| {
                    app.full_recording().is_some_and(|(length, _)| length > 0.0)
                })
            };
            while asked.is_some_and(|asked| asked.elapsed() < Duration::from_secs(5))
                && !has_begun()
            {
                std::thread::sleep(Duration::from_micros(500));
            }
            let after = asked.map_or(0, |asked| asked.elapsed().as_millis());
            crate::timing::note(|| {
                format!("first picture recorded {after} ms after it was asked for")
            });
        });
    }

    /// `was_cut` if nobody asked for the end.
    fn finish_full(&self, was_cut: bool) -> Result<()> {
        let (session, full) = {
            let mut state = lock(&self.recorder.state);
            state.wants_full = false;
            (state.running.clone(), state.full.take())
        };
        let (Some(session), Some(full)) = (session, full) else {
            return Ok(());
        };
        let result = self.keep_full(&session, &full);
        if result.is_ok() {
            // Otherwise the next look at the folder tries to rescue it.
            self.drop_recording_note();
        }
        lock(&self.recorder.state).unfinished.remove(&full.path);
        self.announce_recording();
        self.give_notice(match &result {
            Ok(_) if was_cut => Notice::RecordingCut,
            Ok(clip) => Notice::RecordingSaved(clip.duration),
            Err(_) => Notice::Failed,
        });
        result.map(drop)
    }

    /// Makes what runs fit to what should. Only on the recorder's thread.
    fn reconcile(&self) -> Result<()> {
        let game = self.games.playing();
        let current = lock(&self.recorder.state).full.clone();
        if let Some(of) = current.and_then(|full| full.game) {
            if game.as_ref().is_none_or(|game| game.id != of) {
                self.finish_full(false)?;
            }
        }
        let (switch, wants_full, running) = {
            let state = lock(&self.recorder.state);
            let running = state.running.as_ref().map(|session| session.wish.clone());
            (state.switch, state.wants_full, running)
        };
        let wish = self.wish(game.as_ref(), switch, wants_full);
        match plan::step(running.as_ref(), wants_full, wish) {
            Step::Keep | Step::Later => {}
            Step::Stop => {
                self.end_session();
                lock(&self.recorder.state).problem = None;
                self.announce_recording();
            }
            Step::Start(wish) => {
                self.end_session();
                self.start_session(wish)?;
                self.announce_recording();
            }
        }
        let is_missing = {
            let state = lock(&self.recorder.state);
            state.wants_full && state.full.is_none() && state.running.is_some()
        };
        if is_missing {
            self.begin_full()?;
        }
        Ok(())
    }

    /// What a recorder should do for this game or without one.
    fn wish(&self, game: Option<&Playing>, switch: Option<bool>, recording: bool) -> Option<Wish> {
        let settings = self.settings();
        let profile = game.and_then(|game| self.games.profile(&game.id));
        let quality = record_settings(&settings, profile.as_ref()).quality;
        plan::wish(&Situation {
            settings: &settings,
            game,
            profile: profile.as_ref(),
            switch,
            recording,
            hardware: &self.hardware(),
            choice: &self.recommended(quality),
            spill: self.paths.temporary(),
        })
    }

    fn start_session(&self, wish: Wish) -> Result<()> {
        let session = {
            let mut state = lock(&self.recorder.state);
            state.session += 1;
            state.session
        };
        let handle = self.handle.clone();
        let on_event = move |event| {
            app::with(&handle, |app| {
                app.recorder.send(Message::Event(session, event))
            });
        };
        let begun = Instant::now();
        let recorder = snapclutch_capture::start(wish.config.clone(), Box::new(on_event))?;
        crate::timing::note(|| format!("recorder started in {} ms", begun.elapsed().as_millis()));
        let muted = {
            let mut state = lock(&self.recorder.state);
            state.problem = None;
            state.marks.clear();
            state.running = Some(Session {
                recorder: Arc::from(recorder),
                wish,
                since: Instant::now(),
            });
            state.muted
        };
        if muted {
            if let Some(session) = self.recorder.session() {
                session.recorder.mute(AudioRole::Mic, true);
            }
        }
        Ok(())
    }

    /// Gives back everything the recorder holds.
    fn end_session(&self) {
        // One that was asked for and has not begun is what the next recorder is for.
        let has_begun = lock(&self.recorder.state).full.is_some();
        if has_begun {
            if let Err(error) = self.finish_full(false) {
                eprintln!("could not finish the recording: {error:?}");
            }
        }
        let ended = lock(&self.recorder.state).running.take();
        let had_one = ended.is_some();
        drop(ended);
        #[cfg(windows)]
        if had_one && !window::is_open(&self.handle) {
            window::trim_memory();
        }
        #[cfg(not(windows))]
        let _ = had_one;
    }

    /// Returns whether to try again.
    fn note_trouble(&self, error: AppError) -> bool {
        let may_pass = !matches!(
            error.kind,
            Kind::NotAllowed | Kind::NoEncoder | Kind::Missing | Kind::Unsupported
        );
        eprintln!("recorder: {error:?}");
        // A window that is just being replaced is no reason to worry anybody.
        let is_gone = error.kind == Kind::NotFound;
        {
            let mut state = lock(&self.recorder.state);
            state.problem = (!is_gone).then_some(error);
        }
        self.announce_recording();
        may_pass
    }
}

fn serve(handle: &AppHandle, inbox: &Receiver<Message>) {
    let mut due: Option<Instant> = None;
    let mut failures = 0;
    loop {
        let message = match due {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(due) => inbox.recv_timeout(due.saturating_duration_since(Instant::now())),
        };
        let trouble = match message {
            Ok(Message::Look(delay)) => {
                due = Some(Instant::now() + delay);
                failures = 0;
                continue;
            }
            Ok(Message::Event(session, event)) => app::with(handle, |app| {
                let state = lock(&app.recorder.state);
                let is_current = state.session == session && state.running.is_some();
                let was_steady = state
                    .running
                    .as_ref()
                    .is_some_and(|session| session.since.elapsed() > STEADY);
                drop(state);
                match event {
                    _ if !is_current => None,
                    CaptureEvent::Warning(what) => {
                        eprintln!("recorder: {what}");
                        None
                    }
                    CaptureEvent::RecordingEnded(why) => {
                        eprintln!("the recording ended: {why}");
                        // Keeping it may fail as well while the disk is full. Then the next look at the folder does it.
                        let kept = app.finish_full(true);
                        app.look_at_recording();
                        kept.err()
                    }
                    CaptureEvent::Stopped(error) => {
                        if was_steady {
                            failures = 0;
                        }
                        app.end_session();
                        Some(match error {
                            CaptureError::TargetGone => Kind::NotFound.into(),
                            error => AppError::from(error),
                        })
                    }
                }
            }),
            Err(RecvTimeoutError::Timeout) => {
                due = None;
                app::with(handle, App::reconcile).err()
            }
            Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => {
                app::with(handle, App::end_session);
                return;
            }
        };
        if let Some(error) = trouble {
            let again = app::with(handle, |app| app.note_trouble(error));
            if again && failures < RETRIES.len() {
                due = Some(Instant::now() + RETRIES[failures]);
                failures += 1;
            }
        }
    }
}
