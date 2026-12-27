//! Where all packets go, the same on every system: the replay, a running recording and the numbers.

use crate::{CaptureError, CaptureEvent, OnEvent, Saved};
use snapclutch_core::{CaptureConfig, CaptureStats, EncoderKind};
use snapclutch_replay::{Limits, Mp4Writer, Packet, Replay, SavedFile, StreamInfo, Time};
use std::{
    io::ErrorKind,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Mutex, RwLock,
    },
};

/// Kilobits per second are averaged over this many seconds.
const BITRATE_SECONDS: usize = 4;

pub(crate) struct Sink {
    limits: Limits,
    running: RwLock<Option<Running>>,
    recording: Mutex<Option<Recording>>,
    /// Checked for every packet, so that the lock above is only taken while something records.
    is_recording: AtomicBool,
    /// The next picture has to be one that a file can start with.
    want_key: AtomicBool,
    dropped: AtomicU64,
    video: Mutex<Video>,
    on_event: OnEvent,
}

struct Running {
    replay: Arc<Replay>,
    streams: Vec<StreamInfo>,
    encoder: EncoderKind,
}

struct Recording {
    writer: Mp4Writer,
    size: (u32, u32),
    since: Option<Time>,
    until: Time,
    failed: bool,
}

/// Counts of the current second, and what the last ones came to.
#[derive(Default)]
struct Video {
    second: Time,
    frames: u64,
    frames_now: u32,
    bytes_now: u64,
    fps: f32,
    bytes: [u64; BITRATE_SECONDS],
    seconds: usize,
}

impl Video {
    fn count(&mut self, time: Time, bytes: usize) {
        const SECOND: Time = 1_000_000_000;
        if self.second == 0 {
            self.second = time;
        }
        while time - self.second >= SECOND {
            // After a long pause only the last seconds matter.
            self.second = (self.second + SECOND).max(time - SECOND * BITRATE_SECONDS as Time);
            self.fps = std::mem::take(&mut self.frames_now) as f32;
            self.bytes[self.seconds % BITRATE_SECONDS] = std::mem::take(&mut self.bytes_now);
            self.seconds += 1;
        }
        self.frames += 1;
        self.frames_now += 1;
        self.bytes_now += bytes as u64;
    }

    fn bitrate(&self) -> u32 {
        let known = self.seconds.clamp(1, BITRATE_SECONDS) as u64;
        (self.bytes.iter().sum::<u64>() * 8 / 1000 / known) as u32
    }
}

fn size(streams: &[StreamInfo]) -> (u32, u32) {
    match streams.first() {
        Some(StreamInfo::Video { width, height, .. }) => (*width, *height),
        _ => (0, 0),
    }
}

fn saved(file: SavedFile, (width, height): (u32, u32)) -> Saved {
    Saved {
        path: file.path,
        duration: file.duration,
        width,
        height,
        bytes: file.bytes,
    }
}

fn failed(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Other(error.to_string())
}

impl Sink {
    pub fn new(config: &CaptureConfig, on_event: OnEvent) -> Self {
        Self {
            limits: Limits {
                seconds: config.replay_seconds as f32,
                memory_bytes: config.memory_limit as u64 * 1024 * 1024,
                spill: config.spill_folder.clone(),
            },
            running: RwLock::new(None),
            recording: Mutex::new(None),
            is_recording: AtomicBool::new(false),
            want_key: AtomicBool::new(true),
            dropped: AtomicU64::new(0),
            video: Mutex::default(),
            on_event,
        }
    }

    /// From now on packets are kept. Calling it again starts over with an empty replay, unless nothing changed.
    pub fn begin(&self, encoder: EncoderKind, streams: Vec<StreamInfo>) {
        let mut running = self.running.write().unwrap();
        self.want_key.store(true, Relaxed);
        match &mut *running {
            Some(running) if running.streams == streams => running.encoder = encoder,
            running => {
                *running = Some(Running {
                    replay: Arc::new(Replay::new(streams.clone(), self.limits.clone())),
                    streams,
                    encoder,
                })
            }
        }
    }

    /// The same for a video that comes back with another size or encoder. The sound goes on as it is.
    pub fn begin_video(&self, encoder: EncoderKind, video: StreamInfo) {
        let sound = match &*self.running.read().unwrap() {
            Some(running) => running.streams[1..].to_vec(),
            None => return,
        };
        self.begin(encoder, std::iter::once(video).chain(sound).collect());
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording.load(Relaxed)
    }

    /// True once for every time that somebody needs a key frame.
    pub fn take_key_wish(&self) -> bool {
        self.want_key.swap(false, Relaxed)
    }

