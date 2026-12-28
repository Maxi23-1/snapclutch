//! Fits stretches of real recordings and prints how it went, next to a simple encode with one bitrate at the
//! size of the source.
//!
//! With `+` behind the effort, the clip is analysed first, as the app does in the background.
//!
//! `cargo run --release -p snapclutch-media --example measure -- <ffmpeg> <folder for results> <MB> <effort>
//! <file> <from> <seconds> [<file> <from> <seconds>...]`

use snapclutch_core::{Codec, Effort, ExportSettings};
use snapclutch_media::{fit, probe, Cancel, Cut, Ffmpeg, Output};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

fn main() {
    let mut words = std::env::args().skip(1);
    let mut word = || words.next().expect("see the comment at the top");
    let ffmpeg = Ffmpeg {
        path: word().into(),
    };
    let folder = PathBuf::from(word());
    let target: f32 = word().parse().unwrap();
    let effort = word();
    let ahead = effort.ends_with('+');
    let effort = match effort.trim_end_matches('+') {
        "fast" => Effort::Fast,
        "best" => Effort::Best,
        _ => Effort::Balanced,
    };
    snapclutch_media::remember_encoders_in(&folder.join(".."));
    snapclutch_media::best_encoder(&ffmpeg, Codec::H264);
    let clips: Vec<String> = words.collect();
    std::fs::create_dir_all(&folder).unwrap();
    let settings = ExportSettings {
        floor: 0.0,
        ..Default::default()
    };
    let cancel = Cancel::default();
    println!("clip                          length | time   size    format     encoder  guess score | simple");
    for clip in clips.as_chunks::<3>().0 {
        let path = PathBuf::from(&clip[0]);
        let info = probe(&ffmpeg, &path).unwrap();
        let mut cut = Cut::whole(&path, &info);
        cut.from = clip[1].parse().unwrap();
        cut.to = (cut.from + clip[2].parse::<f64>().unwrap()).min(info.duration);
        let output = Output {
            target_mb: Some(target),
            codec: Codec::H264,
            effort,
            ..Default::default()
        };
        let to = folder.join("fit.mp4");
        let mut before = String::new();
        if ahead {
            let start = Instant::now();
            let analysis = fit::analyse(&ffmpeg, &path, &cancel).unwrap();
            let time = start.elapsed().as_secs_f64();
            let start = Instant::now();
            for size in 1..=100 {
                fit::plan_with(&ffmpeg, &analysis, &cut, size as f32, &settings).unwrap();
            }
            let plan = start.elapsed().as_secs_f64() * 10.0;
            before = format!(" | analysis {time:.1} s, plan {plan:.2} ms");
            fit::remember(analysis);
        }
        let start = Instant::now();
        let done = match fit::fit(&ffmpeg, &cut, &output, &settings, &to, &cancel, &mut |_| {}) {
            Ok(done) => done.into_iter().next().unwrap(),
            Err(error) => {
                println!("{} {error}", clip[0]);
                continue;
            }
        };
        let time = start.elapsed().as_secs_f64();
        let score = fit::quality(&ffmpeg, &cut, &to, &cancel).unwrap();
        // What many programs do: the same size, one rate, one pass, the sound as it always is.
        let simple = folder.join("simple.mp4");
        let rate = f64::from(target) * 8000.0 * 0.97 / cut.length() - 128.0;
        let worked = Command::new(&ffmpeg.path)
            .args("-v error -nostdin -y".split(' '))
            .args([
                "-ss",
                &cut.from.to_string(),
                "-t",
                &cut.length().to_string(),
                "-i",
            ])
            .arg(&path)
            .args("-c:v h264_nvenc -preset p4 -rc cbr -c:a aac -b:a 128k -b:v".split(' '))
            .arg(format!("{:.0}k", rate.max(50.0)))
            .arg(&simple)
            .status()
            .is_ok_and(|status| status.success());
        let other = match worked {
            true => format!(
                "{:.1} at {:.2} MB",
                fit::quality(&ffmpeg, &cut, &simple, &cancel).unwrap_or(-1.0),
                std::fs::metadata(&simple).unwrap().len() as f64 / 1e6
            ),
            false => "failed".into(),
        };
        let name = path.file_name().unwrap().to_string_lossy();
        println!(
            "{name:28} {:7.1} | {time:5.1} {:6.3} {:>9}@{:<4.0} {:8} {:5.1} {score:5.1} | {other}{before}",
            cut.length(),
            done.bytes as f64 / 1e6,
            format!("{}x{}", done.width, done.height),
            done.fps,
            done.encoder
                .map_or("copy".into(), |kind| format!("{kind:?}")),
            done.quality.unwrap_or(0.0),
        );
    }
}
