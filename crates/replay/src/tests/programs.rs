//! Checks and measurements that need programs or time. Set `SNAPCLUTCH_FFMPEG` to the folder with `ffmpeg` and
//! `ffprobe`, and `SNAPCLUTCH_OUT` to keep the files.

use super::*;
use crate::{Limits, Mp4Writer, Replay};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn program(name: &str) -> Command {
    let folder = std::env::var("SNAPCLUTCH_FFMPEG").unwrap_or_default();
    Command::new(Path::new(&folder).join(name))
}

/// Everything that FFmpeg has to say about decoding all tracks.
fn complaints(path: &Path) -> String {
    let mut ffmpeg = program("ffmpeg");
    ffmpeg.args(["-v", "warning", "-xerror", "-i"]).arg(path);
    let output = ffmpeg
        .args(["-map", "0", "-f", "null", "-"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stderr).unwrap()
}

fn probe(path: &Path, what: &str) -> String {
    let mut ffprobe = program("ffprobe");
    ffprobe.args(["-v", "warning", "-of", "csv=p=0", "-show_entries", what]);
    let output = ffprobe.arg(path).output().unwrap();
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().replace('\r', "")
}

#[test]
#[ignore = "needs FFmpeg"]
fn ffmpeg_reads_everything_without_a_warning() {
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        let folder = Folder::new(&format!("ffmpeg-{codec:?}"));
        let out = std::env::var("SNAPCLUTCH_OUT").map_or(folder.0.clone(), PathBuf::from);
        let (streams, packets) = recording(codec, 5);
        let limits = Limits {
            seconds: 60.0,
            memory_bytes: 64 << 20,
            spill: None,
        };
        let replay = Replay::new(streams.clone(), limits);
        let clip = out.join(format!("{codec:?}-clip.mp4"));
        let recording = out.join(format!("{codec:?}-recording.mp4"));
        let cut = out.join(format!("{codec:?}-crashed.mp4"));
        let mut writer = Mp4Writer::create(&recording, &streams).unwrap();
        for packet in &packets {
            replay.push(packet.packet());
            writer.write(&packet.packet()).unwrap();
        }
        replay.snapshot(None).save(&clip).unwrap();
        writer.settle(false);
        std::fs::copy(&recording, &cut).unwrap();
        writer.finish().unwrap();
        for path in [&clip, &recording, &cut] {
            assert_eq!(complaints(path), "", "{path:?}");
            let kinds = probe(
                path,
                "stream=codec_name,color_space:stream_disposition=default",
            );
            let name = format!("{codec:?}").to_lowercase();
            assert_eq!(kinds.trim(), format!("{name},bt709,1\naac,1\nopus,0"));
        }
        for path in [&clip, &recording] {
            let lengths = probe(path, "format=start_time,duration");
            assert_eq!(lengths.trim(), "0.000000,5.000000", "{path:?}");
            let pictures = probe(path, "packet=stream_index");
            assert_eq!(pictures.lines().filter(|l| l.starts_with('0')).count(), 150);
        }
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn ffmpeg_plays_what_a_crash_leaves() {
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        let folder = Folder::new(&format!("crash-{codec:?}"));
        let (streams, packets) = recording(codec, 4);
        let mut writer = Mp4Writer::create(&folder.0.join("recording.mp4"), &streams).unwrap();
        packets
            .iter()
            .for_each(|p| writer.write(&p.packet()).unwrap());
        writer.settle(false);
        let states = writer.states();
        for (i, state) in states.iter().enumerate().skip(2) {
            // The last write may have come only half way, or as zeros.
            let last = states[i - 1].len();
            let cut = last + (state.len() - last) / 2;
            for zeros in [0, 5000] {
                let path = folder.0.join("cut.mp4");
                std::fs::write(&path, [&state[..cut], &vec![0; zeros]].concat()).unwrap();
                let mut ffprobe = program("ffprobe");
                ffprobe.args([
                    "-v",
                    "quiet",
                    "-count_frames",
                    "-select_streams",
                    "v",
                    "-of",
                    "csv=p=0",
                ]);
                let output = ffprobe
                    .args(["-show_entries", "stream=nb_read_frames"])
                    .arg(&path)
                    .output();
                let count = String::from_utf8(output.unwrap().stdout).unwrap();
                let count: usize = count.trim().trim_end_matches(',').parse().unwrap_or(0);
                assert!(
                    count >= i / 2 * 30,
                    "{codec:?}, state {i}: {count} pictures"
                );
            }
        }
    }
}

/// 60 pictures per second at 20 Mbit/s with three sounds.
fn play(replay: &Replay, seconds: i64, pictures: &[Vec<u8>], pushes: &mut Vec<Duration>) {
    let first = pushes.len() as i64;
    for i in first..first + seconds * 60 {
        let pts = START + i * SECOND / 60;
        let key = i % 60 == 0;
        let since = Instant::now();
        replay.push(Packet {
            stream: 0,
            pts,
            dts: pts,
            duration: SECOND / 60,
            key,
            data: &pictures[if key {
                0
            } else {
                1 + i as usize % (pictures.len() - 1)
            }],
        });
        pushes.push(since.elapsed());
        if i % 6 < 5 {
            for stream in 1..=3 {
                let pts = START + (i / 6 * 5 + i % 6) * 20 * MS;
                replay.push(Packet {
                    stream,
                    pts,
                    dts: pts,
                    duration: 20 * MS,
                    key: true,
                    data: &pictures[1][5..405],
                });
            }
        }
    }
}

fn measure(seconds: i64, megabytes: u64, spill: bool) {
    let folder = Folder::new(&format!("measure-{seconds}-{megabytes}"));
    let mut streams = vec![video_info(Codec::H264, &headers())];
    streams.extend(["a", "b", "c"].map(|n| audio_info(n, AudioCodec::Opus)));
    let limits = Limits {
        seconds: seconds as f32,
        memory_bytes: megabytes << 20,
        spill: spill.then(|| folder.0.clone()),
    };
    let replay = Replay::new(streams, limits);
    let mut pictures = vec![picture(0, 120_000, true)];
    pictures.extend((1..60).map(|i| picture(i, 40_000 + (i as usize * 53) % 700, false)));
    let mut pushes = Vec::new();
    while pushes.len() < (seconds as usize + 5) * 60 {
        play(&replay, 1, &pictures, &mut pushes);
        while spill && replay.usage().memory_bytes > (megabytes << 20) / 8 * 7 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    println!("{seconds} s, limit {megabytes} MB: {:?}", replay.usage());
    pushes.sort();
    let count = pushes.len();
    println!(
        "push of a picture: median {:?}, 99% {:?}, longest {:?}",
        pushes[count / 2],
        pushes[count * 99 / 100],
        pushes[count - 1]
    );
    let path = folder.0.join("clip.mp4");
    for _ in 0..if seconds > 100 { 2 } else { 5 } {
        let since = Instant::now();
        let snapshot = replay.snapshot(None);
        let taken = since.elapsed();
        let saved = snapshot.save(&path).unwrap();
        println!(
            "snapshot {taken:?}, saved {:.1} s with {} MB in {:?}",
            saved.duration,
            saved.bytes >> 20,
            since.elapsed()
        );
        std::fs::remove_file(&path).unwrap();
        // The system is still writing the last file, which would slow down the next one.
        std::thread::sleep(Duration::from_secs(4));
    }
}

#[test]
#[ignore = "measures the time that saving takes, best with --release"]
fn saving_a_minute() {
    measure(60, 512, false);
}

#[test]
#[ignore = "writes several gigabytes"]
fn saving_twenty_minutes_from_the_disk() {
    measure(1200, 512, true);
}
