//! The whole recorder on Windows, with pictures that it draws itself. Nothing of the screen is recorded.
#![cfg(windows)]

use snapclutch_capture::start;
use snapclutch_core::CaptureConfig;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "needs a graphics card with an encoder"]
fn a_replay_outlives_its_recorder() {
    std::env::set_var("SNAPCLUTCH_SOURCE", "drawn");
    let name = format!("snapclutch-capture-{}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));
    std::fs::create_dir_all(&folder.0).unwrap();
    let config = CaptureConfig {
        audio: Vec::new(),
        ..CaptureConfig::default()
    };
    let recorder = start(config, Box::new(|event| panic!("{event:?}"))).unwrap();
    std::thread::sleep(Duration::from_secs(3));

    // Taken while it runs, and written when it is long over.
    let snapshot = recorder.snapshot(Some(1.0)).unwrap();
    let before = Instant::now();
    recorder.end_capture();
    println!("ended after {:?}", before.elapsed());
    let frames = recorder.stats().frames;
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(recorder.stats().frames, frames, "it goes on");

    let nowhere = folder.0.join("missing").join("clip.mp4");
    assert!(snapshot.save(&nowhere).is_err());
    let clip = snapshot.save(&folder.0.join("clip.mp4")).unwrap();
    assert!((1.0..2.2).contains(&clip.duration), "{clip:?}");

    let before = Instant::now();
    let all = recorder.save_replay(None, &folder.0.join("all.mp4"));
    let all = all.unwrap();
    println!("saved after {:?}", before.elapsed());
    assert!((2.5..3.5).contains(&all.duration), "{all:?}");
    assert!(recorder.screenshot(&folder.0.join("picture.png")).is_err());
    recorder.end_capture();
}
