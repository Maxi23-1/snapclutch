//! Which game runs, and what the user wants to be different for it.

mod judge;
mod list;
#[cfg(windows)]
mod program;
mod stores;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(not(windows))]
#[path = "unix.rs"]
mod system;

pub use judge::Front;
pub use list::id_of;
#[cfg(windows)]
pub use program::{description, thumbnail};
#[cfg(windows)]
pub use system::path_of;

use crate::{
    app::App,
    detectors,
    error::{AppError, Result},
    notice::Notice,
    store::Document,
    util::{is_safe_id, lock, now_ms, Id},
    window,
};
use base64::Engine as _;
use judge::{Clues, Verdict};
#[cfg(windows)]
use program::icon;
use serde::{Deserialize, Serialize};
use snapclutch_core::GameProfile;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    sync::Mutex,
};
#[cfg(not(windows))]
use system::{description, icon};
use system::{open_programs, Watcher};

/// Saved as `games.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GamesFile {
    /// Only games that differ from the built-in list.
    pub profiles: Vec<GameProfile>,
    pub seen: BTreeMap<Id, SeenGame>,
}

/// A game that was played on this computer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SeenGame {
    pub name: String,
    /// The program, which also has the icon.
    pub path: PathBuf,
    pub last_played: u64,
}

/// The game that runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub id: Id,
    pub name: String,
    pub front: Front,
}

/// `GameInfo` of the window.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    #[serde(flatten)]
    profile: GameProfile,
    clips: usize,
    running: bool,
    last_played: Option<u64>,
    /// An address of the `snap` protocol.
    icon: Option<String>,
    offers: Vec<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpenProgram {
    program: String,
    name: String,
    /// A `data:` address.
    icon: Option<String>,
}

#[derive(Default)]
pub struct Games {
    pub file: Mutex<GamesFile>,
    playing: Mutex<Option<Playing>>,
    watcher: Mutex<Option<Watcher>>,
}

impl Games {
    pub fn new(file: GamesFile) -> Self {
        Self {
            file: Mutex::new(file),
            ..Self::default()
        }
    }

    pub fn playing(&self) -> Option<Playing> {
        lock(&self.playing).clone()
    }

    pub fn profile(&self, id: &str) -> Option<GameProfile> {
        let file = lock(&self.file);
        file.profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
    }

    /// The name of a game from now or from earlier.
    pub fn name_of(&self, id: &str) -> Option<String> {
        let file = lock(&self.file);
        let own = file.profiles.iter().find(|profile| profile.id == id);
        own.map(|profile| profile.name.clone())
            .or_else(|| file.seen.get(id).map(|seen| seen.name.clone()))
            .or_else(|| list::by_id(id).map(|(name, _)| name.to_owned()))
    }

    /// Where the program of a game was when it was last played.
    pub fn program_of(&self, id: &str) -> Option<PathBuf> {
        lock(&self.file).seen.get(id).map(|seen| seen.path.clone())
    }

    /// The other way round, for files in a folder that has the name of a game.
    pub fn id_by_folder(&self, folder: &str) -> Option<Id> {
        let id = id_of(folder);
        self.name_of(&id).map(|_| id)
    }
}

impl App {
    pub fn watch_games(&self) {
        *lock(&self.games.watcher) = Watcher::start(self.handle.clone());
    }

    pub fn stop_watching_games(&self) {
        lock(&self.games.watcher).take();
    }

    fn judge(&self, front: &Front, clues: &impl Clues) -> Verdict {
        let profiles = lock(&self.games.file).profiles.clone();
        judge::judge(front, &profiles, clues)
    }

    /// A game came to the front, or one that runs has another window now.
    fn game_in_front(&self, id: Id, name: String, front: &Front) {
        {
            let mut file = lock(&self.games.file);
            let seen = file.seen.entry(id.clone()).or_default();
            *seen = SeenGame {
                name: name.clone(),
                path: front.path.clone(),
                last_played: now_ms(),
            };
        }
        self.saver.mark(Document::Games);
        let game = Playing {
            id,
            name,
            front: front.clone(),
        };
        if self
            .games
            .profile(&game.id)
            .is_some_and(|profile| !profile.events.is_empty())
        {
            // An update of the game may have taken its settings with it.
            self.prepare_events(&game.id, true);
        }
        let before = lock(&self.games.playing).replace(game.clone());
        if before.is_none_or(|before| before.id != game.id) {
            self.game_changed();
            if self.blocks_keys(&game) {
                self.give_notice(Notice::KeysBlocked);
            }
        } else {
            self.look_at_recording();
        }
    }

    /// Windows does not tell us about keys that are pressed in a program with more rights.
    pub fn blocks_keys(&self, game: &Playing) -> bool {
        game.front.is_elevated && !self.settings().hotkeys.is_empty()
    }

    fn game_ended(&self) {
        let ended = lock(&self.games.playing).take();
        if let Some(ended) = ended {
            if let Some(seen) = lock(&self.games.file).seen.get_mut(&ended.id) {
                seen.last_played = now_ms();
            }
            self.saver.mark(Document::Games);
            self.game_changed();
        }
    }

