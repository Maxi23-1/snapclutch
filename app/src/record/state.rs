//! What the recorder's thread and the keys share, and everything that can be decided from that alone.

use super::{region::Region, Session};
use crate::{error::AppError, notice::Notice, util::Id};
use snapclutch_core::{AudioRole, Hardware, Marker};
use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Many press the key only when the game is over, or has crashed.
const KEPT: Duration = Duration::from_secs(60);
/// A microphone that is just being exchanged is gone for a moment.
const PATIENCE: Duration = Duration::from_secs(5);
/// What is missing this early was missing from the start.
const START: Duration = Duration::from_secs(10);
/// "Everything" of a replay that has only begun is less than this, in seconds.
const JUST_BEGUN: u32 = 15;

#[derive(Default)]
pub(super) struct State {
    /// The user switched the replay on or off, against what the mode would do.
    pub switch: Option<bool>,
    pub muted: bool,
    pub running: Option<Session>,
    /// The replay of the game that ended last.
    pub last: Option<Last>,
    pub session: u64,
    pub problem: Option<AppError>,
    /// A full recording was asked for.
    pub wants_full: bool,
    /// When that was.
    pub asked: Option<Instant>,
    pub full: Option<Full>,
    /// A part of the screen that is recorded next to all this.
    pub region: Option<Region>,
    /// Moments that the user or a game marked.
    pub marks: Vec<(Instant, String)>,
    /// Files that are being written, which are not clips yet.
    pub unfinished: HashSet<PathBuf>,
    /// Clips that are being written right now.
    pub saves: usize,
    /// Tracks that nothing is recorded on, although it should be.
    pub silent: Vec<Silent>,
    /// Those of the recorder before this one that the user knows about.
    pub known_silent: Vec<(AudioRole, String)>,
    /// A microphone has worked on this computer, now or on another day.
    pub mic_has_worked: bool,
    /// The last file had to go into another folder than the user wants.
    pub elsewhere: bool,
}

/// A recorder that has ended and still has its replay.
#[derive(Clone)]
pub(super) struct Last {
    pub session: Session,
    pub ended: Instant,
}

#[derive(Clone, Debug)]
pub(super) struct Silent {
    pub role: AudioRole,
    pub name: String,
    pub since: Instant,
    /// The user counts on it. Without that, the window says it and no notice does.
    pub expected: bool,
    /// The user has seen a notice about it.
    pub told: bool,
}

/// A recording from start to end, next to the replay.
#[derive(Clone)]
pub(super) struct Full {
    pub path: PathBuf,
    pub game: Option<Id>,
    /// What was marked in it, by its place in the file.
    pub marks: Vec<Marker>,
    pub begun: Instant,
    /// It is not in the folder of the clips, because that did not work.
    pub elsewhere: bool,
}

impl State {
    /// What the last `seconds` are saved from, and when that ended if it is over.
    pub fn source(&self, seconds: Option<u32>) -> Option<(Session, Option<Instant>)> {
        let running = self.running.as_ref();
        let running = running.filter(|session| session.wish.has_replay());
        let last = self.last.as_ref().filter(|last| last.is_kept());
        let reaches_back = Duration::from_secs(seconds.unwrap_or(JUST_BEGUN).into());
        match (running, last) {
            // The screen is recorded since the game ended, but not for as long as was asked for.
            (Some(running), Some(last)) if running.since.elapsed() < reaches_back => {
                Some((last.session.clone(), Some(last.ended)))
            }
            (Some(running), _) => Some((running.clone(), None)),
            (None, last) => last.map(|last| (last.session.clone(), Some(last.ended))),
        }
    }

    /// A recording has begun. False if the user has changed their mind meanwhile, and then it has to end.
    pub fn begin(&mut self, full: Full) -> bool {
        self.full = Some(full);
        self.wants_full
    }

    /// The recorder does not work. True if a recording was to begin, which nobody expects any more when it works
    /// again in some minutes, or with the next game.
    pub fn give_up_recording(&mut self) -> bool {
        self.full.is_none() && std::mem::take(&mut self.wants_full)
    }

