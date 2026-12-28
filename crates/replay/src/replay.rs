use crate::{
    clip::{Problem, Source},
    lane::{Entry, Lane, Span},
    nal::{Headers, Units},
    pool::{Block, Pool, BLOCK},
    quiet::quietly,
    ring::{self, Ring, Slot},
    Limits, Packet, SavedFile, StreamInfo, Time, Usage,
};
use std::{
    io,
    path::Path,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
    time::Duration,
};

const SECOND: Time = 1_000_000_000;

/// Sound is kept this much longer than the pictures it belongs to, for decoders that need a start.
const LEAD_IN: Time = SECOND / 10;

/// If the sound is this far ahead, the picture stands still, and time goes on without it.
const STILL: Time = SECOND / 2;

/// Pictures come at least about once a second. If none came for this long, the computer slept, and what was
/// before that is not part of the last seconds any more.
const HOLE: Time = 10 * SECOND;

/// How long to leave a disk alone after it failed.
const RETRY: Duration = Duration::from_secs(30);

/// With less memory not even one group of pictures would fit.
const SMALLEST: u64 = 8 << 20;

/// Blocks that are written to the disk in one go.
const BATCH: usize = 8;

/// The last seconds of a recording. Share it between threads with an `Arc`.
///
/// Send a picture at least about once a second, also when nothing moves: whole groups of pictures are kept, and
/// they can only be replaced by newer ones.
pub struct Replay {
    shared: Arc<Shared>,
}

struct Shared {
    streams: Arc<[StreamInfo]>,
    headers: OnceLock<Arc<Headers>>,
    limits: Limits,
    pool: Arc<Pool>,
    /// Only the video thread uses it.
    units: Mutex<Units>,
    state: Mutex<State>,
    /// There is something to write to the disk, or nothing will come any more.
    wake: Condvar,
}

struct State {
    video: Lane,
    audio: Lane,
    /// The next picture that can be used is a key frame.
    waiting: bool,
    ring: Option<Arc<Ring>>,
    stop: bool,
}

impl Replay {
    /// Never fails: without a usable disk it keeps what fits in memory.
    pub fn new(streams: Vec<StreamInfo>, mut limits: Limits) -> Self {
        limits.memory_bytes = limits.memory_bytes.max(SMALLEST);
        let pool = Pool::new(limits.memory_bytes - limits.memory_bytes / 16);
        let headers = OnceLock::new();
        if let Some(StreamInfo::Video {
            codec, headers: h, ..
        }) = streams.first()
        {
            if let Some(found) = Headers::find(*codec, h) {
                let _ = headers.set(Arc::new(found));
            }
        }
        let shared = Arc::new(Shared {
            streams: streams.into(),
            headers,
            units: Mutex::default(),
            state: Mutex::new(State {
                video: Lane::new(&pool),
                audio: Lane::new(&pool),
                waiting: true,
                ring: None,
                stop: false,
            }),
            wake: Condvar::new(),
            pool,
            limits,
        });
        if shared.limits.spill.is_some() {
            let shared = shared.clone();
            let thread = std::thread::Builder::new().name("replay file".into());
            // Without the thread, the replay is only shorter.
            let _ = thread.spawn(move || shared.spill());
        }
        Self { shared }
    }

    /// Copies the packet. Callable from several threads, but each stream in decoding order.
    pub fn push(&self, packet: Packet) {
        self.shared.push(packet);
    }

    /// The last `seconds`, or everything. It starts on a key frame, so it is usually a little longer.
    pub fn snapshot(&self, seconds: Option<f32>) -> Snapshot {
        let shared = &self.shared;
        let state = shared.state.lock().unwrap();
        let end = state.end();
        let groups = &state.video.groups;
        let from = seconds.map_or(0, |seconds| {
            let wanted = end.saturating_sub((seconds as f64 * 1e9) as Time);
            let open = state.video.open.entries.first();
            match open {
                Some(key) if key.pts <= wanted => groups.len(),
                _ => {
                    let from = groups.partition_point(|g| g.start() <= wanted);
                    let from = from.saturating_sub(1);
                    let is_old = groups.get(from).is_some_and(|g| g.end + HOLE < wanted);
                    from + (is_old && (from + 1 < groups.len() || open.is_some())) as usize
                }
            }
        });
        let video = state.video.span(from);
        let start = video.groups.first().map_or(end, |g| g.start());
        let audio = &state.audio;
        let audio = audio.span(
            audio
                .groups
                .partition_point(|g| g.end <= start.saturating_sub(LEAD_IN)),
        );
        Snapshot {
            streams: shared.streams.clone(),
            headers: shared.headers.get().cloned(),
            video,
            audio,
            end,
        }
    }

    pub fn usage(&self) -> Usage {
        let state = self.shared.state.lock().unwrap();
        let entries = state.video.entries_bytes() + state.audio.entries_bytes();
        Usage {
            memory_bytes: self.shared.pool.allocated_bytes() + entries,
            disk_bytes: state.ring.as_ref().map_or(0, |r| r.bytes()),
            seconds: (state.covered() as f64 / 1e9) as f32,
        }
    }

