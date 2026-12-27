//! The thread that moves pictures from the source to the encoder. It sleeps whenever nothing is due.

use super::{
    convert::{Converter, Overlay},
    d3d::{describe, Device, Usage},
    encode::{self, Encoder, Settings},
    source::{Duplication, Frame, Graphics, Missing, Source, Subject},
    system::{
        now, other, see_real_pixels, set_gpu_priority, wait, Com, Event, GpuPriority, OnTime, Timer,
    },
    target::{find, Found},
};
use crate::{
    pace::Pacer,
    sink::Sink,
    size::{output, Rect},
    CaptureError,
};
use snapclutch_core::{CaptureConfig, Codec, EncoderKind};
use snapclutch_replay::{Packet, StreamInfo, Time};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Sender, SyncSender},
    Arc, Mutex,
};
use windows::Win32::Graphics::Direct3D11::{ID3D11Texture2D, D3D11_BOX};

const SECOND: Time = 1_000_000_000;
/// Between attempts to get a lost source or graphics card back.
const RETRY: Time = SECOND / 2;
/// A driver that is updated is gone for several seconds.
const ATTEMPTS: u32 = 60;

/// What other threads want from this one.
pub struct Orders {
    pub stop: AtomicBool,
    pub wake: Event,
    pub shot: Mutex<Option<Sender<Shot>>>,
}

/// A picture that is on its way to normal memory.
pub struct Shot {
    pub device: Device,
    pub texture: ID3D11Texture2D,
    /// White of normal programs in nits, for HDR.
    pub white: f32,
}

pub type Ready = SyncSender<Result<(EncoderKind, StreamInfo), CaptureError>>;

pub fn run(config: CaptureConfig, sink: Arc<Sink>, orders: Arc<Orders>, ready: Ready) {
    let _com = Com::new();
    let _on_time = OnTime::video();
    see_real_pixels();
    let mut video = match Video::new(&config, sink.clone(), orders.clone()) {
        Ok(video) => video,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok((video.machine.encoder.kind(), video.machine.stream())));
    if let Err(error) = video.work() {
        orders.stop.store(true, Relaxed);
        sink.stopped(error);
    }
}

/// Everything that lives on one graphics card.
struct Machine {
    // Before the device, which it uses until the end.
    encoder: Box<dyn Encoder>,
    converter: Converter,
    device: Device,
    settings: Settings,
    /// The largest picture the encoder takes.
    limit: (u32, u32),
}

impl Machine {
    /// Tries the cards in order, and the processor when none can do it.
    fn new(
        config: &CaptureConfig,
        found: &Found,
        source: (u32, u32),
    ) -> Result<Self, CaptureError> {
        let mut problems = Vec::new();
        let software = config.encoder == Some(EncoderKind::Software);
        for (adapter, software) in found
            .adapters
            .iter()
            .map(|adapter| (adapter, false))
            .filter(|_| !software)
            .chain(found.adapters.first().map(|adapter| (adapter, true)))
        {
            // Nothing but H.264 is fast enough on a processor.
            if software && config.codec != Codec::H264 {
                continue;
            }
            match Self::on(adapter, software, config, source) {
                Ok(machine) => return Ok(machine),
                Err(error) => problems.push(format!("{}: {error}", adapter.name)),
            }
        }
        Err(CaptureError::NoEncoder(problems.join("; ")))
    }

    fn on(
        adapter: &super::d3d::Adapter,
        software: bool,
        config: &CaptureConfig,
        source: (u32, u32),
    ) -> Result<Self, CaptureError> {
        let device = Device::new(adapter)?;
        let limit = encode::limit(&device, config.codec);
        let (width, height) = output(source.0, source.1, config.height, limit);
        let settings = Settings {
            codec: config.codec,
            width,
            height,
            fps: config.fps.max(1),
            bitrate: config.bitrate.max(100),
        };
        let encoder = if software {
            encode::open_software(&device, settings)
        } else {
            encode::open(&device, settings)
        }?;
        let converter = Converter::new(&device, encoder.surfaces()).map_err(other)?;
        Ok(Self {
            encoder,
            converter,
            device,
            settings,
            limit,
        })
    }

    fn stream(&self) -> StreamInfo {
        StreamInfo::Video {
            codec: self.settings.codec,
            width: self.settings.width,
            height: self.settings.height,
            fps: self.settings.fps,
            headers: self.encoder.headers(),
            hdr: false,
        }
    }
}

