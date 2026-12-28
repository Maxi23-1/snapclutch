//! What a run finds out. This is also the format of `results.json`.

use crate::{clip::Clip, frames::Frames};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a group of processes used while the game was measured. Megabytes are 1024 * 1024 bytes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Program names, with a count if there are several.
    pub processes: Vec<String>,
    /// Percent of one core, from counted cycles.
    pub cpu: f64,
    /// Private memory: everything that was reserved and belongs to nobody else.
    pub private_mb: f64,
    /// The part of the private memory that is really in memory.
    pub resident_mb: f64,
    /// As the system counts it. Memory that several processes share is counted for each of them.
    pub working_set_mb: f64,
    /// Written through files, but also through pipes. A second.
    pub written_mb: f64,
    /// Percent of each part of the graphics card, such as `3D` or `VideoEncode`.
    pub card: BTreeMap<String, f64>,
    pub card_memory_mb: f64,
}

impl Usage {
    pub fn engine(&self, name: &str) -> f64 {
        self.card.get(name).copied().unwrap_or(0.0)
    }
}

/// Names of groups that are not a recorder.
pub const GAME: &str = "game";
/// The parts of Windows that work for a recorder without being one: pictures of windows go through `dwm.exe`.
pub const WINDOWS: &str = "windows";
pub const OTHERS: &str = "others";
pub const BENCH: &str = "bench";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    /// Watts of the whole graphics card, on average.
    pub watts: f64,
    pub clock_mhz: u32,
    pub temperature: u32,
    /// It ran slower than it could because of heat or a limit of the hardware.
    pub throttled: bool,
}

/// One run of the game, with or without a recorder.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Slot {
    pub number: usize,
    pub scene: String,
    pub round: usize,
    /// `None` is the game alone.
    pub recorder: Option<String>,
    /// Seconds since 1970.
    pub began: u64,
    pub frames: Frames,
    /// The seconds in which a clip was saved, or the same seconds without one.
    pub saving: Frames,
    pub card_ms: f64,
    pub direct: Option<bool>,
    pub guests: Vec<String>,
    pub usage: BTreeMap<String, Usage>,
    pub card: Card,
    pub save_seconds: Option<f64>,
    pub clip: Option<Clip>,
    /// Why this one does not count. Empty if it does.
    pub problems: Vec<String>,
    /// Does not spoil the measurement, but should be known.
    pub notes: Vec<String>,
}

impl Slot {
    pub fn counts(&self) -> bool {
        self.problems.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub key: String,
    pub name: String,
    /// Frames per second it is held at. 0 is as fast as it can.
    pub cap: f64,
    /// Steps for each pixel, which decide how much the graphics card has to do.
    pub load: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Recorder {
    pub key: String,
    pub name: String,
    pub version: String,
    pub settings: String,
    /// The owner started it by hand.
    pub manual: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub rounds: usize,
    pub seconds: f64,
    pub warm_up: f64,
    pub replay_seconds: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub work: u32,
    /// The game ran behind other windows, which is only good for testing the harness.
    pub behind: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Results {
    /// Seconds since 1970.
    pub began: u64,
    pub minutes: f64,
    /// Name and value, in the order to show them.
    pub computer: Vec<(String, String)>,
    pub plan: Plan,
    pub scenes: Vec<Scene>,
    pub recorders: Vec<Recorder>,
    pub slots: Vec<Slot>,
}
