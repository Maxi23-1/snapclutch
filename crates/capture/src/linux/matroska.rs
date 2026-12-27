//! Reads the live Matroska stream that gpu-screen-recorder writes into a pipe with FFmpeg's muxer.
//!
//! The stream is read as one flat row of elements. Only the segment and its clusters are entered, and what is
//! in them has names of its own, so their ends do not matter.

use crate::units::add_unit;
use snapclutch_core::Codec;
use snapclutch_replay::Time;
use std::io::{self, Read};

const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TIME_SCALE: u32 = 0x2A_D7B1;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK: u32 = 0xAE;
const CLUSTER: u32 = 0x1F43_B675;
const CLUSTER_TIME: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const REFERENCE: u32 = 0xFB;

/// Nothing that is worth reading is larger. A damaged stream must not eat all memory.
const LARGEST: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    number: u64,
    pub kind: Kind,
    /// As the replay wants them.
    pub headers: Vec<u8>,
    /// The muxer writes all times later by this much.
    delay: Time,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Video {
        codec: Codec,
        width: u32,
        height: u32,
    },
    Aac {
        rate: u32,
        channels: u16,
    },
}

pub enum Found<'a> {
    Tracks(&'a [Track]),
    Block {
        /// Index into the tracks.
        track: usize,
        time: Time,
        key: bool,
        /// H.264 and HEVC still have lengths in front of their units.
        data: &'a mut [u8],
    },
}

pub struct Reader<R> {
    input: R,
    tracks: Vec<Track>,
    /// Nanoseconds in one unit of time.
    scale: i64,
    cluster: i64,
    buffer: Vec<u8>,
}

fn damaged(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

impl<R: Read> Reader<R> {
    pub fn new(input: R) -> Self {
        Self {
            input,
            tracks: Vec::new(),
            scale: 1_000_000,
            cluster: 0,
            buffer: Vec::new(),
        }
    }

    /// Waits for the next thing that matters. An error is also how the stream ends.
    pub fn next(&mut self) -> io::Result<Found<'_>> {
        loop {
            let id = self.id()?;
            let size = self.size()?;
            match id {
                SEGMENT | CLUSTER => {}
                INFO | TRACKS | CLUSTER_TIME | SIMPLE_BLOCK | BLOCK_GROUP => {
                    self.load(size.ok_or_else(|| damaged("an element without a size"))?)?;
                    match id {
                        INFO => {
                            for (id, data) in elements(&self.buffer) {
                                if id == TIME_SCALE {
                                    self.scale = number(data).max(1) as i64;
                                }
                            }
                        }
                        CLUSTER_TIME => self.cluster = number(&self.buffer) as i64,
                        TRACKS => {
                            self.tracks = elements(&self.buffer)
                                .filter(|(id, _)| *id == TRACK)
                                .map(|(_, data)| track(data))
                                .collect::<io::Result<_>>()?;
                            return Ok(Found::Tracks(&self.tracks));
                        }
                        _ => {
                            if let Some(block) = self.block(id)? {
                                return Ok(Found::Block {
                                    track: block.track,
                                    time: block.time,
                                    key: block.key,
                                    data: &mut self.buffer[block.data],
                                });
                            }
                        }
                    }
                }
                _ => {
                    let size = size.ok_or_else(|| damaged("an element without a size"))?;
                    io::copy(&mut (&mut self.input).take(size), &mut io::sink())?;
                }
            }
        }
    }

    fn block(&self, id: u32) -> io::Result<Option<Place>> {
        let (from, until, key) = if id == SIMPLE_BLOCK {
            (0, self.buffer.len(), None)
        } else {
            let start = self.buffer.as_ptr() as usize;
            let Some((_, block)) = elements(&self.buffer).find(|(id, _)| *id == BLOCK) else {
                return Ok(None);
            };
            let from = block.as_ptr() as usize - start;
            let key = !elements(&self.buffer).any(|(id, _)| id == REFERENCE);
            (from, from + block.len(), Some(key))
        };
        let data = &self.buffer[from..until];
        let (wanted, length) = variable(data).ok_or_else(|| damaged("a block without a track"))?;
        let Some(&[high, low, flags]) = data.get(length..length + 3) else {
            return Err(damaged("a block that is too short"));
        };
        if flags & 6 != 0 {
            return Err(damaged("several pictures in one block"));
        }
        let Some(track) = self.tracks.iter().position(|track| track.number == wanted) else {
            return Ok(None);
        };
        let time = self.cluster + i16::from_be_bytes([high, low]) as i64;
        let time = time * self.scale - self.tracks[track].delay;
        let key = key.unwrap_or(flags & 0x80 != 0);
        Ok(Some(Place {
            track,
            time,
            key,
            data: from + length + 3..until,
        }))
    }

    fn byte(&mut self) -> io::Result<u8> {
        let mut byte = [0];
        self.input.read_exact(&mut byte)?;
        Ok(byte[0])
    }

    fn id(&mut self) -> io::Result<u32> {
        let first = self.byte()?;
        let more = first.leading_zeros();
        if more > 3 {
            return Err(damaged("no name of an element"));
        }
        (0..more).try_fold(first as u32, |id, _| Ok(id << 8 | self.byte()? as u32))
    }

    /// `None` when the writer did not know it.
    fn size(&mut self) -> io::Result<Option<u64>> {
        let first = self.byte()?;
        let more = first.leading_zeros();
        if more > 7 {
            return Err(damaged("no size of an element"));
        }
        let start = first as u64 & ((1u64 << (7 - more)) - 1);
        let size = (0..more).try_fold(start, |size, _| {
            io::Result::Ok(size << 8 | self.byte()? as u64)
        })?;
        let unknown = (1u64 << (7 * (more + 1))) - 1;
        Ok((size != unknown).then_some(size))
    }

    fn load(&mut self, size: u64) -> io::Result<()> {
        if size > LARGEST {
            return Err(damaged("an element that is too large"));
        }
        self.buffer.resize(size as usize, 0);
        self.input.read_exact(&mut self.buffer)
    }
}

