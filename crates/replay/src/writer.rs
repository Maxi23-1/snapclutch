use crate::{
    boxes::Boxes,
    clip::lead_in,
    lane::Entry,
    movie::{self, Movie},
    nal::{Headers, Units},
    track::Track,
    Packet, SavedFile, StreamInfo, Time,
};
use std::{
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const SECOND: Time = 1_000_000_000;

/// A fragment ends at the first key frame after this, so a crash costs about as much.
const SHORT: Time = SECOND;
/// It ends here even without a key frame.
const LONG: Time = 4 * SECOND;
const LARGE: usize = 32 << 20;

/// What may wait for a slow disk. Then packets are left out until it has caught up.
const WAITING: u64 = 256 << 20;

/// How often the system is asked to really write, for the case of a power cut.
const SYNC: Duration = Duration::from_secs(10);

/// Written batches that are kept for their memory. After a disk was slow there can be a lot of them.
const SPARE: usize = 2;

/// Writes a long recording. The file can be played at any moment, even after a crash.
///
/// While it is recorded, the file is a row of fragments, each complete in itself. At the end an index of
/// everything is added behind them. Then 16 bytes at the start, which were kept free, turn all fragments into
/// plain data of that index. Before and after this one small write the file is complete.
///
/// Players skip a box named `free`, even if its end is missing, but some refuse a whole file for half a `moof`. So
/// each fragment and the index are written as `free`, and get their names when they are complete.
///
/// Dropping it without [`Self::finish`] completes the file later and without the last fragment.
pub struct Mp4Writer {
    codec: snapclutch_core::Codec,
    streams: Arc<[StreamInfo]>,
    headers: Option<Arc<Headers>>,
    units: Units,
    batch: Batch,
    /// Time of the first picture.
    start: Option<Time>,
    /// Packets are left out until the next key frame.
    skipping: bool,
    shared: Arc<Shared>,
    to_disk: Option<Sender<Batch>>,
    thread: Option<JoinHandle<io::Result<SavedFile>>>,
}

#[derive(Default)]
struct Shared {
    /// Why nothing more can be written.
    error: Mutex<Option<(io::ErrorKind, String)>>,
    /// Bytes that wait for the disk.
    waiting: AtomicU64,
    /// Written batches, whose memory is used again.
    empty: Mutex<Vec<Batch>>,
    /// Lets tests fill the disk.
    #[cfg(test)]
    full: std::sync::atomic::AtomicBool,
    /// The file at moments when something is only half written.
    #[cfg(test)]
    states: Mutex<Vec<Vec<u8>>>,
}

#[cfg(test)]
impl Shared {
    fn check(&self, path: &Path) -> io::Result<()> {
        self.states.lock().unwrap().push(std::fs::read(path)?);
        if self.full.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(())
    }
}

/// The packets of one fragment.
#[derive(Default)]
struct Batch {
    parts: Vec<Part>,
    headers: Option<Arc<Headers>>,
    /// Decoding time of the picture after it.
    next: Option<Time>,
}

#[derive(Default)]
struct Part {
    entries: Vec<Entry>,
    data: Vec<u8>,
}

impl Batch {
    fn bytes(&self) -> usize {
        self.parts.iter().map(|p| p.data.len()).sum()
    }

    fn start(&self) -> Option<Time> {
        let firsts = self.parts.iter().filter_map(|p| p.entries.first());
        firsts.map(|e| e.dts).min()
    }

    fn clear(&mut self) {
        for part in &mut self.parts {
            part.entries.clear();
            part.data.clear();
        }
    }
}

impl Part {
    /// Forgets packets that end before `time`.
    fn drop_before(&mut self, time: Time) {
        let count = self.entries.partition_point(|e| e.end() <= time);
        let bytes: usize = self.entries.drain(..count).map(|e| e.len as usize).sum();
        self.data.drain(..bytes);
    }
}

impl Mp4Writer {
    pub fn create(path: &Path, streams: &[StreamInfo]) -> io::Result<Self> {
        let Some(StreamInfo::Video { codec, headers, .. }) = streams.first() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the first stream is not a video",
            ));
        };
        let file = File::create(path)?;
        let (to_disk, batches) = channel();
        let shared = Arc::new(Shared::default());
        let streams: Arc<[StreamInfo]> = streams.into();
        let output = Output {
            path: path.to_owned(),
            file,
            streams: streams.clone(),
            headers: None,
            tracks: Vec::new(),
            start: 0,
            created: movie::now(),
            fragments: 0,
            free_at: 0,
            len: 0,
            synced: Instant::now(),
            shared: shared.clone(),
        };
        let thread = std::thread::Builder::new().name("recording file".into());
        let thread = thread.spawn(move || output.run(batches))?;
        Ok(Self {
            codec: *codec,
            headers: Headers::find(*codec, headers).map(Arc::new),
            streams,
            units: Units::default(),
            batch: Batch::default(),
            start: None,
            skipping: false,
            shared,
            to_disk: Some(to_disk),
            thread: Some(thread),
        })
    }

    /// Copies the packet and returns. A thread does the writing. Video before the first key frame is left out,
    /// and so is sound from before it.
    ///
    /// [`io::ErrorKind::WouldBlock`] means that the disk is too slow and this packet was left out, but the
    /// recording goes on. After any other error nothing more is written, and [`Self::finish`] still completes
    /// what is there.
    pub fn write(&mut self, packet: &Packet) -> io::Result<()> {
        if let Some((kind, text)) = &*self.shared.error.lock().unwrap() {
            return Err(io::Error::new(*kind, text.clone()));
        }
        if packet.stream >= self.streams.len() {
            return Ok(());
        }
        if self.skipping {
            let key = packet.stream == 0 && packet.key;
            if !key || self.shared.waiting.load(Ordering::Relaxed) > WAITING / 2 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            self.skipping = false;
        }
        self.batch
            .parts
            .resize_with(self.streams.len(), Part::default);
        if packet.stream == 0 {
            self.video(packet);
        } else {
            self.audio(packet);
        }
        if self.skipping {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(())
    }

    fn video(&mut self, packet: &Packet) {
        if self.headers.is_none() {
            self.headers = Headers::find(self.codec, packet.data).map(Arc::new);
        }
        let Some(headers) = &self.headers else {
            return;
        };
        self.units.split(headers, packet.data, packet.key);
        if self.units.len() == 0 {
            return;
        }
        match self.start {
            Some(_) => self.cut(packet, Some(packet.dts)),
            None if !packet.key => return,
            None => {
                self.start = Some(packet.pts);
                for (part, info) in self.batch.parts.iter_mut().zip(&*self.streams) {
                    part.drop_before(packet.pts - lead_in(info));
                }
            }
        }
        if self.start.is_some_and(|start| packet.pts < start) || self.skipping {
            return;
        }
        let part = &mut self.batch.parts[0];
        part.entries.push(Entry::new(packet, self.units.len()));
        for piece in self.units.pieces(packet.data) {
            part.data.extend_from_slice(piece);
        }
    }

    fn audio(&mut self, packet: &Packet) {
        let part = &mut self.batch.parts[packet.stream];
        match self.start {
            Some(start) => {
                let from = start - lead_in(&self.streams[packet.stream]);
                if packet.pts + packet.duration <= from {
                    return;
                }
                self.cut(packet, None);
                if self.skipping {
                    return;
                }
            }
            // Only the end of it can matter, and nobody knows yet how far it reaches.
            None => {
                if part
                    .entries
                    .first()
                    .is_some_and(|e| packet.pts - e.pts > 2 * SECOND)
                {
                    part.drop_before(packet.pts - SECOND);
                }
            }
        }
        let part = &mut self.batch.parts[packet.stream];
        part.entries.push(Entry::new(packet, packet.data.len()));
        part.data.extend_from_slice(packet.data);
    }

    /// Hands the fragment to the disk if it is long enough to end before `packet`.
    fn cut(&mut self, packet: &Packet, next: Option<Time>) {
        let long = packet.dts - self.batch.start().unwrap_or(packet.dts);
        let key = packet.stream == 0 && packet.key;
        if (key && long >= SHORT) || long >= LONG || self.batch.bytes() >= LARGE {
            self.send(next);
            self.skipping = self.shared.waiting.load(Ordering::Relaxed) > WAITING;
        }
    }

    /// Waits until the disk has everything so far, and says from now on whether it is full.
    #[cfg(test)]
    pub(crate) fn settle(&self, full: bool) {
        while self.shared.waiting.load(Ordering::Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.shared.full.store(full, Ordering::Relaxed);
    }

    /// What a crash could have left, taken in the middle of writing. Empty after the first call.
    #[cfg(test)]
    pub(crate) fn states(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.shared.states.lock().unwrap())
    }

    fn send(&mut self, next: Option<Time>) {
        let empty = self.shared.empty.lock().unwrap().pop().unwrap_or_default();
        let mut batch = std::mem::replace(&mut self.batch, empty);
        self.batch
            .parts
            .resize_with(self.streams.len(), Part::default);
        batch.next = next;
        batch.headers = self.headers.clone();
        let bytes = batch.bytes() as u64;
        self.shared.waiting.fetch_add(bytes, Ordering::Relaxed);
        if let Some(to_disk) = &self.to_disk {
            // The thread stays until this side is dropped.
            let _ = to_disk.send(batch);
        }
    }

    /// Completes the file. Blocks until everything is on the disk.
    pub fn finish(mut self) -> io::Result<SavedFile> {
        if self.start.is_some() {
            self.send(None);
        }
        self.to_disk = None;
        match self.thread.take().map(|t| t.join()) {
            Some(Ok(result)) => result,
            _ => Err(io::Error::other("the thread that writes the file is gone")),
        }
    }
}

