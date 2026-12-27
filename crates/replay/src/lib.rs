//! The replay buffer and the MP4 writer. Pure Rust: whatever captures and encodes hands its packets in, and
//! `docs/ARCHITECTURE.md` says how the pieces fit.

pub use snapclutch_core as core;

use std::sync::Arc;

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
        /// Annex B parameter sets (SPS, PPS, VPS), or the AV1 sequence header OBU.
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

/// One encoded picture or block of sound. Cheap to clone.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// Index into the recorder's streams. 0 is always the video.
    pub stream: usize,
    pub pts: Time,
    pub dts: Time,
    pub duration: Time,
    pub key: bool,
    /// Annex B for H.264 and HEVC, OBUs for AV1, raw AAC frames (no ADTS), or Opus packets.
    pub data: Arc<[u8]>,
}
