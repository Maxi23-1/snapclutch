//! macOS as a whole: drawings and tones go through VideoToolbox and AudioToolbox into a replay and into files,
//! and those are read back. Only the last test needs a screen.
#![cfg(target_os = "macos")]

mod common;

use common::{decode, tracks};
use snapclutch_capture::{
    hardware, start, start_generated, test_encoders, CaptureError, CaptureEvent, OnEvent,
};
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Codec, Target};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::sleep,
    time::Duration,
};

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("snapclutch-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Events = Arc<Mutex<Vec<CaptureEvent>>>;

fn events() -> (Events, OnEvent) {
    let events = Events::default();
    let own = events.clone();
    (
        events,
        Box::new(move |event| own.lock().unwrap().push(event)),
    )
}

fn config(codec: Codec) -> CaptureConfig {
    CaptureConfig {
        codec,
        height: 720,
        fps: 30,
        bitrate: 6000,
        // A track for the game needs a game.
        game_process: Some(std::process::id()),
        ..CaptureConfig::default()
    }
}

/// Seconds of a file, which has to have a picture for almost every moment and as much of each sound.
fn check(path: &Path, sounds: &[&str], fps: f64) -> f64 {
    let tracks = tracks(path);
    assert_eq!(tracks[0].kind, "vide");
    let names: Vec<_> = tracks[1..]
        .iter()
        .map(|track| track.name.as_str())
        .collect();
    assert_eq!(names, sounds);
    let seconds = tracks[0].seconds;
    assert!(tracks[0].samples as f64 > seconds * fps * 0.6, "{tracks:?}");
    // One each second, or a little less often while nothing moves.
    assert!(tracks[0].keys as f64 * 1.3 + 1.5 >= seconds, "{tracks:?}");
    for sound in &tracks[1..] {
        assert!((sound.seconds - seconds).abs() < 0.4, "{tracks:?}");
    }
    decode(path);
    seconds
}

/// Width and height of a PNG.
fn png_size(path: &Path) -> (u32, u32) {
    let data = std::fs::read(path).unwrap();
    assert_eq!(data[1..4], *b"PNG");
    let number = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

fn records(codec: Codec) {
    const SOUNDS: [&str; 3] = ["Game", "Microphone", "System"];
    let folder = Folder::new(&format!("{codec:?}"));
    let (events, on_event) = events();
    let recorder = start_generated(config(codec), on_event).unwrap();
    sleep(Duration::from_secs(1));
    recorder.mute(AudioRole::Mic, true);
    let recording = folder.file("recording.mp4");
    recorder.start_recording(&recording).unwrap();
    sleep(Duration::from_secs(3));
    let saved = recorder.stop_recording().unwrap();
    assert_eq!((saved.width, saved.height), (1280, 720));
    assert!(
        (2.0..=3.6).contains(&check(&recording, &SOUNDS, 30.0)),
        "{saved:?}"
    );

    let clip = folder.file("clip.mp4");
    let saved = recorder.save_replay(Some(2.0), &clip).unwrap();
    assert!((1.8..=3.4).contains(&saved.duration), "{saved:?}");
    check(&clip, &SOUNDS, 30.0);

    let picture = folder.file("picture.png");
    recorder.screenshot(&picture).unwrap();
    assert_eq!(png_size(&picture), (1280, 720));
    let stats = recorder.stats();
    println!("{codec:?}: {stats:?}");
    assert_eq!((stats.codec, stats.width, stats.height), (codec, 1280, 720));
    assert!(stats.frames > 60 && stats.memory_bytes > 0);
    recorder.end_capture();
    // What was seen can still be saved.
    let saved = recorder.save_replay(None, &clip).unwrap();
    assert!(saved.duration > 3.0, "{saved:?}");
    drop(recorder);
    assert_eq!(*events.lock().unwrap(), []);
}

#[test]
fn describes_the_computer() {
    let found = hardware(Path::new("/tmp/not/there/yet"));
    println!("{found:#?}");
    assert!(!found.cpu.is_empty() && found.cores > 0 && found.threads >= found.cores);
    assert!(found.memory > 1000 && found.free_disk > 0);
    assert!(found
        .encoders
        .iter()
        .any(|encoder| encoder.codec == Codec::H264));
}

/// One after the other, because computers for tests are small.
#[test]
fn records_with_every_encoder_that_works() {
    let encoders = test_encoders();
    println!("{encoders:#?}");
    let works = |codec| {
        encoders
            .iter()
            .any(|encoder| encoder.tested && encoder.codec == codec)
    };
    assert!(works(Codec::H264));
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        // On the processor it may be too slow for a test that looks at the clock.
        let is_fast = encoders.iter().any(|encoder| {
            encoder.codec == codec && encoder.speed.is_some_and(|speed| speed > 60.0)
        });
        if is_fast {
            records(codec);
        } else {
            println!("skipped {codec:?}: no encoder here is fast enough");
        }
    }
}

#[test]
fn says_when_there_is_no_encoder() {
    let encoders = test_encoders();
    if encoders.iter().any(|encoder| encoder.codec == Codec::Av1) {
        println!("skipped: this computer has an encoder for AV1");
        return;
    }
    let error = start_generated(config(Codec::Av1), events().1)
        .err()
        .unwrap();
    assert!(matches!(error, CaptureError::NoEncoder(_)), "{error}");
}

#[test]
#[ignore = "needs a screen and the permission to record it, and may ask for that"]
fn records_the_screen() {
    let folder = Folder::new("screen");
    let config = CaptureConfig {
        target: Target::PrimaryMonitor,
        // The microphone would ask for a permission of its own.
        audio: vec![AudioTrackConfig {
            role: AudioRole::System,
            ..AudioTrackConfig::default()
        }],
        game_process: None,
        ..config(Codec::H264)
    };
    let (events, on_event) = events();
    let recorder = match start(config, on_event) {
        Ok(recorder) => recorder,
        Err(CaptureError::NotAllowed(what)) => {
            println!("SKIPPED: this computer does not allow recording the {what}, so capture was not tested");
            return;
        }
        Err(CaptureError::TargetGone) => {
            println!("SKIPPED: this computer has no screen, so capture was not tested");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    // Nothing may move here, so this also shows that a still picture is repeated.
    sleep(Duration::from_secs(5));
    let clip = folder.file("clip.mp4");
    let saved = recorder.save_replay(None, &clip).unwrap();
    println!("{saved:?} {:?}", recorder.stats());
    assert!(saved.duration > 2.0);
    let picture = folder.file("picture.png");
    recorder.screenshot(&picture).unwrap();
    assert_eq!(png_size(&picture), (saved.width, saved.height));
    assert_eq!(
        check(&clip, &["System"], 0.0).round(),
        saved.duration.round()
    );
    drop(recorder);
    assert_eq!(*events.lock().unwrap(), []);
}