/// A block and where its data is in the buffer.
struct Place {
    track: usize,
    time: Time,
    key: bool,
    data: std::ops::Range<usize>,
}

/// A number whose length is in its first bits, and that length.
fn variable(data: &[u8]) -> Option<(u64, usize)> {
    let first = *data.first()?;
    let length = first.leading_zeros() as usize + 1;
    if length > 8 {
        return None;
    }
    let rest = data.get(1..length)?;
    let start = first as u64 & ((1u64 << (8 - length)) - 1);
    Some((
        rest.iter().fold(start, |all, b| all << 8 | *b as u64),
        length,
    ))
}

/// The elements in a piece of memory, up to the first one that is damaged.
fn elements(mut data: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    std::iter::from_fn(move || {
        let length = data.first()?.leading_zeros() as usize + 1;
        let id = data.get(..length).filter(|_| length <= 4)?;
        let id = id.iter().fold(0u32, |all, b| all << 8 | *b as u32);
        let (size, more) = variable(data.get(length..)?)?;
        let start = length + more;
        let end = start.checked_add(usize::try_from(size).ok()?)?;
        let found = (id, data.get(start..end)?);
        data = &data[end..];
        Some(found)
    })
}

fn number(data: &[u8]) -> u64 {
    data.iter().fold(0, |all, b| all << 8 | *b as u64)
}

fn decimal(data: &[u8]) -> f64 {
    match data.len() {
        4 => f32::from_bits(number(data) as u32) as f64,
        8 => f64::from_bits(number(data)),
        _ => 0.0,
    }
}

