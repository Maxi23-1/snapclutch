//! Turns the results into tables and charts.

mod chart;
mod compare;

use crate::frames::Frames;
use crate::results::{Results, Slot, Usage, GAME};
use chart::{number, Mark, Panel, Row, THEMES};
use compare::{changes, runs, spread, Change, Spread};
use std::{fmt::Write, fs, path::Path};

/// Between these lines of a document, everything is replaced.
const BEGIN: &str = "<!-- results: written by snapclutch-bench report -->";
const END: &str = "<!-- end of results -->";

/// A table for Markdown.
struct Table {
    lines: String,
}

impl Table {
    fn new(columns: &[&str]) -> Self {
        let line = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
        let names = line(columns.iter().map(|name| (*name).to_owned()).collect());
        let rule = columns.iter().enumerate();
        let rule = line(
            rule.map(|(index, _)| if index == 0 { "---" } else { "---:" }.into())
                .collect(),
        );
        Self {
            lines: names + &rule,
        }
    }

    fn row(&mut self, cells: impl IntoIterator<Item = String>) {
        let cells: Vec<String> = cells.into_iter().collect();
        let _ = writeln!(self.lines, "| {} |", cells.join(" | "));
    }
}

const NOTHING: &str = "not measured";

fn with_sign(value: f64, digits: usize) -> String {
    let text = number(value, digits);
    let is_more = value > 0.0 && text.chars().any(|one| ('1'..='9').contains(&one));
    if is_more {
        format!("+{text}")
    } else {
        text
    }
}

/// The middle and, in brackets, the least and the most.
fn change_text(spread: Option<Spread>, digits: usize, unit: &str) -> String {
    spread.map_or(NOTHING.into(), |spread| {
        let [middle, least, most] =
            [spread.middle, spread.least, spread.most].map(|value| with_sign(value, digits));
        format!("{middle}{unit} ({least} to {most})")
    })
}

fn value_text(spread: Option<Spread>, digits: usize) -> String {
    spread.map_or(NOTHING.into(), |spread| number(spread.middle, digits))
}

/// Who can be compared: the recorders of this run, as key and name.
fn recorders(results: &Results) -> Vec<(&str, &str)> {
    let all = results.recorders.iter();
    all.map(|one| (one.key.as_str(), one.name.as_str()))
        .collect()
}

fn usage(slots: &[&Slot], group: &str, of: impl Fn(&Usage) -> f64) -> Option<Spread> {
    Spread::of(
        slots
            .iter()
            .filter_map(|slot| slot.usage.get(group))
            .map(of),
    )
}

fn frames_table(results: &Results, scene: &str) -> String {
    let mut table = Table::new(&[
        "",
        "Average FPS",
        "Change",
        "1% low",
        "0.1% low",
        "99th percentile",
        "Stutter",
        "Runs",
    ]);
    let alone = runs(results, scene, None);
    let middle = |digits, unit: &str, of: fn(&Frames) -> f64| {
        let values = alone.iter().map(|slot| of(&slot.frames));
        Spread::of(values).map_or(NOTHING.into(), |one| number(one.middle, digits) + unit)
    };
    table.row([
        "**Game alone**".to_owned(),
        middle(1, "", |one| one.fps),
        String::new(),
        middle(1, " FPS", |one| one.low_1),
        middle(1, " FPS", |one| one.low_01),
        middle(2, " ms", |one| one.p99),
        middle(2, " ms", |one| one.stutter),
        alone.len().to_string(),
    ]);
    let everybody = [(None, "Game alone, against itself")];
    let with = recorders(results)
        .into_iter()
        .map(|(key, name)| (Some(key), name));
    for (key, name) in everybody.into_iter().chain(with) {
        let slots = runs(results, scene, key);
        let changes = changes(results, scene, key);
        let fps = Spread::of(slots.iter().map(|slot| slot.frames.fps));
        let change =
            |of: fn(&Change) -> f64, digits, unit| change_text(spread(&changes, of), digits, unit);
        table.row([
            name.to_owned(),
            value_text(fps, 1),
            change(|one| one.fps, 1, "%"),
            change(|one| one.low_1, 1, "%"),
            change(|one| one.low_01, 1, "%"),
            change(|one| one.p99, 2, " ms"),
            change(|one| one.stutter, 2, " ms"),
            slots.len().to_string(),
        ]);
    }
    table.lines
}

