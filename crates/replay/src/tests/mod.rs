mod buffer;
mod files;
mod programs;
mod reader;

use crate::{core::AudioRole, core::Codec, AudioCodec, Packet, StreamInfo, Time};
use std::path::PathBuf;

pub const MS: Time = 1_000_000;
pub const SECOND: Time = 1_000 * MS;
/// Clocks of recorders do not start at 0.
pub const START: Time = 123_456 * SECOND + 789;

/// A packet that owns its data.
#[derive(Clone)]
pub struct Owned {
    pub stream: usize,
    pub pts: Time,
    pub dts: Time,
    pub duration: Time,
    pub key: bool,
    pub data: Vec<u8>,
}

impl Owned {
    pub fn packet(&self) -> Packet<'_> {
        Packet {
            stream: self.stream,
            pts: self.pts,
            dts: self.dts,
            duration: self.duration,
            key: self.key,
            data: &self.data,
        }
    }
}

/// A folder of its own for a test, deleted afterwards.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("snapclutch-replay-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn files(&self) -> Vec<String> {
        let files = std::fs::read_dir(&self.0).unwrap();
        files
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The streams that `tests/data/make.py` made.
pub fn stream(name: &str) -> Vec<Owned> {
    let bytes: &[u8] = match name {
        "h264" => include_bytes!("../../tests/data/h264.stream"),
        "hevc" => include_bytes!("../../tests/data/hevc.stream"),
        "av1" => include_bytes!("../../tests/data/av1.stream"),
        "aac" => include_bytes!("../../tests/data/aac.stream"),
        "opus" => include_bytes!("../../tests/data/opus.stream"),
        _ => panic!("no stream {name}"),
    };
    let duration = match name {
        "aac" => 1024 * SECOND / 48_000,
        "opus" => 20 * MS,
        _ => SECOND / 30,
    };
    let mut at = 0;
    let mut packets = Vec::new();
    while at < bytes.len() {
        let int = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let len = int(at) as usize;
        let time = |ticks: i32| START + ticks as Time * SECOND / 90_000;
        packets.push(Owned {
            stream: 0,
            pts: time(int(at + 4)),
            dts: time(int(at + 8)),
            duration,
            key: bytes[at + 12] == 1,
            data: bytes[at + 13..at + 13 + len].to_vec(),
        });
        at += 13 + len;
    }
    packets
}

pub fn video_info(codec: Codec, headers: &[u8]) -> StreamInfo {
    StreamInfo::Video {
        codec,
        width: 64,
        height: 64,
        fps: 30,
        headers: headers.to_vec(),
        hdr: false,
    }
}

pub fn audio_info(name: &str, codec: AudioCodec) -> StreamInfo {
    StreamInfo::Audio {
        role: AudioRole::Game,
        name: name.into(),
        rate: 48_000,
        channels: 1,
        codec,
        headers: match codec {
            AudioCodec::Aac => vec![0x11, 0x88],
            AudioCodec::Opus => stream("opus")[0].data.clone(),
        },
    }
}

/// `count` seconds of a real video with two real sounds that begin a little earlier, sorted by time.
pub fn recording(codec: Codec, count: usize) -> (Vec<StreamInfo>, Vec<Owned>) {
    let name = match codec {
        Codec::H264 => "h264",
        Codec::Hevc => "hevc",
        Codec::Av1 => "av1",
    };
    let video = stream(name);
    let streams = vec![
        video_info(codec, &video[0].data),
        audio_info("Game", AudioCodec::Aac),
        audio_info("Mikrofon ü", AudioCodec::Opus),
    ];
    let mut packets = Vec::new();
    for second in 0..count {
        let mut add = |stream: usize, from: Vec<Owned>, length: Time, shift: Time| {
            packets.extend(from.into_iter().map(|mut p| {
                p.stream = stream;
                p.pts += second as Time * length + shift;
                p.dts += second as Time * length + shift;
                p
            }));
        };
        add(0, video.clone(), SECOND, 0);
        let sound = stream("aac");
        let length = sound.len() as Time * 1024 * SECOND / 48_000;
        add(1, sound, length, -100 * MS);
        let sound = stream("opus")[1..].to_vec();
        let length = sound.len() as Time * 20 * MS;
        add(2, sound, length, -200 * MS);
    }
    packets.sort_by_key(|p| p.dts);
    (streams, packets)
}

/// The headers of the H.264 stream.
pub fn headers() -> Vec<u8> {
    stream("h264")[0].data.clone()
}

/// A made-up H.264 picture of about `size` bytes whose content depends on `number`.
pub fn picture(number: u64, size: usize, key: bool) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 1, if key { 0x65 } else { 0x41 }];
    let mut x = number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    while data.len() < size {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        // No zeros, so that there is no start code by chance.
        data.extend((x | 0x0101_0101_0101_0101).to_le_bytes());
    }
    data
}

/// What the file holds of [`picture`].
pub fn packed(picture: &[u8]) -> Vec<u8> {
    [&(picture.len() as u32 - 4).to_be_bytes()[..], &picture[4..]].concat()
}
