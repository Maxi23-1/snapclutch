//! Decoded audio on disk, and the overview that waveforms are drawn from.

use crate::{
    frames,
    parts::{self, Part, PartsWriter, PARTS},
    Frame, RATE,
};
use snapclutch_dsp::{render_clip, ClipEdit};
use snapclutch_playback::Decoder;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::*},
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, SystemTime},
};

/// Frames behind one step of the overview.
pub const PEAK_FRAMES: usize = 256;
const FRAME_BYTES: usize = 8;
/// Frames that are read for one picture of a wave, about 87 seconds. More comes from the overview.
const MOST_DETAIL: i64 = 4 * 1024 * 1024;
/// Bytes that go to the disk at once.
const PORTION: usize = 1 << 18;
/// The parts of a song are kept this much longer than a recording that was used at the same time.
const SPLIT_BONUS: Duration = Duration::from_secs(7 * 24 * 60 * 60);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 32-bit stereo at 48 kHz without a header. Read from any place, by any thread, even while the
/// rest of it is still being written.
pub struct Pcm {
    file: File,
    frames: AtomicI64,
    complete: AtomicBool,
    /// Of what has been written so far. Empty once it is complete, as it is a file then.
    overview: Mutex<Vec<u8>>,
    /// Set if this is only a part of a song.
    part: Option<Part>,
}

impl Pcm {
    fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let frames = file.metadata()?.len() as i64 / FRAME_BYTES as i64;
        Ok(Self {
            file,
            frames: AtomicI64::new(frames),
            complete: AtomicBool::new(true),
            overview: Mutex::default(),
            part: None,
        })
    }

    pub(crate) fn part(file: File, frames: i64, part: Part) -> Self {
        Self {
            file,
            frames: AtomicI64::new(frames),
            complete: AtomicBool::new(true),
            overview: Mutex::default(),
            part: Some(part),
        }
    }

    /// Frames there are, for now.
    pub fn frames(&self) -> i64 {
        self.frames.load(Acquire)
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / RATE
    }

    pub fn is_complete(&self) -> bool {
        self.complete.load(Acquire)
    }

    /// Makes the system fetch a stretch from the disk, so that reading it later takes no time.
    pub(crate) fn fetch(&self, from: i64, count: i64, scratch: &mut Vec<u8>) {
        scratch.resize(PORTION, 0);
        let end = (from + count).min(self.frames()) * FRAME_BYTES as i64;
        let mut at = from.max(0) * FRAME_BYTES as i64;
        while at < end {
            let part = &mut scratch[..((end - at) as usize).min(PORTION)];
            if read_at(&self.file, part, at as u64).is_err() {
                return;
            }
            at += part.len() as i64;
        }
    }

    /// Fills `out` with what starts at frame `from`. Before the start and after the end is silence.
    pub fn read(&self, from: i64, out: &mut [Frame]) {
        out.fill([0.0; 2]);
        let first = from.max(0);
        let last = (from + out.len() as i64).min(self.frames());
        if last <= first {
            return;
        }
        let out = &mut out[(first - from) as usize..(last - from) as usize];
        if let Some(part) = &self.part {
            return part.read(&self.file, first, out);
        }
        let mut bytes = [0u8; 512 * FRAME_BYTES];
        let mut at = first as u64 * FRAME_BYTES as u64;
        for part in out.chunks_mut(512) {
            let bytes = &mut bytes[..part.len() * FRAME_BYTES];
            if read_at(&self.file, bytes, at).is_err() {
                return;
            }
            at += bytes.len() as u64;
            for (frame, bytes) in part.iter_mut().zip(bytes.as_chunks::<FRAME_BYTES>().0) {
                let [a, b, c, d, e, f, g, h] = *bytes;
                *frame = [
                    f32::from_le_bytes([a, b, c, d]),
                    f32::from_le_bytes([e, f, g, h]),
                ];
            }
        }
    }

    /// Lowest and highest sample in each of `count` equal parts, as pairs of 16-bit numbers. For
    /// looking closer than the overview allows.
    fn detail(&self, from: f64, to: f64, count: usize) -> Vec<i16> {
        let first = frames(from);
        let length = (frames(to) - first).clamp(1, MOST_DETAIL) as usize;
        let mut audio = vec![[0.0; 2]; length];
        self.read(first, &mut audio);
        let whole = |value: f32| (value.clamp(-1.0, 1.0) * 32767.0) as i16;
        (0..count)
            .flat_map(|part| {
                let start = part * length / count;
                let end = ((part + 1) * length / count).max(start + 1).min(length);
                let part = audio[start.min(length - 1)..end].iter().flatten();
                let (low, high) = part.fold((f32::MAX, f32::MIN), |(low, high), &sample| {
                    (low.min(sample), high.max(sample))
                });
                [whole(low), whole(high)]
            })
            .collect()
    }
}