    fn game_changed(&self) {
        if self.games.playing().is_some() {
            self.let_window_go();
            self.stop_forecasting();
        } else {
            self.go_on_forecasting();
        }
        self.look_at_recording();
        self.refresh_voice();
        self.refresh_detectors();
        self.jobs.game_runs(self.games.playing().is_some());
        self.announce_games();
    }

    /// Everything the window shows: games that were played, changed, or have clips.
    pub fn list_games(&self) -> Vec<GameInfo> {
        let clips = self.library.count_by_game();
        let playing = self.games.playing().map(|game| game.id);
        let file = lock(&self.games.file).clone();
        let mut ids: Vec<&Id> = file.seen.keys().collect();
        ids.extend(file.profiles.iter().map(|profile| &profile.id));
        ids.extend(clips.keys());
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .map(|id| self.describe(id, &file, &clips, playing.as_ref()))
            .collect()
    }

    fn describe(
        &self,
        id: &Id,
        file: &GamesFile,
        clips: &HashMap<Id, usize>,
        playing: Option<&Id>,
    ) -> GameInfo {
        let seen = file.seen.get(id);
        let own = file.profiles.iter().find(|profile| profile.id == *id);
        let profile = own.cloned().unwrap_or_else(|| {
            let known = list::by_id(id);
            let of_seen = || {
                let program = seen.and_then(|seen| seen.path.file_name());
                program
                    .map(|name| name.to_string_lossy().to_lowercase())
                    .into_iter()
                    .collect()
            };
            GameProfile {
                id: id.clone(),
                name: seen
                    .map(|seen| seen.name.clone())
                    .or_else(|| known.as_ref().map(|(name, _)| (*name).to_owned()))
                    .unwrap_or_else(|| id.clone()),
                programs: known.map_or_else(of_seen, |(_, programs)| programs),
                ..GameProfile::default()
            }
        });
        let has_icon = cfg!(windows) && seen.is_some_and(|seen| seen.path.exists());
        GameInfo {
            clips: clips.get(id).copied().unwrap_or(0),
            running: playing == Some(id),
            last_played: seen.map(|seen| seen.last_played),
            icon: has_icon.then(|| format!("icon/{id}")),
            offers: detectors::offers(id),
            profile,
        }
    }

    pub fn set_game(&self, mut game: GameProfile) -> Result<()> {
        if !is_safe_id(&game.id) || game.name.trim().is_empty() {
            return Err(AppError::unsupported("a game without a name"));
        }
        for program in &mut game.programs {
            *program = program.trim().to_lowercase();
        }
        game.programs.retain(|program| !program.is_empty());
        if let Some(record) = &mut game.record {
            crate::settings::tidy_record(record);
        }
        self.prepare_events(&game.id, !game.events.is_empty());
        {
            let mut file = lock(&self.games.file);
            match file.profiles.iter_mut().find(|own| own.id == game.id) {
                Some(own) => *own = game,
                None => file.profiles.push(game),
            }
        }
        self.games_changed();
        Ok(())
    }

    /// The game is as if it had never been seen. Its clips stay.
    pub fn forget_game(&self, id: &str) {
        self.prepare_events(id, false);
        {
            let mut file = lock(&self.games.file);
            file.profiles.retain(|profile| profile.id != id);
            if self.games.playing().is_none_or(|game| game.id != id) {
                file.seen.remove(id);
            }
        }
        self.games_changed();
    }

    fn games_changed(&self) {
        self.saver.mark(Document::Games);
        if let Some(watcher) = &*lock(&self.games.watcher) {
            watcher.judge_again();
        }
        self.look_at_recording();
        self.refresh_detectors();
        self.announce_games();
    }

    pub fn announce_games(&self) {
        if window::is_open(&self.handle) {
            self.tell_window("games", || self.list_games());
        }
    }

    /// Slow the first time: the icon is taken from the program and kept.
    pub fn game_icon(&self, id: &str) -> Result<Vec<u8>> {
        let file = self.paths.icons().join(format!("{id}.png"));
        if let Ok(known) = fs::read(&file) {
            return Ok(known);
        }
        let picture = self.games.program_of(id).and_then(|path| icon(&path));
        let picture = picture.ok_or_else(AppError::not_found)?;
        fs::create_dir_all(self.paths.icons())?;
        fs::write(file, &picture)?;
        Ok(picture)
    }
}

/// Programs that the user can make a game of.
pub fn running_programs() -> Vec<OpenProgram> {
    let mut found: Vec<OpenProgram> = open_programs()
        .iter()
        .filter_map(|path| {
            let program = path.file_name()?.to_string_lossy().to_lowercase();
            let stem = path.file_stem()?.to_string_lossy();
            Some(OpenProgram {
                name: description(path).unwrap_or_else(|| stem.into_owned()),
                icon: icon(path).map(|picture| {
                    let text = base64::engine::general_purpose::STANDARD.encode(picture);
                    format!("data:image/png;base64,{text}")
                }),
                program,
            })
        })
        .collect();
    found.sort_by_key(|program| program.name.to_lowercase());
    found.dedup_by(|a, b| a.program == b.program);
    found
}
