//! The built-in list of games and of programs that are never one. Both are searched as text when a
//! program comes to the front, so they cost no memory in between.

static GAMES: &str = include_str!("../../data/games.txt");
static OTHERS: &str = include_str!("../../data/others.txt");

/// What the lists look at. Everything in lower case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// Without `.exe`.
    pub name: String,
    /// With `/` between folders.
    pub path: String,
    pub title: String,
}

impl Program {
    pub fn new(path: &std::path::Path, title: &str) -> Self {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        Self {
            name: plain_name(&file),
            path: path.to_string_lossy().to_lowercase().replace('\\', "/"),
            title: title.to_lowercase(),
        }
    }
}

/// How programs are compared: `CS2.exe` is `cs2`.
pub fn plain_name(file: &str) -> String {
    let name = file.trim().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

#[derive(Debug, PartialEq)]
struct Rule<'a> {
    name: &'a str,
    path: Option<&'a str>,
    title: Option<&'a str>,
}

impl<'a> Rule<'a> {
    fn parse(text: &'a str) -> Self {
        let (name, condition) = match text.trim().split_once('[') {
            Some((name, condition)) => (name, condition.trim_end_matches(']')),
            None => (text.trim(), ""),
        };
        Self {
            name,
            path: condition.strip_prefix("path="),
            title: condition.strip_prefix("title="),
        }
    }

    fn has_condition(&self) -> bool {
        self.path.is_some() || self.title.is_some()
    }

    fn fits(&self, program: &Program) -> bool {
        self.name == program.name
            && self.path.is_none_or(|part| program.path.contains(part))
            && self
                .title
                .is_none_or(|start| program.title.starts_with(start))
    }
}

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn games() -> impl Iterator<Item = (&'static str, &'static str)> {
    lines(GAMES).filter_map(|line| line.split_once(" = "))
}

/// Name of the game that a program belongs to. A rule with a condition says more than one without.
pub fn find(program: &Program) -> Option<&'static str> {
    let mut found = None;
    for (name, rules) in games() {
        for rule in rules.split(',').map(Rule::parse) {
            if rule.fits(program) {
                if rule.has_condition() {
                    return Some(name);
                }
                found = found.or(Some(name));
            }
        }
    }
    found
}

/// Browsers, launchers, editors and the like.
pub fn is_never_a_game(program: &str) -> bool {
    lines(OTHERS).any(|line| line.split(',').any(|other| other.trim() == program))
}

/// The built-in game with this id: its name and its programs.
pub fn by_id(id: &str) -> Option<(&'static str, Vec<String>)> {
    let (name, rules) = games().find(|(name, _)| id_of(name) == id)?;
    let mut programs: Vec<String> = Vec::new();
    for rule in rules.split(',').map(Rule::parse) {
        let program = format!("{}{}", rule.name, std::env::consts::EXE_SUFFIX);
        if !programs.contains(&program) {
            programs.push(program);
        }
    }
    Some((name, programs))
}

/// `Counter-Strike 2` is `counter-strike-2`. Safe as a file name.
pub fn id_of(name: &str) -> String {
    let mut id = String::new();
    for letter in name.to_lowercase().chars() {
        match letter {
            'a'..='z' | '0'..='9' => id.push(letter),
            '\'' | '.' | '’' => {}
            _ if id.ends_with('-') || id.is_empty() => {}
            _ => id.push('-'),
        }
    }
    id.truncate(60);
    let id = id.trim_end_matches('-');
    if id.is_empty() {
        // A name in another script. It only has to be the same every time.
        let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        });
        return format!("game-{hash:016x}");
    }
    id.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::is_safe_id;
    use std::{collections::HashSet, path::Path};

    fn of(path: &str, title: &str) -> Option<&'static str> {
        find(&Program::new(Path::new(path), title))
    }

    #[test]
    fn the_list_is_large_and_clean() {
        let mut ids = HashSet::new();
        let mut plain = HashSet::new();
        for (name, rules) in games() {
            let id = id_of(name);
            assert!(is_safe_id(&id), "{id}");
            assert!(ids.insert(id), "{name} is there twice");
            for rule in rules.split(',').map(Rule::parse) {
                assert_eq!(rule.name, plain_name(rule.name), "{name}");
                assert!(!rule.name.is_empty(), "{name}");
                if !rule.has_condition() {
                    assert!(plain.insert(rule.name), "{} is in two games", rule.name);
                    assert!(!is_never_a_game(rule.name), "{} is in both", rule.name);
                }
            }
        }
        assert!(ids.len() >= 300, "{}", ids.len());
        assert_eq!(lines(GAMES).count(), games().count());
    }

    #[test]
    fn programs_are_found_by_name() {
        assert_eq!(
            of("D:/Games/CS2.exe", "Counter-Strike 2"),
            Some("Counter-Strike 2")
        );
        assert_eq!(of("C:/x/notepad.exe", ""), None);
        assert!(is_never_a_game("chrome") && is_never_a_game("robloxstudiobeta"));
        assert!(!is_never_a_game("robloxplayerbeta"));
    }

    #[test]
    fn conditions_tell_shared_names_apart() {
        let hl2 = |folder: &str| of(&format!("C:/steamapps/common/{folder}/hl2.exe"), "");
        assert_eq!(hl2("GarrysMod"), Some("Garry's Mod"));
        assert_eq!(hl2("Portal"), Some("Portal"));
        assert_eq!(hl2("Something else"), None);
        let java = |title| of("C:/java/bin/javaw.exe", title);
        assert_eq!(java("Minecraft 1.21.4 - Singleplayer"), Some("Minecraft"));
        assert_eq!(java("Eclipse"), None);
        let poe = |folder: &str| of(&format!("C:/{folder}/PathOfExile.exe"), "");
        assert_eq!(poe("Path of Exile"), Some("Path of Exile"));
        assert_eq!(poe("Path of Exile 2"), Some("Path of Exile 2"));
    }

    #[test]
    fn ids_are_stable() {
        assert_eq!(
            id_of("Tom Clancy's Rainbow Six Siege"),
            "tom-clancys-rainbow-six-siege"
        );
        assert_eq!(id_of("R.E.P.O."), "repo");
        assert_eq!(id_of("  Hello -- World! "), "hello-world");
        assert!(id_of("原神").starts_with("game-"));
        let (name, programs) = by_id("rocket-league").unwrap();
        assert_eq!(name, "Rocket League");
        assert!(programs[0].starts_with("rocketleague"));
    }
}