#[cfg(unix)]
pub(crate) fn read_at(file: &File, bytes: &mut [u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, bytes, at)
}

#[cfg(windows)]
pub(crate) fn read_at(file: &File, mut bytes: &mut [u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let count = file.seek_read(bytes, at)?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        bytes = &mut bytes[count..];
        at += count as u64;
    }
    Ok(())
}

/// Sums audio up in steps of [`PEAK_FRAMES`]: lowest, highest and average level, a byte each.
#[derive(Default)]
struct Overview {
    bytes: Vec<u8>,
    low: f32,
    high: f32,
    energy: f32,
    count: usize,
}

impl Overview {
    fn push(&mut self, mut audio: &[Frame]) {
        while !audio.is_empty() {
            let count = (PEAK_FRAMES - self.count).min(audio.len());
            let (part, rest) = audio.split_at(count);
            for [left, right] in part {
                self.low = self.low.min(*left).min(*right);
                self.high = self.high.max(*left).max(*right);
                self.energy += (left * left + right * right) / 2.0;
            }
            self.count += count;
            if self.count == PEAK_FRAMES {
                self.close();
            }
            audio = rest;
        }
    }

    fn close(&mut self) {
        if self.count == 0 {
            return;
        }
        let signed = |value: f32| (value.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        let average = (self.energy / self.count as f32).sqrt().min(1.0);
        let level = (average * 255.0).round() as u8;
        self.bytes
            .extend([signed(self.low), signed(self.high), level]);
        (self.low, self.high, self.energy, self.count) = (0.0, 0.0, 0.0, 0);
    }
}

/// The same as [`Pcm::detail`] out of an overview.
fn coarse(overview: &[u8], from: f64, to: f64, count: usize) -> Vec<i16> {
    let steps = overview.as_chunks::<3>().0;
    let place = |share: f64| (from + (to - from) * share).max(0.0) * RATE / PEAK_FRAMES as f64;
    let whole = |value: i8| (f32::from(value) / 127.0 * 32767.0) as i16;
    (0..count)
        .flat_map(|part| {
            let first = place(part as f64 / count as f64) as usize;
            let last = (place((part + 1) as f64 / count as f64) as usize).max(first + 1);
            let steps = steps.get(first.min(steps.len())..last.min(steps.len()));
            let steps = steps.unwrap_or_default().iter();
            let (low, high) = steps.fold((0, 0), |(low, high), step| {
                (low.min(step[0] as i8), high.max(step[1] as i8))
            });
            [whole(low), whole(high)]
        })
        .collect()
}

/// Writes a recording, wherever its audio comes from. It gets its name only once it is complete.
pub struct Writer {
    file: File,
    pending: Vec<u8>,
    overview: Overview,
    unfinished: PathBuf,
    path: PathBuf,
    /// The same recording, for those who read it already.
    pcm: Arc<Pcm>,
}

impl Writer {
    fn new(path: PathBuf) -> io::Result<Self> {
        let unfinished = path.with_extension("part");
        let file = File::create(&unfinished)?;
        let pcm = Pcm::open(&unfinished)?;
        pcm.complete.store(false, Release);
        Ok(Self {
            file,
            pending: Vec::with_capacity(PORTION),
            overview: Overview::default(),
            unfinished,
            path,
            pcm: Arc::new(pcm),
        })
    }