    pub fn push(&self, packet: Packet) {
        {
            let running = self.running.read().unwrap();
            let Some(running) = &*running else { return };
            running.replay.push(packet);
        }
        if packet.stream == 0 {
            self.video
                .lock()
                .unwrap()
                .count(packet.pts, packet.data.len());
        }
        if self.is_recording() {
            self.record(&packet);
        }
    }

    fn record(&self, packet: &Packet) {
        let mut recording = self.recording.lock().unwrap();
        let Some(recording) = &mut *recording else {
            return;
        };
        if recording.failed {
            return;
        }
        if packet.stream == 0 && packet.key {
            recording.since.get_or_insert(packet.pts);
        }
        recording.until = recording.until.max(packet.pts);
        match recording.writer.write(packet) {
            Ok(()) => {}
            // The disk is too slow and this packet is left out. Pictures need a new start after that.
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if packet.stream == 0 {
                    self.dropped();
                    self.want_key.store(true, Relaxed);
                }
            }
            Err(error) => {
                recording.failed = true;
                self.is_recording.store(false, Relaxed);
                self.warn(format!("The recording stopped: {error}"));
            }
        }
    }

    pub fn dropped(&self) {
        self.dropped.fetch_add(1, Relaxed);
    }

    pub fn warn(&self, text: String) {
        (self.on_event)(CaptureEvent::Warning(text));
    }

    pub fn stopped(&self, error: CaptureError) {
        (self.on_event)(CaptureEvent::Stopped(error));
    }

    pub fn save_replay(&self, seconds: Option<f32>, path: &Path) -> Result<Saved, CaptureError> {
        let (replay, size) = match &*self.running.read().unwrap() {
            Some(running) => (running.replay.clone(), size(&running.streams)),
            None => return Err(failed("nothing is recorded yet")),
        };
        let file = replay.snapshot(seconds).save(path).map_err(failed)?;
        Ok(saved(file, size))
    }

    pub fn start_recording(&self, path: &Path) -> Result<(), CaptureError> {
        let mut recording = self.recording.lock().unwrap();
        if recording.is_some() {
            return Err(failed("already recording"));
        }
        let running = self.running.read().unwrap();
        let Some(running) = &*running else {
            return Err(failed("nothing is recorded yet"));
        };
        *recording = Some(Recording {
            writer: Mp4Writer::create(path, &running.streams).map_err(failed)?,
            size: size(&running.streams),
            since: None,
            until: 0,
            failed: false,
        });
        self.want_key.store(true, Relaxed);
        self.is_recording.store(true, Relaxed);
        Ok(())
    }

    pub fn stop_recording(&self) -> Result<Saved, CaptureError> {
        self.is_recording.store(false, Relaxed);
        let recording = self.recording.lock().unwrap().take();
        let recording = recording.ok_or_else(|| failed("nothing is being recorded"))?;
        // Even after an error, what was written before it is worth keeping.
        let file = recording.writer.finish().map_err(failed)?;
        Ok(saved(file, recording.size))
    }

    pub fn stats(&self) -> CaptureStats {
        let mut stats = CaptureStats {
            dropped: self.dropped.load(Relaxed),
            recording: self.recording.lock().unwrap().as_ref().map(|recording| {
                let since = recording.since.unwrap_or(recording.until);
                (recording.until - since) as f32 / 1e9
            }),
            ..CaptureStats::default()
        };
        if let Some(running) = &*self.running.read().unwrap() {
            let usage = running.replay.usage();
            stats.encoder = Some(running.encoder);
            if let Some(StreamInfo::Video { codec, .. }) = running.streams.first() {
                stats.codec = *codec;
            }
            (stats.width, stats.height) = size(&running.streams);
            stats.buffered = usage.seconds;
            stats.memory_bytes = usage.memory_bytes;
            stats.disk_bytes = usage.disk_bytes;
        }
        let video = self.video.lock().unwrap();
        stats.fps = video.fps;
        stats.frames = video.frames;
        stats.bitrate = video.bitrate();
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_frames_and_bits_per_second() {
        let mut video = Video::default();
        for index in 0..600i64 {
            video.count(1 + index * 1_000_000_000 / 60, 10_000);
        }
        assert_eq!(video.frames, 600);
        assert!((59.0..=61.0).contains(&video.fps), "{}", video.fps);
        assert!(
            (4700..=4900).contains(&video.bitrate()),
            "{}",
            video.bitrate()
        );
        // A minute of a still picture.
        video.count(70_000_000_000, 100);
        assert!(video.bitrate() < 100, "{}", video.bitrate());
    }
}
