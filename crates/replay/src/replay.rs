use crate::{Limits, Packet, SavedFile, StreamInfo, Usage};
use std::{io, path::Path};

/// The last seconds of a recording. Share it between threads with an `Arc`.
pub struct Replay {}

impl Replay {
    /// Never fails: without a usable disk it keeps what fits in memory.
    pub fn new(streams: Vec<StreamInfo>, limits: Limits) -> Self {
        let _ = (streams, limits);
        Self {}
    }

    /// Copies the packet. Callable from several threads, but each stream in decoding order.
    pub fn push(&self, packet: Packet) {
        let _ = packet;
    }

    /// The last `seconds`, or everything. It starts on a key frame, so it is usually a little longer.
    pub fn snapshot(&self, seconds: Option<f32>) -> Snapshot {
        let _ = seconds;
        Snapshot {}
    }

    pub fn usage(&self) -> Usage {
        Usage::default()
    }
}

/// A part of a [`Replay`] that stays as it is while the replay goes on.
pub struct Snapshot {}

impl Snapshot {
    /// Writes an MP4. Blocks until it is complete.
    pub fn save(&self, path: &Path) -> io::Result<SavedFile> {
        let _ = path;
        Err(io::Error::other("not built yet"))
    }
}