    /// The part that others can read already. It grows in portions of about two thirds of a second.
    pub fn begun(&self) -> &Pcm {
        &self.pcm
    }

    pub fn push(&mut self, audio: &[Frame]) -> io::Result<()> {
        for part in audio.chunks(1024) {
            let from = self.pending.len();
            self.pending.resize(from + part.len() * FRAME_BYTES, 0);
            let bytes = self.pending[from..].as_chunks_mut::<4>().0;
            let mut fine = true;
            for (bytes, sample) in bytes.iter_mut().zip(part.as_flattened()) {
                fine &= sample.is_finite();
                *bytes = sample.to_le_bytes();
            }
            if fine {
                self.overview.push(part);
            } else {
                let mut part = part.to_vec();
                for sample in part.as_flattened_mut() {
                    if !sample.is_finite() {
                        *sample = 0.0;
                    }
                }
                self.pending.truncate(from);
                self.push(&part)?;
            }
            if self.pending.len() >= PORTION {
                self.flush()?;
            }
        }
        Ok(())
    }

    /// Hands what there is to those who read already.
    fn flush(&mut self) -> io::Result<()> {
        self.file.write_all(&self.pending)?;
        let count = self.pending.len() / FRAME_BYTES;
        self.pending.clear();
        self.pcm.frames.fetch_add(count as i64, Release);
        lock(&self.pcm.overview).append(&mut self.overview.bytes);
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        self.overview.close();
        self.flush()?;
        let mut peaks = File::create(self.path.with_extension("peaks"))?;
        peaks.write_all(&lock(&self.pcm.overview))?;
        self.pcm.complete.store(true, Release);
        lock(&self.pcm.overview).clear();
        // They are kept for long, and a crash of the computer must not leave files full of nothing.
        peaks.sync_data()?;
        self.file.sync_data()?;
        fs::rename(self.unfinished, self.path)
    }
}

/// Decoded audio, in a folder that can be thrown away at any time. What it is called never stands
/// for other audio, so files from earlier can be trusted.
///
/// Names are `<media id>.<audio stream>`, and every ending is put behind that.
pub struct Store {
    folder: PathBuf,
    open: Mutex<HashMap<String, Arc<Pcm>>>,
    /// Names that somebody writes at the moment.
    writing: Mutex<HashSet<String>>,
    written: Condvar,
}

/// The right to write a recording. Two at once would spoil each other's file.
struct Turn<'a> {
    store: &'a Store,
    name: &'a str,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        lock(&self.store.writing).remove(self.name);
        self.store.written.notify_all();
    }
}