    /// Takes what runs away. A replay that is `kept` can be saved for a while. Whoever calls this ends the capture,
    /// without holding the lock.
    pub fn end(&mut self, kept: bool) -> Option<Session> {
        let ended = self.running.take()?;
        let told = self.silent.drain(..).filter(|silent| silent.told);
        self.known_silent = told.map(|silent| (silent.role, silent.name)).collect();
        if kept && ended.wish.has_replay() && ended.wish.game.is_some() {
            self.last = Some(Last {
                session: ended.clone(),
                ended: Instant::now(),
            });
        }
        Some(ended)
    }

    /// What the computer was like when the recorder of this game began.
    pub fn hardware_of(&self, game: Option<&Id>) -> Option<Hardware> {
        let running = self.running.as_ref()?;
        let of = running.wish.game.as_ref().map(|(id, _)| id);
        (of == game).then(|| running.hardware.clone())
    }

    /// Hands out the old replay if its time is over. Dropping it gives its memory back, which takes a moment.
    pub fn take_outdated(&mut self) -> Option<Last> {
        self.last.take_if(|last| !last.is_kept())
    }

    /// Whether a microphone is being recorded, and has been for long enough to be sure.
    pub fn mic_works(&self) -> bool {
        let is_missing = self
            .silent
            .iter()
            .any(|silent| silent.role == AudioRole::Mic);
        !is_missing
            && self.running.as_ref().is_some_and(|session| {
                session.since.elapsed() >= START && session.wish.mics().next().is_some()
            })
    }

    /// Many computers have no microphone, and their users know that.
    fn is_expected(&self, role: AudioRole) -> bool {
        let is_chosen = || {
            let running = self.running.as_ref();
            running.is_some_and(|session| session.wish.mics().any(|mic| mic.device.is_some()))
        };
        role != AudioRole::Mic || self.mic_has_worked || is_chosen()
    }

    /// Something that a sound is recorded from is gone, or back.
    pub fn sound_changed(&mut self, role: AudioRole, name: String, is_silent: bool) {
        let known = self
            .silent
            .iter()
            .position(|silent| silent.role == role && silent.name == name);
        match (known, is_silent) {
            (None, true) => {
                // Nobody has to hear with every game that the microphone is still missing.
                let has_just_begun = self
                    .running
                    .as_ref()
                    .is_some_and(|session| session.since.elapsed() < START);
                let key = (role, name);
                let told = has_just_begun && self.known_silent.contains(&key);
                let (role, name) = key;
                let expected = self.is_expected(role);
                self.silent.push(Silent {
                    role,
                    name,
                    since: Instant::now(),
                    expected,
                    told,
                });
            }
            (Some(at), false) => _ = self.silent.remove(at),
            _ => {}
        }
    }

    /// For the window: `mic` for the own voice, and `sound` for anything else.
    pub fn silent_sounds(&self) -> Vec<&'static str> {
        let is_voice = |silent: &Silent| silent.role == AudioRole::Mic;
        let mut sounds = Vec::new();
        if self.silent.iter().any(is_voice) {
            sounds.push("mic");
        }
        if !self.silent.iter().all(is_voice) {
            sounds.push("sound");
        }
        sounds
    }

    /// What to say about sounds that have been missing for a while. Each is said once, until it was there again.
    pub fn news_of_silence(&mut self) -> Option<Notice> {
        let mut news = None;
        for silent in &mut self.silent {
            if silent.is_untold() && silent.since.elapsed() >= PATIENCE {
                silent.told = true;
                // The own voice is what cannot be had back in any other way.
                news = match silent.role {
                    AudioRole::Mic => Some(Notice::MicSilent),
                    _ => news.or(Some(Notice::SoundSilent)),
                };
            }
        }
        news
    }

    /// When there is something to do that nobody will ask for.
    pub fn next_chore(&self) -> Option<Instant> {
        let forget = self.last.as_ref().map(|last| last.ended + KEPT);
        let untold = self.silent.iter().filter(|silent| silent.is_untold());
        let tell = untold.map(|silent| silent.since + PATIENCE);
        tell.chain(forget).min()
    }
}

impl Silent {
    fn is_untold(&self) -> bool {
        self.expected && !self.told
    }
}

