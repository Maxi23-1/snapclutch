//! `ftyp`, `moov` and `moof`.

use crate::{
    boxes::{version_for, Boxes},
    config,
    nal::Headers,
    track::{scale, Sample, Track, TICKS},
    AudioCodec, StreamInfo, Time,
};
use snapclutch_core::Codec;
use std::time::{SystemTime, UNIX_EPOCH};

/// Sample flags of fragments: whether others are needed to decode it.
const KEY: u32 = 0x0200_0000;
const NOT_KEY: u32 = 0x0101_0000;

/// Everything about a file but its packets.
pub struct Movie<'a> {
    pub streams: &'a [StreamInfo],
    pub headers: &'a Headers,
    /// One for each stream. Tracks without packets are left out of finished files.
    pub tracks: &'a [Track],
    /// What is shown and heard, on the recorder's clock.
    pub start: Time,
    pub end: Time,
    /// Seconds since 1970.
    pub created: u64,
}

pub fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |t| t.as_secs())
}

pub fn file_type(codec: Codec, out: &mut Boxes) {
    out.nest(b"ftyp", |b| {
        b.bytes(b"isom\0\0\x02\0isomiso2iso6mp41");
        b.bytes(match codec {
            Codec::H264 => b"avc1",
            Codec::Hevc => b"hvc1",
            Codec::Av1 => b"av01",
        });
    });
}

/// Which part of a track is played, in ticks.
struct Edit {
    /// Nothing for so long, in ticks of the movie.
    pause: u64,
    /// Then from here on, in ticks of the track, counted from its first packet.
    from: u64,
    /// For so long, in ticks of the movie.
    length: u64,
}

