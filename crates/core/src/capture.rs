use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    H264,
    Hevc,
    Av1,
}

/// Who does the encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncoderKind {
    Nvenc,
    Amf,
    QuickSync,
    VideoToolbox,
    Vaapi,
    /// Vulkan Video, on Linux.
    Vulkan,
    /// On the processor. Never picked for recording unless nothing else works.
    Software,
}

/// What is recorded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Target {
    /// The monitor with this id, or the main one.
    #[default]
    PrimaryMonitor,
    #[serde(rename_all = "camelCase")]
    Monitor { id: String },
    /// The window of a program. On Windows `window` is the HWND.
    #[serde(rename_all = "camelCase")]
    Window { window: u64, process: u32 },
    /// A part of the monitor with this id, in its physical pixels.
    #[serde(rename_all = "camelCase")]
    Region {
        monitor: String,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioRole {
    Game,
    Mic,
    /// Everything the computer plays except the game.
    System,
    /// One chosen program, such as a voice chat.
    App,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioTrackConfig {
    pub role: AudioRole,
    pub enabled: bool,
    /// 1.0 is unchanged. Applied before encoding.
    pub volume: f32,
    /// Microphone id. `None` follows the system's default.
    pub device: Option<String>,
    /// For [`AudioRole::App`]: file name of the program, such as `Discord.exe`.
    pub program: Option<String>,
    /// Microphone only: mix down to one channel.
    pub mono: bool,
}

impl Default for AudioTrackConfig {
    fn default() -> Self {
        Self {
            role: AudioRole::Game,
            enabled: true,
            volume: 1.0,
            device: None,
            program: None,
            mono: false,
        }
    }
}

/// Everything a recorder needs to start. Made from [`crate::Settings`], a profile and the hardware.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureConfig {
    pub target: Target,
    pub codec: Codec,
    /// `None` lets the recorder take the best one that works.
    pub encoder: Option<EncoderKind>,
    /// Longest height. The width follows the shape of the source. 0 keeps the source's size.
    pub height: u32,
    pub fps: u32,
    /// Kilobits per second, as an average. Peaks may be 1.5 times higher.
    pub bitrate: u32,
    /// Seconds between key frames.
    pub key_interval: f32,
    pub cursor: bool,
    pub audio: Vec<AudioTrackConfig>,
    /// Program whose sound is [`AudioRole::Game`].
    pub game_process: Option<u32>,
    pub replay_seconds: u32,
    /// Megabytes the replay may take in memory. Beyond this the oldest part goes to a small file.
    pub memory_limit: u32,
    /// Where that file goes. `None` never touches the disk and keeps less instead.
    pub spill_folder: Option<PathBuf>,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            target: Target::PrimaryMonitor,
            codec: Codec::H264,
            encoder: None,
            height: 1080,
            fps: 60,
            bitrate: 20_000,
            key_interval: 1.0,
            cursor: true,
            audio: vec![
                AudioTrackConfig {
                    role: AudioRole::Game,
                    ..Default::default()
                },
                AudioTrackConfig {
                    role: AudioRole::Mic,
                    ..Default::default()
                },
                AudioTrackConfig {
                    role: AudioRole::System,
                    ..Default::default()
                },
            ],
            game_process: None,
            replay_seconds: 60,
            memory_limit: 512,
            spill_folder: None,
        }
    }
}

/// What a running recorder reports. Reading it costs nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureStats {
    pub encoder: Option<EncoderKind>,
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    /// Frames that reached the encoder during the last second.
    pub fps: f32,
    pub frames: u64,
    /// Frames that were due but could not be captured or encoded in time.
    pub dropped: u64,
    /// Kilobits per second over the last seconds.
    pub bitrate: u32,
    /// Seconds that a save would contain right now.
    pub buffered: f32,
    pub memory_bytes: u64,
    pub disk_bytes: u64,
    /// A full recording is running, for this many seconds.
    pub recording: Option<f32>,
    /// The recording waits. `recording` does not count this time.
    pub paused: bool,
}
