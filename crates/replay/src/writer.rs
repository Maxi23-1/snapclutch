use crate::{Packet, SavedFile, StreamInfo};
use std::{io, path::Path};

/// Writes a long recording. The file can be played at any moment, even after a crash.
pub struct Mp4Writer {}

impl Mp4Writer {
    pub fn create(path: &Path, streams: &[StreamInfo]) -> io::Result<Self> {
        let _ = (path, streams);
        Err(io::Error::other("not built yet"))
    }

    /// Copies the packet and returns. A thread does the writing. Video before the first key frame is left out.
    pub fn write(&mut self, packet: &Packet) -> io::Result<()> {
        let _ = packet;
        Ok(())
    }

    pub fn finish(self) -> io::Result<SavedFile> {
        Err(io::Error::other("not built yet"))
    }
}
