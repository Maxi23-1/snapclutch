//! The thread that records all sounds.
//!
//! Windows stamps every block with its time and keeps it for a while. So one look now and then is enough for all
//! tracks, instead of a thread for each that wakes up a hundred times per second.

mod aac;
mod programs;
mod wasapi;

use super::system::{now, other, wait, Com, Event, OnTime, Timer};
use crate::{
    sink::Sink,
    timeline::{stretch, Timeline},
    CaptureError,
};
use aac::{Aac, RATE};
use programs::Program;
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Target};
use snapclutch_replay::{AudioCodec, Packet, StreamInfo, Time};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::SyncSender,
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
use wasapi::{Devices, Stream, What};

const SECOND: Time = 1_000_000_000;
/// The sound of programs is only kept for 30 ms, whatever we ask for. What is older is lost.
const LOOK_EVERY: Time = SECOND * 15 / 1000;
/// A microphone keeps a second, and without any stream there is only silence to write.
const LOOK_SELDOM: Time = SECOND / 10;
/// Sound that is not here after this time was silence.
const LATEST: Time = SECOND * 6 / 100;
/// The same for microphones. Wireless and virtual ones need much longer than the sound of programs.
const LATEST_MICROPHONE: Time = SECOND / 4;
/// A silence that is longer has a hole instead of packets. It means that the computer slept.
const LONGEST_SILENCE: usize = 60 * RATE as usize;
/// Between two looks for a program that is not running.
const LOOK_FOR_PROGRAM: Time = 3 * SECOND;
const LONGEST_RETRY: Time = 30 * SECOND;

/// What other threads want from this one.
pub struct Orders {
    pub stop: AtomicBool,
    pub wake: Arc<Event>,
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

impl Orders {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            stop: AtomicBool::new(false),
            wake: Arc::new(Event::new()?),
            muted: Default::default(),
            done: Mutex::new(0),
            news: Condvar::new(),
        })
    }

    pub fn mute(&self, role: AudioRole, muted: bool) {
        self.muted[index(role)].store(muted, Relaxed);
    }

    /// Waits until everything that was heard up to now is in the replay.
    pub fn catch_up(&self) {
        let time = now();
        self.wake.set();
        let done = self.done.lock().unwrap();
        let patience = Duration::from_millis(200);
        let _ = self.news.wait_timeout_while(done, patience, |done| {
            *done < time && !self.stop.load(Relaxed)
        });
    }
}

pub type Ready = SyncSender<Result<Vec<StreamInfo>, CaptureError>>;

pub fn run(config: CaptureConfig, sink: Arc<Sink>, orders: Arc<Orders>, ready: Ready) {
    let _com = Com::new();
    let _on_time = OnTime::sound();
    let start = now();
    let tracks: Result<Vec<Track>, _> = plan(&config)
        .into_iter()
        .enumerate()
        .map(|(index, (config, wanted))| Track::new(index + 1, config, wanted, start))
        .collect();
    // What they are does not depend on whether they can be heard already, so nobody has to wait for that.
    let mut tracks = match tracks {
        Ok(tracks) => tracks,
        Err(error) => {
            let _ = ready.send(Err(other(error)));
            return;
        }
    };
    let streams = tracks.iter().map(Track::stream).collect();
    if ready.send(Ok(streams)).is_err() || tracks.is_empty() {
        return;
    }
    let timer = match Timer::new() {
        Ok(timer) => timer,
        Err(error) => return sink.warn(format!("Sound is not recorded: {}", other(error))),
    };
    // Without it a new microphone is only noticed when the old one fails.
    let devices = Devices::new(orders.wake.clone()).ok();
    let mut default = devices.as_ref().and_then(Devices::default_microphone);

    while !orders.stop.load(Relaxed) {
        let hurry = tracks.iter().any(Track::is_in_a_hurry);
        let pause = if hurry { LOOK_EVERY } else { LOOK_SELDOM };
        // The usual clock ticks every 16 ms, which would be too late every time.
        wait(&[orders.wake.handle(), timer.start(pause)], u32::MAX);
        if let Some(devices) = devices.as_ref().filter(|devices| devices.changed()) {
            let preferred = devices.default_microphone();
            let changed = preferred != default;
            default = preferred;
            for track in &mut tracks {
                track.devices_changed(changed);
            }
        }
        let time = now();
        for track in &mut tracks {
            let muted = orders.muted[index(track.config.role)].load(Relaxed);
            track.advance(time, muted, &sink);
        }
        *orders.done.lock().unwrap() = time;
        orders.news.notify_all();
    }
}