impl Movie<'_> {
    fn ticks(&self) -> u64 {
        scale((self.end - self.start).max(0), TICKS) as u64
    }

    fn edit(&self, track: &Track) -> Edit {
        let lead = track.clock.tick(self.start) - track.first;
        let to_movie = |ticks: i64| {
            let rate = track.clock.ticks as u128;
            ((ticks.max(0) as u128 * TICKS as u128 + rate / 2) / rate) as u64
        };
        let pause = to_movie(-lead);
        let end = track.end().min(track.clock.tick(self.end));
        Edit {
            pause,
            from: lead.max(0) as u64,
            length: to_movie(end - track.first.max(track.clock.tick(self.start))),
        }
    }

    /// The finished index. `base` is added to the position of every chunk.
    pub fn index(&self, base: u64, out: &mut Boxes) {
        self.write(Some(base), out);
    }

    /// The index in front of fragments: descriptions without packets.
    pub fn fragmented(&self, out: &mut Boxes) {
        self.write(None, out);
    }

    fn write(&self, base: Option<u64>, out: &mut Boxes) {
        // MP4 counts from 1904.
        let created = self.created + 2_082_844_800;
        let whole = if base.is_some() { self.ticks() } else { 0 };
        out.nest(b"moov", |b| {
            let version = version_for(&[created, whole]);
            b.full(b"mvhd", version, 0, |b| {
                b.sized(version, created);
                b.sized(version, created);
                b.u32(TICKS);
                b.sized(version, whole);
                b.u32(0x10000);
                b.u16(0x100);
                b.zeros(10);
                matrix(b);
                b.zeros(24);
                b.u32(self.streams.len() as u32 + 1);
            });
            let mut heard = false;
            for (i, (info, track)) in self.streams.iter().zip(self.tracks).enumerate() {
                if base.is_some() && track.is_empty() {
                    continue;
                }
                let sound = matches!(info, StreamInfo::Audio { .. });
                let enabled = !sound || !heard;
                heard |= sound;
                self.track(i as u32 + 1, info, track, enabled, created, base, b);
            }
            if base.is_none() {
                b.nest(b"mvex", |b| {
                    for i in 0..self.streams.len() as u32 {
                        b.full(b"trex", 0, 0, |b| {
                            b.u32(i + 1);
                            b.u32(1);
                            b.zeros(8);
                            b.u32(if i == 0 { NOT_KEY } else { KEY });
                        });
                    }
                });
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn track(
        &self,
        id: u32,
        info: &StreamInfo,
        track: &Track,
        enabled: bool,
        created: u64,
        base: Option<u64>,
        out: &mut Boxes,
    ) {
        let edit = self.edit(track);
        let durations = track.durations();
        let media: u64 = durations.iter().map(|&(n, d)| n as u64 * d as u64).sum();
        let finished = base.is_some();
        let shown = if finished {
            edit.pause + edit.length
        } else {
            0
        };
        out.nest(b"trak", |b| {
            let version = version_for(&[created, shown]);
            // Players that mix all enabled tracks would play the same sound twice, so only one is on.
            b.full(b"tkhd", version, 2 | enabled as u32, |b| {
                b.sized(version, created);
                b.sized(version, created);
                b.u32(id);
                b.u32(0);
                b.sized(version, shown);
                b.zeros(8);
                b.u16(0);
                match info {
                    StreamInfo::Video { width, height, .. } => {
                        b.u16(0);
                        b.zeros(4);
                        matrix(b);
                        b.u32(width << 16);
                        b.u32(height << 16);
                    }
                    StreamInfo::Audio { .. } => {
                        // Tracks of one group are alternatives to each other.
                        b.u16(1);
                        b.u16(0x100);
                        b.zeros(2);
                        matrix(b);
                        b.zeros(8);
                    }
                }
            });
            let cut = track.clock.tick(self.end) < track.end();
            if edit.pause > 0 || edit.from > 0 || (finished && cut) {
                edits(&edit, finished, b);
            }
            b.nest(b"mdia", |b| {
                let media = if finished { media } else { 0 };
                let version = version_for(&[created, media]);
                b.full(b"mdhd", version, 0, |b| {
                    b.sized(version, created);
                    b.sized(version, created);
                    b.u32(track.clock.ticks);
                    b.sized(version, media);
                    // No language
                    b.u16(0x55c4);
                    b.u16(0);
                });
                let (kind, name) = match info {
                    StreamInfo::Video { .. } => (b"vide", "Video"),
                    StreamInfo::Audio { name, .. } => (b"soun", &name[..]),
                };
                b.full(b"hdlr", 0, 0, |b| {
                    b.u32(0);
                    b.bytes(kind);
                    b.zeros(12);
                    b.bytes(name.as_bytes());
                    b.u8(0);
                });
                b.nest(b"minf", |b| {
                    match info {
                        StreamInfo::Video { .. } => b.full(b"vmhd", 0, 1, |b| b.zeros(8)),
                        StreamInfo::Audio { .. } => b.full(b"smhd", 0, 0, |b| b.zeros(4)),
                    }
                    b.nest(b"dinf", |b| {
                        b.full(b"dref", 0, 0, |b| {
                            b.u32(1);
                            b.full(b"url ", 0, 1, |_| {});
                        });
                    });
                    b.nest(b"stbl", |b| {
                        let seconds = media as f64 / track.clock.ticks as f64;
                        let bitrate = if seconds > 0.0 {
                            (track.bytes as f64 * 8.0 / seconds) as u32
                        } else {
                            0
                        };
                        b.full(b"stsd", 0, 0, |b| {
                            b.u32(1);
                            describe(info, self.headers, bitrate, b);
                        });
                        tables(track, &durations, base, b);
                    });
                });
            });
            if let StreamInfo::Audio { name, .. } = info {
                b.nest(b"udta", |b| b.nest(b"name", |b| b.bytes(name.as_bytes())));
            }
        });
    }
}

fn matrix(b: &mut Boxes) {
    for value in [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000] {
        b.u32(value);
    }
}

fn edits(edit: &Edit, finished: bool, out: &mut Boxes) {
    // Length 0 in a file of fragments means everything that follows.
    let length = if finished { edit.length } else { 0 };
    let version = version_for(&[edit.pause, length, edit.from * 2]);
    out.nest(b"edts", |b| {
        b.full(b"elst", version, 0, |b| {
            b.u32(1 + (edit.pause > 0) as u32);
            let mut entry = |length: u64, from: u64| {
                b.sized(version, length);
                b.sized(version, from);
                b.u32(0x10000);
            };
            if edit.pause > 0 {
                // -1 stands for nothing.
                entry(edit.pause, u64::MAX);
            }
            entry(length, edit.from);
        });
    });
}

fn describe(info: &StreamInfo, headers: &Headers, bitrate: u32, out: &mut Boxes) {
    match info {
        StreamInfo::Video {
            codec,
            width,
            height,
            hdr,
            ..
        } => {
            let kind = match codec {
                Codec::H264 => b"avc1",
                // Parameter sets are only in the description, which Apple's players insist on.
                Codec::Hevc => b"hvc1",
                Codec::Av1 => b"av01",
            };
            out.nest(kind, |b| {
                b.zeros(6);
                b.u16(1);
                b.zeros(16);
                b.u16(*width as u16);
                b.u16(*height as u16);
                b.u32(72 << 16);
                b.u32(72 << 16);
                b.u32(0);
                b.u16(1);
                b.zeros(32);
                b.u16(24);
                b.u16(0xffff);
                if let Some(config) = config::video(headers) {
                    b.bytes(&config.0);
                }
                b.nest(b"colr", |b| {
                    b.bytes(b"nclx");
                    let [primaries, transfer, matrix] = if *hdr { [9, 16, 9] } else { [1, 1, 1] };
                    b.u16(primaries);
                    b.u16(transfer);
                    b.u16(matrix);
                    b.u8(0);
                });
                b.nest(b"pasp", |b| {
                    b.u32(1);
                    b.u32(1);
                });
                if bitrate > 0 {
                    b.nest(b"btrt", |b| {
                        b.u32(0);
                        b.u32(bitrate);
                        b.u32(bitrate);
                    });
                }
            });
        }
        StreamInfo::Audio {
            rate,
            channels,
            codec,
            headers,
            ..
        } => {
            let (kind, rate) = match codec {
                AudioCodec::Aac => (b"mp4a", *rate),
                AudioCodec::Opus => (b"Opus", 48_000),
            };
            out.nest(kind, |b| {
                b.zeros(6);
                b.u16(1);
                b.zeros(8);
                b.u16(*channels);
                b.u16(16);
                b.zeros(4);
                // Higher rates do not fit, and decoders take them from the codec's own header.
                b.u32(if rate < 0x10000 { rate << 16 } else { 0 });
                match codec {
                    AudioCodec::Aac => config::aac(headers, bitrate, b),
                    AudioCodec::Opus => config::opus(headers, *channels, rate, b),
                }
            });
        }
    }
}

/// `base` is `None` in front of fragments, where the tables are empty.
fn tables(track: &Track, durations: &[(u32, u32)], base: Option<u64>, out: &mut Boxes) {
    let Some(base) = base else {
        for kind in [b"stts", b"stsc", b"stco"] {
            out.full(kind, 0, 0, |b| b.u32(0));
        }
        out.full(b"stsz", 0, 0, |b| b.zeros(8));
        return;
    };
    out.full(b"stts", 0, 0, |b| {
        b.u32(durations.len() as u32);
        for &(count, duration) in durations {
            b.u32(count);
            b.u32(duration);
        }
    });
    if let Some(offsets) = track.offsets() {
        // Only version 1 may be negative, and older players know only version 0.
        let version = offsets.iter().any(|&(_, o)| o < 0) as u8;
        out.full(b"ctts", version, 0, |b| {
            b.u32(offsets.len() as u32);
            for &(count, offset) in offsets {
                b.u32(count);
                b.u32(offset as u32);
            }
        });
    }
    // Without this table, every packet can be decoded alone.
    if !track.keys.is_empty() && track.keys.len() < track.sizes.len() {
        out.full(b"stss", 0, 0, |b| {
            b.u32(track.keys.len() as u32);
            track.keys.iter().for_each(|&key| b.u32(key));
        });
    }
    out.full(b"stsc", 0, 0, |b| {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for (i, chunk) in track.chunks.iter().enumerate() {
            if runs.last().is_none_or(|r| r.1 != chunk.samples) {
                runs.push((i as u32 + 1, chunk.samples));
            }
        }
        b.u32(runs.len() as u32);
        for (first, samples) in runs {
            b.u32(first);
            b.u32(samples);
            b.u32(1);
        }
    });
    out.full(b"stsz", 0, 0, |b| {
        b.u32(0);
        b.u32(track.sizes.len() as u32);
        track.sizes.iter().for_each(|&size| b.u32(size));
    });
    let wide = track
        .chunks
        .last()
        .is_some_and(|c| c.at + base > u32::MAX as u64);
    out.full(if wide { b"co64" } else { b"stco" }, 0, 0, |b| {
        b.u32(track.chunks.len() as u32);
        for chunk in &track.chunks {
            b.sized(wide as u8, chunk.at + base);
        }
    });
}

/// One piece of a file that is still being recorded. `tracks` holds the packets of each stream, whose data
/// follows in the same order. `next` is the tick at which the picture behind them is decoded.
pub fn fragment(number: u32, tracks: &[Vec<Sample>], next: Option<i64>, out: &mut Boxes) {
    let start = out.0.len();
    // Positions count from the start of `moof`, whose size is only known at the end.
    let mut positions = Vec::new();
    let mut data = 8u32;
    out.nest(b"moof", |b| {
        b.full(b"mfhd", 0, 0, |b| b.u32(number));
        for (i, samples) in tracks.iter().enumerate() {
            let Some(first) = samples.first() else {
                continue;
            };
            b.nest(b"traf", |b| {
                b.full(b"tfhd", 0, 0x2_0000, |b| b.u32(i as u32 + 1));
                b.full(b"tfdt", 1, 0, |b| b.u64(first.dts as u64));
                let video = i == 0;
                let flags = if video { 0xf01 } else { 0x301 };
                b.full(b"trun", 1, flags, |b| {
                    b.u32(samples.len() as u32);
                    positions.push((b.0.len(), data));
                    b.u32(0);
                    for (i, sample) in samples.iter().enumerate() {
                        let next = samples.get(i + 1).map(|s| s.dts).or(next.filter(|_| video));
                        let duration = next.map(|next| (next - sample.dts).max(1) as u32);
                        b.u32(duration.unwrap_or(sample.duration));
                        b.u32(sample.size);
                        if video {
                            b.u32(if sample.key { KEY } else { NOT_KEY });
                            b.u32(sample.offset as u32);
                        }
                        data += sample.size;
                    }
                });
            });
        }
    });
    let size = (out.0.len() - start) as u32;
    for (at, position) in positions {
        out.0[at..at + 4].copy_from_slice(&(position + size).to_be_bytes());
    }
}
