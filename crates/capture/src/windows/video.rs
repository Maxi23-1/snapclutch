//! The thread that moves pictures from the source to the encoder. It sleeps whenever nothing is due.

use super::{
    convert::{Converter, Overlay},
    d3d::{describe, Device, Usage},
    encode::{self, Encoder, Settings},
    source::{Drawn, Duplication, Frame, Graphics, Missing, Source, Subject},
    system::{now, other, prefer_our_gpu_work, see_real_pixels, wait, Com, Event, OnTime, Timer},
    target::{find, Found},
};
use crate::{
    pace::Pacer,
    sink::Sink,
    size::{framed, output, Rect, SMALLEST},
    CaptureError,
};
use snapclutch_core::{CaptureConfig, Codec, EncoderKind, Target};
use snapclutch_replay::{Packet, StreamInfo, Time};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Sender, SyncSender},
    Arc, Mutex,
};
use windows::Win32::Graphics::{
    Direct3D11::{ID3D11Texture2D, D3D11_BOX},
    Dxgi::DXGI_ERROR_DEVICE_REMOVED,
};

const SECOND: Time = 1_000_000_000;
/// Between attempts to get a lost source or graphics card back.
const RETRY: Time = SECOND / 2;
/// If a source shows nothing new for this long, nothing moves.
const STILL: Time = SECOND / 25;
/// A driver that is updated is gone for several seconds.
const ATTEMPTS: u32 = 60;
/// So often the processor does not take over from a graphics card that is gone, because it may only be a new driver.
const FAITHFUL: u32 = 20;
/// Seconds without an answer after which an encoder is given up.
const STUCK: u32 = 5;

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
        // Whoever waits for a screenshot learns at once that none comes.
        orders.shot.lock().unwrap().take();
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
        may_be_software: bool,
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
            if software && (config.codec != Codec::H264 || !may_be_software) {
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
        let limit = encode::limit(config.codec);
        let size = output(source.0, source.1, config.height, limit);
        let mut sizes = SMALLEST.map(|smallest| framed(size, smallest)).to_vec();
        sizes.dedup();
        let mut result = Err(CaptureError::NoEncoder("no size".into()));
        for (width, height) in sizes {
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
            };
            result = encoder.map(|encoder| (encoder, settings));
            if result.is_ok() {
                break;
            }
        }
        let (encoder, settings) = result?;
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

/// While a game takes the whole graphics card, a recording at normal priority has holes of more than a second. The
/// game is not slower for it, see `docs/research/capture-windows.md`.
fn prioritise(device: &Device) {
    prefer_our_gpu_work();
    let _ = device.set_priority(7);
}