/// The side of the thread.
struct Output {
    path: PathBuf,
    file: File,
    streams: Arc<[StreamInfo]>,
    headers: Option<Arc<Headers>>,
    tracks: Vec<Track>,
    start: Time,
    created: u64,
    fragments: u32,
    /// Where the 16 bytes for the end are.
    free_at: u64,
    /// Length of everything that is complete.
    len: u64,
    synced: Instant,
    shared: Arc<Shared>,
}

impl Output {
    fn run(mut self, batches: Receiver<Batch>) -> io::Result<SavedFile> {
        let mut failed = None;
        for mut batch in batches {
            let bytes = batch.bytes() as u64;
            if failed.is_none() && bytes > 0 {
                if let Err(error) = self.fragment(&batch) {
                    // Half a fragment is no use, and its space may be what the index needs.
                    let _ = self.file.set_len(self.len);
                    *self.shared.error.lock().unwrap() = Some((error.kind(), error.to_string()));
                    failed = Some(error);
                }
            }
            batch.clear();
            let mut empty = self.shared.empty.lock().unwrap();
            if empty.len() < SPARE {
                empty.push(batch);
            }
            drop(empty);
            self.shared.waiting.fetch_sub(bytes, Ordering::Relaxed);
        }
        if self.fragments == 0 {
            // Without a single picture there is nothing to keep.
            drop(self.file);
            let _ = std::fs::remove_file(&self.path);
            let nothing = || io::Error::new(io::ErrorKind::InvalidData, "nothing was recorded yet");
            return Err(failed.unwrap_or_else(nothing));
        }
        self.finish()
    }

