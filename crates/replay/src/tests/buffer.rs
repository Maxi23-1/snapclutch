use super::*;
use crate::{pool::BLOCK, Limits, Replay, Snapshot};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const FPS: i64 = 60;

/// A replay that is fed with made-up pictures, one key frame per second.
struct Feed {
    replay: Arc<Replay>,
    size: usize,
    next: i64,
}

fn time(number: i64) -> Time {
    START + number * SECOND / FPS
}

fn feed(seconds: f32, megabytes: u64, spill: Option<&Path>, size: usize) -> Feed {
    let streams = vec![
        video_info(Codec::H264, &headers()),
        audio_info("Game", AudioCodec::Aac),
    ];
    let limits = Limits {
        seconds,
        memory_bytes: megabytes << 20,
        spill: spill.map(|p| p.to_owned()),
    };
    Feed {
        replay: Arc::new(Replay::new(streams, limits)),
        size,
        next: 0,
    }
}

impl Feed {
    fn picture(&mut self, key: bool) {
        let data = picture(self.next as u64, self.size, key);
        self.replay.push(Packet {
            stream: 0,
            pts: time(self.next),
            dts: time(self.next),
            duration: SECOND / FPS,
            key,
            data: &data,
        });
        self.next += 1;
    }

    fn seconds(&mut self, count: i64) {
        for _ in 0..count * FPS {
            self.picture(self.next % FPS == 0);
        }
    }

    /// As [`Self::seconds`], but no faster than the disk.
    fn slowly(&mut self, count: i64) {
        for _ in 0..count {
            self.seconds(1);
            wait_until(|| self.replay.settled());
        }
    }

    fn check(&self, snapshot: &Snapshot, folder: &Folder, end: i64) -> f64 {
        check(snapshot, folder, self.size, end)
    }
}

/// Saves it and compares every picture. It must end with picture `end - 1`. Returns the duration.
fn check(snapshot: &Snapshot, folder: &Folder, size: usize, end: i64) -> f64 {
    static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let path = folder.0.join(format!("{number}.mp4"));
    let saved = snapshot.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(saved.bytes, bytes.len() as u64);
    let movie = reader::read(&bytes);
    let samples = &movie.tracks[0].samples;
    let first = end - samples.len() as i64;
    for (i, sample) in samples.iter().enumerate() {
        let number = first + i as i64;
        let expected = packed(&picture(number as u64, size, sample.key));
        assert!(
            bytes[sample.at..sample.at + sample.size] == expected,
            "picture {number}"
        );
    }
    assert!(samples[0].key);
    saved.duration
}

#[test]
fn keeps_whole_groups_and_no_more() {
    let folder = Folder::new("groups");
    let mut feed = feed(15.0, 512, None, 2_000);
    for second in 1..=40 {
        feed.seconds(1);
        let seconds = feed.replay.usage().seconds;
        // Lengths of pictures are rounded down, so a full second is not quite full.
        let expected = second.min(16) as f32;
        assert!(
            (seconds - expected).abs() < 0.001,
            "{seconds} after {second}"
        );
    }
    feed.seconds(1);
    feed.picture(true);
    // One picture of the new group is there, so the oldest group is still needed.
    assert!((feed.replay.usage().seconds - 15.0167).abs() < 0.001);
    let all = feed.check(&feed.replay.snapshot(None), &folder, feed.next);
    assert!((all - 15.0167).abs() < 0.001);
    for (asked, given) in [
        (5.0, 5.0167),
        (0.01, 0.0167),
        (4.5, 5.0167),
        (99.0, 15.0167),
    ] {
        let duration = feed.check(&feed.replay.snapshot(Some(asked)), &folder, feed.next);
        assert!((duration - given).abs() < 0.001, "{duration} for {asked}");
    }
}

#[test]
fn counts_its_memory() {
    // 20 Mbit/s
    let mut feed = feed(60.0, 512, None, 41_666);
    feed.seconds(10);
    let usage = feed.replay.usage();
    let data = 10 * FPS as u64 * 41_672;
    assert!(usage.memory_bytes >= data);
    assert!(
        usage.memory_bytes < data + 4 * BLOCK as u64,
        "{usage:?} for {data}"
    );
    assert_eq!(usage.disk_bytes, 0);

    // A snapshot holds on to what the replay lets go.
    let snapshot = feed.replay.snapshot(None);
    feed.seconds(70);
    let with = feed.replay.usage().memory_bytes;
    drop(snapshot);
    let without = feed.replay.usage().memory_bytes;
    assert!(with - without > data / 2, "{with} {without}");
    let kept = 61 * FPS as u64 * 41_672;
    assert!(without < kept + 12 * BLOCK as u64, "{without} for {kept}");
}

#[test]
fn keeps_less_without_a_disk() {
    let folder = Folder::new("less");
    let mut feed = feed(60.0, 32, None, 41_666);
    for _ in 0..40 {
        feed.seconds(1);
        assert!(feed.replay.usage().memory_bytes <= 32 << 20);
    }
    let usage = feed.replay.usage();
    assert!(usage.seconds > 9.0 && usage.seconds < 14.0, "{usage:?}");
    feed.check(&feed.replay.snapshot(None), &folder, feed.next);
}