fn prioritise(device: &Device) {
    let read = |name| {
        std::env::var(name)
            .ok()
            .and_then(|text| text.parse::<i32>().ok())
    };
    set_gpu_priority(match read("SNAP_CLASS") {
        Some(2) => GpuPriority::Normal,
        Some(3) => GpuPriority::AboveNormal,
        _ => GpuPriority::High,
    });
    let _ = device.set_priority(read("SNAP_THREAD").unwrap_or(7));
}

struct Video {
    config: CaptureConfig,
    sink: Arc<Sink>,
    orders: Arc<Orders>,
    found: Found,
    source: Option<Box<dyn Source>>,
    /// The source records the whole monitor, because the window is in exclusive full screen.
    exclusive: bool,
    /// The source had a picture when it was asked last, so it may have another one.
    more: bool,
    machine: Machine,
    pacer: Pacer,
    timer: Timer,
    /// Of the last picture that was sent, and its surface.
    last: Option<(Time, usize)>,
    last_key: Time,
    /// Since when the source has had a size that deserves a new recording.
    outgrown: Option<Time>,
    /// When a screenshot was asked for.
    shot: Option<Time>,
    /// When the rare checks were done last.
    checked: Time,
    is_broken: bool,
    /// The size that the next picture has to be recorded in.
    larger: Option<(u32, u32)>,
    retry: Time,
    attempts: u32,
}

fn open_source(
    device: &Device,
    found: &Found,
    config: &CaptureConfig,
    exclusive: bool,
) -> windows::core::Result<Box<dyn Source>> {
    let every = SECOND / config.fps.max(1) as Time;
    let duplicate = || {
        Duplication::new(device, found.monitor, config.cursor, found.hdr)
            .map(|source| Box::new(source) as Box<dyn Source>)
    };
    let graphics = || {
        Graphics::new(device, found.subject, config.cursor, found.hdr, every)
            .map(|source| Box::new(source) as Box<dyn Source>)
    };
    let asked = std::env::var("SNAPCLUTCH_SOURCE").is_ok_and(|way| way == "duplication");
    if exclusive || (asked && matches!(found.subject, Subject::Monitor(_))) {
        return duplicate().or_else(|error| if exclusive { Err(error) } else { graphics() });
    }
    graphics()
}

impl Video {
    fn new(
        config: &CaptureConfig,
        sink: Arc<Sink>,
        orders: Arc<Orders>,
    ) -> Result<Self, CaptureError> {
        let found = find(&config.target, config.encoder)?;
        let size = found.size();
        let machine = Machine::new(config, &found, size)?;
        prioritise(&machine.device);
        let mut video = Self {
            config: config.clone(),
            sink,
            orders,
            source: None,
            exclusive: found.is_exclusive(),
            found,
            more: false,
            machine,
            pacer: Pacer::new(config.fps),
            timer: Timer::new().map_err(other)?,
            last: None,
            last_key: 0,
            outgrown: None,
            shot: None,
            checked: 0,
            is_broken: false,
            larger: None,
            retry: 0,
            attempts: 0,
        };
        video.open().map_err(other)?;
        Ok(video)
    }

    fn open(&mut self) -> windows::core::Result<()> {
        self.source = None;
        let white = self.found.hdr.then_some(self.found.white);
        self.machine.converter.set_white(white);
        self.source = Some(open_source(
            &self.machine.device,
            &self.found,
            &self.config,
            self.exclusive,
        )?);
        Ok(())
    }

    fn work(&mut self) -> Result<(), CaptureError> {
        while !self.orders.stop.load(Relaxed) {
            self.collect()?;
            self.wait();
            if self.orders.shot.lock().unwrap().is_some() {
                self.shot.get_or_insert_with(now);
            } else {
                self.shot = None;
            }
            let time = now();
            if self.source.is_none() {
                if time >= self.retry {
                    self.restore()?;
                }
            } else if self.pacer.wait(time) == 0 {
                self.step()?;
            }
            if let Some(size) = self.larger.take() {
                self.grow(size)?;
            }
            self.rest(now())?;
        }
        Ok(())
    }

