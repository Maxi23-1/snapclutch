//! The replay buffer and the MP4 writer. Pure Rust: whatever captures and encodes hands its packets in, and
//! `docs/ARCHITECTURE.md` says how the pieces fit.

pub use snapclutch_core as core;

mod bits;
mod boxes;
mod clip;
mod config;
mod disk;
mod lane;
mod movie;
mod nal;
mod pool;
mod quiet;
mod replay;
mod ring;
#[cfg(test)]
mod tests;
mod track;
mod writer;

pub use replay::{Replay, Snapshot};
pub use writer::Mp4Writer;

use std::path::PathBuf;

/// Nanoseconds on one clock that all streams of a recorder share.
pub type Time = i64;

#[derive(Clone, Debug, PartialEq)]
pub enum StreamInfo {
    Video {
        codec: snapclutch_core::Codec,
        width: u32,
        height: u32,
        /// Nominal. Real times come from the packets, and gaps are fine.
        fps: u32,
        /// Annex B parameter sets (SPS, PPS, VPS), or the AV1 sequence header OBU. When
        /// empty, they are taken from the first key frame.
        headers: Vec<u8>,
        /// BT.709 limited range unless this is set.
        hdr: bool,
    },
    Audio {
        role: snapclutch_core::AudioRole,
        /// Shown by players as the name of the track.
        name: String,
        rate: u32,
        channels: u16,
        codec: AudioCodec,
        /// AudioSpecificConfig, or the OpusHead payload.
        headers: Vec<u8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    Opus,
}

/// One encoded picture or block of sound. It borrows its data, so an encoder's own buffer can be handed in
/// directly: [`Replay::push`] and [`Mp4Writer::write`] copy it into large blocks that are used again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet<'a> {
    /// Index into the recorder's streams. 0 is always the video.
    pub stream: usize,
    /// When it is shown or heard. For AAC, the encoder's delay is already taken off.
    pub pts: Time,
    pub dts: Time,
    pub duration: Time,
    pub key: bool,
    /// Annex B for H.264 and HEVC, OBUs for AV1, raw AAC frames (no ADTS), or Opus packets.
    pub data: &'a [u8],
}

/// How much a [`Replay`] keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub seconds: f32,
    pub memory_bytes: u64,
    /// Folder for the ring file. `None` never touches the disk and keeps fewer seconds instead.
    pub spill: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub memory_bytes: u64,
    pub disk_bytes: u64,
    /// What a snapshot of everything would contain now.
    pub seconds: f32,
}

/// A finished MP4.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedFile {
    pub path: PathBuf,
    pub duration: f64,
    pub bytes: u64,
}
