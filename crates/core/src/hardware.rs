use crate::{Codec, EncoderKind};
use serde::{Deserialize, Serialize};

/// What this computer can do. Found once and kept until the graphics driver changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hardware {
    pub cpu: String,
    pub cores: u32,
    pub threads: u32,
    /// Megabytes.
    pub memory: u32,
    pub gpus: Vec<Gpu>,
    pub monitors: Vec<Monitor>,
    pub encoders: Vec<EncoderInfo>,
    /// Free gigabytes where clips are saved.
    pub free_disk: u32,
    pub on_battery: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Gpu {
    pub name: String,
    pub vendor: String,
    /// Megabytes of its own.
    pub memory: u32,
    pub integrated: bool,
    pub driver: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh: f32,
    pub primary: bool,
    pub hdr: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderInfo {
    pub kind: EncoderKind,
    pub codec: Codec,
    /// Name of the graphics card it belongs to.
    pub gpu: String,
    /// It encoded a test picture on this computer. Listed is not the same as working.
    pub tested: bool,
    /// Frames per second it managed at 1080p in the test, if it was measured.
    pub speed: Option<f32>,
}