    /// Nothing waits for the disk.
    #[cfg(test)]
    pub(crate) fn settled(&self) -> bool {
        self.shared.state.lock().unwrap().memory_bytes() <= self.shared.high_water()
    }

    #[cfg(test)]
    pub(crate) fn ring(&self) -> Option<Arc<Ring>> {
        self.shared.state.lock().unwrap().ring.clone()
    }
}

impl Drop for Replay {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.stop = true;
        state.video.clear();
        state.audio.clear();
        state.ring = None;
        self.shared.wake.notify_all();
    }
}

impl Shared {
    fn push(&self, packet: Packet) {
        match self.streams.get(packet.stream) {
            Some(StreamInfo::Video { codec, .. }) => {
                let headers = match self.headers.get() {
                    Some(headers) => headers,
                    None => {
                        let Some(found) = Headers::find(*codec, packet.data) else {
                            return;
                        };
                        self.headers.get_or_init(|| Arc::new(found))
                    }
                };
                // Taking the picture apart is the slow part, so it happens before others have to wait.
                let mut units = self.units.lock().unwrap();
                units.split(headers, packet.data, packet.key);
                let entry = Entry::new(&packet, units.len());
                if entry.len == 0 {
                    return;
                }
                let mut state = self.state.lock().unwrap();
                if state.waiting && !entry.key {
                    return;
                }
                state.waiting = false;
                if entry.key {
                    state.video.close_group();
                }
                state.video.push(entry, units.pieces(packet.data));
                self.trim(state);
            }
            Some(StreamInfo::Audio { .. }) => {
                let entry = Entry::new(&packet, packet.data.len());
                let mut state = self.state.lock().unwrap();
                let open = state.audio.open.entries.first();
                if open.is_some_and(|first| entry.pts - first.pts >= SECOND) {
                    state.audio.close_group();
                }
                state.audio.push(entry, std::iter::once(packet.data));
                self.trim(state);
            }
            None => {}
        }
    }

    /// Lets the oldest groups go and wakes the thread for the disk.
    fn trim(&self, mut state: MutexGuard<State>) {
        let wanted = state
            .end()
            .saturating_sub((self.limits.seconds as f64 * 1e9) as Time);
        while let (Some(next), Some(front)) = (state.video.next_start(), state.video.groups.front())
        {
            if next > wanted && front.end + HOLE >= wanted {
                break;
            }
            state.video.pop_front();
        }
        while state.memory_bytes() > self.limits.memory_bytes {
            if !state.video.groups.is_empty() {
                state.video.pop_front();
            } else if !state.audio.groups.is_empty() {
                state.audio.pop_front();
            } else {
                // A single group that does not fit. The next one may.
                state.video.clear();
                state.waiting = true;
                break;
            }
        }
        let needed = if state.video.is_empty() {
            state.audio.open.end.saturating_sub(2 * SECOND)
        } else {
            state.video.start() - LEAD_IN
        };
        while state.audio.groups.front().is_some_and(|g| g.end <= needed) {
            state.audio.pop_front();
        }
        let wake = self.limits.spill.is_some() && state.memory_bytes() > self.high_water();
        drop(state);
        if wake {
            self.wake.notify_one();
        }
    }

    /// Above this, memory is moved to the disk. The rest is for the time that a busy disk needs.
    fn high_water(&self) -> u64 {
        self.limits.memory_bytes / 4 * 3
    }

    /// The thread that writes the ring file.
    fn spill(&self) {
        let Some(folder) = &self.limits.spill else {
            return;
        };
        quietly(|| ring::clean(folder));
        let batch = ((self.high_water() / BLOCK as u64 / 4) as usize).clamp(1, BATCH);
        let mut state = self.state.lock().unwrap();
        loop {
            let blocks = if state.memory_bytes() > self.high_water() {
                state.oldest(batch)
            } else {
                Vec::new()
            };
            if state.stop {
                return;
            }
            if blocks.is_empty() {
                state = self.wake.wait(state).unwrap();
                continue;
            }
            let ring = state.ring.clone();
            let places = state.places(self.limits.seconds, self.high_water());
            drop(state);

            let ring = match ring {
                Some(ring) => Ok(ring),
                None => quietly(|| Ring::create(folder, places)),
            };
            let result = ring.and_then(|ring| Ok((store(&ring, &blocks)?, ring)));
            let (slots, result) = match result {
                Ok((slots, ring)) => (slots, Ok(ring)),
                Err(error) => (Vec::new(), Err(error)),
            };

            state = self.state.lock().unwrap();
            for (block, slot) in blocks.iter().zip(slots) {
                let lane = if block.audio {
                    &mut state.audio
                } else {
                    &mut state.video
                };
                lane.moved(block.number, slot);
            }
            // Giving the memory back takes a moment, so nobody has to wait for that.
            drop(state);
            drop(blocks);
            state = self.state.lock().unwrap();
            match result {
                Ok(ring) if !state.stop => state.ring = Some(ring),
                Ok(_) => return,
                Err(_) => {
                    let waited = self.wake.wait_timeout_while(state, RETRY, |s| !s.stop);
                    state = waited.unwrap().0;
                }
            }
        }
    }
}