fn usage_tables(results: &Results, scene: &str) -> String {
    let mut computer = Table::new(&[
        "",
        "Processor, % of a core",
        "Windows' own, change",
        "Really in memory, MB",
        "Private memory, MB",
        "Working set, MB",
        "Written, MB/s",
    ]);
    let mut card = Table::new(&[
        "",
        "3D, %",
        "Windows' own 3D, change",
        "Copy, %",
        "Video encoder, %",
        "Card memory, MB",
        "Power of the card, change",
    ]);
    for (key, name) in recorders(results) {
        let slots = runs(results, scene, Some(key));
        let changes = changes(results, scene, Some(key));
        let own = |digits, of: fn(&Usage) -> f64| value_text(usage(&slots, key, of), digits);
        let more = |unit, of: fn(&Change) -> f64| {
            spread(&changes, of).map_or(NOTHING.into(), |one| with_sign(one.middle, 1) + unit)
        };
        computer.row([
            name.to_owned(),
            own(1, |one| one.cpu),
            more("", |one| one.windows_cpu),
            own(0, |one| one.resident_mb),
            own(0, |one| one.private_mb),
            own(0, |one| one.working_set_mb),
            own(1, |one| one.written_mb),
        ]);
        card.row([
            name.to_owned(),
            own(1, |one| one.engine("3D")),
            more("", |one| one.windows_card),
            own(1, |one| one.engine("Copy")),
            own(1, |one| one.engine("VideoEncode")),
            own(0, |one| one.card_memory_mb),
            more(" W", |one| one.watts),
        ]);
    }
    format!("{}\n{}", computer.lines, card.lines)
}

/// Programs of which something runs all the time, and what that needs without a recording.
fn idle_table(results: &Results) -> Option<String> {
    let mut table = Table::new(&[
        "",
        "Processor, % of a core",
        "Really in memory, MB",
        "Processes",
    ]);
    let mut any = false;
    for (key, name) in recorders(results) {
        let alone = results
            .slots
            .iter()
            .filter(|slot| slot.recorder.is_none() && slot.counts());
        let alone: Vec<&Slot> = alone.collect();
        let Some(last) = alone.iter().rev().find_map(|slot| slot.usage.get(key)) else {
            continue;
        };
        any = true;
        table.row([
            name.to_owned(),
            value_text(usage(&alone, key, |one| one.cpu), 1),
            value_text(usage(&alone, key, |one| one.resident_mb), 0),
            last.processes.join(", "),
        ]);
    }
    any.then_some(table.lines)
}

fn clips_table(results: &Results) -> String {
    let mut table = Table::new(&[
        "",
        "Clips",
        "Pictures",
        "Missing",
        "Doubled",
        "Unevenness",
        "Bitrate, Mbit/s",
        "Saving took",
        "Longest frame of the game meanwhile",
    ]);
    let longest = |slots: &[&Slot]| {
        let longest = Spread::of(slots.iter().map(|slot| slot.saving.longest));
        longest.map_or(NOTHING.into(), |one| {
            format!("{} ms", number(one.middle, 1))
        })
    };
    let all = |key: Option<&str>| -> Vec<&Slot> {
        let slots = results.slots.iter();
        slots
            .filter(|slot| slot.recorder.as_deref() == key && slot.counts())
            .collect()
    };
    let mut alone = vec!["**Game alone**".to_owned()];
    alone.resize(8, String::new());
    alone.push(longest(&all(None)));
    table.row(alone);
    for (key, name) in recorders(results) {
        let slots = all(Some(key));
        let clips: Vec<_> = slots.iter().filter_map(|slot| slot.clip.as_ref()).collect();
        let pictures: usize = clips.iter().map(|clip| clip.frames).sum();
        let share = |count: usize| {
            let percent = count as f64 / pictures.max(1) as f64 * 100.0;
            if clips.is_empty() {
                NOTHING.into()
            } else {
                format!("{count} ({percent:.2}%)")
            }
        };
        let judder = Spread::of(clips.iter().map(|clip| clip.judder));
        let saving = Spread::of(slots.iter().filter_map(|slot| slot.save_seconds));
        table.row([
            name.to_owned(),
            clips.len().to_string(),
            pictures.to_string(),
            share(clips.iter().map(|clip| clip.missing).sum()),
            share(clips.iter().map(|clip| clip.doubled).sum()),
            judder.map_or(NOTHING.into(), |one| {
                format!("{} ms", number(one.middle, 2))
            }),
            value_text(
                Spread::of(clips.iter().map(|clip| clip.bitrate / 1000.0)),
                1,
            ),
            saving.map_or(NOTHING.into(), |one| format!("{} s", number(one.middle, 2))),
            longest(&slots),
        ]);
    }
    table.lines
}

struct Picture {
    file: &'static str,
    title: String,
    note: String,
    panels: Vec<Panel>,
}

fn rows(results: &Results, value: impl Fn(&str) -> Option<Spread>) -> Vec<Row> {
    let row = |(key, name): (&str, &str)| Row {
        name: name.to_owned(),
        value: value(key),
        main: key.starts_with("snapclutch"),
    };
    recorders(results).into_iter().map(row).collect()
}

