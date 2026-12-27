use crate::{lane::Entry, AudioCodec, StreamInfo, Time};

/// Ticks per second of pictures and of the whole movie. All usual frame rates have whole numbers of them.
pub const TICKS: u32 = 90_000;

/// Where in the file some packets of a track lie back to back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chunk {
    pub at: u64,
    pub samples: u32,
}

/// A packet in the units of its track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub dts: i64,
    /// From decoding to showing.
    pub offset: i32,
    pub duration: u32,
    pub size: u32,
    pub key: bool,
}

/// Turns the times of packets into ticks, one after the other.
#[derive(Clone, Copy)]
pub struct Clock {
    pub ticks: u32,
    video: bool,
    /// The time of tick 0.
    origin: Time,
    last: Option<Sample>,
}

impl Clock {
    pub fn tick(&self, time: Time) -> i64 {
        scale(time - self.origin, self.ticks)
    }

    /// The next packet in decoding order.
    pub fn next(&mut self, entry: &Entry) -> Sample {
        let duration = scale(entry.duration, self.ticks).clamp(0, u32::MAX as i64);
        let pts = self.tick(entry.pts);
        let dts = match self.last {
            // Some encoders count decoding times in another way. No picture can be shown before it is decoded.
            None if self.video => self.tick(entry.dts.min(entry.pts)),
            Some(last) if self.video => self.tick(entry.dts.min(entry.pts)).max(last.dts + 1),
            None => pts,
            Some(last) => {
                // Sound is counted in samples. Small steps are rounding, larger ones are real gaps.
                let expected = last.dts + last.duration as i64;
                if (pts - expected).abs() <= self.ticks as i64 / 100 {
                    expected
                } else {
                    pts.max(last.dts + 1)
                }
            }
        };
        let sample = Sample {
            dts,
            offset: if self.video { (pts - dts) as i32 } else { 0 },
            duration: duration as u32,
            size: entry.len,
            key: entry.key,
        };
        self.last = Some(sample);
        sample
    }
}

/// The tables of one track, compact enough for recordings of many hours.
pub struct Track {
    pub clock: Clock,
    /// Tick of the first packet.
    pub first: i64,
    last: Option<Sample>,
    /// The latest moment that is still covered.
    end: i64,
    /// How much longer than its own duration the last picture stays.
    held: i64,
    pub sizes: Vec<u32>,
    /// Durations as (count, ticks). The last packet's is still missing.
    durations: Vec<(u32, u32)>,
    /// Offsets as (count, ticks). Empty when all are 0.
    offsets: Vec<(u32, i32)>,
    /// Numbers of the key frames, from 1.
    pub keys: Vec<u32>,
    pub chunks: Vec<Chunk>,
    pub bytes: u64,
}