/// A block on its way to the disk.
struct Leaving {
    audio: bool,
    number: u64,
    data: Arc<Block>,
}

/// Writes the blocks and says where they are. If not all fit, these are only the first ones.
fn store(ring: &Arc<Ring>, blocks: &[Leaving]) -> io::Result<Vec<Slot>> {
    // Taking and giving back places needs a lock that the capture threads take too.
    let mut slots = Vec::with_capacity(blocks.len());
    for _ in blocks {
        match ring.take() {
            Ok(slot) => slots.push(slot),
            Err(_) if !slots.is_empty() => break,
            Err(error) => return Err(error),
        }
    }
    let mut written = 0;
    let result = quietly(|| {
        for (slot, block) in slots.iter().zip(blocks) {
            slot.write(&block.data)?;
            written += 1;
        }
        Ok(())
    });
    slots.truncate(written);
    match result {
        Err(error) if slots.is_empty() => Err(error),
        _ => Ok(slots),
    }
}

impl State {
    /// The newest moment.
    fn end(&self) -> Time {
        let end = |lane: &Lane| {
            let closed = lane.groups.back().map_or(Time::MIN, |g| g.end);
            closed.max(lane.open.end)
        };
        let (video, audio) = (end(&self.video), end(&self.audio));
        if audio > video.saturating_add(STILL) && !self.video.is_empty() {
            audio
        } else {
            video
        }
    }

    fn covered(&self) -> Time {
        if self.video.is_empty() {
            0
        } else {
            self.end() - self.video.start()
        }
    }

    fn memory_bytes(&self) -> u64 {
        self.video.memory_bytes() + self.audio.memory_bytes()
    }

    /// The `count` oldest blocks in memory, in the order of their times.
    fn oldest(&self, count: usize) -> Vec<Leaving> {
        let mut video = self.video.in_memory().peekable();
        let mut audio = self.audio.in_memory().peekable();
        let mut oldest = Vec::with_capacity(count);
        while oldest.len() < count {
            let sound_first = match (video.peek(), audio.peek()) {
                (Some(v), Some(a)) => a.1 < v.1,
                (None, Some(_)) => true,
                (_, None) => false,
            };
            let next = if sound_first {
                audio.next()
            } else {
                video.next()
            };
            let Some((number, _, block)) = next else {
                break;
            };
            oldest.push(Leaving {
                audio: sound_first,
                number,
                data: block.clone(),
            });
        }
        oldest
    }

    /// How many blocks the file needs, going by what was recorded so far.
    fn places(&self, seconds: f32, in_memory: u64) -> u32 {
        let covered = (self.covered() as f64 / 1e9).max(1.0);
        let rate = (self.video.data_bytes() + self.audio.data_bytes()) as f64 / covered;
        let total = rate * (seconds as f64 + 4.0) * 1.1;
        ((total - in_memory as f64).max(0.0) / BLOCK as f64) as u32 + 2 * BATCH as u32
    }
}

/// A part of a [`Replay`] that stays as it is while the replay goes on. It holds on to memory, so drop it soon.
pub struct Snapshot {
    streams: Arc<[StreamInfo]>,
    headers: Option<Arc<Headers>>,
    video: Span,
    audio: Span,
    end: Time,
}

impl Snapshot {
    /// Writes an MP4 with the index in front. Blocks until it is complete, and replaces a file of that name.
    pub fn save(&self, path: &Path) -> io::Result<SavedFile> {
        let Some(headers) = &self.headers else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "nothing was recorded yet",
            ));
        };
        let source = Source {
            streams: &self.streams,
            headers,
            video: &self.video,
            audio: &self.audio,
            end: self.end,
        };
        let mut result = source.save(0, path);
        if matches!(result, Err(Problem::Reading(_))) {
            // The disk with the older part is gone. The newer part is still worth saving.
            if let Some(from) = self.first_in_memory() {
                result = source.save(from, path);
            }
        }
        result.map_err(|problem| match problem {
            Problem::Reading(error) | Problem::Writing(error) => error,
        })
    }

    /// The first group of pictures that, with its sound, needs nothing from the disk.
    fn first_in_memory(&self) -> Option<usize> {
        let video = self.video.first_in_memory()?;
        let sound = match self.audio.first_in_memory() {
            Some(0) => Time::MIN,
            Some(group) => self.audio.groups[group].start() + LEAD_IN,
            None if self.audio.groups.is_empty() => Time::MIN,
            None => return None,
        };
        let groups = self.video.groups.iter().skip(video);
        Some(video + groups.take_while(|g| g.start() < sound).count())
    }
}
