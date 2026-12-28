//! The thread that records all sounds, and the sounds of programs.
//!
//! The system hands over blocks of sound on threads of its own. They only go into an [`Inbox`]. Everything
//! else happens here, ten times per second for all tracks at once.

use super::{
    aac::Aac,
    content::Content,
    microphone,
    plan::{self, pairs, pairs_of_mixed, What, RATE},
    recorder::Ready,
    stream::{smallest, Stream},
    system::{now, runs, time, Bell},
};
use crate::{
    sink::Sink,
    timeline::{stretch, Timeline},
    CaptureError,
};
use objc2::rc::autoreleasepool;
use objc2_core_audio_types::{kAudioFormatFlagIsFloat, AudioBuffer, AudioBufferList};
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMSampleBuffer};
use objc2_screen_capture_kit::SCStreamOutputType;
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig};
use snapclutch_replay::{AudioCodec, Packet, StreamInfo, Time};
use std::{
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};

const SECOND: Time = 1_000_000_000;
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Sound that is not here after this time was silence.
const LATEST: Time = SECOND / 5;
/// Between two looks for a program that is not there, or a better source.
const LOOK_FOR: Time = 5 * SECOND;
const LONGEST_RETRY: Time = 30 * SECOND;

/// Something that can be heard.
pub trait Source {
    /// Hands over what came since the last time: when it was heard, and samples of two channels. `false` when
    /// nothing will come any more.
    fn read(&mut self, take: &mut dyn FnMut(Time, &[f32])) -> bool;
    /// Opening it again would give something better.
    fn is_outdated(&self) -> bool {
        false
    }
}

/// `None` when there is nothing to hear yet, which is no problem.
pub type Open = fn(&What) -> Result<Option<Box<dyn Source>>, CaptureError>;

/// Where threads of the system put blocks of two channels.
#[derive(Default)]
pub struct Inbox {
    blocks: Mutex<Vec<(Time, Vec<f32>)>>,
    lost: AtomicBool,
}

impl Inbox {
    pub fn put(&self, time: Time, samples: Vec<f32>) {
        self.blocks.lock().unwrap().push((time, samples));
    }

    pub fn lose(&self) {
        self.lost.store(true, Relaxed);
    }

    pub fn start_over(&self) {
        self.blocks.lock().unwrap().clear();
        self.lost.store(false, Relaxed);
    }

    /// When the last block was heard, and `false` when it is lost.
    pub fn read(&self, take: &mut dyn FnMut(Time, &[f32])) -> (Option<Time>, bool) {
        let blocks = std::mem::take(&mut *self.blocks.lock().unwrap());
        for (time, samples) in &blocks {
            take(*time, samples);
        }
        (
            blocks.last().map(|(time, _)| *time),
            !self.lost.load(Relaxed),
        )
    }
}

/// What other threads want from this one.
#[derive(Default)]
pub struct Sounds {
    bell: Bell,
    muted: [AtomicBool; 4],
    /// Until when everything was handed on.
    done: Mutex<Time>,
    news: Condvar,
}

fn index(role: AudioRole) -> usize {
    match role {
        AudioRole::Game => 0,
        AudioRole::Mic => 1,
        AudioRole::System => 2,
        AudioRole::App => 3,
    }
}

impl Sounds {
    pub fn mute(&self, role: AudioRole, muted: bool) {
        self.muted[index(role)].store(muted, Relaxed);
    }

    /// Waits until everything that was heard up to now is in the replay.
    pub fn catch_up(&self) {
        let time = now();
        self.bell.ring();
        let done = self.done.lock().unwrap();
        let _ = self.news.wait_timeout_while(done, 2 * LOOK_EVERY, |done| {
            *done < time && !self.bell.is_over()
        });
    }

    pub fn stop(&self) {
        self.bell.end();
    }

    pub fn run(
        &self,
        config: &CaptureConfig,
        sink: &Sink,
        open: Open,
        ready: Ready<Vec<StreamInfo>>,
    ) {
        let start = now();
        let tracks: Result<Vec<Track>, _> = plan::tracks(config)
            .into_iter()
            .enumerate()
            .map(|(index, (config, what))| Track::new(index + 1, config, what, open, start))
            .collect();
        let mut tracks = match tracks {
            Ok(tracks) => tracks,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        let streams = tracks.iter().map(Track::stream).collect();
        if ready.send(Ok(streams)).is_err() || tracks.is_empty() {
            // Nobody has to wait for sound then.
            self.bell.end();
            return;
        }
        while self.bell.wait(LOOK_EVERY) {
            let time = now();
            autoreleasepool(|_| {
                for track in &mut tracks {
                    let muted = self.muted[index(track.config.role)].load(Relaxed);
                    track.advance(time, muted, sink);
                }
            });
            *self.done.lock().unwrap() = time;
            self.news.notify_all();
        }
    }
}

struct Track {
    config: AudioTrackConfig,
    what: What,
    open: Open,
    source: Option<Box<dyn Source>>,
    /// When to look again, and how long to wait after the next failure.
    retry: (Time, Time),
    /// The user knows that it cannot be encoded.
    told: bool,
    output: Output,
}

/// From blocks of sound to packets.
struct Output {
    index: usize,
    timeline: Timeline,
    aac: Aac,
    mixed: Vec<f32>,
    stretched: Vec<f32>,
}

impl Track {
    fn new(
        index: usize,
        config: AudioTrackConfig,
        what: What,
        open: Open,
        start: Time,
    ) -> Result<Self, CaptureError> {
        let mono = config.role == AudioRole::Mic && config.mono;
        Ok(Self {
            config,
            what,
            open,
            source: None,
            retry: (0, SECOND),
            told: false,
            output: Output {
                index,
                timeline: Timeline::new(start, RATE),
                aac: Aac::new(if mono { 1 } else { 2 }, start)?,
                mixed: Vec::new(),
                stretched: Vec::new(),
            },
        })
    }