struct Fresh {
    /// Older pictures do not count.
    from: Time,
    /// When to stop waiting and start the source again.
    patience: Time,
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
    /// The newest picture, which a screenshot takes. It stays ours until the next one comes.
    held: Option<Frame>,
    /// Somebody wants the pictures.
    wanted: bool,
    /// A picture of now is needed, and what the source has ready may be old.
    fresh: Option<Fresh>,
    /// Since when pictures are wanted. None can be from before.
    since: Time,
    /// Of the last picture that was sent, and its surface.
    last: Option<(Time, usize)>,
    last_key: Time,
    /// Since when the source has had a size that deserves a new recording.
    outgrown: Option<Time>,
    /// When the rare checks were done last.
    checked: Time,
    is_broken: bool,
    /// The size that the next picture has to be recorded in.
    larger: Option<(u32, u32)>,
    retry: Time,
    attempts: u32,
    /// How often in a row the monitor was not there.
    missed: u32,
    /// The encoder has delivered something since the last rare checks, and how many of them it was silent.
    answered: bool,
    silent: u32,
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
    let way = std::env::var("SNAPCLUTCH_SOURCE").unwrap_or_default();
    if way == "drawn" {
        // As large as the whole picture, of which a region is a part.
        let size = found.whole_size();
        return Ok(Box::new(Drawn::new(device, size, every)?));
    }
    let asked = way == "duplication";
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
        let machine = Machine::new(config, &found, size, true)?;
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
            held: None,
            wanted: false,
            fresh: None,
            since: 0,
            last: None,
            last_key: 0,
            outgrown: None,
            checked: 0,
            is_broken: false,
            larger: None,
            retry: 0,
            attempts: 0,
            missed: 0,
            answered: false,
            silent: 0,
        };
        video.open().map_err(other)?;
        Ok(video)
    }

    fn open(&mut self) -> windows::core::Result<()> {
        self.held = None;
        self.source = None;
        let white = self.found.hdr.then_some(self.found.white);
        self.machine.converter.set_white(white);
        self.machine
            .converter
            .set_enlarging(self.found.part.is_none());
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
            self.wait();
            self.collect()?;
            self.listen();
            let time = now();
            if self.source.is_none() {
                if time >= self.retry {
                    self.restore()?;
                }
            } else if self.is_looking() && self.pacer.wait(time) == 0 {
                self.step()?;
            }
            if let Some(size) = self.larger.take() {
                self.grow(size)?;
            }
            self.rest(now())?;
        }
        Ok(())
    }

    /// Finds out what the others want.
    fn listen(&mut self) {
        let wanted = self.sink.is_wanted();
        if wanted && !self.wanted {
            self.look_again();
            self.last = None;
        }
        self.wanted = wanted;
        if self.orders.shot.lock().unwrap().is_some() {
            if !self.wanted && self.fresh.is_none() {
                self.look_again();
            }
            self.answer();
        }
    }

    /// What the source has ready may be minutes old.
    fn look_again(&mut self) {
        self.held = None;
        self.since = now();
        self.fresh = Some(Fresh {
            from: self.since,
            patience: self.since + STILL,
        });
    }

    fn is_looking(&self) -> bool {
        self.wanted || self.fresh.is_some()
    }

    /// Gives the picture in hand to whoever asked for a screenshot. It stays asked for if there is none.
    fn answer(&mut self) {
        let Some(frame) = &self.held else { return };
        let Some(asked) = self.orders.shot.lock().unwrap().take() else {
            return;
        };
        if let Ok(mut copy) = copy(&self.machine.device, &frame.texture, frame.crop) {
            copy.white = self.found.white;
            let _ = asked.send(copy);
        }
    }

    /// Sleeps until a picture is due and there, or the encoder is done with one, or somebody wants something.
    fn wait(&mut self) {
        let time = now();
        let mut handles = [self.orders.wake.handle(); 4];
        let mut count = 1;
        let due = self.pacer.wait(time);
        let mut milliseconds = (self.quiet_until() - time).max(0) / 1_000_000 + 1;
        if let Some(pending) = self.machine.encoder.pending() {
            // Somebody may wait for a key frame. The others are fetched when the next picture is taken, which
            // saves waking up for each of them.
            let is_key = self.last.is_some_and(|(last, _)| last == self.last_key);
            if is_key || self.machine.encoder.is_behind() {
                handles[count] = pending;
                count += 1;
            } else {
                milliseconds = milliseconds.min(self.pacer.interval() * 3 / 1_000_000 + 1);
            }
        }
        if let Some(fresh) = &self.fresh {
            milliseconds = milliseconds.min((fresh.patience - time).max(0) / 1_000_000 + 1);
        }
        match &self.source {
            None => milliseconds = milliseconds.min((self.retry - time).max(0) / 1_000_000 + 1),
            Some(_) if !self.is_looking() => {}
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
        let mut came = false;
        let result = self.machine.encoder.collect(&mut |picture| {
            came = true;
            sink.push(Packet {
                stream: 0,
                pts: picture.pts,
                dts: picture.dts,
                duration: interval,
                key: picture.key,
                data: picture.data,
            })
        });
        if came {
            self.answered = true;
            self.attempts = 0;
        }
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
        let mut frame = match taken {
            Ok(frame) => frame,
            Err(Missing::Nothing) => return Ok(()),
            Err(Missing::Lost(error)) => return self.lost(error),
        };
        if self
            .fresh
            .as_ref()
            .is_some_and(|fresh| frame.time < fresh.from)
        {
            return Ok(());
        }
        if let Some(part) = self.found.part {
            frame.crop = part.within(frame.crop.width(), frame.crop.height());
            if frame.crop.width() == 0 || frame.crop.height() == 0 {
                // The monitor just became smaller. `rest` looks for what is left.
                return Ok(());
            }
        }
        self.fresh = None;
        if !self.wanted {
            self.held = Some(frame);
            self.answer();
            return Ok(());
        }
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
        let time = frame.time.max(self.since);
        let drawn = self.draw(&frame, surface);
        self.held = Some(frame);
        match drawn {
            Ok(()) => self.send(surface, time),
            Err(error) => self.lost(error),
        }
    }

    fn draw(&mut self, frame: &Frame, surface: usize) -> windows::core::Result<()> {
        let picture = &frame.texture;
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
        let done = self.machine.encoder.submit(surface, time, key);
        match done {
            // An encoder that works while it is called never has anything pending.
            Ok(()) if self.machine.encoder.pending().is_none() => self.collect(),
            Ok(()) => Ok(()),
            Err(error) => self.broken(error),
        }
    }

    /// What is only done when a second passed without a new picture, or once per second.
    fn rest(&mut self, time: Time) -> Result<(), CaptureError> {
        if self.source.is_some()
            && self
                .fresh
                .as_ref()
                .is_some_and(|fresh| time >= fresh.patience)
        {
            // Nothing moves. A new source always begins with a picture.
            if let Err(error) = self.open() {
                return self.lost(error);
            }
            self.fresh = Some(Fresh {
                from: 0,
                patience: time + SECOND,
            });
        }
        if time - self.checked < SECOND {
            return Ok(());
        }
        self.checked = time;
        if self.source.is_some() {
            if self.machine.device.is_lost() {
                // Not every source says so by itself.
                return self.lost(DXGI_ERROR_DEVICE_REMOVED.into());
            }
            if !self.found.exists()
                || self.found.is_outdated()
                || self.exclusive != self.found.is_exclusive()
            {
                self.find_again()?;
            }
        }
        let is_silent = self.machine.encoder.pending().is_some() && !self.answered;
        self.silent = if is_silent { self.silent + 1 } else { 0 };
        self.answered = false;
        if self.silent >= STUCK {
            return self.broken(CaptureError::Other("the encoder does not answer".into()));
        }
        let still = self
            .last
            .filter(|(last, _)| time - last >= self.key_interval().max(SECOND));
        let still = still.filter(|_| self.wanted);
        if let (Some((_, surface)), None) = (still, self.machine.encoder.pending()) {
            // A little in the past, because a new picture may be on its way with a time just before now.
            self.send(surface, time - SECOND / 10)?;
        }
        Ok(())
    }

    /// Looks for the target again and starts a new source for it.
    fn find_again(&mut self) -> Result<(), CaptureError> {
        if !self.find()? {
            return Ok(());
        }
        self.open().or_else(|error| self.lost(error))
    }

    /// False if a monitor is not there at the moment. Another resolution, HDR or a new driver take it away for a
    /// while. A window never comes back.
    fn find(&mut self) -> Result<bool, CaptureError> {
        match find(&self.config.target, self.config.encoder) {
            Ok(found) => {
                self.exclusive = found.is_exclusive();
                self.found = found;
                self.missed = 0;
                Ok(true)
            }
            Err(error) => {
                (self.held, self.source) = (None, None);
                self.retry = now() + RETRY;
                self.missed += 1;
                let is_window = matches!(self.config.target, Target::Window { .. });
                if is_window || self.missed > ATTEMPTS {
                    return Err(error);
                }
                Ok(false)
            }
        }
    }

    /// The source is gone. It is tried again until the target is gone too.
    fn lost(&mut self, error: windows::core::Error) -> Result<(), CaptureError> {
        (self.held, self.source) = (None, None);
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
        self.silent = 0;
        (self.held, self.source) = (None, None);
        self.last = None;
        self.retry = now() + RETRY;
        self.attempts += 1;
        if self.attempts > ATTEMPTS {
            return Err(error);
        }
        Ok(())
    }

    fn restore(&mut self) -> Result<(), CaptureError> {
        if !self.find()? {
            return Ok(());
        }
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
        (self.held, self.source) = (None, None);
        self.last = None;
        let is_software = self.machine.encoder.kind() == EncoderKind::Software;
        let may_be_software = is_software || self.attempts >= FAITHFUL;
        self.machine = Machine::new(&self.config, &self.found, size, may_be_software)?;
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
