//! Decides whether the program in front is a game.

use super::{
    list::{self, Program},
    stores,
};
use snapclutch_core::GameProfile;
use std::path::PathBuf;

/// How much of its monitor a window takes up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cover {
    /// All of it, and there is no title bar.
    Full,
    /// Large enough to play in.
    Large,
    #[default]
    Small,
}

/// A program with a window, as it was found in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Front {
    pub process: u32,
    /// The HWND on Windows. 0 where windows have no number.
    pub window: u64,
    pub path: PathBuf,
    pub title: String,
    /// What the system calls the monitor that it is on.
    pub monitor: String,
    pub cover: Cover,
    /// It runs with the rights of an administrator, and we do not.
    pub is_elevated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Game {
        id: String,
        name: String,
    },
    Never,
    /// It does not look like one now. That may change once it has finished starting.
    NotYet,
}

/// What takes longer to find out, and is only asked for if nothing else helps.
pub trait Clues {
    /// The program draws with Direct3D or Vulkan.
    fn draws(&self, front: &Front) -> bool;
    /// What the program calls itself.
    fn product(&self, front: &Front) -> Option<String>;
}

/// `profiles` are those that the user made or changed.
pub fn judge(front: &Front, profiles: &[GameProfile], clues: &impl Clues) -> Verdict {
    let program = Program::new(&front.path, &front.title);
    if program.name.is_empty() {
        return Verdict::NotYet;
    }
    let as_profile = |profile: &GameProfile| {
        if profile.ignored {
            Verdict::Never
        } else {
            Verdict::Game {
                id: profile.id.clone(),
                name: profile.name.clone(),
            }
        }
    };
    let is_of = |profile: &&GameProfile| {
        let mut programs = profile.programs.iter();
        programs.any(|other| list::plain_name(other) == program.name)
    };
    // What the user added goes before everything else, even a browser.
    if let Some(profile) = profiles.iter().filter(|p| p.custom).find(is_of) {
        return as_profile(profile);
    }
    let named = |name: String| {
        let id = list::id_of(&name);
        match profiles.iter().find(|profile| profile.id == id) {
            Some(profile) => as_profile(profile),
            None => Verdict::Game { id, name },
        }
    };
    if let Some(name) = list::find(&program) {
        return named(name.to_owned());
    }
    if list::is_never_a_game(&program.name) {
        return Verdict::Never;
    }
    if front.cover == Cover::Small {
        return Verdict::NotYet;
    }
    if let Some(folder) = stores::folder_of(&front.path) {
        return named(stores::name_of(&folder));
    }
    if front.cover != Cover::Full {
        return Verdict::NotYet;
    }
    // Asking for the libraries of a program is the last resort: files next to it say the same and
    // leave the program alone.
    if !stores::has_marks(&front.path) && !clues.draws(front) {
        return Verdict::NotYet;
    }
    let own = front.path.file_stem().unwrap_or_default();
    let name = clues.product(front);
    named(name.unwrap_or_else(|| own.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(bool);

    impl Clues for Fake {
        fn draws(&self, _: &Front) -> bool {
            self.0
        }

        fn product(&self, _: &Front) -> Option<String> {
            Some("Tiny Quest".into())
        }
    }

    fn front(path: &str, cover: Cover) -> Front {
        Front {
            process: 1,
            path: path.split('/').collect(),
            cover,
            ..Front::default()
        }
    }

    fn name(verdict: Verdict) -> Option<String> {
        match verdict {
            Verdict::Game { name, .. } => Some(name),
            _ => None,
        }
    }

    #[test]
    fn known_games_count_in_any_size() {
        let verdict = judge(&front("C:/a/cs2.exe", Cover::Small), &[], &Fake(false));
        let id = "counter-strike-2".to_owned();
        let name = "Counter-Strike 2".to_owned();
        assert_eq!(verdict, Verdict::Game { id, name });
    }

    #[test]
    fn browsers_never_count() {
        for program in [
            "chrome.exe",
            "Discord.exe",
            "RobloxStudioBeta.exe",
            "vlc.exe",
        ] {
            let front = front(&format!("C:/steamapps/common/x/{program}"), Cover::Full);
            assert_eq!(judge(&front, &[], &Fake(true)), Verdict::Never);
        }
    }

    #[test]
    fn unknown_programs_have_to_look_like_a_game() {
        let at = |cover| front("C:/tools/tiny.exe", cover);
        assert_eq!(judge(&at(Cover::Full), &[], &Fake(false)), Verdict::NotYet);
        assert_eq!(judge(&at(Cover::Large), &[], &Fake(true)), Verdict::NotYet);
        let found = judge(&at(Cover::Full), &[], &Fake(true));
        assert_eq!(name(found).as_deref(), Some("Tiny Quest"));
    }

    #[test]
    fn games_from_a_store_may_run_in_a_window() {
        let at = |cover| front("C:/steamapps/common/Tiny Quest/bin/tiny.exe", cover);
        let found = judge(&at(Cover::Large), &[], &Fake(false));
        assert_eq!(name(found).as_deref(), Some("Tiny Quest"));
        assert_eq!(judge(&at(Cover::Small), &[], &Fake(true)), Verdict::NotYet);
    }

    #[test]
    fn the_user_has_the_last_word() {
        let mut profile = GameProfile {
            id: "counter-strike-2".into(),
            name: "CS".into(),
            ..GameProfile::default()
        };
        let cs2 = front("C:/a/cs2.exe", Cover::Full);
        let profiles = [profile.clone()];
        assert_eq!(
            name(judge(&cs2, &profiles, &Fake(false))).as_deref(),
            Some("CS")
        );
        profile.ignored = true;
        assert_eq!(judge(&cs2, &[profile], &Fake(true)), Verdict::Never);

        let custom = GameProfile {
            id: "exe-chrome".into(),
            name: "Browser games".into(),
            programs: vec!["chrome.exe".into()],
            custom: true,
            ..GameProfile::default()
        };
        let chrome = front("C:/a/Chrome.exe", Cover::Small);
        assert_eq!(
            name(judge(&chrome, &[custom], &Fake(false))).as_deref(),
            Some("Browser games")
        );
    }
}