    fn stream(&self) -> StreamInfo {
        StreamInfo::Audio {
            role: self.config.role,
            name: plan::title(&self.config),
            rate: RATE,
            channels: self.output.aac.channels() as u16,
            codec: AudioCodec::Aac,
            headers: self.output.aac.headers(),
        }
    }

    fn connect(&mut self, time: Time, sink: &Sink) {
        match (self.open)(&self.what) {
            Ok(source) => {
                self.source = source;
                self.retry = (time + LOOK_FOR, SECOND);
                sink.sound(self.config.role, &plan::title(&self.config), None);
            }
            Err(error) => {
                self.source = None;
                self.retry = (time + self.retry.1, (self.retry.1 * 2).min(LONGEST_RETRY));
                let problem = Some(error.to_string());
                sink.sound(self.config.role, &plan::title(&self.config), problem);
            }
        }
    }

    fn tell(&mut self, sink: &Sink, problem: std::fmt::Arguments) {
        if !std::mem::replace(&mut self.told, true) {
            sink.warn(format!("{} {problem}", plan::title(&self.config)));
        }
    }

    fn advance(&mut self, time: Time, muted: bool, sink: &Sink) {
        if time >= self.retry.0 {
            self.retry.0 = time + LOOK_FOR;
            if self
                .source
                .as_ref()
                .is_none_or(|source| source.is_outdated())
            {
                self.connect(time, sink);
            }
        }
        // Silence costs the encoder next to nothing.
        let volume = if muted || !sink.is_wanted() {
            0.0
        } else {
            self.config.volume
        };
        let mut result = Ok(());
        if let Some(source) = &mut self.source {
            let output = &mut self.output;
            let goes_on = source.read(&mut |time, samples| {
                if let Err(error) = output.push(time, samples, volume, sink) {
                    result = Err(error);
                }
            });
            if !goes_on {
                self.source = None;
                self.retry.0 = time + self.retry.1;
            }
        }
        if let Err(error) = result.and_then(|()| self.output.fill(time - LATEST, sink)) {
            self.tell(sink, format_args!("cannot be encoded: {error}"));
        }
    }
}

impl Output {
    /// Takes a block of two channels that was heard at `time`.
    fn push(
        &mut self,
        time: Time,
        samples: &[f32],
        volume: f32,
        sink: &Sink,
    ) -> Result<(), CaptureError> {
        let place = self.timeline.place(time, samples.len() / 2);
        self.silence(place.silence, sink)?;
        let samples = &samples[place.skip * 2..];
        self.mixed.clear();
        if self.aac.channels() == 1 {
            let both = samples.as_chunks::<2>().0;
            self.mixed.extend(
                both.iter()
                    .map(|[left, right]| (left + right) * 0.5 * volume),
            );
        } else {
            self.mixed
                .extend(samples.iter().map(|sample| sample * volume));
        }
        let ready = if place.stretch != 0 && !self.mixed.is_empty() {
            self.stretched.clear();
            stretch(
                &self.mixed,
                &mut self.stretched,
                self.aac.channels(),
                place.stretch,
            );
            &self.stretched
        } else {
            &self.mixed
        };
        let index = self.index;
        self.aac.push(ready.iter().copied(), &mut |time, data| {
            sink.push(packet(index, time, data))
        })
    }

    fn silence(&mut self, length: usize, sink: &Sink) -> Result<(), CaptureError> {
        let index = self.index;
        let zeros = std::iter::repeat_n(0.0, length * self.aac.channels());
        self.aac.push(zeros, &mut |time, data| {
            sink.push(packet(index, time, data))
        })
    }

    fn fill(&mut self, until: Time, sink: &Sink) -> Result<(), CaptureError> {
        let length = self.timeline.fill(until);
        self.silence(length, sink)
    }
}

fn packet(stream: usize, time: Time, data: &[u8]) -> Packet<'_> {
    Packet {
        stream,
        pts: time,
        dts: time,
        duration: Aac::duration(),
        key: true,
        data,
    }
}

