//! What you hear in your headphones.

use crate::{
    devices::{self, Direction, OpenStream},
    outlet::{AtomicF32, Outlet, Voice},
    resample::Resampler,
    soft_clip, Limiter, RATE,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// An unused output stream is closed after this long, so an idle app costs nothing.
const LINGER: Duration = Duration::from_secs(45);
const RETRY: Duration = Duration::from_secs(2);

pub struct Monitor {
    device: Option<String>,
    stream: Option<OpenStream>,
    inbox: Option<Producer<Voice>>,
    retired: Option<Consumer<Voice>>,
    level: Arc<AtomicF32>,
    last_used: Instant,
    last_failure: Option<Instant>,
}

impl Monitor {
    pub fn new(level: Arc<AtomicF32>) -> Self {
        Self {
            device: None,
            stream: None,
            inbox: None,
            retired: None,
            level,
            last_used: Instant::now(),
            last_failure: None,
        }
    }

    pub fn set_device(&mut self, device: Option<String>) {
        if device != self.device {
            self.device = device;
            self.close();
            self.last_failure = None;
        }
    }

    pub fn play(&mut self, voice: Voice) -> bool {
        self.last_used = Instant::now();
        if self.stream.is_none() && !self.open() {
            return false;
        }
        self.inbox
            .as_mut()
            .is_some_and(|inbox| inbox.push(voice).is_ok())
    }

    pub fn is_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Regular upkeep. Returns false when the device disappeared under a running sound.
    pub fn tend(&mut self, in_use: bool) -> bool {
        if let Some(retired) = &mut self.retired {
            while retired.pop().is_ok() {}
        }
        if in_use {
            self.last_used = Instant::now();
        }
        let lost = self.stream.as_ref().is_some_and(OpenStream::is_lost);
        if lost || self.last_used.elapsed() > LINGER {
            self.close();
        }
        !lost
    }

    fn close(&mut self) {
        self.stream = None;
        self.inbox = None;
        self.retired = None;
    }

    fn open(&mut self) -> bool {
        if self.last_failure.is_some_and(|at| at.elapsed() < RETRY) {
            return false;
        }
        // A device that was unplugged falls back to whatever the system uses now.
        let device = devices::find(self.device.as_deref(), Direction::Output)
            .or_else(|| devices::find(None, Direction::Output));
        let (inbox_tx, inbox_rx) = RingBuffer::new(64);
        let (retired_tx, retired_rx) = RingBuffer::new(64);
        let level = self.level.clone();
        let opened = device.and_then(|device| {
            devices::open_output(&device, |rate| mixer(rate, inbox_rx, retired_tx, level)).ok()
        });
        self.last_failure = opened.is_none().then(Instant::now);
        self.stream = opened;
        self.inbox = Some(inbox_tx);
        self.retired = Some(retired_rx);
        self.stream.is_some()
    }
}

/// Builds the audio callback. Everything it needs is allocated here.
fn mixer(
    rate: u32,
    mut inbox: Consumer<Voice>,
    mut retired: Producer<Voice>,
    level: Arc<AtomicF32>,
) -> impl FnMut(&mut [f32]) + Send + 'static {
    let mut outlet = Outlet::new();
    let mut resampler = (rate != RATE).then(|| Resampler::<2>::new(RATE as f64, rate as f64));
    let mut chunk = [0.0f32; 128];
    let mut position = chunk.len();
    let mut limiter = Limiter::new(rate);
    move |out| {
        while let Ok(voice) = inbox.pop() {
            outlet.add(voice);
        }
        let mut mix = |out: &mut [f32]| outlet.mix(out, |voice| drop(retired.push(voice)));
        match &mut resampler {
            None => mix(out),
            Some(resampler) => {
                for frame in out.as_chunks_mut::<2>().0 {
                    while resampler.hungry() {
                        if position == chunk.len() {
                            chunk.fill(0.0);
                            mix(&mut chunk);
                            position = 0;
                        }
                        resampler.push([chunk[position], chunk[position + 1]]);
                        position += 2;
                    }
                    frame.copy_from_slice(&resampler.pop());
                }
            }
        }
        limiter.stereo(out);
        let mut peak = 0.0f32;
        for sample in out.iter_mut() {
            *sample = soft_clip(*sample);
            peak = peak.max(sample.abs());
        }
        level.raise(peak);
    }
}