fn track(data: &[u8]) -> io::Result<Track> {
    let (mut index, mut delay) = (0, 0);
    let (mut name, mut private): (&[u8], &[u8]) = (&[], &[]);
    let (mut width, mut height, mut rate, mut channels) = (0, 0, 8000.0, 1);
    for (id, data) in elements(data) {
        match id {
            0xD7 => index = number(data),
            0x86 => name = data,
            0x63A2 => private = data,
            0x56AA => delay = number(data) as Time,
            0xE0 => {
                for (id, data) in elements(data) {
                    match id {
                        0xB0 => width = number(data) as u32,
                        0xBA => height = number(data) as u32,
                        _ => {}
                    }
                }
            }
            0xE1 => {
                for (id, data) in elements(data) {
                    match id {
                        0xB5 => rate = decimal(data),
                        0x9F => channels = number(data) as u16,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let video = |codec| Kind::Video {
        codec,
        width,
        height,
    };
    let (kind, headers) = match name {
        b"V_MPEG4/ISO/AVC" => (video(Codec::H264), avc(private)),
        b"V_MPEGH/ISO/HEVC" => (video(Codec::Hevc), hevc(private)),
        // Without them the replay looks into the first key frame.
        b"V_AV1" => (
            video(Codec::Av1),
            Some(private.get(4..).unwrap_or_default().to_vec()),
        ),
        b"A_AAC" => {
            let rate = rate as u32;
            (Kind::Aac { rate, channels }, Some(private.to_vec()))
        }
        other => {
            let other = String::from_utf8_lossy(other);
            return Err(damaged(&format!("the codec {other} was not asked for")));
        }
    };
    Ok(Track {
        number: index,
        kind,
        headers: headers.ok_or_else(|| damaged("headers of the video that cannot be read"))?,
        delay,
    })
}

/// Takes units with a length of two bytes from the front of `data`.
fn units(data: &mut &[u8], count: usize, out: &mut Vec<u8>) -> Option<()> {
    for _ in 0..count {
        let (length, rest) = data.split_first_chunk::<2>()?;
        let (unit, rest) = rest.split_at_checked(u16::from_be_bytes(*length) as usize)?;
        add_unit(out, unit);
        *data = rest;
    }
    Some(())
}

fn avc(private: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    // Lengths of another size than four bytes are allowed, but nobody writes them.
    (private.get(4)? & 3 == 3).then_some(())?;
    let mut rest = private.get(6..)?;
    units(&mut rest, (private[5] & 0x1F) as usize, &mut out)?;
    let (count, mut rest) = rest.split_first()?;
    units(&mut rest, *count as usize, &mut out)?;
    Some(out)
}

fn hevc(private: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    (private.get(21)? & 3 == 3).then_some(())?;
    let mut rest = private.get(23..)?;
    for _ in 0..*private.get(22)? {
        let (start, more) = rest.split_first_chunk::<3>()?;
        rest = more;
        units(
            &mut rest,
            u16::from_be_bytes([start[1], start[2]]) as usize,
            &mut out,
        )?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five seconds with a picture and two sounds, written by FFmpeg into a pipe with the options that
    /// gpu-screen-recorder gets from us.
    const LIVE: &[u8] = include_bytes!("../../tests/data/live.mkv");

    fn times(track: usize) -> Vec<(Time, bool, usize)> {
        let mut reader = Reader::new(LIVE);
        let mut found = Vec::new();
        while let Ok(next) = reader.next() {
            if let Found::Block {
                track: of,
                time,
                key,
                data,
            } = next
            {
                if of == track {
                    found.push((time, key, data.len()));
                }
            }
        }
        found
    }

    #[test]
    fn finds_the_tracks() {
        let mut reader = Reader::new(LIVE);
        let Ok(Found::Tracks(tracks)) = reader.next() else {
            panic!("no tracks");
        };
        assert_eq!(tracks.len(), 3);
        let video = Kind::Video {
            codec: Codec::H264,
            width: 320,
            height: 180,
        };
        assert_eq!(tracks[0].kind, video);
        // SPS and PPS.
        assert_eq!(tracks[0].headers[..5], [0, 0, 0, 1, 0x67]);
        assert!(tracks[0]
            .headers
            .windows(5)
            .any(|part| part == [0, 0, 0, 1, 0x68]));
        for sound in &tracks[1..] {
            let kind = Kind::Aac {
                rate: 48_000,
                channels: 2,
            };
            assert_eq!(sound.kind, kind);
            assert_eq!(sound.headers[..2], [0x11, 0x90]);
        }
    }

    #[test]
    fn finds_every_picture_and_every_sound() {
        let video = times(0);
        assert_eq!(video.len(), 150);
        assert_eq!(video.iter().filter(|(_, key, _)| *key).count(), 5);
        assert_eq!((video[0].0, video[0].1), (0, true));
        assert_eq!(video[149].0, 4_967_000_000);
        for track in [1, 2] {
            let sound = times(track);
            // Five seconds, and the start that the encoder needs.
            assert_eq!(sound.len(), 235 + 1);
            assert!(
                (-21_400_000..=-20_900_000).contains(&sound[0].0),
                "{}",
                sound[0].0
            );
        }
    }

    #[test]
    fn units_can_be_turned_into_start_codes() {
        let mut reader = Reader::new(LIVE);
        let mut count = 0;
        while let Ok(next) = reader.next() {
            if let Found::Block { track: 0, data, .. } = next {
                assert!(crate::units::start_codes(data));
                count += 1;
            }
        }
        assert_eq!(count, 150);
    }

    #[test]
    fn ends_at_damage_and_at_text() {
        // The program prints a line after its stream.
        let mut data = LIVE.to_vec();
        data.extend(b"/dev/stdout\n");
        let mut reader = Reader::new(&data[..]);
        while reader.next().is_ok() {}
        for cut in [0, 3, 40, 1000, LIVE.len() / 2] {
            let mut reader = Reader::new(&LIVE[..cut]);
            while reader.next().is_ok() {}
        }
        // Any byte can be wrong.
        for at in (0..2000).step_by(3) {
            let mut data = LIVE[..4000].to_vec();
            data[at] ^= 0xFF;
            let mut reader = Reader::new(&data[..]);
            while reader.next().is_ok() {}
        }
    }

    #[test]
    fn reads_a_group_like_a_simple_block() {
        let mut data = vec![0x16, 0x54, 0xAE, 0x6B, 0x8D, 0xAE, 0x8B];
        data.extend([0xD7, 0x81, 5, 0x86, 0x85]);
        data.extend(b"A_AAC");
        data.extend([0xE1, 0x80]);
        data[4] = 0x80 | (data.len() - 5) as u8;
        data[6] = 0x80 | (data.len() - 7) as u8;
        data.extend([0xE7, 0x81, 100]);
        data.extend([0xA0, 0x8A, 0xA1, 0x85, 0x85, 0, 7, 0, 42, 0xFB, 0x81, 1]);
        let mut reader = Reader::new(&data[..]);
        assert!(matches!(reader.next(), Ok(Found::Tracks(_))));
        let Ok(Found::Block {
            track,
            time,
            key,
            data,
        }) = reader.next()
        else {
            panic!("no block");
        };
        assert_eq!((track, time, key), (0, 107_000_000, false));
        assert_eq!(data, [42]);
    }

    #[test]
    fn reads_the_headers_of_hevc() {
        let mut private = vec![0; 23];
        private[21] = 3;
        private[22] = 2;
        private.extend([32, 0, 1, 0, 2, 0x40, 1]);
        private.extend([33, 0, 1, 0, 1, 0x42]);
        let expected = [0, 0, 0, 1, 0x40, 1, 0, 0, 0, 1, 0x42];
        assert_eq!(hevc(&private).unwrap(), expected);
        assert_eq!(hevc(&private[..28]), None);
        assert_eq!(avc(&[1, 100, 0, 13, 0xFF, 0xE1, 0, 9]), None);
    }
}
