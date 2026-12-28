//! From pictures to packets: which ones are taken, and what happens when nothing moves.

use super::{
    encode::{Encoder, Settings},
    plan,
    system::Anywhere,
};
use crate::{pace::Pacer, sink::Sink, CaptureError};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use snapclutch_core::{CaptureConfig, EncoderKind};
use snapclutch_replay::{Packet, StreamInfo, Time};
use std::sync::{Arc, Mutex};

/// Pictures inside the encoder. More means that it does not keep up, and each one holds a surface of the
/// screen's few.
const MOST_INSIDE: usize = 4;
/// An encoder that is full for this long does not work on the pictures, it waits for more.
const STUCK: Time = 500_000_000;
/// A picture arrives later than it was shown. A still one is repeated with a time that leaves room for that.
const LATE: Time = 100_000_000;

pub type Picture = Anywhere<CFRetained<CVPixelBuffer>>;

pub struct Pictures {
    sink: Arc<Sink>,
    kinds: &'static [EncoderKind],
    state: Mutex<State>,
}

struct State {
    settings: Settings,
    kind: EncoderKind,
    /// `None` after it failed.
    encoder: Option<Encoder>,
    pacer: Pacer,
    last: Option<Picture>,
    /// Time of the last picture that was encoded.
    sent: Time,
}

fn open(
    kinds: &[EncoderKind],
    settings: &Settings,
    sink: &Arc<Sink>,
) -> Result<(EncoderKind, Encoder), CaptureError> {
    let duration = 1_000_000_000 / settings.fps.max(1) as Time;
    let mut problems = Vec::new();
    for kind in kinds {
        let sink = sink.clone();
        let take = move |time, key, data: &[u8]| {
            sink.push(Packet {
                stream: 0,
                pts: time,
                dts: time,
                duration,
                key,
                data,
            })
        };
        match Encoder::new(*kind, settings, Box::new(take)) {
            Ok(encoder) => return Ok((*kind, encoder)),
            Err(error) => problems.push(error.to_string()),
        }
    }
    Err(CaptureError::NoEncoder(problems.join("; ")))
}

impl Pictures {
    pub fn new(
        config: &CaptureConfig,
        sink: Arc<Sink>,
        size: (u32, u32),
    ) -> Result<Self, CaptureError> {
        let settings = Settings {
            codec: config.codec,
            width: size.0,
            height: size.1,
            fps: config.fps.max(1),
            bitrate: config.bitrate,
            key_interval: config.key_interval,
        };
        let kinds = plan::encoders(config.encoder);
        let (kind, encoder) = open(kinds, &settings, &sink)?;
        Ok(Self {
            sink,
            kinds,
            state: Mutex::new(State {
                pacer: Pacer::new(settings.fps),
                settings,
                kind,
                encoder: Some(encoder),
                last: None,
                sent: 0,
            }),
        })
    }

    pub fn kind(&self) -> EncoderKind {
        self.state.lock().unwrap().kind
    }

    pub fn size(&self) -> (u32, u32) {
        let state = self.state.lock().unwrap();
        (state.settings.width, state.settings.height)
    }

    pub fn stream(&self) -> StreamInfo {
        self.state.lock().unwrap().stream()
    }

    pub fn last(&self) -> Option<Picture> {
        let state = self.state.lock().unwrap();
        state.last.as_ref().map(|last| Anywhere(last.0.clone()))
    }

    /// A new picture that was shown at `time`.
    pub fn take(&self, picture: CFRetained<CVPixelBuffer>, time: Time) {
        let mut state = self.state.lock().unwrap();
        if time <= state.sent {
            return;
        }
        // Kept even when it is not taken, because it may be the one that then stands still.
        state.last = Some(Anywhere(picture));
        if state.pacer.wait(time) == 0 {
            state.pacer.took(time);
            state.encode(time, &self.sink);
        }
    }

    /// Encodes the last picture again when nothing moved, so that a clip can start and end there.
    pub fn repeat(&self, now: Time) {
        let mut state = self.state.lock().unwrap();
        let interval = (state.settings.key_interval * 1e9) as Time;
        let time = now - LATE;
        if state.last.is_some() && time - state.sent >= interval {
            state.encode(time, &self.sink);
        }
    }

    /// Goes on with another size. What the replay holds is lost, because one file has one size.
    pub fn resize(&self, (width, height): (u32, u32)) -> Result<(), CaptureError> {
        let mut state = self.state.lock().unwrap();
        (state.settings.width, state.settings.height) = (width, height);
        state.last = None;
        self.reopen(&mut state)
    }

    /// Opens the encoder again if it failed, which happens after the computer slept.
    pub fn repair(&self) -> Result<(), CaptureError> {
        let mut state = self.state.lock().unwrap();
        match state.encoder {
            Some(_) => Ok(()),
            None => self.reopen(&mut state),
        }
    }

    fn reopen(&self, state: &mut State) -> Result<(), CaptureError> {
        // First, so that none of its packets come after the change.
        state.encoder = None;
        let (kind, encoder) = open(self.kinds, &state.settings, &self.sink)?;
        (state.kind, state.encoder) = (kind, Some(encoder));
        self.sink.begin_video(kind, state.stream());
        Ok(())
    }

    /// Gives the encoder and the last surface back.
    pub fn end(&self) {
        let mut state = self.state.lock().unwrap();
        (state.encoder, state.last) = (None, None);
    }
}

impl State {
    fn stream(&self) -> StreamInfo {
        StreamInfo::Video {
            codec: self.settings.codec,
            width: self.settings.width,
            height: self.settings.height,
            fps: self.settings.fps,
            // They come with every key frame.
            headers: Vec::new(),
            hdr: false,
        }
    }

    fn encode(&mut self, time: Time, sink: &Sink) {
        if !sink.is_wanted() {
            return;
        }
        let (Some(encoder), Some(picture)) = (&self.encoder, &self.last) else {
            return;
        };
        if encoder.inside() >= MOST_INSIDE {
            if time - self.sent < STUCK {
                sink.dropped();
                return;
            }
            encoder.finish();
        }
        match encoder.encode(&picture.0, time, sink.take_key_wish()) {
            Ok(()) => self.sent = time,
            // `repair` tries again.
            Err(_) => self.encoder = None,
        }
    }
}