    fn fragment(&mut self, batch: &Batch) -> io::Result<()> {
        let mut out = Boxes::default();
        if self.fragments == 0 {
            self.front(batch, &mut out);
        }
        // The tables change only when the fragment is in the file.
        let mut clocks: Vec<_> = self.tracks.iter().map(|t| t.clock).collect();
        let mut samples = Vec::with_capacity(batch.parts.len());
        for (clock, part) in clocks.iter_mut().zip(&batch.parts) {
            samples.push(
                part.entries
                    .iter()
                    .map(|e| clock.next(e))
                    .collect::<Vec<_>>(),
            );
        }
        let next = batch.next.map(|next| clocks[0].tick(next));
        let head = out.0.len();
        movie::fragment(self.fragments + 1, &samples, next, &mut out);
        let data = batch.bytes() as u32 + 8;
        out.u32(data);
        out.bytes(b"mdat");

        hide(&mut out.0[head..]);
        self.file.write_all(&out.0)?;
        #[cfg(test)]
        self.shared.check(&self.path)?;
        for part in &batch.parts {
            self.file.write_all(&part.data)?;
        }
        #[cfg(test)]
        self.shared.check(&self.path)?;
        self.name(self.len + head as u64, b"moof")?;
        let mut at = self.len + out.0.len() as u64;
        for (i, track) in self.tracks.iter_mut().enumerate() {
            track.clock = clocks[i];
            samples[i].iter().for_each(|s| track.record(*s));
            track.chunk(at, samples[i].len());
            at += batch.parts[i].data.len() as u64;
        }
        self.len = at;
        self.fragments += 1;
        if self.synced.elapsed() >= SYNC {
            // Some network drives cannot do this, and the recording is worth more than the precaution.
            let _ = self.file.sync_data();
            self.synced = Instant::now();
        }
        Ok(())
    }