fn pictures(results: &Results) -> Vec<Picture> {
    let has = |key: &str| results.scenes.iter().find(|scene| scene.key == key);
    let first = results.scenes.first();
    let mut pictures = Vec::new();
    if let Some(scene) = has("full") {
        let panel = |title: &str, of: fn(&Change) -> f64| Panel {
            title: title.into(),
            unit: "%",
            mark: Mark::Dot,
            digits: 1,
            noise: spread(&changes(results, &scene.key, None), of),
            rows: rows(results, |key| {
                spread(&changes(results, &scene.key, Some(key)), of)
            }),
        };
        pictures.push(Picture {
            file: "benchmark-fps",
            title: "Change of the game's frame rate while recording".into(),
            note: "Graphics card at its limit. Dot: median, line: all rounds, grey area: what the game varies by itself."
                .into(),
            panels: vec![panel("Average FPS", |one| one.fps), panel("1% low", |one| one.low_1)],
        });
    }
    if let Some(scene) = has("busy").or(first) {
        let panel = |title: &str, unit, digits, of: fn(&Usage) -> f64| Panel {
            title: title.into(),
            unit,
            mark: Mark::Bar,
            digits,
            noise: None,
            rows: rows(results, |key| {
                usage(&runs(results, &scene.key, Some(key)), key, of)
            }),
        };
        pictures.push(Picture {
            file: "benchmark-usage",
            title: "What the recorders use themselves".into(),
            note: format!(
                "All their processes together. {}. Bar: median, line: all rounds. Shorter is better.",
                scene.name
            ),
            panels: vec![
                panel("Processor, % of one core", "%", 1, |one| one.cpu),
                panel("Really in memory", " MB", 0, |one| one.resident_mb),
            ],
        });
    }
    pictures
}

