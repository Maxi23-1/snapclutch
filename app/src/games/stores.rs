//! Where stores put their games, and what the files next to a program say about it. Only folders and
//! file names are looked at, never the memory of a program.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// How many folders above the program its game may begin.
const LEVELS: usize = 5;

/// The folder above, and the name of the game in it.
const FOLDERS: &[&[&str]] = &[
    &["steamapps", "common"],
    &["epic games"],
    &["epicgames"],
    &["gog games"],
    &["gog galaxy", "games"],
    &["riot games"],
    &["ubisoft game launcher", "games"],
    &["ea games"],
    &["origin games"],
    &["xboxgames"],
    &["amazon games", "library"],
    &["rockstar games"],
    &["hoyoplay", "games"],
    &["heroic"],
];

/// Folders of the stores themselves and of what they install along.
const NOT_GAMES: &[&str] = &[
    "launcher",
    "riot client",
    "directxredist",
    "steamworks shared",
    "steam controller configs",
    "social club",
    "wallpaper_engine",
    "steamvr",
    "steamvr_tracker",
    "proton",
];

/// Files that only games have in the folder of the program or a few levels above it.
const MARKS: &[&str] = &[
    ".egstore",
    "microsoftgame.config",
    "steam_appid.txt",
    "steam_api64.dll",
    "steam_api.dll",
    "steam_api64.so",
    "libsteam_api.so",
    "unityplayer.dll",
    "gameassembly.dll",
    "unityplayer.so",
    "battleye",
    "easyanticheat",
    "easyanticheat_eos",
    "data.win",
    "goggame.dll",
    "eossdk-win64-shipping.dll",
];

/// The folder of a game in a store, if the program is in one.
pub fn folder_of(program: &Path) -> Option<PathBuf> {
    let parts: Vec<_> = program.components().collect();
    let name = |at: usize| parts[at].as_os_str().to_string_lossy().to_lowercase();
    // The last part is the program itself.
    for at in (0..parts.len().saturating_sub(2)).rev() {
        let is_store = FOLDERS.iter().any(|store| {
            store.len() <= at + 1
                && store
                    .iter()
                    .rev()
                    .enumerate()
                    .all(|(back, part)| name(at - back) == *part)
        });
        if is_store {
            let game = name(at + 1);
            let is_game = !NOT_GAMES.iter().any(|other| game.starts_with(other));
            return is_game.then(|| parts[..=at + 1].iter().collect());
        }
    }
    None
}

/// The name on Steam, which is nicer than that of the folder, or the name of the folder.
pub fn name_of(folder: &Path) -> String {
    let own = folder.file_name().unwrap_or_default().to_string_lossy();
    steam_name(folder, &own).unwrap_or_else(|| own.into_owned())
}

fn steam_name(folder: &Path, own: &str) -> Option<String> {
    let apps = folder.parent()?.parent()?;
    if !apps
        .file_name()?
        .to_string_lossy()
        .eq_ignore_ascii_case("steamapps")
    {
        return None;
    }
    let manifests = fs::read_dir(apps).ok()?.flatten().filter(|file| {
        let name = file.file_name();
        let name = name.to_string_lossy();
        name.starts_with("appmanifest_") && name.ends_with(".acf")
    });
    for manifest in manifests {
        let Ok(text) = fs::read_to_string(manifest.path()) else {
            continue;
        };
        if value(&text, "installdir").is_some_and(|folder| folder.eq_ignore_ascii_case(own)) {
            return value(&text, "name").map(str::to_owned);
        }
    }
    None
}

/// A line such as `"name"  "Portal 2"`.
fn value<'a>(manifest: &'a str, key: &str) -> Option<&'a str> {
    manifest.lines().find_map(|line| {
        let mut parts = line.split('"');
        let found = parts.nth(1)? == key;
        found.then(|| parts.nth(1)).flatten()
    })
}

/// Whether the files around a program belong to a game.
pub fn has_marks(program: &Path) -> bool {
    let stem = program.file_stem().unwrap_or_default().to_string_lossy();
    // How the Unreal Engine names what it builds.
    if stem.to_lowercase().ends_with("-shipping") {
        return true;
    }
    let folders = program.ancestors().skip(1).take(LEVELS);
    folders
        .take_while(|folder| folder.parent().is_some() && !is_shared(folder))
        .any(|folder| {
            fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .any(|file| {
                    let name = file.file_name().to_string_lossy().to_lowercase();
                    MARKS.contains(&name.as_str())
                        || name.starts_with("goggame-")
                        || name == format!("{}_data", stem.to_lowercase())
                })
        })
}

/// Folders of many programs, whose files say nothing about this one.
fn is_shared(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    [
        "program files",
        "program files (x86)",
        "windows",
        "system32",
        "windowsapps",
        "local",
        "roaming",
        "programs",
        "games",
        "common",
        "downloads",
        "desktop",
        "bin",
    ]
    .iter()
    .any(|shared| name.eq_ignore_ascii_case(shared))
        && !folder.join("steam_api64.dll").exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    fn folder(path: &str) -> Option<String> {
        let path: PathBuf = path.split('/').collect();
        let found = folder_of(&path)?;
        Some(found.file_name().unwrap().to_string_lossy().into_owned())
    }

    #[test]
    fn games_in_stores_are_found() {
        assert_eq!(
            folder("D:/SteamLibrary/steamapps/common/Portal 2/portal2.exe").as_deref(),
            Some("Portal 2")
        );
        assert_eq!(
            folder("C:/Program Files/Epic Games/Fortnite/Game/Binaries/x.exe").as_deref(),
            Some("Fortnite")
        );
        assert_eq!(
            folder("C:/XboxGames/Grounded/Content/a.exe").as_deref(),
            Some("Grounded")
        );
        for other in [
            "C:/Program Files (x86)/Epic Games/Launcher/Portal/EpicGamesLauncher.exe",
            "C:/Riot Games/Riot Client/RiotClientServices.exe",
            "C:/Steam/steamapps/common/wallpaper_engine/wallpaper64.exe",
            "C:/steamapps/common/loose.exe",
            "C:/Tools/Thing/thing.exe",
        ] {
            assert_eq!(folder(other), None, "{other}");
        }
    }

    #[test]
    fn steam_knows_the_name() {
        let root = TestFolder::new();
        let apps = root.0.join("steamapps");
        let game = apps.join("common").join("hoi4");
        fs::create_dir_all(&game).unwrap();
        assert_eq!(name_of(&game), "hoi4");
        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"Hearts of Iron IV\"\n\t\"installdir\"\t\t\"HoI4\"\n}";
        fs::write(apps.join("appmanifest_1.acf"), manifest).unwrap();
        assert_eq!(name_of(&game), "Hearts of Iron IV");
    }

    #[test]
    fn files_give_a_game_away() {
        let root = TestFolder::new();
        let program = root.0.join("thing").join("Thing.exe");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        assert!(!has_marks(&program));
        fs::create_dir(program.with_file_name("Thing_Data")).unwrap();
        assert!(has_marks(&program));
        assert!(has_marks(Path::new("Any-Win64-Shipping.exe")));
    }
}