    /// Sleeps until a picture is due and there, or the encoder is done with one, or somebody wants something.
    fn wait(&mut self) {
        let time = now();
        let mut handles = [self.orders.wake.handle(); 4];
        let mut count = 1;
        if let Some(pending) = self.machine.encoder.pending() {
            handles[count] = pending;
            count += 1;
        }
        let due = self.pacer.wait(time);
        let mut milliseconds = (self.quiet_until() - time).max(0) / 1_000_000 + 1;
        match &self.source {
            None => milliseconds = milliseconds.min((self.retry - time).max(0) / 1_000_000 + 1),
            Some(_) if due > 0 => {
                handles[count] = self.timer.start(due);
                count += 1;
            }
            // Two pictures can ring the bell once.
            Some(_) if self.more => milliseconds = 0,
            Some(source) => match source.arrival() {
                Some(arrival) => {
                    handles[count] = arrival.handle();
                    count += 1;
                }
                // It waits by itself when it is asked for a picture.
                None => return,
            },
        }
        wait(&handles[..count], milliseconds as u32);
    }

    /// When a picture is repeated because nothing has changed since. Files start and end with a picture, so
    /// there has to be one from time to time.
    fn quiet_until(&self) -> Time {
        self.last.map_or(0, |(time, _)| time).max(self.checked) + self.key_interval().max(SECOND)
    }

    fn key_interval(&self) -> Time {
        (self.config.key_interval.clamp(0.1, 60.0) as f64 * 1e9) as Time
    }

    fn collect(&mut self) -> Result<(), CaptureError> {
        let (sink, interval) = (&self.sink, self.pacer.interval());
        let result = self.machine.encoder.collect(&mut |picture| {
            sink.push(Packet {
                stream: 0,
                pts: picture.pts,
                dts: picture.dts,
                duration: interval,
                key: picture.key,
                data: picture.data,
            })
        });
        result.or_else(|error| self.broken(error))
    }

    /// Takes one picture and sends it to the encoder.
    fn step(&mut self) -> Result<(), CaptureError> {
        // Short enough to look after the encoder, which finishes the last picture in the meantime.
        const PATIENCE: u32 = 50;
        let Some(source) = &mut self.source else {
            return Ok(());
        };
        let taken = source.take(PATIENCE);
        self.more = taken.is_ok();
        let frame = match taken {
            Ok(frame) => frame,
            Err(Missing::Nothing) => return Ok(()),
            Err(Missing::Lost(error)) => return self.lost(error),
        };
        self.pacer.took(now());
        // The clock of the pictures must never run backwards, not even when another source takes over.
        if self.last.is_some_and(|(last, _)| frame.time <= last) {
            return Ok(());
        }
        self.watch_size(&frame);
        let Some(surface) = self.machine.encoder.free() else {
            self.sink.dropped();
            return Ok(());
        };
        let time = frame.time;
        match self.draw(frame, surface) {
            Ok(()) => self.send(surface, time),
            Err(error) => self.lost(error),
        }
    }

    fn draw(&mut self, frame: Frame, surface: usize) -> windows::core::Result<()> {
        let picture = &frame.texture;
        if self.shot.take().is_some() {
            if let Some(shot) = self.orders.shot.lock().unwrap().take() {
                let mut copy = copy(&self.machine.device, picture, frame.crop)?;
                copy.white = self.found.white;
                let _ = shot.send(copy);
            }
        }
        let overlay = frame.pointer.as_ref().map(|pointer| Overlay {
            texture: &pointer.texture,
            left: pointer.left,
            top: pointer.top,
        });
        self.machine
            .converter
            .convert(picture, frame.crop, surface, overlay)
    }

    fn send(&mut self, surface: usize, time: Time) -> Result<(), CaptureError> {
        // Half a picture early is closer than half a picture late.
        let due = time - self.last_key >= self.key_interval() - self.pacer.interval() / 2;
        let key = self.sink.take_key_wish() || due;
        if key {
            self.last_key = time;
        }
        self.last = Some((time, surface));
        match self.machine.encoder.submit(surface, time, key) {
            // An encoder that works while it is called never has anything pending.
            Ok(()) if self.machine.encoder.pending().is_none() => self.collect(),
            Ok(()) => {
                self.attempts = 0;
                Ok(())
            }
            Err(error) => self.broken(error),
        }
    }

