//! `play <file>`: plays a file quietly and prints what the engine measures.

use snapclutch_playback::{Engine, Play, Settings};
use std::{thread::sleep, time::Duration};

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let engine = Engine::new(Settings::default(), |event| println!("{event:?}"));
    engine.play(Play {
        sound: "example".into(),
        path: path.into(),
        gain: 0.2,
        start: 0.0,
        looping: false,
        duration: None,
    });
    for _ in 0..12 {
        sleep(Duration::from_millis(500));
        println!("{:.3} {:?}", engine.level(), engine.now_playing());
    }
}