impl Store {
    pub fn new(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        Ok(Self {
            folder,
            open: Mutex::default(),
            writing: Mutex::default(),
            written: Condvar::new(),
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.pcm"))
    }

    /// `None` until all of it has been decoded.
    pub fn get(&self, name: &str) -> Option<Arc<Pcm>> {
        self.begun(name).filter(|pcm| pcm.is_complete())
    }

    /// `None` until some of it has been decoded.
    pub fn begun(&self, name: &str) -> Option<Arc<Pcm>> {
        if let Some(pcm) = lock(&self.open).get(name) {
            return Some(pcm.clone());
        }
        let pcm = Arc::new(Pcm::open(&self.path(name)).ok()?);
        let mut open = lock(&self.open);
        Some(open.entry(name.to_owned()).or_insert(pcm).clone())
    }

    /// Three bytes for every [`PEAK_FRAMES`]: lowest, highest (both signed) and average level. Only
    /// of the start while the rest is still being decoded.
    pub fn overview(&self, name: &str) -> io::Result<Vec<u8>> {
        if let Some(pcm) = self.begun(name) {
            let overview = lock(&pcm.overview);
            if !pcm.is_complete() {
                return Ok(overview.clone());
            }
        }
        fs::read(self.path(name).with_extension("peaks"))
    }

    /// Waits until nobody else writes this recording. Also says whether somebody did.
    fn turn<'a>(&'a self, name: &'a str) -> (Turn<'a>, bool) {
        let mut writing = lock(&self.writing);
        let mut waited = false;
        while !writing.insert(name.to_owned()) {
            waited = true;
            writing = self
                .written
                .wait(writing)
                .unwrap_or_else(PoisonError::into_inner);
        }
        (Turn { store: self, name }, waited)
    }

    /// Lowest and highest sample in each of `count` equal parts of a stretch, in seconds, as pairs of 16-bit numbers.
    /// What is not decoded yet is silent.
    pub fn wave(&self, name: &str, from: f64, to: f64, count: usize) -> io::Result<Vec<i16>> {
        if frames(to) - frames(from) > MOST_DETAIL {
            return Ok(coarse(&self.overview(name)?, from, to, count));
        }
        let pcm = self.begun(name).ok_or(io::ErrorKind::NotFound)?;
        Ok(pcm.detail(from, to, count))
    }

    /// Stores what `fill` writes. If it fails, nothing is left behind. If another thread is writing the same
    /// recording already, this waits for it and takes what it made.
    pub fn write(
        &self,
        name: &str,
        fill: impl FnOnce(&mut Writer) -> io::Result<()>,
    ) -> io::Result<Arc<Pcm>> {
        let (_turn, waited) = self.turn(name);
        if let Some(pcm) = self.get(name).filter(|_| waited) {
            return Ok(pcm);
        }
        let mut writer = Writer::new(self.path(name))?;
        let (unfinished, pcm) = (writer.unfinished.clone(), writer.pcm.clone());
        lock(&self.open).insert(name.to_owned(), pcm.clone());
        let result = fill(&mut writer).and_then(|()| writer.finish());
        if let Err(error) = result {
            lock(&self.open).remove(name);
            let _ = fs::remove_file(unfinished);
            let _ = fs::remove_file(self.path(name).with_extension("peaks"));
            return Err(error);
        }
        Ok(pcm)
    }

    /// Decodes an audio file, or only its first `longest` seconds. `progress` is called every now
    /// and then, when there is more to hear than before.
    pub fn decode(
        &self,
        name: &str,
        file: &Path,
        longest: f64,
        mut progress: impl FnMut(&Pcm),
    ) -> io::Result<Arc<Pcm>> {
        let unreadable = |error| io::Error::new(io::ErrorKind::InvalidData, format!("{error}"));
        let mut decoder = Decoder::open(file).map_err(unreadable)?;
        self.write(name, |writer| {
            let mut samples = Vec::new();
            let mut left = frames(longest) as usize;
            let mut any = false;
            let mut told = 0;
            while left > 0 && decoder.next(&mut samples).map_err(unreadable)? {
                let audio = samples.as_chunks::<2>().0;
                let audio = &audio[..audio.len().min(left)];
                writer.push(audio)?;
                left -= audio.len();
                any |= !audio.is_empty();
                samples.clear();
                let frames = writer.pcm.frames();
                if frames > told {
                    told = frames;
                    progress(&writer.pcm);
                }
            }
            if any {
                Ok(())
            } else {
                Err(io::Error::new(io::ErrorKind::InvalidData, "no audio"))
            }
        })
    }

    /// What a song consists of: voice, drums, bass and the rest. `None` if nobody has told them
    /// apart yet, or if that was long ago.
    pub fn parts(&self, song: &str) -> Option<[Arc<Pcm>; PARTS]> {
        parts::open(&self.path(song).with_extension("split"), &self.get(song)?)
    }

    pub fn has_parts(&self, song: &str) -> bool {
        self.path(song).with_extension("split").exists()
    }

    /// Stores what `fill` writes as the parts of a song. If it fails or returns false, nothing is
    /// left behind.
    pub fn write_parts(
        &self,
        song: &str,
        fill: impl FnOnce(&mut PartsWriter) -> io::Result<bool>,
    ) -> io::Result<Option<[Arc<Pcm>; PARTS]>> {
        let path = self.path(song).with_extension("split");
        let unfinished = path.with_extension("splitting");
        let mut writer = PartsWriter::new(&unfinished)?;
        let result = fill(&mut writer).and_then(|go_on| {
            writer.finish()?;
            if go_on {
                fs::rename(&unfinished, &path)?;
            }
            Ok(go_on)
        });
        if !matches!(result, Ok(true)) {
            let _ = fs::remove_file(unfinished);
        }
        Ok(result?.then(|| self.parts(song)).flatten())
    }

    /// Remembers that a recording was of use today, so that it is among the last to go.
    pub fn touch(&self, name: &str) {
        for path in [self.path(name), self.path(name).with_extension("split")] {
            if let Ok(file) = File::options().write(true).open(path) {
                let _ = file.set_modified(SystemTime::now());
            }
        }
    }

    /// Deletes a recording at all its speeds. The id of a medium stands for all its audio streams.
    pub fn forget(&self, media: &str) {
        self.forget_all(|name| {
            name.strip_prefix(media).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with("-s") || rest.starts_with('.')
            })
        });
    }

    /// Deletes all recordings with such a name.
    pub fn forget_all(&self, is_of: impl Fn(&str) -> bool) {
        lock(&self.open).retain(|name, _| !is_of(name));
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = file.path();
            let name = path.file_stem().and_then(|name| name.to_str());
            if name.is_some_and(&is_of) {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Deletes what was not used for the longest time until the rest takes up at most `most` bytes,
    /// and what an earlier run did not finish. Nothing that is in use goes.
    pub fn tidy(&self, most: u64) {
        let open = lock(&self.open);
        let mut files = Vec::new();
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = file.path();
            let in_use = path
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(|name| open.contains_key(name));
            let Ok(about) = file.metadata() else {
                continue;
            };
            match path.extension().and_then(|extension| extension.to_str()) {
                Some("pcm") => {
                    files.push((about.modified().ok(), about.len(), in_use, path));
                }
                // To make them again takes much longer.
                Some("split") => {
                    let modified = about.modified().ok().map(|time| time + SPLIT_BONUS);
                    files.push((modified, about.len(), in_use, path));
                }
                Some("part" | "splitting") if !in_use => {
                    let _ = fs::remove_file(path);
                }
                _ => {}
            }
        }
        files.sort();
        let mut size: u64 = files.iter().map(|(_, size, ..)| size).sum();
        for (_, length, in_use, path) in files {
            if size <= most {
                return;
            }
            if !in_use && fs::remove_file(&path).is_ok() {
                let _ = fs::remove_file(path.with_extension("peaks"));
                size -= length;
            }
        }
    }

    /// Like [`Self::tidy`], but whatever nobody holds on to right now may go.
    pub fn prune(&self, most: u64) {
        lock(&self.open).retain(|_, pcm| Arc::strong_count(pcm) > 1);
        self.tidy(most);
    }

    /// Name of `media` at another speed or pitch.
    pub fn variant(media: &str, speed: f64, pitch: f64) -> String {
        if speed == 1.0 && pitch == 0.0 {
            media.to_owned()
        } else {
            format!("{media}-s{:.0}-p{:.0}", speed * 1e4, pitch * 1e2)
        }
    }

    /// Makes `media` at another speed or pitch, if it is not there yet. Takes about a second for
    /// each minute of audio.
    pub fn make_variant(&self, media: &str, speed: f64, pitch: f64) -> io::Result<()> {
        /// Seconds worked on at once, which keeps memory in check.
        const PIECE: f64 = 45.0;
        /// Extra audio on either side of a piece, so that its edges are settled.
        const MARGIN: f64 = 0.5;
        const JOINT: usize = 1920;

        let name = Self::variant(media, speed, pitch);
        if name == media || self.get(&name).is_some() {
            return Ok(());
        }
        let source = self
            .get(media)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let edit = ClipEdit {
            speed: speed as f32,
            pitch: pitch as f32,
            ..ClipEdit::default()
        };
        let written = self.write(&name, |writer| {
            let pieces = (source.duration() / PIECE).ceil().max(1.0) as usize;
            // The end of one piece, still to be blended with the start of the next.
            let mut last: Vec<Frame> = Vec::new();
            for piece in 0..pieces {
                let is_last = piece + 1 == pieces;
                let start = piece as f64 * PIECE;
                let end = if is_last {
                    source.duration()
                } else {
                    start + PIECE
                };
                let lead = if piece == 0 { 0.0 } else { MARGIN };
                let trail = if is_last { 0.0 } else { MARGIN };
                let mut audio = vec![[0.0; 2]; frames(end + trail - start + lead) as usize];
                source.read(frames(start - lead), &mut audio);
                let audio = render_clip(audio.as_flattened(), 2, RATE as f32, &edit);
                let audio = audio.as_chunks::<2>().0;

                let from = (frames(lead / speed) as usize).min(audio.len());
                let length = (frames(end / speed) - frames(start / speed)) as usize;
                let body = &audio[from..];
                let blend = last.len().min(body.len());
                let joint: Vec<Frame> = (0..blend)
                    .map(|i| {
                        let t = i as f32 / blend as f32;
                        let mix = |c: usize| last[i][c] * (1.0 - t) + body[i][c] * t;
                        [mix(0), mix(1)]
                    })
                    .collect();
                writer.push(&joint)?;
                let length = if is_last {
                    body.len()
                } else {
                    length.min(body.len())
                };
                writer.push(&body[blend.min(length)..length])?;
                let extra = (length + JOINT).min(body.len());
                last = body[length..extra].to_vec();
            }
            Ok(())
        });
        written.map(drop)
    }
}

