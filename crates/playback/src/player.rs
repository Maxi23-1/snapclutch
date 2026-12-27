//! Keeps every playing sound's rings full, on one thread that sleeps when nothing plays.

use crate::{
    decode::Decoder,
    feed::Shared,
    monitor::Monitor,
    outlet::{Voice, VoiceControl},
    priority, Event, NowPlaying, Play, RATE,
};
use rtrb::{Producer, RingBuffer};
use std::{
    path::PathBuf,
    sync::{
        atomic::Ordering::*,
        mpsc::{Receiver, RecvTimeoutError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// Audio decoded ahead of time, per sound.
const AHEAD_SECONDS: f32 = 0.4;
/// Rings are topped up this often while something plays.
const TICK: Duration = Duration::from_millis(40);
/// A sound nobody has pulled for this long is over: there is no device to play it on.
const UNHEARD: Duration = Duration::from_millis(1500);

/// Where a playing sound comes from: a file, or something that is made while it plays.
pub trait Stream: Send {
    /// Appends the next stretch of interleaved stereo at [`RATE`]. False at the end.
    fn next(&mut self, out: &mut Vec<f32>) -> bool;
    /// False if it cannot go there.
    fn seek(&mut self, seconds: f32) -> bool;
    /// Seconds that are made ahead of time. Changes are heard this much later. Where that turns out
    /// to be too little, more is made.
    fn ahead(&self) -> f32 {
        AHEAD_SECONDS
    }
    /// The moment that is heard after `seconds`, for streams that go around in circles.
    fn moment(&self, seconds: f32) -> f32 {
        seconds
    }
}

impl Stream for Decoder {
    fn next(&mut self, out: &mut Vec<f32>) -> bool {
        matches!(Decoder::next(self, out), Ok(true))
    }

    fn seek(&mut self, seconds: f32) -> bool {
        Decoder::seek(self, seconds).is_ok()
    }
}

/// How long before a cue this thread stops waiting for its regular turn.
const CLOSE: Duration = Duration::from_millis(5);

/// Seconds left of a sound once it has reached its cue, which is `before` seconds from the end.
fn due(position: f32, duration: f32, before: f32) -> Option<f32> {
    let left = (duration - position).max(0.0);
    (duration > 0.0 && left <= before + CLOSE.as_secs_f32()).then_some(left)
}

pub enum PlayerMessage {
    /// The number is a fade at the start, in seconds.
    Play(u64, Play, f32),
    /// Made live by somebody else, until it is closed.
    Feed(Arc<Shared>),
    /// Instead of the file named in it.
    PlayStream(u64, Play, Box<dyn Stream>),
    Stop {
        id: u64,
        fade: f32,
    },
    StopSound {
        sound: String,
        fade: f32,
    },
    StopAll {
        fade: f32,
    },
    Pause(u64, bool),
    Loop(u64, bool),
    /// Ends a sound with a long fade, which goes on while the next one plays.
    FadeOut(u64, f32),
    /// Asks for an [`Event::Cue`] this many seconds before the end, or no longer.
    Cue(u64, Option<f32>),
    Seek(u64, f32),
    SoundGain {
        sound: String,
        gain: f32,
    },
    Volume(f32),
    Output(Option<String>),
    Quit,
}

/// A sound on its way to the outlet.
struct Feed {
    ring: Producer<f32>,
    control: Arc<VoiceControl>,
}

struct Playing {
    id: u64,
    sound: String,
    path: PathBuf,
    gain: f32,
    duration: f32,
    looping: bool,
    paused: bool,
    /// Gone as soon as the sound is stopped, so that its file can be deleted.
    stream: Option<Box<dyn Stream>>,
    /// The stream has nothing more to give.
    over: bool,
    pending: Vec<f32>,
    /// Gone while there is no device to play on.
    feed: Option<Feed>,
    /// Seconds to keep in the ring.
    ahead: f32,
    /// Where in the file the current feed started.
    origin: f32,
    last_heard: (u64, Instant),
    /// For the next start only.
    fade_in: f32,
    /// Fades out for good.
    leaving: bool,
    cue: Option<f32>,
}

pub struct Player {
    pub inbox: Receiver<PlayerMessage>,
    pub monitor: Monitor,
    pub volume: f32,
    pub now: Arc<Mutex<Vec<NowPlaying>>>,
    pub events: Box<dyn Fn(Event) + Send>,
    /// Seconds that this computer was found to need ahead of time.
    pub cushion: f32,
}

impl Player {
    pub fn run(mut self) {
        snapclutch_dsp::prepare_thread();
        priority::raise();
        let mut playing: Vec<Playing> = Vec::new();
        // In here, because only this thread ever uses them.
        let mut feeds: Vec<Arc<Shared>> = Vec::new();
        loop {
            let wait = if !playing.is_empty() || !feeds.is_empty() {
                let shortest = playing.iter().map(|sound| sound.ahead);
                let shortest = shortest.fold(AHEAD_SECONDS, f32::min);
                let regular = TICK.min(Duration::from_secs_f32(shortest / 8.0));
                let cues = playing.iter().filter_map(Playing::until_cue);
                cues.min().map_or(regular, |cue| cue.clamp(CLOSE, regular))
            } else if self.monitor.is_open() {
                Duration::from_secs(1)
            } else {
                Duration::from_secs(3600)
            };
            let first = match self.inbox.recv_timeout(wait) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            for message in first
                .into_iter()
                .chain(self.inbox.try_iter().collect::<Vec<_>>())
            {
                if matches!(message, PlayerMessage::Quit) {
                    return;
                }
                match message {
                    PlayerMessage::Feed(feed) => feeds.push(feed),
                    message => self.receive(message, &mut playing, &feeds),
                }
            }
            feeds.retain(|feed| !feed.is_closed());
            playing.retain_mut(|sound| {
                let alive = sound.fill();
                if !alive {
                    (self.events)(Event::Ended {
                        id: sound.id,
                        sound: sound.sound.clone(),
                    });
                }
                self.cushion = sound.learn().max(self.cushion);
                if let Some(left) = sound.take_cue().filter(|_| alive) {
                    (self.events)(Event::Cue { id: sound.id, left });
                }
                alive
            });
            if !self.monitor.tend(!playing.is_empty() || !feeds.is_empty()) {
                // The headphones went away. Carry on through whatever the system uses now.
                for sound in &mut playing {
                    if sound.feed.take().is_some() {
                        let at = sound.position();
                        self.start(sound, at);
                    }
                }
                feeds.iter().for_each(|feed| feed.unhook());
            }
            for feed in feeds.iter().filter(|feed| !feed.is_hooked()) {
                let voice = feed.hook(self.volume);
                if !self.monitor.play(voice) {
                    feed.unhook();
                }
            }
            self.publish(&playing);
        }
    }

    fn receive(
        &mut self,
        message: PlayerMessage,
        playing: &mut Vec<Playing>,
        feeds: &[Arc<Shared>],
    ) {
        match message {
            PlayerMessage::Play(id, play, fade) => match Decoder::open(&play.path) {
                Ok(decoder) => {
                    let duration = decoder.duration().or(play.duration).unwrap_or(0.0);
                    playing.push(self.begin(id, play, duration, Box::new(decoder), fade));
                }
                Err(error) => (self.events)(Event::Failed {
                    sound: play.sound,
                    reason: error.to_string(),
                }),
            },
            PlayerMessage::PlayStream(id, play, stream) => {
                let duration = play.duration.unwrap_or(0.0);
                playing.push(self.begin(id, play, duration, stream, 0.0));
            }
            PlayerMessage::Stop { id, fade } => playing
                .iter_mut()
                .filter(|p| p.id == id)
                .for_each(|p| p.stop(fade)),
            PlayerMessage::StopSound { sound, fade } => playing
                .iter_mut()
                .filter(|p| p.sound == sound)
                .for_each(|p| p.stop(fade)),
            PlayerMessage::StopAll { fade } => playing.iter_mut().for_each(|p| p.stop(fade)),
            PlayerMessage::Pause(id, paused) => {
                for sound in playing.iter_mut().filter(|p| p.id == id) {
                    sound.paused = paused;
                    sound.last_heard.1 = Instant::now();
                    if let Some(feed) = &sound.feed {
                        feed.control.paused.store(paused, Relaxed);
                    }
                }
            }
            PlayerMessage::Loop(id, looping) => playing
                .iter_mut()
                .filter(|p| p.id == id)
                .for_each(|p| p.looping = looping),
            PlayerMessage::FadeOut(id, seconds) => {
                for sound in playing.iter_mut().filter(|p| p.id == id) {
                    sound.leaving = true;
                    sound.looping = false;
                    if let Some(feed) = &sound.feed {
                        feed.control.fall(seconds);
                    }
                }
            }
            PlayerMessage::Cue(id, before) => playing
                .iter_mut()
                .filter(|p| p.id == id)
                .for_each(|p| p.cue = before),
            PlayerMessage::Seek(id, seconds) => {
                for sound in playing.iter_mut().filter(|p| p.id == id) {
                    if let Some(feed) = &sound.feed {
                        feed.control.stop(0.02);
                    }
                    self.start(sound, seconds);
                }
            }
            PlayerMessage::SoundGain { sound, gain } => {
                for playing in playing.iter_mut().filter(|p| p.sound == sound) {
                    playing.gain = gain;
                    playing.apply(self.volume);
                }
            }
            PlayerMessage::Volume(volume) => {
                self.volume = volume;
                playing.iter().for_each(|p| p.apply(volume));
                feeds.iter().for_each(|feed| feed.set_gain(volume));
            }
            PlayerMessage::Output(device) => {
                self.monitor.set_device(device);
                feeds.iter().for_each(|feed| feed.unhook());
                for sound in playing.iter_mut() {
                    if sound.feed.take().is_some() {
                        let at = sound.position();
                        self.start(sound, at);
                    }
                }
            }
            PlayerMessage::Feed(_) | PlayerMessage::Quit => {}
        }
    }

    fn begin(
        &mut self,
        id: u64,
        play: Play,
        duration: f32,
        stream: Box<dyn Stream>,
        fade_in: f32,
    ) -> Playing {
        let mut sound = Playing {
            id,
            sound: play.sound,
            path: play.path,
            gain: play.gain,
            duration,
            looping: play.looping,
            paused: false,
            stream: Some(stream),
            over: false,
            pending: Vec::new(),
            feed: None,
            ahead: AHEAD_SECONDS,
            origin: 0.0,
            last_heard: (0, Instant::now()),
            fade_in,
            leaving: false,
            cue: None,
        };
        if let Some(stream) = &sound.stream {
            sound.ahead = stream.ahead().max(self.cushion).min(AHEAD_SECONDS);
        }
        self.start(&mut sound, play.start);
        (self.events)(Event::Started {
            id,
            sound: sound.sound.clone(),
        });
        sound
    }

    /// Points a sound at `seconds` and hooks a fresh ring up to the outlet.
    fn start(&mut self, sound: &mut Playing, seconds: f32) {
        if sound.leaving {
            // Its place is taken already.
            return sound.stop(0.0);
        }
        if sound.stream.is_none() {
            let decoder = Decoder::open(&sound.path).ok();
            sound.stream = decoder.map(|decoder| Box::new(decoder) as Box<dyn Stream>);
        }
        if let Some(stream) = &mut sound.stream {
            // It may already be past this point, so even zero needs a seek.
            if seconds > 0.0 || sound.origin > 0.0 || sound.feed.is_some() {
                stream.seek(seconds);
            }
        }
        sound.over = sound.stream.is_none();
        sound.pending.clear();
        sound.origin = seconds;
        sound.last_heard = (0, Instant::now());

        let fade_in = std::mem::take(&mut sound.fade_in);
        let (feed, voice) = feed(sound.gain * self.volume, fade_in);
        feed.control.paused.store(sound.paused, Relaxed);
        sound.feed = Some(feed);
        // Filled before the outlet sees it, so the first block is never short.
        sound.fill();
        if !self.monitor.play(voice) {
            sound.feed = None;
        }
    }

    fn publish(&self, playing: &[Playing]) {
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        now.clear();
        now.extend(playing.iter().map(|sound| NowPlaying {
            id: sound.id,
            sound: sound.sound.clone(),
            position: sound.position(),
            duration: sound.duration,
            paused: sound.paused,
            looping: sound.looping,
        }));
    }
}

fn feed(gain: f32, fade_in: f32) -> (Feed, Voice) {
    let (ring, rx) = RingBuffer::new((RATE as f32 * AHEAD_SECONDS) as usize * 2);
    let control = VoiceControl::new(gain);
    control.rise(fade_in);
    let voice = Voice::new(rx, control.clone());
    (Feed { ring, control }, voice)
}

impl Playing {
    fn frames_played(&self) -> u64 {
        self.feed
            .as_ref()
            .map_or(0, |feed| feed.control.frames_played.load(Relaxed))
    }

    /// The outlet is done with it, or there is none.
    fn is_finished(&self) -> bool {
        self.feed
            .as_ref()
            .is_none_or(|feed| feed.control.finished.load(Acquire))
    }

    fn position(&self) -> f32 {
        let at = self.origin + self.frames_played() as f32 / RATE as f32;
        let at = self.stream.as_ref().map_or(at, |stream| stream.moment(at));
        if self.looping && self.duration > 0.0 {
            at % self.duration
        } else if self.duration > 0.0 {
            at.min(self.duration)
        } else {
            at
        }
    }

    /// How long until the cue, if this sound has one and gets there.
    fn until_cue(&self) -> Option<Duration> {
        let before = self.cue.filter(|_| !self.paused && !self.looping)?;
        let left = self.duration - before - self.position();
        Some(Duration::from_secs_f32(left.max(0.0)))
    }

    /// Seconds left of the sound, once, when it reaches its cue.
    fn take_cue(&mut self) -> Option<f32> {
        let before = self.cue.filter(|_| !self.paused && !self.looping)?;
        let left = due(self.position(), self.duration, before)?;
        self.cue = None;
        Some(left)
    }

    fn stop(&mut self, fade: f32) {
        self.cue = None;
        self.stream = None;
        self.over = true;
        self.looping = false;
        self.paused = false;
        if let Some(feed) = &self.feed {
            feed.control.stop(fade);
        }
    }

    fn apply(&self, volume: f32) {
        if let Some(feed) = &self.feed {
            feed.control.gain.set(self.gain * volume);
        }
    }

    /// Keeps more in the ring after it ran dry. Returns how much, or zero if all is well.
    fn learn(&mut self) -> f32 {
        let dry = |feed: &Feed| feed.control.ran_dry.swap(false, Relaxed);
        if self.over || !self.feed.as_ref().is_some_and(dry) {
            return 0.0;
        }
        self.ahead = (self.ahead * 1.6).min(AHEAD_SECONDS);
        self.ahead
    }

    /// Tops up the ring. Returns false once the sound is over.
    fn fill(&mut self) -> bool {
        if self.leaving && self.is_finished() {
            self.stop(0.02);
        }
        while !self.over && (self.pending.is_empty() || self.deliver()) {
            let Some(stream) = &mut self.stream else {
                break;
            };
            if stream.next(&mut self.pending) {
                continue;
            }
            // One without a length would start over forever.
            self.over = !(self.looping && self.duration > 0.0 && stream.seek(0.0));
        }
        if self.over && (self.pending.is_empty() || self.deliver()) {
            if let Some(feed) = &self.feed {
                feed.control.complete.store(true, Release);
            }
        }

        let played = self.frames_played();
        if played != self.last_heard.0 || self.paused {
            self.last_heard = (played, Instant::now());
        }
        !self.is_finished() && self.last_heard.1.elapsed() <= UNHEARD
    }

    /// Moves pending audio into the ring. True when all of it fitted.
    fn deliver(&mut self) -> bool {
        let Some(feed) = &mut self.feed else {
            return false;
        };
        let wanted = (self.ahead * RATE as f32) as usize * 2;
        let whole = feed.ring.buffer().capacity();
        let missing = wanted.min(whole).saturating_sub(whole - feed.ring.slots());
        let count = missing.min(self.pending.len()) & !1;
        if let Ok(chunk) = feed.ring.write_chunk_uninit(count) {
            chunk.fill_from_iter(self.pending[..count].iter().copied());
        }
        self.pending.drain(..count);
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outlet::Outlet;

    struct Tone;

    impl Stream for Tone {
        fn next(&mut self, out: &mut Vec<f32>) -> bool {
            out.extend([0.5; 1024]);
            true
        }
        fn seek(&mut self, _: f32) -> bool {
            true
        }
        fn ahead(&self) -> f32 {
            0.1
        }
    }

    #[test]
    fn keeps_little_ahead_until_that_was_too_little() {
        let (feed, voice) = feed(1.0, 0.0);
        let mut sound = Playing {
            id: 1,
            sound: String::new(),
            path: PathBuf::new(),
            gain: 1.0,
            duration: 100.0,
            looping: false,
            paused: false,
            stream: Some(Box::new(Tone)),
            over: false,
            pending: Vec::new(),
            feed: Some(feed),
            ahead: Tone.ahead(),
            origin: 0.0,
            last_heard: (0, Instant::now()),
            fade_in: 0.0,
            leaving: false,
            cue: None,
        };
        let mut outlet = Outlet::new();
        outlet.add(voice);
        let queued = |sound: &Playing| {
            let ring = &sound.feed.as_ref().unwrap().ring;
            (ring.buffer().capacity() - ring.slots()) / 2
        };
        for _ in 0..5 {
            assert!(sound.fill());
            assert_eq!(queued(&sound), 4800);
            assert_eq!(sound.learn(), 0.0);
            outlet.mix(&mut [0.0; 960], drop);
        }
        // The feeder came too late once.
        outlet.mix(&mut [0.0; 9600], drop);
        assert!(sound.learn() > 0.15);
        assert!(sound.fill());
        assert_eq!(queued(&sound), 7680);
        assert_eq!(sound.learn(), 0.0);
    }

    #[test]
    fn a_cue_is_due_near_its_moment_and_after_it() {
        assert_eq!(due(6.9, 10.0, 3.0), None);
        assert!(due(6.996, 10.0, 3.0).is_some());
        // Jumped to, or asked for too late: less is left than was asked for.
        assert_eq!(due(9.0, 10.0, 3.0), Some(1.0));
        assert_eq!(due(11.0, 10.0, 3.0), Some(0.0));
        // Nobody knows how long it is.
        assert_eq!(due(1.0, 0.0, 3.0), None);
    }
}
