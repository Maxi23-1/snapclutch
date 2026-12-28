//! Turns the recorder on and off. One thread does this, and it sleeps until something changes: a game,
//! a setting, a key, or the recorder itself.

mod plan;
mod region;
mod rescue;
mod save;
mod slow;
mod state;

pub use plan::{record_settings, Wish};
pub use region::Video;
pub use save::Why;

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    games::Playing,
    notice::Notice,
    util::{lock, Id},
};
use plan::{Situation, Step};
use serde::Serialize;
use snapclutch_capture::{CaptureError, CaptureEvent, Recorder};
use snapclutch_core::{AudioRole, CaptureStats, Hardware, Marker, RecordMode};
use state::{Full, State};
use std::{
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
    /// From the recorder of a session, and when it happened.
    Event(u64, CaptureEvent, Instant),
    Quit,
}

#[derive(Default)]
pub struct Control {
    state: Mutex<State>,
    messages: Mutex<Option<Sender<Message>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Several threads look for a recording to rescue, and it must be found once.
    rescuing: Mutex<()>,
}

#[derive(Clone)]
struct Session {
    recorder: Arc<dyn Recorder>,
    wish: Wish,
    since: Instant,
    /// What the computer was like when it began. Automatic settings stay the same until the game ends.
    hardware: Hardware,
}