/// Opens what is asked for on this computer.
pub fn open(what: &What) -> Result<Option<Box<dyn Source>>, CaptureError> {
    let content = match what {
        What::Microphone(device) => return microphone::open(device.as_deref()).map(Some),
        _ => Content::now()?,
    };
    let (programs, looks_for) = match what {
        What::Program(process) | What::AllBut(Some(process)) => {
            (content.program(*process), Some(*process))
        }
        What::App(name) => (content.program_called(name), None),
        What::AllBut(None) | What::Microphone(_) => (Vec::new(), None),
    };
    let filter = match what {
        What::AllBut(_) => content.sound_without(&programs)?,
        // The window server does not know it yet, or it does not run.
        _ if programs.is_empty() => return Ok(None),
        _ => content.sound_of(&programs)?,
    };
    let inbox = Arc::new(Inbox::default());
    let (own, end) = (inbox.clone(), inbox.clone());
    let settings = smallest();
    unsafe {
        settings.setCapturesAudio(true);
        settings.setSampleRate(RATE as isize);
        settings.setChannelCount(2);
        settings.setExcludesCurrentProcessAudio(true);
    }
    let take = move |sample: &CMSampleBuffer| {
        if let Some((time, _, samples)) = heard(sample) {
            own.put(time, samples);
        }
    };
    let stream = Stream::open(
        &filter,
        &settings,
        SCStreamOutputType::Audio,
        take,
        move |_| end.lose(),
    )?;
    Ok(Some(Box::new(Programs {
        looks_for: looks_for.filter(|_| programs.is_empty()),
        processes: programs
            .iter()
            .map(|program| unsafe { program.processID() } as u32)
            .collect(),
        inbox,
        _stream: stream,
    })))
}

/// The sound of some programs, or of all others.
struct Programs {
    processes: Vec<u32>,
    /// Should be left out, but was not there yet.
    looks_for: Option<u32>,
    inbox: Arc<Inbox>,
    _stream: Stream,
}

impl Source for Programs {
    fn read(&mut self, take: &mut dyn FnMut(Time, &[f32])) -> bool {
        self.inbox.read(take).1
    }

    fn is_outdated(&self) -> bool {
        if !self.processes.is_empty() {
            // One that starts again is another program for the system.
            return !self.processes.iter().any(|process| runs(*process));
        }
        self.looks_for.is_some_and(|process| {
            let content = Content::now();
            content.is_ok_and(|content| !content.program(process).is_empty())
        })
    }
}

/// When a block was heard, its rate, and its samples in two channels.
pub fn heard(sample: &CMSampleBuffer) -> Option<(Time, u32, Vec<f32>)> {
    const MOST: usize = 16;
    /// The list of the system ends with an array of any length.
    #[repr(C)]
    struct List {
        first: AudioBufferList,
        more: [AudioBuffer; MOST - 1],
    }
    let time = time(unsafe { sample.presentation_time_stamp() })?;
    let format = unsafe { sample.format_description() }?;
    let format = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref() }?;
    let mut list: List = unsafe { std::mem::zeroed() };
    let mut block = null_mut();
    let status = unsafe {
        let (first, size) = ((&raw mut list).cast(), size_of::<List>());
        sample.audio_buffer_list_with_retained_block_buffer(
            null_mut(),
            first,
            size,
            None,
            None,
            0,
            &mut block,
        )
    };
    // It owns the memory that the list points to.
    let _block = std::ptr::NonNull::new(block)
        .map(|block| unsafe { objc2_core_foundation::CFRetained::from_raw(block) })
        .filter(|_| status == 0)?;
    let count = (list.first.mNumberBuffers as usize).min(MOST);
    let buffers = unsafe {
        std::slice::from_raw_parts(
            (&raw const list.first.mBuffers).cast::<AudioBuffer>(),
            count,
        )
    };
    let is_float = format.mFormatFlags & kAudioFormatFlagIsFloat != 0;
    let whole: Vec<Vec<f32>>;
    let channels: Vec<&[f32]> = match format.mBitsPerChannel {
        32 if is_float => buffers
            .iter()
            .map(|buffer| unsafe { samples(buffer) })
            .collect(),
        16 if !is_float => {
            let small = |sample: &i16| *sample as f32 / 32768.0;
            let read = |buffer| {
                unsafe { samples::<i16>(buffer) }
                    .iter()
                    .map(small)
                    .collect()
            };
            whole = buffers.iter().map(read).collect();
            whole.iter().map(Vec::as_slice).collect()
        }
        _ => return None,
    };
    let mut out = Vec::new();
    match channels[..] {
        [mixed] => pairs_of_mixed(mixed, buffers[0].mNumberChannels as usize, &mut out),
        _ => pairs(&channels, &mut out),
    }
    Some((time, format.mSampleRate as u32, out))
}

/// # Safety
/// The buffer has to hold samples of this kind, or nothing.
unsafe fn samples<T>(buffer: &AudioBuffer) -> &[T] {
    if buffer.mData.is_null() {
        return &[];
    }
    let length = buffer.mDataByteSize as usize / size_of::<T>();
    unsafe { std::slice::from_raw_parts(buffer.mData.cast(), length) }
}
