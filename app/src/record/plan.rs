//! What should be recorded right now, as pure functions of the situation.

use crate::{games::Playing, recommend, util::Id};
use snapclutch_core::{
    AudioRole, CaptureConfig, GameProfile, Hardware, RecordMode, RecordSettings, Settings, Target,
};
use std::path::PathBuf;

pub struct Situation<'a> {
    pub settings: &'a Settings,
    pub game: Option<&'a Playing>,
    pub profile: Option<&'a GameProfile>,
    /// The user switched the replay on or off by hand.
    pub switch: Option<bool>,
    /// A full recording was asked for, so there has to be a recorder.
    pub recording: bool,
    pub hardware: &'a Hardware,
    /// What the hardware is good for, for the quality of [`record_settings`].
    pub choice: &'a recommend::Choice,
    /// Where the part of the replay goes that memory has no room for.
    pub spill: PathBuf,
}

/// What a recorder does, or should do.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub config: CaptureConfig,
    /// Id and name.
    pub game: Option<(Id, String)>,
}

impl Wish {
    pub fn is_of_screen(&self) -> bool {
        !matches!(self.config.target, Target::Window { .. })
    }
}

/// The settings of the game, or the general ones.
pub fn record_settings<'a>(
    settings: &'a Settings,
    profile: Option<&'a GameProfile>,
) -> &'a RecordSettings {
    profile
        .and_then(|profile| profile.record.as_ref())
        .unwrap_or(&settings.record)
}

/// `None` if nothing should be recorded.
pub fn wish(now: &Situation) -> Option<Wish> {
    let by_itself = match now.settings.mode {
        RecordMode::Games => now.game.is_some(),
        RecordMode::Always => true,
        RecordMode::Manual => false,
    };
    if !now.switch.unwrap_or(by_itself) && !now.recording {
        return None;
    }
    let own = record_settings(now.settings, now.profile);
    let record = if own.automatic {
        recommend::apply(own, now.choice)
    } else {
        own.clone()
    };
    let mut memory = now.settings.memory_limit;
    if own.automatic {
        memory = memory.min(now.choice.memory);
    }
    let mut audio = record.audio;
    if now.game.is_none() {
        // Without a game all sound of the computer is on the other track.
        audio.retain(|track| track.role != AudioRole::Game);
    }
    Some(Wish {
        config: CaptureConfig {
            target: target(now),
            codec: record.codec,
            encoder: record.encoder,
            height: record.height,
            fps: record.fps,
            bitrate: record.bitrate,
            cursor: record.cursor,
            audio,
            game_process: now.game.map(|game| game.front.process),
            replay_seconds: record.replay_seconds,
            memory_limit: memory,
            spill_folder: now.settings.spill_to_disk.then(|| now.spill.clone()),
            ..CaptureConfig::default()
        },
        game: now.game.map(|game| (game.id.clone(), game.name.clone())),
    })
}