/// Copies `file` to `to` without using up space twice where the disk allows that. The contents of
/// files in the library never change, so sharing them is safe.
pub fn link_or_copy(file: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(file, to).or_else(|_| fs::copy(file, to).map(drop))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let name = format!("snapclutch-studio-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_any_stretch() {
        let folder = Folder::new("read");
        let store = Store::new(folder.0.clone()).unwrap();
        let ramp: Vec<Frame> = (0..2000).map(|i| [i as f32 / 2000.0, -0.5]).collect();
        let pcm = store.write("a", |writer| writer.push(&ramp)).unwrap();
        assert_eq!(pcm.frames(), 2000);
        let mut out = [[9.0; 2]; 4];
        pcm.read(-2, &mut out);
        assert_eq!(out, [[0.0; 2], [0.0; 2], ramp[0], ramp[1]]);
        pcm.read(1998, &mut out);
        assert_eq!(out, [ramp[1998], ramp[1999], [0.0; 2], [0.0; 2]]);
        let mut long = vec![[0.0; 2]; 1500];
        pcm.read(100, &mut long);
        assert_eq!(long, ramp[100..1600]);

        let overview = store.overview("a").unwrap();
        assert_eq!(overview.len(), 2000usize.div_ceil(PEAK_FRAMES) * 3);
        assert_eq!(overview[0] as i8, -64);
        let detail = pcm.detail(0.0, 2000.0 / RATE, 2);
        assert_eq!(detail.len(), 4);
        assert!((detail[1] as f32 / 32767.0 - 0.4995).abs() < 1e-3);
    }

    #[test]
    fn failures_leave_nothing_behind() {
        let folder = Folder::new("fail");
        let store = Store::new(folder.0.clone()).unwrap();
        assert!(store
            .write("a", |_| Err(io::ErrorKind::Other.into()))
            .is_err());
        assert!(store.get("a").is_none());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[test]
    fn two_who_need_the_same_recording_share_it() {
        let folder = Folder::new("both");
        let store = Store::new(folder.0.clone()).unwrap();
        let second = vec![[0.25; 2]; 48_000];
        // The editor still decodes what the export has just asked for.
        let (begun, has_begun) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let editor = scope.spawn(|| {
                store.write("a", |writer| {
                    writer.push(&second)?;
                    begun.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(200));
                    writer.push(&second)
                })
            });
            has_begun.recv().unwrap();
            let export = store.write("a", |writer| writer.push(&second));
            assert_eq!(export.unwrap().frames(), 96_000);
            assert_eq!(editor.join().unwrap().unwrap().frames(), 96_000);
        });
        let mut out = [[0.0; 2]; 2];
        store.get("a").unwrap().read(90_000, &mut out);
        assert_eq!(out, [[0.25; 2]; 2]);
        assert_eq!(store.overview("a").unwrap().len(), 375 * 3);

        // If the first one gives up, the next does it.
        let (begun, has_begun) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let written = store.write("b", |_| {
                    begun.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                    Err(io::ErrorKind::Interrupted.into())
                });
                assert!(written.is_err());
            });
            has_begun.recv().unwrap();
            let export = store.write("b", |writer| writer.push(&second));
            assert_eq!(export.unwrap().frames(), 48_000);
        });
        assert!(store.get("b").is_some());
    }

    #[test]
    fn waves_of_long_recordings_show_all_of_it() {
        let folder = Folder::new("long");
        let store = Store::new(folder.0.clone()).unwrap();
        // Silent, but for its last tenth.
        let (all, loud) = (120, 108);
        store
            .write("a", |writer| {
                for second in 0..all {
                    let level = if second < loud { 0.0 } else { 0.5 };
                    writer.push(&vec![[level, -level]; 48_000])?;
                }
                Ok(())
            })
            .unwrap();
        let wave = |to| store.wave("a", 0.0, to, 10).unwrap();
        for (at, pair) in wave(120.0).as_chunks::<2>().0.iter().enumerate() {
            assert_eq!(
                pair[1] > 16_000 && pair[0] < -16_000,
                at == 9,
                "{at}: {pair:?}"
            );
        }
        // Beyond its end is silence, both from the overview and from the recording itself.
        assert_eq!(store.wave("a", 121.0, 300.0, 10).unwrap(), [0; 20]);
        assert_eq!(store.wave("a", 121.0, 122.0, 10).unwrap(), [0; 20]);
    }

    #[test]
    fn what_is_written_can_be_read_before_the_rest_is_there() {
        let folder = Folder::new("begun");
        let store = Store::new(folder.0.clone()).unwrap();
        let second = vec![[0.25, f32::NAN]; 48_000];
        store
            .write("a", |writer| {
                writer.push(&second)?;
                assert!(store.get("a").is_none());
                let begun = store.begun("a").unwrap();
                let there = begun.frames();
                assert!(there >= 32_768, "{there}");
                let mut out = [[9.0; 2]; 2];
                begun.read(there - 1, &mut out);
                assert_eq!(out, [[0.25, 0.0], [0.0; 2]]);
                let overview = store.overview("a")?;
                assert!(overview.len() / 3 >= there as usize / PEAK_FRAMES);
                Ok(())
            })
            .unwrap();
        assert_eq!(store.get("a").unwrap().frames(), 48_000);
        assert_eq!(store.overview("a").unwrap().len(), 188 * 3);
    }

    #[test]
    fn old_recordings_make_room_for_new_ones() {
        let folder = Folder::new("tidy");
        let second = |level: f32| vec![[level; 2]; 48_000];
        let size = 48_000 * FRAME_BYTES as u64;
        let earlier = Store::new(folder.0.clone()).unwrap();
        for (age, name) in ["a", "b", "c", "c-s15000-p0"].into_iter().enumerate() {
            earlier
                .write(name, |writer| writer.push(&second(0.1)))
                .unwrap();
            let file = File::options().write(true).open(earlier.path(name));
            let when = SystemTime::now() - std::time::Duration::from_secs(1000 - age as u64);
            file.unwrap().set_modified(when).unwrap();
        }
        fs::write(folder.0.join("d.part"), "half").unwrap();
        let store = Store::new(folder.0.clone()).unwrap();
        store.touch("a");
        store.tidy(3 * size);
        assert!(store.get("a").is_some() && store.get("b").is_none());
        assert!(!folder.0.join("b.peaks").exists() && !folder.0.join("d.part").exists());
        // What is open stays, however little room there is.
        store.tidy(0);
        assert!(store.get("a").is_some());
        assert!(!folder.0.join("c.pcm").exists());
        store.forget("a");
        assert!(store.get("a").is_none());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[test]
    fn audio_streams_of_one_file_are_told_apart() {
        let folder = Folder::new("streams");
        let store = Store::new(folder.0.clone()).unwrap();
        for (name, level) in [("m1.1", 0.1), ("m1.10", 0.2), ("m1.2", 0.3), ("m10.1", 0.4)] {
            store
                .write(name, |writer| writer.push(&[[level; 2]; 48_000]))
                .unwrap();
            store.make_variant(name, 1.5, -2.0).unwrap();
        }
        let slow = Store::variant("m1.1", 1.5, -2.0);
        assert_eq!(slow, "m1.1-s15000-p-200");
        let split = |writer: &mut PartsWriter| {
            let part = vec![[0.0; 2]; 48_000];
            writer.push([&part; PARTS]).map(|()| true)
        };
        assert!(store.write_parts("m1.1", split).unwrap().is_some());

        // As after a restart, when only the files are left.
        let store = Store::new(folder.0.clone()).unwrap();
        let level = |name: &str| {
            let mut out = [[0.0; 2]];
            store.get(name).unwrap().read(1000, &mut out);
            out[0][0]
        };
        assert_eq!((level("m1.1"), level("m1.10")), (0.1, 0.2));
        assert!(!store.overview("m1.1").unwrap().is_empty() && store.has_parts("m1.1"));
        // Both are open and stay. What is made of them, and the others, are not.
        store.tidy(0);
        assert!(store.get("m1.1").is_some() && store.get("m1.10").is_some());
        assert!(store.get(&slow).is_none() && store.get("m1.2").is_none());
        for name in ["m1.2", "m10.1"] {
            store
                .write(name, |writer| writer.push(&[[0.5; 2]; 100]))
                .unwrap();
        }
        store.make_variant("m1.1", 1.5, -2.0).unwrap();
        store.forget("m1.1");
        assert!(store.get("m1.1").is_none() && store.get(&slow).is_none());
        assert!(!store.has_parts("m1.1") && store.get("m1.10").is_some());
        store.forget("m1");
        assert!(store.get("m1.10").is_none() && store.get("m1.2").is_none());
        assert!(store.get("m10.1").is_some());
        let left = fs::read_dir(&folder.0).unwrap().count();
        assert_eq!(left, 2, "only the audio of the other file and its overview");
    }

    #[test]
    fn long_recordings_are_stretched_without_gaps() {
        let folder = Folder::new("stretch");
        let store = Store::new(folder.0.clone()).unwrap();
        let tone = |i: usize| (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
        store
            .write("a", |writer| {
                for second in 0..50 {
                    let audio: Vec<Frame> = (0..48_000)
                        .map(|i| [tone(second * 48_000 + i); 2])
                        .collect();
                    writer.push(&audio)?;
                }
                Ok(())
            })
            .unwrap();
        store.make_variant("a", 2.0, 0.0).unwrap();
        let pcm = store.get(&Store::variant("a", 2.0, 0.0)).unwrap();
        assert!((pcm.duration() - 25.0).abs() < 0.05, "{}", pcm.duration());
        // Around the joint at 22.5 s the level holds.
        let mut audio = vec![[0.0; 2]; 480];
        for step in 0..40 {
            pcm.read(frames(22.3) + step * 480, &mut audio);
            let rms = (audio.iter().map(|f| f[0] * f[0]).sum::<f32>() / 480.0).sqrt();
            assert!((0.2..0.45).contains(&rms), "{rms} at {step}");
        }
    }
}
