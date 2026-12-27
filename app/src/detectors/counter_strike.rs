//! Counter-Strike 2 sends its state to any address that a file in its settings folder names. Valve
//! calls this game state integration, and tournaments use it for their overlays.

use super::{http, Detector, Setup, Stop};
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const PORT: u16 = 34_727;
const FILE: &str = "gamestate_integration_snapclutch.cfg";
/// Kills in one round.
const MANY: u64 = 3;
const ALL: u64 = 5;

pub struct CounterStrike;

/// The player's numbers in one match.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Score {
    kills: u64,
    deaths: u64,
    mvps: u64,
    in_round: u64,
}

/// `None` while the player only watches somebody else.
fn score(message: &Value) -> Option<Score> {
    let player = &message["player"];
    if player["steamid"].as_str()? != message["provider"]["steamid"].as_str()? {
        return None;
    }
    let number = |value: &Value| value.as_u64().unwrap_or(0);
    let stats = &player["match_stats"];
    stats.is_object().then(|| Score {
        kills: number(&stats["kills"]),
        deaths: number(&stats["deaths"]),
        mvps: number(&stats["mvps"]),
        in_round: number(&player["state"]["round_kills"]),
    })
}

/// What happened between two states.
fn compare(before: Score, now: Score) -> Vec<&'static str> {
    let mut events = Vec::new();
    // In a new match everything starts at 0 again.
    if now.kills > before.kills {
        events.push("kill");
        let reached = |count| now.in_round >= count && before.in_round < count;
        if reached(MANY) {
            events.push("multiKill");
        }
        if reached(ALL) {
            events.push("ace");
        }
    }
    if now.deaths > before.deaths {
        events.push("death");
    }
    if now.mvps > before.mvps {
        events.push("mvp");
    }
    events
}

/// `.../game/bin/win64/cs2.exe` has its settings in `.../game/csgo/cfg`.
fn settings_folder(program: &Path) -> Option<PathBuf> {
    let folder = program.ancestors().nth(3)?.join("csgo").join("cfg");
    folder.is_dir().then_some(folder)
}

fn settings(key: &str) -> String {
    format!(
        r#""Snapclutch"
{{
    "uri" "http://127.0.0.1:{PORT}"
    "timeout" "2.0"
    "buffer" "0.1"
    "throttle" "0.2"
    "heartbeat" "60.0"
    "auth"
    {{
        "token" "{key}"
    }}
    "data"
    {{
        "provider" "1"
        "map" "1"
        "round" "1"
        "player_id" "1"
        "player_state" "1"
        "player_match_stats" "1"
    }}
}}
"#
    )
}

impl Detector for CounterStrike {
    fn game(&self) -> &'static str {
        "counter-strike-2"
    }

    fn events(&self) -> &'static [&'static str] {
        &["kill", "multiKill", "ace", "death", "mvp"]
    }

    /// The game reads the file when it starts.
    fn prepare(&self, setup: &Setup, on: bool) -> io::Result<()> {
        let Some(folder) = settings_folder(&setup.program) else {
            return Ok(());
        };
        let file = folder.join(FILE);
        let wanted = settings(&setup.key);
        if !on {
            return match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        if fs::read_to_string(&file).is_ok_and(|now| now == wanted) {
            return Ok(());
        }
        fs::write(file, wanted)
    }

    fn watch(&self, setup: &Setup, stop: &Stop, report: &dyn Fn(&'static str)) {
        let mut before: Option<Score> = None;
        let served = http::serve(PORT, stop, |body| {
            let Ok(message) = serde_json::from_slice::<Value>(body) else {
                return;
            };
            // A web page could send something here too, but it does not know the key.
            if message["auth"]["token"].as_str() != Some(&setup.key) {
                return;
            }
            if let Some(now) = score(&message) {
                if let Some(before) = before {
                    compare(before, now).into_iter().for_each(report);
                }
                before = Some(now);
            }
        });
        if let Err(error) = served {
            eprintln!("events of Counter-Strike: {error}");
        }
    }

    fn wake(&self) {
        http::wake(PORT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;
    use serde_json::json;

    fn message(player: &str, kills: u64, in_round: u64, deaths: u64) -> Value {
        json!({
            "provider": { "name": "Counter-Strike: Global Offensive", "steamid": "1" },
            "player": {
                "steamid": player,
                "state": { "health": 100, "round_kills": in_round, "round_killhs": 1 },
                "match_stats": { "kills": kills, "assists": 0, "deaths": deaths, "mvps": 0, "score": 2 },
            },
        })
    }

    #[test]
    fn only_the_player_counts() {
        assert_eq!(score(&message("1", 3, 1, 0)).unwrap().kills, 3);
        assert_eq!(score(&message("2", 3, 1, 0)), None);
        assert_eq!(score(&json!({ "provider": { "steamid": "1" } })), None);
    }

    #[test]
    fn differences_become_events() {
        let of = |kills, in_round, deaths| score(&message("1", kills, in_round, deaths)).unwrap();
        assert!(compare(of(3, 1, 0), of(3, 1, 0)).is_empty());
        assert_eq!(compare(of(3, 1, 0), of(4, 2, 0)), ["kill"]);
        assert_eq!(compare(of(4, 2, 0), of(5, 3, 0)), ["kill", "multiKill"]);
        assert_eq!(compare(of(6, 4, 0), of(7, 5, 0)), ["kill", "ace"]);
        assert_eq!(compare(of(7, 5, 0), of(7, 0, 1)), ["death"]);
        // The next match.
        assert!(compare(of(20, 5, 9), of(0, 0, 0)).is_empty());
    }

    #[test]
    fn the_file_comes_and_goes_with_the_wish() {
        let root = TestFolder::new();
        let folder = root.0.join("game").join("csgo").join("cfg");
        fs::create_dir_all(&folder).unwrap();
        let program = ["game", "bin", "win64", "cs2.exe"]
            .iter()
            .collect::<PathBuf>();
        let setup = Setup {
            program: root.0.join(program),
            key: "secret".into(),
        };
        CounterStrike.prepare(&setup, true).unwrap();
        let text = fs::read_to_string(folder.join(FILE)).unwrap();
        assert!(text.contains(r#""token" "secret""#) && text.contains("127.0.0.1:34727"));
        CounterStrike.prepare(&setup, false).unwrap();
        CounterStrike.prepare(&setup, false).unwrap();
        assert!(!folder.join(FILE).exists());
        // Somewhere else, nothing happens at all.
        let program = root.0.join("cs2.exe");
        let elsewhere = Setup { program, ..setup };
        CounterStrike.prepare(&elsewhere, true).unwrap();
    }
}