fn target(now: &Situation) -> Target {
    let Some(game) = now.game else {
        return Target::PrimaryMonitor;
    };
    if !now.settings.prefer_screen {
        return Target::Window {
            window: game.front.window,
            process: game.front.process,
        };
    }
    // The screen that the game is on.
    let mut monitors = now.hardware.monitors.iter();
    match monitors.find(|monitor| monitor.id == game.front.monitor) {
        Some(monitor) => Target::Monitor {
            id: monitor.id.clone(),
        },
        None => Target::PrimaryMonitor,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Keep,
    Start(Wish),
    Stop,
    /// Something is different, but a full recording must not be cut in two for it.
    Later,
}

/// How to get from what runs to what should.
pub fn step(running: Option<&Wish>, recording: bool, wish: Option<Wish>) -> Step {
    match (running, wish) {
        (None, None) => Step::Keep,
        (None, Some(wish)) => Step::Start(wish),
        (Some(_), None) => Step::Stop,
        (Some(running), Some(wish)) if *running == wish => Step::Keep,
        (Some(running), Some(wish)) => {
            let same_game = match (&running.game, &wish.game) {
                (Some(running), Some(wish)) => running.0 == wish.0,
                // The user records the screen, and a game was started meanwhile.
                (None, _) => true,
                (Some(_), None) => false,
            };
            if recording && same_game {
                Step::Later
            } else {
                Step::Start(wish)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::Front;
    use snapclutch_core::{Monitor, Quality};

    fn game(id: &str) -> Playing {
        Playing {
            id: id.into(),
            name: id.to_uppercase(),
            front: Front {
                process: 7,
                window: 9,
                monitor: "two".into(),
                ..Front::default()
            },
        }
    }

    struct Setup {
        settings: Settings,
        game: Option<Playing>,
        profile: Option<GameProfile>,
        switch: Option<bool>,
        recording: bool,
    }

    impl Default for Setup {
        fn default() -> Self {
            Self {
                settings: Settings::default(),
                game: Some(game("a")),
                profile: None,
                switch: None,
                recording: false,
            }
        }
    }

    impl Setup {
        fn wish(&self) -> Option<Wish> {
            let hardware = Hardware {
                monitors: vec![Monitor {
                    id: "two".into(),
                    ..Monitor::default()
                }],
                ..Hardware::default()
            };
            let choice = recommend::recommend(&hardware, Quality::Balanced, &[]);
            wish(&Situation {
                settings: &self.settings,
                game: self.game.as_ref(),
                profile: self.profile.as_ref(),
                switch: self.switch,
                recording: self.recording,
                hardware: &hardware,
                choice: &choice,
                spill: "spill".into(),
            })
        }

        fn mode(mode: RecordMode, game: Option<Playing>) -> Self {
            Self {
                settings: Settings {
                    mode,
                    ..Settings::default()
                },
                game,
                ..Self::default()
            }
        }
    }

    #[test]
    fn the_mode_decides_unless_the_user_does() {
        let is_on = |mode, game, switch| {
            let setup = Setup {
                switch,
                ..Setup::mode(mode, game)
            };
            setup.wish().is_some()
        };
        assert!(is_on(RecordMode::Games, Some(game("a")), None));
        assert!(!is_on(RecordMode::Games, None, None));
        assert!(is_on(RecordMode::Games, None, Some(true)));
        assert!(!is_on(RecordMode::Games, Some(game("a")), Some(false)));
        assert!(is_on(RecordMode::Always, None, None));
        assert!(!is_on(RecordMode::Manual, Some(game("a")), None));
        assert!(is_on(RecordMode::Manual, Some(game("a")), Some(true)));
    }

    #[test]
    fn a_full_recording_needs_a_recorder() {
        let setup = Setup {
            recording: true,
            ..Setup::mode(RecordMode::Manual, None)
        };
        let wish = setup.wish().unwrap();
        assert_eq!(wish.config.target, Target::PrimaryMonitor);
        assert!(wish.is_of_screen());
        let mut roles = wish.config.audio.iter().map(|track| track.role);
        assert!(roles.all(|role| role != AudioRole::Game));
    }

    #[test]
    fn the_window_or_its_screen_is_recorded() {
        let mut setup = Setup::default();
        let (window, process) = (9, 7);
        let wish = setup.wish().unwrap();
        assert_eq!(wish.config.target, Target::Window { window, process });
        assert_eq!(wish.config.game_process, Some(7));
        setup.settings.prefer_screen = true;
        let id = "two".to_owned();
        assert_eq!(setup.wish().unwrap().config.target, Target::Monitor { id });
    }

    #[test]
    fn a_profile_replaces_the_general_settings() {
        let mut setup = Setup::default();
        let record = RecordSettings {
            automatic: false,
            fps: 144,
            replay_seconds: 300,
            ..RecordSettings::default()
        };
        setup.profile = Some(GameProfile {
            record: Some(record),
            ..GameProfile::default()
        });
        let config = setup.wish().unwrap().config;
        assert_eq!((config.fps, config.replay_seconds), (144, 300));
        // Automatic settings follow the hardware instead, which is an unknown one here.
        setup.profile = None;
        let config = setup.wish().unwrap().config;
        assert_eq!((config.fps, config.height), (30, 720));
    }

    #[test]
    fn it_only_starts_again_for_a_reason() {
        let mut setup = Setup::default();
        let first = setup.wish().unwrap();
        assert_eq!(step(None, false, None), Step::Keep);
        assert_eq!(
            step(None, false, Some(first.clone())),
            Step::Start(first.clone())
        );
        assert_eq!(step(Some(&first), false, None), Step::Stop);

        // Things that have nothing to do with recording.
        setup.settings.accent = "#ffffff".into();
        setup.settings.storage_limit = 7;
        assert_eq!(step(Some(&first), false, setup.wish()), Step::Keep);

        setup.settings.record.replay_seconds = 90;
        let second = setup.wish();
        assert_eq!(step(Some(&first), true, second.clone()), Step::Later);
        assert_eq!(
            step(Some(&first), false, second.clone()),
            Step::Start(second.unwrap())
        );
    }

    #[test]
    fn a_full_recording_ends_with_its_game() {
        let one = Setup::default().wish().unwrap();
        let other = Setup {
            game: Some(game("b")),
            ..Setup::default()
        };
        let other = other.wish().unwrap();
        assert_eq!(
            step(Some(&one), true, Some(other.clone())),
            Step::Start(other.clone())
        );
        // But one of the screen goes on when a game starts.
        let screen = Setup::mode(RecordMode::Always, None).wish().unwrap();
        assert_eq!(step(Some(&screen), true, Some(other)), Step::Later);
    }
}