/// Where the sound of a track comes from.
enum Wanted {
    Fixed(What),
    /// A program that may start later and more than once.
    Program(String),
}

/// The tracks that make sense: a track for the game only if there is one.
fn plan(config: &CaptureConfig) -> Vec<(AudioTrackConfig, Wanted)> {
    let game = config.game_process.or(match config.target {
        Target::Window { process, .. } if process != 0 => Some(process),
        _ => None,
    });
    config
        .audio
        .iter()
        .filter(|track| track.enabled)
        .filter_map(|track| {
            let wanted = match track.role {
                AudioRole::Game => Wanted::Fixed(What::Program(game?)),
                // Without a game nothing is left out but our own sounds, such as the one after saving.
                AudioRole::System => {
                    Wanted::Fixed(What::AllBut(game.unwrap_or(std::process::id())))
                }
                AudioRole::Mic => Wanted::Fixed(What::Microphone(track.device.clone())),
                AudioRole::App => {
                    Wanted::Program(track.program.clone().filter(|name| !name.is_empty())?)
                }
            };
            Some((track.clone(), wanted))
        })
        .collect()
}

struct Track {
    config: AudioTrackConfig,
    wanted: Wanted,
    program: Option<Program>,
    stream: Option<Stream>,
    /// When to try again while there is no stream, and how long to wait after that.
    retry: (Time, Time),
    /// The user knows that it does not work.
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
        wanted: Wanted,
        start: Time,
    ) -> windows::core::Result<Self> {
        let mono = config.role == AudioRole::Mic && config.mono;
        Ok(Self {
            config,
            wanted,
            program: None,
            stream: None,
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

    fn is_microphone(&self) -> bool {
        matches!(self.wanted, Wanted::Fixed(What::Microphone(_)))
    }

    fn is_in_a_hurry(&self) -> bool {
        self.stream.is_some() && !self.is_microphone()
    }

    /// How long to wait for sound before it counts as silence.
    fn patience(&self) -> Time {
        if self.stream.is_some() && self.is_microphone() {
            LATEST_MICROPHONE
        } else {
            LATEST
        }
    }

    fn name(&self) -> String {
        match self.config.role {
            AudioRole::Game => "Game".into(),
            AudioRole::Mic => "Microphone".into(),
            AudioRole::System => "System".into(),
            AudioRole::App => {
                let program = self.config.program.as_deref().unwrap_or("App");
                let stem = std::path::Path::new(program).file_stem();
                stem.unwrap_or_default().to_string_lossy().into_owned()
            }
        }
    }

    fn stream(&self) -> StreamInfo {
        StreamInfo::Audio {
            role: self.config.role,
            name: self.name(),
            rate: RATE,
            channels: self.output.aac.channels() as u16,
            codec: AudioCodec::Aac,
            headers: self.output.aac.headers.clone(),
        }
    }

    fn connect(&mut self, sink: &Sink) {
        let what = match &self.wanted {
            Wanted::Fixed(what) => what.clone(),
            Wanted::Program(name) => {
                self.program = Program::find(name);
                match &self.program {
                    Some(program) => What::Program(program.id),
                    // Not running is normal and no reason for a warning.
                    None => {
                        self.retry.0 = now() + LOOK_FOR_PROGRAM;
                        return;
                    }
                }
            }
        };
        match Stream::open(&what) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.retry.1 = SECOND;
                self.told = false;
            }
            Err(error) => {
                self.retry = (now() + self.retry.1, (self.retry.1 * 2).min(LONGEST_RETRY));
                if !std::mem::replace(&mut self.told, true) {
                    sink.warn(format!("{} is not recorded: {}", self.name(), other(error)));
                }
            }
        }
    }

    fn devices_changed(&mut self, default_changed: bool) {
        let Wanted::Fixed(What::Microphone(id)) = &self.wanted else {
            return;
        };
        if id.is_none() && default_changed {
            self.stream = None;
        }
        // Perhaps the missing one is back.
        self.retry = (0, SECOND);
    }

    fn advance(&mut self, time: Time, muted: bool, sink: &Sink) {
        if self.program.as_ref().is_some_and(|program| !program.runs()) {
            (self.program, self.stream) = (None, None);
        }
        if self.stream.is_none() && time >= self.retry.0 {
            self.connect(sink);
        }
        // Silence costs the encoder nothing.
        let volume = if muted || !sink.is_wanted() {
            0.0
        } else {
            self.config.volume
        };
        let mut result = Ok(());
        if let Some(stream) = &self.stream {
            let output = &mut self.output;
            let read = stream.read(&mut |time, samples| {
                if let Err(error) = output.push(time, samples, volume, sink) {
                    result = Err(error);
                }
            });
            if read.is_err() {
                // Unplugged, or the sound service restarts. What comes next says whether that is a problem.
                self.stream = None;
                self.retry = (0, SECOND);
            }
        }
        let until = time - self.patience();
        if let Err(error) = result.and_then(|()| self.output.fill(until, sink)) {
            if !std::mem::replace(&mut self.told, true) {
                sink.warn(format!(
                    "{} cannot be encoded: {}",
                    self.name(),
                    other(error)
                ));
            }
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
    ) -> windows::core::Result<()> {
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
            let channels = self.aac.channels();
            stretch(&self.mixed, &mut self.stretched, channels, place.stretch);
            &self.stretched
        } else {
            &self.mixed
        };
        let index = self.index;
        self.aac.push(ready.iter().copied(), &mut |time, data| {
            sink.push(packet(index, time, data))
        })
    }

    fn silence(&mut self, length: usize, sink: &Sink) -> windows::core::Result<()> {
        if length > LONGEST_SILENCE {
            // What is still inside the encoder has to come out first.
            self.silence(LONGEST_SILENCE / 60, sink)?;
            let rest = self.aac.skip(length - LONGEST_SILENCE / 60);
            return self.silence(rest, sink);
        }
        let index = self.index;
        let zeros = std::iter::repeat_n(0.0, length * self.aac.channels());
        self.aac.push(zeros, &mut |time, data| {
            sink.push(packet(index, time, data))
        })
    }

    fn fill(&mut self, until: Time, sink: &Sink) -> windows::core::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(config: &CaptureConfig) -> Vec<AudioRole> {
        plan(config).iter().map(|(track, _)| track.role).collect()
    }

    #[test]
    fn a_track_for_the_game_needs_a_game() {
        let mut config = CaptureConfig::default();
        assert_eq!(roles(&config), [AudioRole::Mic, AudioRole::System]);
        config.target = Target::Window {
            window: 1,
            process: 7,
        };
        let tracks = plan(&config);
        assert!(matches!(tracks[0].1, Wanted::Fixed(What::Program(7))));
        assert!(matches!(tracks[2].1, Wanted::Fixed(What::AllBut(7))));
        config.game_process = Some(8);
        assert!(matches!(
            plan(&config)[0].1,
            Wanted::Fixed(What::Program(8))
        ));
    }

    #[test]
    fn a_track_for_a_program_needs_its_name() {
        let track = |program: Option<&str>| CaptureConfig {
            audio: vec![AudioTrackConfig {
                role: AudioRole::App,
                program: program.map(Into::into),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(plan(&track(None)).is_empty());
        assert_eq!(roles(&track(Some("Discord.exe"))), [AudioRole::App]);
    }
}