impl Track {
    pub fn new(info: &StreamInfo, origin: Time) -> Self {
        let (ticks, video) = match info {
            StreamInfo::Video { .. } => (TICKS, true),
            StreamInfo::Audio {
                codec: AudioCodec::Opus,
                ..
            } => (48_000, false),
            StreamInfo::Audio { rate, .. } => (*rate, false),
        };
        Self {
            clock: Clock {
                ticks,
                video,
                origin,
                last: None,
            },
            first: 0,
            last: None,
            end: 0,
            held: 0,
            sizes: Vec::new(),
            durations: Vec::new(),
            offsets: Vec::new(),
            keys: Vec::new(),
            chunks: Vec::new(),
            bytes: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sizes.is_empty()
    }

    pub fn add(&mut self, entry: &Entry) -> Sample {
        let sample = self.clock.next(entry);
        self.record(sample);
        sample
    }

    /// Adds a packet that the clock has already seen.
    pub fn record(&mut self, sample: Sample) {
        match self.last {
            None => {
                self.first = sample.dts;
                self.end = sample.dts;
            }
            Some(last) => run(&mut self.durations, (sample.dts - last.dts) as u32),
        }
        let end = sample.dts + sample.offset as i64 + sample.duration as i64;
        self.end = self.end.max(end);
        if sample.offset != 0 && self.offsets.is_empty() && !self.sizes.is_empty() {
            self.offsets.push((self.sizes.len() as u32, 0));
        }
        if sample.offset != 0 || !self.offsets.is_empty() {
            run(&mut self.offsets, sample.offset);
        }
        self.sizes.push(sample.size);
        if self.clock.video && sample.key {
            self.keys.push(self.sizes.len() as u32);
        }
        self.bytes += sample.size as u64;
        self.last = Some(sample);
    }

    /// Notes where the last `samples` packets went.
    pub fn chunk(&mut self, at: u64, samples: usize) {
        if samples > 0 {
            self.chunks.push(Chunk {
                at,
                samples: samples as u32,
            });
        }
    }

    /// The last moment that is covered, as a tick.
    pub fn end(&self) -> i64 {
        self.end
    }

    /// Keeps the last picture until `time`, if it would end before.
    pub fn hold_until(&mut self, time: Time) {
        let held = (self.clock.tick(time) - self.end).max(0);
        self.held += held;
        self.end += held;
    }

    /// All durations, with that of the last packet.
    pub fn durations(&self) -> Vec<(u32, u32)> {
        let mut all = self.durations.clone();
        if let Some(last) = self.last {
            run(&mut all, last.duration + self.held as u32);
        }
        all
    }

    /// `None` when every picture is shown as soon as it is decoded.
    pub fn offsets(&self) -> Option<&[(u32, i32)]> {
        (!self.offsets.is_empty()).then_some(&self.offsets)
    }
}

/// Nanoseconds in ticks, to the nearest one.
pub fn scale(time: Time, ticks: u32) -> i64 {
    (time as i128 * ticks as i128 + 500_000_000).div_euclid(1_000_000_000) as i64
}

fn run<T: PartialEq>(runs: &mut Vec<(u32, T)>, value: T) {
    match runs.last_mut() {
        Some((count, last)) if *last == value => *count += 1,
        _ => runs.push((1, value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapclutch_core::{AudioRole, Codec};

    const MS: Time = 1_000_000;

    fn entry(pts: Time, dts: Time, duration: Time) -> Entry {
        Entry {
            pts,
            dts,
            duration,
            len: 10,
            stream: 0,
            key: pts == dts,
        }
    }

    fn video(origin: Time) -> Track {
        let info = StreamInfo::Video {
            codec: Codec::H264,
            width: 64,
            height: 64,
            fps: 60,
            headers: vec![],
            hdr: false,
        };
        Track::new(&info, origin)
    }

    fn audio(origin: Time) -> Track {
        let info = StreamInfo::Audio {
            role: AudioRole::Game,
            name: "Game".into(),
            rate: 48_000,
            channels: 2,
            codec: AudioCodec::Aac,
            headers: vec![],
        };
        Track::new(&info, origin)
    }

    #[test]
    fn rounding_does_not_add_up() {
        // 144 pictures per second, whose length is not a whole number of nanoseconds
        let origin = 987_654_321_987;
        let mut track = video(origin);
        for i in 0..144_000 {
            let at = origin + i * 1_000_000_000 / 144;
            assert_eq!(track.add(&entry(at, at, 6_944_444)).dts, i * 625);
        }
        assert_eq!(track.durations(), [(144_000, 625)]);
        assert!(track.offsets().is_none());
    }

    #[test]
    fn keeps_variable_rates_and_b_frames() {
        let mut track = video(0);
        for (pts, dts) in [(20, 0), (60, 10), (40, 35), (100, 60)] {
            track.add(&entry(pts * MS, dts * MS, 20 * MS));
        }
        assert_eq!(
            track.offsets().unwrap(),
            [(1, 1800), (1, 4500), (1, 450), (1, 3600)]
        );
        assert_eq!(track.durations(), [(1, 900), (2, 2250), (1, 1800)]);
        assert_eq!(track.end(), 120 * 90);
    }

    #[test]
    fn repairs_decoding_times() {
        let mut track = video(0);
        // Later than shown, and twice the same.
        for (pts, dts) in [(0, 5), (10, 10), (20, 10), (30, 30)] {
            track.add(&entry(pts * MS, dts * MS, 10 * MS));
        }
        assert_eq!(track.durations(), [(1, 900), (1, 1), (1, 1799), (1, 900)]);
    }

    #[test]
    fn sound_hides_jitter_but_not_gaps() {
        let mut track = audio(0);
        let frame = 1024 * 1_000_000_000 / 48_000;
        track.add(&entry(0, 0, frame));
        track.add(&entry(frame + 2 * MS, 0, frame));
        track.add(&entry(2 * frame - 3 * MS, 0, frame));
        track.add(&entry(3 * frame + 100 * MS, 0, frame));
        assert_eq!(track.durations(), [(2, 1024), (1, 1024 + 4800), (1, 1024)]);
    }
}
