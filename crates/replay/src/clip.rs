//! Writes a snapshot as a finished MP4 with the index in front.

use crate::{
    boxes::Boxes,
    lane::{Entry, Reader, Span},
    movie::{self, Movie},
    nal::Headers,
    track::Track,
    AudioCodec, SavedFile, StreamInfo, Time,
};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

/// Pictures and sound take turns in the file this often, so that a player never has to jump far.
const TURN: Time = 500_000_000;

/// How much sound a decoder needs before the first moment that is heard. The edit list hides it.
pub fn lead_in(info: &StreamInfo) -> Time {
    match info {
        StreamInfo::Audio { codec, rate, .. } => match codec {
            AudioCodec::Aac => 1024 * 1_000_000_000 / *rate as Time,
            AudioCodec::Opus => 80_000_000,
        },
        StreamInfo::Video { .. } => 0,
    }
}

pub struct Source<'a> {
    pub streams: &'a [StreamInfo],
    pub headers: &'a Headers,
    pub video: &'a Span,
    pub audio: &'a Span,
    pub end: Time,
}

pub enum Problem {
    /// The replay's own file cannot be read.
    Reading(io::Error),
    Writing(io::Error),
}

/// Data of one lane that is copied in one go.
struct Copy {
    audio: bool,
    at: u64,
    len: u64,
}

/// Where everything goes, made before the first byte is written.
struct Plan {
    tracks: Vec<Track>,
    copies: Vec<Copy>,
    bytes: u64,
}

impl Plan {
    /// Packets of a stream from the front of `entries` that start before `until`.
    fn add(&mut self, stream: usize, entries: &[(Entry, u64)], until: Time) -> usize {
        let count = entries.partition_point(|(e, _)| e.dts < until);
        let track = &mut self.tracks[stream];
        track.chunk(self.bytes, count);
        for &(entry, at) in &entries[..count] {
            track.add(&entry);
            let audio = stream > 0;
            let len = entry.len as u64;
            self.bytes += len;
            match self.copies.last_mut() {
                Some(last) if last.audio == audio && last.at + last.len == at => last.len += len,
                _ => self.copies.push(Copy { audio, at, len }),
            }
        }
        count
    }
}

impl Source<'_> {
    /// Starts with the video group number `from`.
    pub fn save(&self, from: usize, path: &Path) -> Result<SavedFile, Problem> {
        let nothing = || {
            Problem::Writing(io::Error::new(
                io::ErrorKind::InvalidData,
                "nothing was recorded yet",
            ))
        };
        let start = self.video.groups.get(from).ok_or_else(nothing)?.start();
        let plan = self.plan(from, start);

        let movie = Movie {
            streams: self.streams,
            headers: self.headers,
            tracks: &plan.tracks,
            start,
            end: self.end,
            created: movie::now(),
        };
        let front = front(&movie, plan.bytes);
        let bytes = front.len() as u64 + plan.bytes;

        // Under another name until it is complete, so that nobody finds half a clip.
        let part = part_path(path);
        let result = self
            .write(&part, &front, &plan.copies, bytes)
            .and_then(|()| {
                std::fs::rename(&part, path).map_err(Problem::Writing)?;
                Ok(SavedFile {
                    path: path.to_owned(),
                    duration: (self.end - start) as f64 / 1e9,
                    bytes,
                })
            });
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    fn plan(&self, from: usize, start: Time) -> Plan {
        let mut video = Vec::new();
        // Pictures shown before the first key frame belong to a group that is not there.
        video.extend(
            self.video
                .entries_from(from)
                .filter(|(e, _)| e.pts >= start),
        );
        let mut sounds = vec![Vec::new(); self.streams.len()];
        for (entry, at) in self.audio.entries_from(0) {
            let stream = entry.stream as usize;
            if entry.end() > start - lead_in(&self.streams[stream]) && entry.pts < self.end {
                sounds[stream].push((entry, at));
            }
        }

        let mut plan = Plan {
            tracks: self.streams.iter().map(|s| Track::new(s, start)).collect(),
            copies: Vec::new(),
            bytes: 0,
        };
        let mut done = vec![0; self.streams.len()];
        let mut until = video[0].0.dts.min(start);
        while done[0] < video.len() {
            until += TURN;
            // No empty turns while the picture stood still.
            until = until.max(video[done[0]].0.dts + 1);
            done[0] += plan.add(0, &video[done[0]..], until);
            if done[0] == video.len() {
                until = Time::MAX;
            }
            for (stream, sound) in sounds.iter().enumerate().skip(1) {
                done[stream] += plan.add(stream, &sound[done[stream]..], until);
            }
        }
        plan.tracks[0].hold_until(self.end);
        plan
    }

    fn write(&self, path: &Path, front: &[u8], copies: &[Copy], bytes: u64) -> Result<(), Problem> {
        let file = File::create(path).map_err(Problem::Writing)?;
        // A full disk shows here, before any work, and the file gets its place in one piece.
        file.set_len(bytes).map_err(Problem::Writing)?;
        let mut file = BufWriter::with_capacity(256 << 10, file);
        file.write_all(front).map_err(Problem::Writing)?;
        let mut readers: [Reader; 2] = [self.video.reader(), self.audio.reader()];
        for copy in copies {
            let reader = &mut readers[copy.audio as usize];
            let end = copy.at + copy.len;
            let mut at = copy.at;
            while at < end {
                let data = reader.read(at..end).map_err(Problem::Reading)?;
                file.write_all(data).map_err(Problem::Writing)?;
                at += data.len() as u64;
            }
        }
        file.flush().map_err(Problem::Writing)?;
        // Games crash whole computers, and then a clip that was only in the cache would be full of zeros. Some
        // network drives cannot do this.
        let _ = file.get_ref().sync_data();
        Ok(())
    }
}

/// Everything in front of the packets.
fn front(movie: &Movie, data: u64) -> Vec<u8> {
    let mut out = Boxes::default();
    movie::file_type(movie.headers.codec, &mut out);
    let index_at = out.0.len();
    let header = if data + 8 > u32::MAX as u64 { 16 } else { 8 };
    // The index holds positions behind itself, so its size must be known first. It changes when the positions
    // stop fitting into 32 bits, and then once more is enough.
    let mut base = 0;
    loop {
        movie.index(base, &mut out);
        let needed = out.0.len() as u64 + header;
        if needed == base {
            break;
        }
        base = needed;
        out.0.truncate(index_at);
    }
    if header == 16 {
        out.u32(1);
        out.bytes(b"mdat");
        out.u64(data + 16);
    } else {
        out.u32(data as u32 + 8);
        out.bytes(b"mdat");
    }
    out.0
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    name.into()
}
