//! Decoding, playback in the headphones, devices and noise filters. See `docs/ARCHITECTURE.md`.
//!
//! [`Engine`] is a handle to a thread that decodes and feeds sounds. It sleeps when nothing plays.

mod decode;
mod devices;
mod feed;
mod limiter;
mod monitor;
mod noise;
mod outlet;
mod player;
mod priority;
mod resample;

pub use decode::{analyse, bars, decode_all, write_wav, Analysis, Decoder};
pub use devices::{list as list_devices, raw_id, DeviceInfo, DeviceList, Direction};
pub use feed::Feed;
pub use noise::{NoiseFilter, NoiseMode, NoiseSettings};
pub use player::Stream;
pub use priority::{lower as work_quietly, raise as work_in_time};

use limiter::Limiter;
use monitor::Monitor;
use outlet::AtomicF32;
use player::{Player, PlayerMessage};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering::*},
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
};

/// Everything inside the engine runs at this rate.
pub const RATE: u32 = 48_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The id of a device, or `None` for the one the system uses.
    pub output: Option<String>,
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output: None,
            volume: 1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Play {
    /// Any name. [`Engine::stop_sound`] and the events use it.
    pub sound: String,
    pub path: PathBuf,
    pub gain: f32,
    pub start: f32,
    pub looping: bool,
    /// Used when the file does not say how long it is.
    pub duration: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Started {
        id: u64,
        sound: String,
    },
    Ended {
        id: u64,
        sound: String,
    },
    Failed {
        sound: String,
        reason: String,
    },
    /// A sound is `left` seconds from its end. See [`Engine::cue`].
    Cue {
        id: u64,
        left: f32,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub id: u64,
    pub sound: String,
    pub position: f32,
    pub duration: f32,
    pub paused: bool,
    pub looping: bool,
}

pub struct Engine {
    player: Sender<PlayerMessage>,
    settings: Mutex<Settings>,
    now: Arc<Mutex<Vec<NowPlaying>>>,
    level: Arc<AtomicF32>,
    next_id: AtomicU64,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn new(settings: Settings, events: impl Fn(Event) + Send + 'static) -> Self {
        let level = Arc::new(AtomicF32::default());
        let now = Arc::new(Mutex::new(Vec::new()));
        let (tx, inbox) = channel();
        let mut monitor = Monitor::new(level.clone());
        monitor.set_device(settings.output.clone());
        let player = Player {
            inbox,
            monitor,
            volume: settings.volume,
            now: now.clone(),
            events: Box::new(events),
            cushion: 0.0,
        };
        let thread = thread::Builder::new()
            .name("player".into())
            .spawn(move || player.run())
            .expect("the system can start a thread");
        Self {
            player: tx,
            settings: Mutex::new(settings),
            now,
            level,
            next_id: AtomicU64::new(1),
            thread: Some(thread),
        }
    }

    pub fn apply(&self, settings: Settings) {
        let mut current = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        if current.output != settings.output {
            self.tell(PlayerMessage::Output(settings.output.clone()));
        }
        if current.volume != settings.volume {
            self.tell(PlayerMessage::Volume(settings.volume));
        }
        *current = settings;
    }

    pub fn play(&self, play: Play) -> u64 {
        self.fade_in(play, 0.0)
    }

    /// The same, rising from silence over some seconds.
    pub fn fade_in(&self, play: Play, seconds: f32) -> u64 {
        let id = self.next_id.fetch_add(1, Relaxed);
        self.tell(PlayerMessage::Play(id, play, seconds));
        id
    }

    /// Ends a sound with a fade as long as you like. [`Self::stop`] is for short ones.
    pub fn fade_out(&self, id: u64, seconds: f32) {
        self.tell(PlayerMessage::FadeOut(id, seconds));
    }

    /// Asks for an [`Event::Cue`] this many seconds before the end of a sound. It is sent once, at
    /// the right moment even after pausing or seeking. `None` takes the request back.
    pub fn cue(&self, id: u64, before_end: Option<f32>) {
        self.tell(PlayerMessage::Cue(id, before_end));
    }

    /// Plays something that is made on the way. The file in `play` is not looked at.
    pub fn play_stream(&self, play: Play, stream: Box<dyn Stream>) -> u64 {
        let id = self.next_id.fetch_add(1, Relaxed);
        self.tell(PlayerMessage::PlayStream(id, play, stream));
        id
    }

    /// A way into your headphones for sound that is made live. See [`Feed`].
    pub fn feed(&self) -> Feed {
        let feed = Feed::new();
        self.tell(PlayerMessage::Feed(feed.0.clone()));
        feed
    }

    pub fn stop(&self, id: u64, fade: f32) {
        self.tell(PlayerMessage::Stop { id, fade });
    }

    pub fn stop_sound(&self, sound: &str, fade: f32) {
        let sound = sound.to_owned();
        self.tell(PlayerMessage::StopSound { sound, fade });
    }

    pub fn stop_all(&self, fade: f32) {
        self.tell(PlayerMessage::StopAll { fade });
    }

    pub fn pause(&self, id: u64, paused: bool) {
        self.tell(PlayerMessage::Pause(id, paused));
    }

    pub fn set_loop(&self, id: u64, looping: bool) {
        self.tell(PlayerMessage::Loop(id, looping));
    }

    pub fn seek(&self, id: u64, seconds: f32) {
        self.tell(PlayerMessage::Seek(id, seconds));
    }

    /// Changes the level of a sound that may be playing.
    pub fn set_sound_gain(&self, sound: &str, gain: f32) {
        let sound = sound.to_owned();
        self.tell(PlayerMessage::SoundGain { sound, gain });
    }

    pub fn now_playing(&self) -> Vec<NowPlaying> {
        self.now.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The highest peak since the last call.
    pub fn level(&self) -> f32 {
        self.level.take()
    }

    // A send fails only while the engine shuts down.
    fn tell(&self, message: PlayerMessage) {
        let _ = self.player.send(message);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.tell(PlayerMessage::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Transparent up to 0.8, then bends towards 1.0 instead of clipping.
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let size = x.abs();
    if size <= KNEE {
        return x;
    }
    let over = (size - KNEE) / (1.0 - KNEE);
    (KNEE + (1.0 - KNEE) * (over / (1.0 + over))).copysign(x)
}