#[test]
fn starts_over_when_a_group_does_not_fit() {
    let folder = Folder::new("huge");
    let mut feed = feed(60.0, 8, None, 100_000);
    feed.picture(true);
    for _ in 0..500 {
        feed.picture(false);
        assert!(feed.replay.usage().memory_bytes <= 9 << 20);
    }
    feed.picture(true);
    feed.picture(false);
    feed.check(&feed.replay.snapshot(None), &folder, feed.next);
}

#[test]
fn moves_old_groups_to_the_disk() {
    let folder = Folder::new("spill");
    let ring = folder.0.join("ring");
    let mut feed = feed(30.0, 16, Some(&ring), 41_666);
    feed.slowly(35);
    let usage = feed.replay.usage();
    assert!((30.0..31.01).contains(&usage.seconds), "{usage:?}");
    assert!(
        usage.disk_bytes > 50 << 20 && usage.disk_bytes < 100 << 20,
        "{usage:?}"
    );
    let old = feed.replay.snapshot(None);
    let old_end = feed.next;

    // The ring goes round several times while the snapshot waits.
    feed.slowly(100);
    let grown = feed.replay.usage().disk_bytes;
    assert!(grown < 250 << 20, "{grown}");
    let duration = feed.check(&old, &folder, old_end);
    assert!((30.0..31.01).contains(&duration));
    drop(old);
    feed.slowly(60);
    assert_eq!(feed.replay.usage().disk_bytes, grown);
    assert!(feed.check(&feed.replay.snapshot(None), &folder, feed.next) > 29.9);

    // A snapshot can still be read after the replay is gone, and then the file is deleted.
    let last = feed.replay.snapshot(None);
    let end = feed.next;
    drop(feed);
    check(&last, &folder, 41_666, end);
    drop(last);
    wait_until(|| std::fs::read_dir(&ring).unwrap().next().is_none());
}