    /// Everything before the first fragment.
    fn front(&mut self, batch: &Batch, out: &mut Boxes) {
        let first = batch.parts[0].entries[0];
        self.start = first.pts;
        self.headers = batch.headers.clone();
        self.tracks.clear();
        for (info, part) in self.streams.iter().zip(&batch.parts) {
            // Times in fragments cannot be negative.
            let origin = part
                .entries
                .first()
                .map_or(self.start, |e| e.dts.min(e.pts));
            self.tracks.push(Track::new(info, origin.min(self.start)));
        }
        if let Some(headers) = &self.headers {
            movie::file_type(headers.codec, out);
            self.free_at = out.0.len() as u64;
            out.nest(b"free", |b| b.zeros(8));
            self.movie(headers).fragmented(out);
        }
    }

    fn movie<'a>(&'a self, headers: &'a Headers) -> Movie<'a> {
        let video = &self.tracks[0];
        let shown = (video.end() - video.clock.tick(self.start)) as i128 * SECOND as i128;
        Movie {
            streams: &self.streams,
            headers,
            tracks: &self.tracks,
            start: self.start,
            end: self.start + (shown / video.clock.ticks as i128) as Time,
            created: self.created,
        }
    }

    fn finish(mut self) -> io::Result<SavedFile> {
        let mut out = Boxes::default();
        let mut duration = 0;
        if let Some(headers) = &self.headers {
            let movie = self.movie(headers);
            duration = movie.end - movie.start;
            movie.index(0, &mut out);
        }
        let mut bytes = self.len;
        hide(&mut out.0);
        match self.close(&out.0) {
            Ok(()) => bytes += out.0.len() as u64,
            // It stays a file of fragments, which plays as well.
            Err(_) => self.file.set_len(self.len)?,
        }
        Ok(SavedFile {
            path: self.path,
            duration: duration as f64 / 1e9,
            bytes,
        })
    }

    /// Gives the box at `at` its name and goes back to the end of the file.
    fn name(&mut self, at: u64, name: &[u8; 4]) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(at + 4))?;
        self.file.write_all(name)?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn close(&mut self, index: &[u8]) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(self.len))?;
        self.file.write_all(index)?;
        #[cfg(test)]
        self.shared.check(&self.path)?;
        self.name(self.len, b"moov")?;
        // The index must be there before anything points to it.
        self.file.sync_data()?;
        let mut data = Boxes::default();
        data.u32(1);
        data.bytes(b"mdat");
        data.u64(self.len - self.free_at);
        self.file.seek(SeekFrom::Start(self.free_at))?;
        self.file.write_all(&data.0)?;
        // From here on the file needs its index, so there is no way back.
        let _ = self.file.sync_data();
        Ok(())
    }
}

/// Makes players skip a box.
fn hide(data: &mut [u8]) {
    if let Some(name) = data.get_mut(4..8) {
        name.copy_from_slice(b"free");
    }
}
