//! Measures what recorders cost a game. `docs/BENCHMARKS.md` explains the method.

// The other systems only build the parts that need no graphics card, to test them.
#![cfg_attr(not(windows), allow(dead_code))]

mod args;
mod clip;
mod frames;
mod report;
mod results;
mod stamp;

#[cfg(windows)]
mod computer;
#[cfg(windows)]
mod game;
#[cfg(windows)]
mod meter;
#[cfg(windows)]
mod recorders;
#[cfg(windows)]
mod runner;

use args::Args;
use std::path::{Path, PathBuf};

const HELP: &str = include_str!("help.txt");

fn write_report(arguments: &Args) -> Result<(), String> {
    let file = arguments.first().ok_or("which results?")?;
    let bytes = std::fs::read(file).map_err(|error| format!("{file}: {error}"))?;
    let results = serde_json::from_slice(&bytes).map_err(|error| format!("{file}: {error}"))?;
    let mut results: results::Results = results;
    if arguments.has("--all") {
        // To look at a report before the computer is quiet. It says so at its top.
        results.plan.behind = true;
        results
            .slots
            .iter_mut()
            .for_each(|slot| slot.problems.clear());
    }
    match arguments.get("--into") {
        Some(_) if results.plan.behind => Err("a test of the harness is nothing to publish".into()),
        Some(document) => report::publish(&results, Path::new(document)),
        None => report::write(&results, Path::new(file).parent().unwrap_or(Path::new("."))),
    }
}

fn read_clip(arguments: &Args) -> Result<(), String> {
    let file = arguments.first().ok_or("which clip?")?;
    let frames = arguments.get("--frames").ok_or("--frames is missing")?;
    let bytes = std::fs::read(frames).map_err(|error| format!("{frames}: {error}"))?;
    let shown = clip::moments(&bytes);
    let ffmpeg = PathBuf::from(arguments.get("--ffmpeg").unwrap_or("ffmpeg"));
    let clip = clip::read(
        &ffmpeg,
        Path::new(file),
        &shown,
        arguments.number("--fps", 60.0),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&clip).expect("plain data")
    );
    Ok(())
}

#[cfg(windows)]
fn measure(arguments: &Args) -> Result<(), String> {
    let process: u32 = arguments.number("--process", 0);
    let mut meter = meter::Meter::new()?;
    meter.begin();
    let seconds: f64 = arguments.number("--seconds", 10.0);
    std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    let reading = meter.end(0, Some(("process", process)), &recorders::programs());
    println!(
        "{}",
        serde_json::to_string_pretty(&reading.usage).expect("plain data")
    );
    println!(
        "{}",
        serde_json::to_string_pretty(&reading.card).expect("plain data")
    );
    println!("busiest of the others: {:.1?}", reading.busiest);
    Ok(())
}

fn main() {
    let mut all = std::env::args().skip(1);
    let command = all.next().unwrap_or_default();
    let arguments = Args::new(all);
    let outcome = match command.as_str() {
        "report" => write_report(&arguments),
        "read" => read_clip(&arguments),
        #[cfg(windows)]
        "game" => game::main(&arguments),
        #[cfg(windows)]
        "meter" => measure(&arguments),
        #[cfg(windows)]
        "run" => runner::main(&arguments),
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(error) = outcome {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