fn wait_until(done: impl Fn() -> bool) {
    let since = Instant::now();
    while !done() {
        assert!(since.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_long_group_goes_to_the_disk_too() {
    let folder = Folder::new("long");
    let ring = folder.0.join("ring");
    let mut feed = feed(20.0, 16, Some(&ring), 41_666);
    feed.picture(true);
    for _ in 0..30 {
        for _ in 0..60 {
            feed.picture(false);
        }
        wait_until(|| feed.replay.settled());
    }
    let duration = feed.check(&feed.replay.snapshot(None), &folder, feed.next);
    assert!((duration - 30.0167).abs() < 0.01);
}

#[test]
fn a_full_disk_only_costs_seconds() {
    let folder = Folder::new("full");
    let ring = folder.0.join("ring");
    let mut feed = feed(30.0, 16, Some(&ring), 41_666);
    feed.slowly(15);
    let broken = feed.replay.ring().unwrap().broken.clone();
    broken.writes.store(true, Ordering::Relaxed);
    for _ in 0..40 {
        feed.seconds(1);
        assert!(feed.replay.usage().memory_bytes <= 17 << 20);
    }
    let usage = feed.replay.usage();
    assert!(usage.seconds > 3.0 && usage.seconds < 8.0, "{usage:?}");
    feed.check(&feed.replay.snapshot(None), &folder, feed.next);
}

#[test]
fn a_dead_disk_only_costs_the_older_part() {
    let folder = Folder::new("dead");
    let ring = folder.0.join("ring");
    let mut feed = feed(30.0, 16, Some(&ring), 41_666);
    feed.slowly(15);
    let broken = feed.replay.ring().unwrap().broken.clone();
    broken.reads.store(true, Ordering::Relaxed);
    let duration = feed.check(&feed.replay.snapshot(None), &folder, feed.next);
    assert!(duration > 1.5 && duration < 7.0, "{duration}");
    assert!(!folder.files().iter().any(|f| f.ends_with(".part")));
}

#[test]
fn an_impossible_folder_is_no_problem() {
    let folder = Folder::new("impossible");
    let file = folder.0.join("a file");
    std::fs::write(&file, "x").unwrap();
    let mut feed = feed(30.0, 16, Some(&file), 41_666);
    feed.seconds(30);
    assert!(feed.replay.usage().seconds > 3.0);
    feed.check(&feed.replay.snapshot(None), &folder, feed.next);
}

#[test]
fn cleans_up_after_a_power_cut() {
    let folder = Folder::new("clean");
    let old = folder.0.join("snapclutch-1-0.ring");
    let other = folder.0.join("other.ring");
    std::fs::write(&old, "x").unwrap();
    std::fs::write(&other, "x").unwrap();
    let mut first = feed(30.0, 16, Some(&folder.0), 41_666);
    first.slowly(12);
    wait_until(|| !old.exists());
    // Another replay in the same folder does not touch the file in use.
    let second = feed(30.0, 16, Some(&folder.0), 41_666);
    std::thread::sleep(Duration::from_millis(100));
    first.check(&first.replay.snapshot(None), &folder, first.next);
    drop((first, second));
    wait_until(|| folder.files() == ["other.ring"]);
}

#[test]
fn many_threads_push_at_once() {
    let folder = Folder::new("threads");
    let streams = vec![
        video_info(Codec::H264, &headers()),
        audio_info("a", AudioCodec::Aac),
        audio_info("b", AudioCodec::Aac),
    ];
    let limits = Limits {
        seconds: 15.0,
        memory_bytes: 64 << 20,
        spill: None,
    };
    let replay = Replay::new(streams, limits);
    let done = AtomicBool::new(false);
    let frames = 60 * FPS;
    std::thread::scope(|scope| {
        for stream in [1, 2] {
            let replay = &replay;
            scope.spawn(move || {
                for i in 0..frames * 1000 / FPS / 20 {
                    let data = [stream as u8; 400];
                    let pts = START + i * 20 * MS;
                    replay.push(Packet {
                        stream,
                        pts,
                        dts: pts,
                        duration: 20 * MS,
                        key: true,
                        data: &data,
                    });
                }
            });
        }
        scope.spawn(|| {
            for i in 0..frames {
                let key = i % FPS == 0;
                replay.push(Packet {
                    stream: 0,
                    pts: time(i),
                    dts: time(i),
                    duration: SECOND / FPS,
                    key,
                    data: &picture(i as u64, 20_000, key),
                });
            }
            done.store(true, Ordering::Relaxed);
        });
        let path = folder.0.join("clip.mp4");
        while !done.load(Ordering::Relaxed) {
            if replay.snapshot(Some(5.0)).save(&path).is_err() {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let movie = reader::read(&bytes);
            for sample in &movie.tracks[0].samples {
                assert_eq!(
                    bytes[sample.at..sample.at + 4],
                    (sample.size as u32 - 4).to_be_bytes()
                );
            }
            for track in &movie.tracks[1..] {
                let value = track.name.as_bytes()[0] - b'a' + 1;
                for sample in &track.samples {
                    assert_eq!(bytes[sample.at..sample.at + sample.size], [value; 400]);
                }
            }
        }
    });
    let duration = check(&replay.snapshot(None), &folder, 20_000, frames);
    assert!((duration - 15.0).abs() < 0.1, "{duration}");
}

#[test]
fn a_still_picture_does_not_stop_time() {
    let folder = Folder::new("still");
    let mut feed = feed(15.0, 64, None, 2_000);
    feed.seconds(2);
    for i in 0..500 {
        let pts = START + i * 20 * MS;
        feed.replay.push(Packet {
            stream: 1,
            pts,
            dts: pts,
            duration: 20 * MS,
            key: true,
            data: &[1; 100],
        });
    }
    assert!((feed.replay.usage().seconds - 10.0).abs() < 0.01);
    let duration = feed.check(&feed.replay.snapshot(None), &folder, feed.next);
    assert!((duration - 10.0).abs() < 0.01);
}

#[test]
fn nothing_to_save() {
    let folder = Folder::new("nothing");
    let replay = feed(15.0, 64, None, 100).replay;
    let path = folder.0.join("clip.mp4");
    assert!(replay.snapshot(None).save(&path).is_err());
    assert!(replay.snapshot(Some(10.0)).save(&path).is_err());
    assert_eq!(replay.usage().seconds, 0.0);
    assert!(folder.files().is_empty());
}

#[test]
fn a_sleep_is_not_part_of_a_clip() {
    let folder = Folder::new("sleep");
    let mut feed = feed(15.0, 64, None, 2_000);
    feed.seconds(20);
    // The clock of Windows goes on while the computer sleeps.
    feed.next += 3 * 3600 * FPS;
    feed.picture(true);
    let duration = feed.check(&feed.replay.snapshot(None), &folder, feed.next);
    assert!(duration < 0.1, "{duration}");
    assert!(feed.replay.usage().seconds < 0.1);

    // A shorter one that still fits into the replay, but not into the clip.
    feed.next = (feed.next / FPS + 1) * FPS;
    feed.seconds(2);
    feed.next += 11 * FPS;
    feed.seconds(1);
    let duration = feed.check(&feed.replay.snapshot(Some(1.5)), &folder, feed.next);
    assert!((duration - 1.0).abs() < 0.01, "{duration}");
    assert!(feed.replay.usage().seconds > 13.0);
}

#[test]
fn a_snapshot_can_be_saved_elsewhere() {
    let folder = Folder::new("elsewhere");
    let mut feed = feed(15.0, 64, None, 2_000);
    feed.seconds(3);
    let snapshot = feed.replay.snapshot(None);
    let end = feed.next;
    feed.seconds(3);
    assert!(snapshot.save(&folder.0.join("missing/clip.mp4")).is_err());
    assert!((feed.check(&snapshot, &folder, end) - 3.0).abs() < 0.01);
}
