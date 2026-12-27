//! League of Legends answers questions about the running match on this computer. Riot calls this the
//! live client data API. It does not send anything by itself, so it is asked once a second while a match
//! runs, and only then.

use super::{Detector, Setup, Stop};
use serde_json::Value;
use std::time::Duration;

const ADDRESS: &str = "https://127.0.0.1:2999/liveclientdata";
const ASK_EVERY: Duration = Duration::from_secs(1);
/// While the match is loading there is no answer yet.
const NOT_YET: Duration = Duration::from_secs(5);

pub struct League;

/// Names in events come with or without the part after the `#`.
fn is_same(a: &str, b: &str) -> bool {
    let plain = |name: &str| {
        name.split('#')
            .next()
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    !a.is_empty() && plain(a) == plain(b)
}

/// What an event of the match means for the player.
fn meaning(event: &Value, player: &str) -> Vec<&'static str> {
    let is_player = |field: &str| {
        event[field]
            .as_str()
            .is_some_and(|name| is_same(name, player))
    };
    match event["EventName"].as_str().unwrap_or_default() {
        "ChampionKill" if is_player("KillerName") => vec!["kill"],
        "ChampionKill" if is_player("VictimName") => vec!["death"],
        "Multikill" if is_player("KillerName") => match event["KillStreak"].as_u64() {
            Some(5..) => vec!["multiKill", "ace"],
            Some(3 | 4) => vec!["multiKill"],
            _ => Vec::new(),
        },
        "DragonKill" | "BaronKill" | "HeraldKill" if is_player("KillerName") => {
            vec!["bossDefeated"]
        }
        "GameEnd" if event["Result"].as_str() == Some("Win") => vec!["matchWon"],
        _ => Vec::new(),
    }
}

/// Events after the one with the number `last`, and the number of the newest.
fn news(answer: &Value, player: &str, last: Option<i64>) -> (Vec<&'static str>, Option<i64>) {
    let mut found = Vec::new();
    let mut newest = last;
    for event in answer["Events"].as_array().into_iter().flatten() {
        let Some(id) = event["EventID"].as_i64() else {
            continue;
        };
        if last.is_none_or(|last| id > last) {
            found.extend(meaning(event, player));
            newest = Some(newest.map_or(id, |newest| newest.max(id)));
        }
    }
    (found, newest)
}

async fn ask(client: &reqwest::Client, what: &str) -> Option<Value> {
    let answer = client.get(format!("{ADDRESS}/{what}")).send().await.ok()?;
    answer.error_for_status().ok()?.json().await.ok()
}

impl Detector for League {
    fn game(&self) -> &'static str {
        "league-of-legends"
    }

    fn events(&self) -> &'static [&'static str] {
        &[
            "kill",
            "multiKill",
            "ace",
            "death",
            "bossDefeated",
            "matchWon",
        ]
    }

    fn watch(&self, _: &Setup, stop: &Stop, report: &dyn Fn(&'static str)) {
        // The game signs its own certificate, and the address never leaves this computer.
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build();
        let Ok(client) = client else {
            return;
        };
        let ask = |what: &str| tauri::async_runtime::block_on(ask(&client, what));
        let player = loop {
            match ask("activeplayername") {
                Some(Value::String(name)) if !name.is_empty() => break name,
                _ if stop.wait(NOT_YET) => return,
                _ => {}
            }
        };
        // What happened before we looked is not news.
        let mut last =
            ask("eventdata").map_or(Some(-1), |all| news(&all, &player, None).1.or(Some(-1)));
        while !stop.wait(ASK_EVERY) {
            if let Some(answer) = ask("eventdata") {
                let (found, newest) = news(&answer, &player, last);
                last = newest;
                found.into_iter().for_each(report);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer() -> Value {
        json!({ "Events": [
            { "EventID": 0, "EventName": "GameStart", "EventTime": 0.02 },
            { "EventID": 1, "EventName": "ChampionKill", "KillerName": "Ahri Main", "VictimName": "Other" },
            { "EventID": 2, "EventName": "Multikill", "KillerName": "Ahri Main", "KillStreak": 3 },
            { "EventID": 3, "EventName": "ChampionKill", "KillerName": "Other", "VictimName": "Ahri Main" },
            { "EventID": 4, "EventName": "DragonKill", "KillerName": "Somebody" },
            { "EventID": 5, "EventName": "GameEnd", "Result": "Win" },
        ] })
    }

    #[test]
    fn the_player_is_found_in_the_events() {
        let (found, newest) = news(&answer(), "Ahri Main#EUW", None);
        assert_eq!(found, ["kill", "multiKill", "death", "matchWon"]);
        assert_eq!(newest, Some(5));
    }

    #[test]
    fn events_are_told_once() {
        let (found, newest) = news(&answer(), "Ahri Main", Some(3));
        assert_eq!((found, newest), (vec!["matchWon"], Some(5)));
        assert_eq!(news(&answer(), "Ahri Main", Some(5)), (vec![], Some(5)));
        assert_eq!(news(&json!({}), "x", None), (vec![], None));
    }
}