    /// What is only done when a second passed without a new picture, or once per second.
    fn rest(&mut self, time: Time) -> Result<(), CaptureError> {
        if self.source.is_some() && self.shot.is_some_and(|since| time - since > SECOND / 5) {
            // Nothing moves. A new source always begins with a picture.
            self.shot = Some(time);
            if let Err(error) = self.open() {
                return self.lost(error);
            }
        }
        if time - self.checked < SECOND {
            return Ok(());
        }
        self.checked = time;
        if !self.found.exists() {
            self.find_again()?;
        } else if self.found.is_outdated() || self.exclusive != self.found.is_exclusive() {
            self.find_again()?;
        }
        let still = self
            .last
            .filter(|(last, _)| time - last >= self.key_interval().max(SECOND));
        if let (Some((_, surface)), None) = (still, self.machine.encoder.pending()) {
            // A little in the past, because a new picture may be on its way with a time just before now.
            self.send(surface, time - SECOND / 10)?;
        }
        Ok(())
    }

    /// Looks for the target again and starts a new source for it.
    fn find_again(&mut self) -> Result<(), CaptureError> {
        self.found = find(&self.config.target, self.config.encoder)?;
        self.exclusive = self.found.is_exclusive();
        self.open().or_else(|error| self.lost(error))
    }

    /// The source is gone. It is tried again until the target is gone too.
    fn lost(&mut self, error: windows::core::Error) -> Result<(), CaptureError> {
        self.source = None;
        self.retry = now() + RETRY / 10;
        self.attempts += 1;
        if self.attempts > ATTEMPTS {
            return Err(other(error));
        }
        Ok(())
    }

    /// The encoder is gone, usually together with the graphics card.
    fn broken(&mut self, error: CaptureError) -> Result<(), CaptureError> {
        self.is_broken = true;
        self.source = None;
        self.last = None;
        self.retry = now() + RETRY;
        self.attempts += 1;
        if self.attempts > ATTEMPTS {
            return Err(error);
        }
        Ok(())
    }

    fn restore(&mut self) -> Result<(), CaptureError> {
        self.found = find(&self.config.target, self.config.encoder)?;
        self.exclusive = self.found.is_exclusive();
        if self.is_broken || self.machine.device.is_lost() {
            if let Err(error) = self.rebuild(self.found.size()) {
                return self.broken(error);
            }
        }
        match self.open() {
            Ok(()) => Ok(()),
            Err(error) => {
                let result = self.lost(error);
                self.retry = now() + RETRY;
                result
            }
        }
    }

    /// Starts over with a new encoder. The replay goes on if the pictures still have the same form.
    fn rebuild(&mut self, size: (u32, u32)) -> Result<(), CaptureError> {
        self.source = None;
        self.last = None;
        self.machine = Machine::new(&self.config, &self.found, size)?;
        prioritise(&self.machine.device);
        self.is_broken = false;
        self.sink
            .begin_video(self.machine.encoder.kind(), self.machine.stream());
        Ok(())
    }

    fn grow(&mut self, size: (u32, u32)) -> Result<(), CaptureError> {
        match self.rebuild(size) {
            Ok(()) => self.open().or_else(|error| self.lost(error)),
            Err(error) => self.broken(error),
        }
    }

    /// Games open with a small window or a picture of their logo. A replay in that size would be useless,
    /// so it starts over when the game shows itself much larger and stays like that.
    fn watch_size(&mut self, frame: &Frame) {
        const LARGER: f64 = 1.5;
        let area = |(width, height): (u32, u32)| width as f64 * height as f64;
        let source = (frame.crop.width(), frame.crop.height());
        let now_size = (self.machine.settings.width, self.machine.settings.height);
        let wanted = output(source.0, source.1, self.config.height, self.machine.limit);
        if area(wanted) < area(now_size) * LARGER || self.sink.is_recording() {
            self.outgrown = None;
            return;
        }
        let since = *self.outgrown.get_or_insert(frame.time);
        if frame.time - since > SECOND {
            self.outgrown = None;
            self.larger = Some(source);
        }
    }
}

/// Copies a part of a picture to where the processor can read it, without waiting for it.
fn copy(device: &Device, picture: &ID3D11Texture2D, part: Rect) -> windows::core::Result<Shot> {
    let size = (part.width(), part.height());
    let texture = device.texture(size, describe(picture).Format, Usage::Read)?;
    let part = D3D11_BOX {
        left: part.left as u32,
        top: part.top as u32,
        front: 0,
        right: part.right as u32,
        bottom: part.bottom as u32,
        back: 1,
    };
    unsafe {
        device
            .context
            .CopySubresourceRegion(&texture, 0, 0, 0, 0, picture, 0, Some(&part));
        device.context.Flush();
    }
    Ok(Shot {
        device: device.clone(),
        texture,
        white: 80.0,
    })
}