impl Last {
    fn is_kept(&self) -> bool {
        self.ended.elapsed() < KEPT
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::record::Wish;
    use snapclutch_capture::{CaptureError, Recorder, Saved, Snapshot};
    use snapclutch_core::{AudioTrackConfig, CaptureConfig, CaptureStats};
    use std::{
        path::Path,
        sync::{
            atomic::{AtomicBool, Ordering::Relaxed},
            Arc,
        },
    };

    /// A recorder that records nothing.
    #[derive(Default)]
    pub struct StandIn {
        pub ended: AtomicBool,
    }

    impl Recorder for StandIn {
        fn snapshot(&self, _: Option<f32>) -> Result<Snapshot, CaptureError> {
            Err(CaptureError::Other("only a stand-in".into()))
        }
        fn end_capture(&self) {
            self.ended.store(true, Relaxed);
        }
        fn start_recording(&self, _: &Path) -> Result<(), CaptureError> {
            Ok(())
        }
        fn pause_recording(&self, _: bool) -> Result<(), CaptureError> {
            Ok(())
        }
        fn stop_recording(&self) -> Result<Saved, CaptureError> {
            Err(CaptureError::Other("only a stand-in".into()))
        }
        fn screenshot(&self, _: &Path) -> Result<(), CaptureError> {
            Ok(())
        }
        fn mute(&self, _: AudioRole, _: bool) {}
        fn stats(&self) -> CaptureStats {
            CaptureStats::default()
        }
    }

    fn ago(seconds: u64) -> Instant {
        Instant::now() - Duration::from_secs(seconds)
    }

    /// A recorder that has run for so many seconds.
    fn session(game: Option<&str>, seconds: u64) -> Session {
        Session {
            recorder: Arc::new(StandIn::default()),
            wish: Wish {
                config: CaptureConfig::default(),
                game: game.map(|id| (id.into(), id.into())),
            },
            since: ago(seconds),
            hardware: Hardware::default(),
        }
    }

    fn state(running: Option<Session>) -> State {
        State {
            running,
            ..State::default()
        }
    }

    fn game_of(source: Option<(Session, Option<Instant>)>) -> Option<(Option<Id>, bool)> {
        source.map(|(session, ended)| (session.wish.game.map(|(id, _)| id), ended.is_some()))
    }

    #[test]
    fn the_replay_of_a_game_outlives_it_for_a_minute() {
        let mut state = state(Some(session(Some("a"), 500)));
        assert_eq!(game_of(state.source(None)), Some((Some("a".into()), false)));
        assert!(state.end(true).is_some());
        assert!(state.running.is_none() && state.next_chore().is_some());
        assert_eq!(
            game_of(state.source(Some(30))),
            Some((Some("a".into()), true))
        );
        assert!(state.take_outdated().is_none());
        state.last.as_mut().unwrap().ended = ago(61);
        assert_eq!(game_of(state.source(Some(30))), None);
        assert!(state.take_outdated().is_some() && state.last.is_none());
    }

    #[test]
    fn a_replay_that_nobody_wants_any_more_is_not_kept() {
        let mut switched_off = state(Some(session(Some("a"), 500)));
        switched_off.end(false);
        let mut of_the_screen = state(Some(session(None, 500)));
        of_the_screen.end(true);
        let mut by_hand = session(Some("a"), 500);
        by_hand.wish.config.replay_seconds = 0;
        let mut by_hand = state(Some(by_hand));
        by_hand.end(true);
        for state in [switched_off, of_the_screen, by_hand] {
            assert!(state.last.is_none() && state.source(None).is_none());
        }
    }

    #[test]
    fn right_after_a_game_the_game_counts_and_not_the_screen() {
        let mut state = state(Some(session(Some("a"), 500)));
        state.end(true);
        state.last.as_mut().unwrap().ended = ago(20);
        state.running = Some(session(None, 20));
        let of_game = Some((Some("a".into()), true));
        assert_eq!(game_of(state.source(Some(30))), of_game);
        // The screen has these seconds by now.
        assert_eq!(game_of(state.source(Some(15))), Some((None, false)));
        assert_eq!(game_of(state.source(None)), Some((None, false)));
    }

    #[test]
    fn a_recording_only_goes_on_if_it_is_still_wanted() {
        let full = || Full {
            path: "a.mp4".into(),
            game: None,
            marks: Vec::new(),
            begun: Instant::now(),
            elsewhere: false,
        };
        let mut state = State {
            wants_full: true,
            ..State::default()
        };
        assert!(state.begin(full()));
        // One that runs is not given up because of the replay.
        assert!(!state.give_up_recording() && state.wants_full);
        // The key was pressed again while a slow disk made the file.
        state = State::default();
        assert!(!state.begin(full()) && state.full.is_some());
        state = State {
            wants_full: true,
            ..State::default()
        };
        assert!(state.give_up_recording() && !state.wants_full);
        assert!(!state.give_up_recording());
    }

    #[test]
    fn the_computer_stays_the_same_for_a_game() {
        let mut running = session(Some("a"), 5);
        running.hardware.memory = 7;
        let state = state(Some(running));
        let memory = |id: &str| state.hardware_of(Some(&id.into())).map(|all| all.memory);
        assert_eq!((memory("a"), memory("b")), (Some(7), None));
        assert_eq!(State::default().hardware_of(None), None);
    }

    #[test]
    fn a_missing_sound_is_said_once_and_not_at_once() {
        let mut state = State {
            mic_has_worked: true,
            ..State::default()
        };
        state.sound_changed(AudioRole::Mic, "Microphone".into(), true);
        assert_eq!(state.news_of_silence(), None);
        assert!(state.next_chore().is_some());
        state.silent[0].since = ago(6);
        assert_eq!(state.news_of_silence(), Some(Notice::MicSilent));
        assert_eq!(state.news_of_silence(), None);
        assert!(state.next_chore().is_none());
        assert_eq!(state.silent_sounds(), ["mic"]);
        // Gone again after it was back is news.
        state.sound_changed(AudioRole::Mic, "Microphone".into(), false);
        assert!(state.silent.is_empty());
        state.sound_changed(AudioRole::Mic, "Microphone".into(), true);
        assert!(!state.silent[0].told);
    }

    /// What is said a while after the microphone went missing.
    fn missing(state: &mut State) -> Option<Notice> {
        state.sound_changed(AudioRole::Mic, "Microphone".into(), true);
        state.silent[0].since = ago(6);
        state.news_of_silence()
    }

    fn with_mic(mut session: Session, enabled: bool, device: Option<&str>) -> Session {
        session.wish.config.audio = vec![AudioTrackConfig {
            role: AudioRole::Mic,
            enabled,
            device: device.map(Into::into),
            ..AudioTrackConfig::default()
        }];
        session
    }

    #[test]
    fn a_computer_without_a_microphone_gets_no_notice() {
        let mut state = state(Some(with_mic(session(Some("a"), 1), true, None)));
        assert_eq!(missing(&mut state), None);
        assert!(state.next_chore().is_none());
        assert_eq!(state.silent_sounds(), ["mic"]);
        // Other sounds are there on every computer.
        state.sound_changed(AudioRole::Game, "Game".into(), true);
        state.silent[1].since = ago(6);
        assert_eq!(state.news_of_silence(), Some(Notice::SoundSilent));
        // The user chose one by name since then.
        state.end(true);
        state.running = Some(with_mic(session(Some("a"), 1), true, Some("usb")));
        assert_eq!(missing(&mut state), Some(Notice::MicSilent));
    }

    #[test]
    fn a_microphone_works_when_it_was_recorded_for_a_while() {
        let works = |seconds, enabled| {
            state(Some(with_mic(session(None, seconds), enabled, None))).mic_works()
        };
        assert!(works(11, true) && !works(1, true) && !works(11, false));
        assert!(!State::default().mic_works());
        let mut state = state(Some(with_mic(session(None, 11), true, None)));
        state.sound_changed(AudioRole::Mic, "Microphone".into(), true);
        assert!(!state.mic_works());
    }

    #[test]
    fn a_microphone_that_stays_away_is_missed_only_once() {
        let mut state = state(Some(session(Some("a"), 1)));
        state.mic_has_worked = true;
        assert_eq!(missing(&mut state), Some(Notice::MicSilent));
        state.end(true);
        assert!(state.silent_sounds().is_empty());
        state.running = Some(session(Some("b"), 1));
        assert_eq!(missing(&mut state), None);
        assert_eq!(state.silent_sounds(), ["mic"]);
        // Unplugged in the middle of a game is another thing.
        state.silent.clear();
        state.running = Some(session(Some("b"), 100));
        assert_eq!(missing(&mut state), Some(Notice::MicSilent));
    }
}