/// The whole report. `images` is where the charts lie as seen from the document.
fn markdown(results: &Results, images: &str) -> String {
    let mut text = String::new();
    // Writing to a string cannot fail.
    macro_rules! put { ($($part:tt)*) => { let _ = writeln!(text, $($part)*); } }
    let plan = &results.plan;
    let used = results.slots.iter().filter(|slot| slot.counts()).count();
    if plan.behind {
        put!("> **Only a test of the harness.** The computer was in use or the game was hidden, so these numbers mean nothing.\n");
    }
    put!(
        "{} rounds, {} seconds each after {} seconds of warm-up. {used} of {} runs count.\n",
        plan.rounds,
        plan.seconds,
        plan.warm_up,
        results.slots.len()
    );
    for picture in pictures(results) {
        put!("<picture>");
        put!(
            "  <source media=\"(prefers-color-scheme: dark)\" srcset=\"{images}{}-dark.svg\">",
            picture.file
        );
        put!(
            "  <img alt=\"{}\" src=\"{images}{}-light.svg\">",
            picture.title,
            picture.file
        );
        put!("</picture>\n");
    }
    put!("### The game\n");
    put!(
        "Changes are against the game alone right before and after each run: the median, and in brackets the least and \
         the most of all rounds. The first row has the values of the game alone. The second shows how much the same comparison finds when \
         nothing is different. A recorder whose numbers lie within that cannot be told apart from no recorder.\n"
    );
    for scene in &results.scenes {
        let frames = frames_table(results, &scene.key);
        put!("**{}**\n\n{frames}", scene.name);
    }
    put!("### The recorders\n");
    put!(
        "Medians, with all processes that belong to a recorder. The columns called change are what Windows and the \
         whole graphics card used more than with the game alone.\n"
    );
    for scene in &results.scenes {
        let usage = usage_tables(results, &scene.key);
        put!("**{}**\n\n{usage}", scene.name);
    }
    if let Some(idle) = idle_table(results) {
        put!("**What is there without a recording**\n\n{idle}");
    }
    put!("### The recordings\n\n{}", clips_table(results));
    let mut presence = String::new();
    let mut guests = String::new();
    let mut shown = |name: &str, slots: &[&Slot]| {
        let direct = |wanted| {
            slots
                .iter()
                .filter(|slot| slot.direct == Some(wanted))
                .count()
        };
        // Not every driver tells it.
        if direct(true) + direct(false) > 0 {
            let _ = writeln!(
                presence,
                "- {name}: directly in {} runs, put together with other windows first in {}",
                direct(true),
                direct(false)
            );
        }
    };
    let alone: Vec<&Slot> = results
        .slots
        .iter()
        .filter(|slot| slot.recorder.is_none())
        .collect();
    shown("Game alone", &alone);
    for (key, name) in recorders(results) {
        let slots: Vec<&Slot> = results
            .slots
            .iter()
            .filter(|slot| slot.recorder.as_deref() == Some(key))
            .collect();
        shown(name, &slots);
        let mut names: Vec<&str> = slots
            .iter()
            .flat_map(|slot| slot.guests.iter().map(String::as_str))
            .collect();
        names.sort();
        names.dedup();
        let known = results.slots.iter().filter(|slot| slot.recorder.is_none());
        let known: Vec<&str> = known
            .flat_map(|slot| slot.guests.iter().map(String::as_str))
            .collect();
        names.retain(|name| !known.contains(name));
        if !names.is_empty() {
            let _ = writeln!(guests, "- {name}: {}", names.join(", "));
        }
    }
    if !presence.is_empty() {
        put!("**How Windows showed the game**\n\n{presence}");
    }
    if !guests.is_empty() {
        put!("**Loaded into the game**\n\n{guests}");
    }
    put!("### Computer and programs\n");
    let mut table = Table::new(&["", ""]);
    for (name, value) in &results.computer {
        table.row([name.clone(), value.clone()]);
    }
    put!("{}", table.lines.replace("---:", "---"));
    for recorder in &results.recorders {
        let version = if recorder.version.is_empty() {
            String::new()
        } else {
            format!(" {}", recorder.version)
        };
        let last = results
            .slots
            .iter()
            .rev()
            .find(|slot| slot.recorder.as_deref() == Some(&recorder.key));
        let processes = last.and_then(|slot| slot.usage.get(&recorder.key));
        let processes = processes.map_or(String::new(), |usage| usage.processes.join(", "));
        put!(
            "- **{}**{version}: {} Processes: {processes}.",
            recorder.name,
            recorder.settings
        );
    }
    let bad: Vec<&Slot> = results.slots.iter().filter(|slot| !slot.counts()).collect();
    if !bad.is_empty() {
        put!("\n### Runs that do not count\n");
        for slot in bad {
            let who = slot.recorder.as_deref().unwrap_or("game alone");
            put!(
                "- {}, {who}, round {}: {}",
                slot.scene,
                slot.round,
                slot.problems.join("; ")
            );
        }
    }
    let game = Spread::of(
        results
            .slots
            .iter()
            .filter_map(|slot| slot.usage.get(GAME))
            .map(|one| one.cpu),
    );
    if let Some(game) = game {
        put!(
            "\nThe game itself used {}% of one core.",
            number(game.middle, 0)
        );
    }
    text
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

fn save_pictures(results: &Results, folder: &Path) -> Result<(), String> {
    for picture in pictures(results) {
        for theme in &THEMES {
            let svg = chart::draw(&picture.title, &picture.note, &picture.panels, theme);
            save(
                &folder.join(format!("{}-{}.svg", picture.file, theme.name)),
                &svg,
            )?;
        }
    }
    Ok(())
}

/// Next to the results.
pub fn write(results: &Results, folder: &Path) -> Result<(), String> {
    save_pictures(results, folder)?;
    save(&folder.join("report.md"), &markdown(results, ""))
}

/// Puts the results into a document that has a place for them, and the charts into `images` next to it.
pub fn publish(results: &Results, document: &Path) -> Result<(), String> {
    let old =
        fs::read_to_string(document).map_err(|error| format!("{}: {error}", document.display()))?;
    let new = place(&old, &markdown(results, "images/"));
    let new = new.ok_or(format!("{} has no place for results", document.display()))?;
    let images = document.with_file_name("images");
    fs::create_dir_all(&images).map_err(|error| error.to_string())?;
    save_pictures(results, &images)?;
    save(document, &new)
}

fn place(document: &str, results: &str) -> Option<String> {
    let (before, rest) = document.split_once(BEGIN)?;
    let (_, after) = rest.split_once(END)?;
    Some(format!("{before}{BEGIN}\n\n{results}\n{END}{after}"))
}

#[cfg(test)]
mod tests {
    use super::{compare::tests::example, *};

    #[test]
    fn a_report_names_everybody() {
        let text = markdown(&example(), "images/");
        assert!(
            text.contains("| Snapclutch | 98.0 | \u{2212}3.0% (\u{2212}3.0 to \u{2212}3.0)"),
            "{text}"
        );
        assert!(text.contains("| Other | 90.0 | \u{2212}10.0%"));
        assert!(text.contains("images/benchmark-fps-dark.svg"));
        assert!(!text.contains("NaN") && !text.contains("inf"));
    }

    #[test]
    fn an_empty_run_has_a_report_too() {
        let mut results = example();
        results.slots.clear();
        assert!(markdown(&results, "").contains(NOTHING));
        assert_eq!(pictures(&results).len(), 2);
    }

    #[test]
    fn results_replace_older_ones() {
        let document = format!("a\n{BEGIN}\nold\n{END}\nb");
        let new = place(&document, "new").unwrap();
        assert_eq!(new, format!("a\n{BEGIN}\n\nnew\n{END}\nb"));
        assert_eq!(place(&new, "new"), Some(new.clone()));
        assert_eq!(place("nothing", "new"), None);
    }
}