/// `Recording` of the window.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInfo {
    active: bool,
    /// The replay runs, or will by itself.
    on: bool,
    problem: Option<AppError>,
    game: Option<GameName>,
    target: Option<&'static str>,
    mic_muted: bool,
    stats: Option<CaptureStats>,
    /// Sounds that should be recorded and are not: `mic` or `sound`.
    silent: Vec<&'static str>,
    /// The clips folder did not work, so the last file is in another one.
    elsewhere: bool,
    /// Windows keeps keys that are pressed in this game from us.
    keys_blocked: bool,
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
        lock(&self.state).source(None).is_some()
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
        lock(&self.recorder.state).mic_has_worked = self.microphone_note().exists();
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
        let on = self.is_replay_on();
        let keys_blocked = self
            .games
            .playing()
            .is_some_and(|game| self.blocks_keys(&game));
        let state = lock(&self.recorder.state);
        let running = state.running.as_ref();
        let game = running
            .and_then(|session| session.wish.game.clone())
            .or_else(|| self.games.playing().map(|game| (game.id, game.name)));
        RecordingInfo {
            active: running.is_some_and(|session| session.wish.has_replay()),
            on,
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
            silent: state.silent_sounds(),
            elsewhere: state.elsewhere,
            keys_blocked,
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
        self.announce_recording();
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
        } else {
            Ok(())
        };
        // This begins it, with a new recorder if there is none, and ends a recorder that is not needed any more.
        self.look_at_recording();
        result
    }

    /// Only on the recorder's thread, so that nobody else begins the same recording. Tells the user by itself how
    /// that went.
    fn begin_full(&self) {
        let Some(session) = self.recorder.session() else {
            return;
        };
        let begun = self.begin_file(&session);
        let still_wanted = begun.map(|full| lock(&self.recorder.state).begin(full));
        match still_wanted {
            Ok(true) => {
                self.note_first_picture();
                self.give_notice(Notice::RecordingStarted);
            }
            // The key was pressed again while the disk was busy.
            Ok(false) => {
                if let Err(error) = self.finish_full(false) {
                    eprintln!("could not finish the recording: {error:?}");
                }
            }
            Err(error) => {
                eprintln!("could not begin a recording: {error:?}");
                lock(&self.recorder.state).wants_full = false;
                self.give_notice(Notice::Failed);
            }
        }
        self.announce_recording();
    }

    fn begin_file(&self, session: &Session) -> Result<Full> {
        let game = session.wish.game.as_ref();
        let begun = Instant::now();
        let (path, elsewhere) = self.in_first_folder(|folder| {
            let path = self.new_clip_path_in(folder, game, "mp4")?;
            if let Err(error) = session.recorder.start_recording(&path) {
                self.path_is_finished(&path);
                return Err(error.into());
            }
            Ok(path)
        })?;
        let title = self.title_for(game);
        let audio = &session.wish.config.audio;
        self.note_recording(&path, title, game.map(|(id, _)| id.clone()), audio);
        Ok(Full {
            path,
            game: game.map(|(id, _)| id.clone()),
            marks: Vec::new(),
            begun,
            elsewhere,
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
            Ok(_) if full.elsewhere => Notice::SavedElsewhere,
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
                if let Err(error) = self.finish_full(false) {
                    eprintln!("could not finish the recording: {error:?}");
                }
            }
        }
        let (switch, wants_full, running) = {
            let state = lock(&self.recorder.state);
            let running = state.running.as_ref().map(|session| session.wish.clone());
            (state.switch, state.wants_full, running)
        };
        let wish = self.wish(game.as_ref(), switch, wants_full);
        // Not when the user switched the replay off, or wants it to be different.
        let is_over = running.as_ref().is_some_and(|running| {
            let of = running.game.as_ref().map(|(id, _)| id);
            of != game.as_ref().map(|game| &game.id)
        });
        match plan::step(running.as_ref(), wants_full, wish) {
            Step::Keep | Step::Later => {}
            Step::Stop => {
                self.end_session(is_over);
                lock(&self.recorder.state).problem = None;
            }
            Step::Start(wish) => {
                self.end_session(is_over);
                self.start_session(wish)?;
            }
        }
        self.announce_recording();
        let is_missing = {
            let state = lock(&self.recorder.state);
            state.wants_full && state.full.is_none() && state.running.is_some()
        };
        if is_missing {
            self.begin_full();
        }
        Ok(())
    }

    /// What a recorder should do for this game or without one.
    fn wish(&self, game: Option<&Playing>, switch: Option<bool>, recording: bool) -> Option<Wish> {
        let settings = self.settings();
        let profile = game.and_then(|game| self.games.profile(&game.id));
        let quality = record_settings(&settings, profile.as_ref()).quality;
        let hardware = self.hardware();
        // Unplugging a laptop or a disk that fills up must not empty the replay in the middle of a game.
        let since_start = lock(&self.recorder.state).hardware_of(game.map(|game| &game.id));
        let choice = self.recommended_for(since_start.as_ref().unwrap_or(&hardware), quality);
        plan::wish(&Situation {
            settings: &settings,
            game,
            profile: profile.as_ref(),
            switch,
            recording,
            hardware: &hardware,
            choice: &choice,
            spill: self.paths.temporary(),
        })
    }

    fn start_session(&self, wish: Wish) -> Result<()> {
        let hardware = self.hardware();
        let (session, before) = {
            let mut state = lock(&self.recorder.state);
            state.session += 1;
            // A game needs the memory.
            let before = state.last.take_if(|_| wish.game.is_some());
            if state.last.is_none() {
                state.marks.clear();
            }
            (state.session, before)
        };
        drop(before);
        let handle = self.handle.clone();
        let on_event = move |event| {
            app::with(&handle, |app| {
                app.recorder
                    .send(Message::Event(session, event, Instant::now()))
            });
        };
        let begun = Instant::now();
        let recorder = snapclutch_capture::start(wish.config.clone(), Box::new(on_event))?;
        crate::timing::note(|| format!("recorder started in {} ms", begun.elapsed().as_millis()));
        let muted = {
            let mut state = lock(&self.recorder.state);
            state.problem = None;
            state.running = Some(Session {
                recorder: Arc::from(recorder),
                wish,
                since: Instant::now(),
                hardware,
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

    /// Gives back what the recorder holds, except for a replay that is `kept` for a while.
    fn end_session(&self, kept: bool) {
        // One that was asked for and has not begun is what the next recorder is for.
        let has_begun = lock(&self.recorder.state).full.is_some();
        if has_begun {
            if let Err(error) = self.finish_full(false) {
                eprintln!("could not finish the recording: {error:?}");
            }
        }
        self.note_microphone();
        let ended = lock(&self.recorder.state).end(kept);
        if let Some(session) = ended {
            session.recorder.end_capture();
            drop(session);
            self.trim_memory();
        }
    }

    fn microphone_note(&self) -> PathBuf {
        self.paths.root.join("microphone")
    }

    /// Remembers for good that a microphone worked, because only then is it news when there is none.
    fn note_microphone(&self) {
        let is_new = {
            let mut state = lock(&self.recorder.state);
            let is_new = !state.mic_has_worked && state.mic_works();
            state.mic_has_worked |= is_new;
            is_new
        };
        if is_new {
            // Losing this only means that a missing one is not reported after the next start.
            let _ = std::fs::write(self.microphone_note(), "");
        }
    }

    fn trim_memory(&self) {
        #[cfg(windows)]
        if !crate::window::is_open(&self.handle) {
            crate::window::trim_memory();
        }
    }

    /// What nobody asks for: forgets the replay of a game that is over, and says that a sound is missing.
    fn do_chores(&self) {
        let (outdated, news) = {
            let mut state = lock(&self.recorder.state);
            (state.take_outdated(), state.news_of_silence())
        };
        if outdated.is_some() {
            drop(outdated);
            self.trim_memory();
            self.refresh_tray();
        }
        if let Some(notice) = news {
            self.give_notice(notice);
        }
    }

    /// Returns whether to try again. Tells the user when that is over.
    fn note_trouble(&self, error: AppError, has_tries: bool) -> bool {
        let may_pass = !matches!(
            error.kind,
            Kind::NotAllowed | Kind::NoEncoder | Kind::Missing | Kind::Unsupported
        );
        eprintln!("recorder: {error:?}");
        let again = may_pass && has_tries;
        // A window that is just being replaced is no reason to worry anybody.
        let is_gone = error.kind == Kind::NotFound;
        let was_asked = {
            let mut state = lock(&self.recorder.state);
            state.problem = (!is_gone).then_some(error);
            state.give_up_recording()
        };
        self.announce_recording();
        if was_asked {
            self.give_notice(Notice::Failed);
        } else if !again && !is_gone {
            self.give_notice(Notice::ReplayEnded);
        }
        again
    }

    /// Returns what keeps the recorder from going on.
    fn recorder_event(&self, session: u64, event: CaptureEvent, at: Instant) -> Option<AppError> {
        let is_current = {
            let state = lock(&self.recorder.state);
            state.session == session && state.running.is_some()
        };
        if !is_current {
            return None;
        }
        match event {
            CaptureEvent::Warning(what) => {
                eprintln!("recorder: {what}");
                None
            }
            CaptureEvent::Sound {
                role,
                name,
                problem,
            } => {
                eprintln!("sound of {name}: {}", problem.as_deref().unwrap_or("fine"));
                // It may have worked until now.
                self.note_microphone();
                lock(&self.recorder.state).sound_changed(role, name, problem.is_some());
                self.announce_recording();
                None
            }
            CaptureEvent::RecordingEnded(why) => {
                eprintln!("the recording ended: {why}");
                let is_meant = {
                    let state = lock(&self.recorder.state);
                    // It may be about the one before.
                    state.full.as_ref().is_some_and(|full| full.begun <= at)
                };
                if is_meant {
                    // Keeping it may fail as well while the disk is full. Then the next look at the folder does it.
                    if let Err(error) = self.finish_full(true) {
                        eprintln!("could not keep it: {error:?}");
                    }
                    self.look_at_recording();
                }
                None
            }
            CaptureEvent::Stopped(error) => {
                self.end_session(true);
                Some(match error {
                    CaptureError::TargetGone => Kind::NotFound.into(),
                    error => AppError::from(error),
                })
            }
        }
    }
}

fn serve(handle: &AppHandle, inbox: &Receiver<Message>) {
    let mut due: Option<Instant> = None;
    let mut failures = 0;
    loop {
        let chore = app::with(handle, |app| lock(&app.recorder.state).next_chore());
        let message = match due.into_iter().chain(chore).min() {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(next) => inbox.recv_timeout(next.saturating_duration_since(Instant::now())),
        };
        let trouble = match message {
            Ok(Message::Look(delay)) => {
                due = Some(Instant::now() + delay);
                failures = 0;
                continue;
            }
            Ok(Message::Event(session, event, at)) => app::with(handle, |app| {
                let since = app.recorder.session().map(|session| session.since);
                if since.is_some_and(|since| since.elapsed() > STEADY) {
                    failures = 0;
                }
                app.recorder_event(session, event, at)
            }),
            Err(RecvTimeoutError::Timeout) => {
                app::with(handle, App::do_chores);
                if due.is_none_or(|due| Instant::now() < due) {
                    continue;
                }
                due = None;
                app::with(handle, App::reconcile).err()
            }
            Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => {
                app::with(handle, |app| {
                    app.end_session(false);
                    let last = lock(&app.recorder.state).last.take();
                    drop(last);
                });
                return;
            }
        };
        if let Some(error) = trouble {
            let has_tries = failures < RETRIES.len();
            if app::with(handle, |app| app.note_trouble(error, has_tries)) {
                due = Some(Instant::now() + RETRIES[failures]);
                failures += 1;
            }
        }
    }
}
