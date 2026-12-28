//! Makes a video file out of a project.
//!
//! Four things run at the same time: the sources are decoded, the graphics card draws, finished frames go to
//! the encoder, and the sound is mixed. None of them waits for a single frame of another.

mod plain;
mod readers;
mod sound;

use crate::{render::*, Content, Project, Seen};
use readers::Readers;
use snapclutch_core::ExportSettings;
use snapclutch_media::{
    fit, Cancel, Cut, Done, Encode, EncodeSettings, Ffmpeg, FitPlan, MediaError, Output, Pixels,
    Rate, Result, Sound,
};
use snapclutch_studio::Store;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{channel, sync_channel, Receiver, Sender, SyncSender},
        Arc,
    },
    thread,
    time::Instant,
};

/// Frames that are on the graphics card or on their way back at the same time.
const SLOTS: usize = 6;

/// Everything an export needs to know. Nothing in it is changed.
#[derive(Clone, Copy)]
pub struct Export<'a> {
    pub project: &'a Project,
    /// A stretch of the timeline in seconds. `None` is its start and its end.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub output: &'a Output,
    pub settings: &'a ExportSettings,
    pub rasters: &'a Rasters,
    /// The decoded sounds of the editor. What is missing in it is decoded first.
    pub store: &'a Arc<Store>,
    pub ffmpeg: &'a Ffmpeg,
    /// Kept by whoever has the editor open, because it takes a moment to start.
    pub gpu: &'a Arc<Gpu>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// 0 to 1.
    pub share: f32,
    /// Seconds, once it can be told.
    pub left: Option<f64>,
}

/// Turns shares into time. Several steps can follow each other, each with its part of the whole.
struct Clock<'a> {
    begun: Instant,
    report: &'a mut dyn FnMut(Progress),
    from: f32,
    to: f32,
}

impl Clock<'_> {
    fn step(&mut self, from: f32, to: f32) -> &mut Self {
        (self.from, self.to) = (from, to);
        self.at(0.0);
        self
    }

    fn at(&mut self, share: f32) {
        let share = self.from + (self.to - self.from) * share.clamp(0.0, 1.0);
        let passed = self.begun.elapsed().as_secs_f64();
        let left =
            (share > 0.03 && passed > 0.5).then_some(passed * (1.0 - share as f64) / share as f64);
        (self.report)(Progress { share, left });
    }
}

impl From<GpuError> for MediaError {
    fn from(error: GpuError) -> Self {
        MediaError::Other(error.to_string())
    }
}

/// Size and frame rate of the result.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    width: u32,
    height: u32,
    fps: f64,
}

impl Shape {
    /// `lines` is the shorter side and `fps` the highest rate, as everywhere in `snapclutch_media`. Nothing is
    /// made larger than the canvas, and rates are divided evenly if they can be.
    fn of(project: &Project, lines: u32, fps: u32) -> Self {
        let canvas = &project.canvas;
        let short = canvas.width.min(canvas.height);
        let scale = if lines > 0 {
            (lines as f64 / short as f64).min(1.0)
        } else {
            1.0
        };
        let even = |side: u32| ((side as f64 * scale / 2.0).round() as u32 * 2).max(2);
        // Such as 59.94, which a number of 32 bits does not hold exactly.
        let own = (canvas.fps as f64 * 1000.0).round() / 1000.0;
        let wanted = fps as f64;
        let rate = if fps == 0 || wanted > own - 0.5 {
            own
        } else {
            let divided = own / (own / wanted).round();
            if (divided - wanted).abs() < 0.5 {
                divided
            } else {
                wanted
            }
        };
        Self {
            width: even(canvas.width),
            height: even(canvas.height),
            fps: rate,
        }
    }
}

impl<'a> Export<'a> {
    fn stretch(&self) -> Result<(f64, f64)> {
        let length = self.project.length();
        let from = self.from.unwrap_or(0.0).clamp(0.0, length);
        let to = self.to.unwrap_or(length).clamp(from, length);
        if to - from < 0.001 {
            return Err(MediaError::Other("there is nothing to export".into()));
        }
        Ok((from, to))
    }

    /// Writes the video to `to`. More than one file comes out only if `output.split` allows it.
    pub fn run(
        &self,
        to: &Path,
        cancel: &Cancel,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Vec<Done>> {
        let (from, end) = self.stretch()?;
        let mut clock = Clock {
            begun: Instant::now(),
            report: progress,
            from: 0.0,
            to: 1.0,
        };
        clock.at(0.0);
        let infos = readers::probe_all(self.project, self.ffmpeg)?;
        if let Some(cut) = plain::as_cut(self.project, from, end, &infos) {
            let mut report = |share: f32| clock.at(share);
            return if self.output.target_mb.is_some() {
                fit::fit(
                    self.ffmpeg,
                    &cut,
                    self.output,
                    self.settings,
                    to,
                    cancel,
                    &mut report,
                )
            } else {
                let done = snapclutch_media::trim(
                    self.ffmpeg,
                    &cut,
                    self.output,
                    to,
                    cancel,
                    &mut report,
                )?;
                Ok(vec![done])
            };
        }
        sound::prepare(self.project, self.store, self.ffmpeg, cancel)?;
        match self.output.target_mb {
            Some(_) => self.fitted(from, end, &infos, to, cancel, &mut clock),
            None => {
                let shape = Shape::of(self.project, self.output.height, self.output.fps);
                let rate = Rate::Quality(self.output.quality);
                let work = Work {
                    export: self,
                    infos: &infos,
                    shape,
                    rate,
                    has_sound: true,
                };
                Ok(vec![work.run(
                    &[(from, end)],
                    to,
                    cancel,
                    &mut |share| clock.at(share),
                )?])
            }
        }
    }

    /// What fitting the project into a size would mean.
    pub fn plan(&self, target_mb: f32, cancel: &Cancel) -> Result<FitPlan> {
        self.plan_with(&self.sample(cancel)?, target_mb, cancel)
    }

    /// The part of a plan that is the same for all sizes.
    pub fn sample(&self, cancel: &Cancel) -> Result<Sample> {
        let (from, to) = self.stretch()?;
        let infos = readers::probe_all(self.project, self.ffmpeg)?;
        Ok(Sample(
            match plain::as_cut(self.project, from, to, &infos) {
                Some(cut) => Kind::Plain(cut),
                None => self.sampled(from, to, &infos, cancel)?,
            },
        ))
    }

    /// `sample` has to be of the same project and stretch.
    pub fn plan_with(&self, sample: &Sample, target_mb: f32, cancel: &Cancel) -> Result<FitPlan> {
        match &sample.0 {
            Kind::Plain(cut) => fit::plan(self.ffmpeg, cut, target_mb, self.settings, cancel),
            Kind::Drawn(_, samples) => {
                fit::plan_samples(self.ffmpeg, samples, target_mb, self.settings, cancel)
            }
        }
    }

    /// `fit` never keeps more than 60 pictures per second, so drawing more would be for nothing.
    fn shape_to_fit(&self) -> Shape {
        let fps = match self.output.fps {
            0 => 60,
            fps => fps.min(60),
        };
        Shape::of(self.project, self.output.height, fps)
    }

    /// Draws only a few short stretches and lets them stand for all of it.
    fn sampled(
        &self,
        from: f64,
        to: f64,
        infos: &HashMap<String, snapclutch_media::Info>,
        cancel: &Cancel,
    ) -> Result<Kind> {
        let (starts, length) = fit::sample_places(to - from);
        let shape = self.shape_to_fit();
        let places: Vec<_> = starts
            .iter()
            .map(|start| (from + start, (from + start + length).min(to)))
            .collect();
        let file = Temporary::new("samples");
        let work = Work {
            export: self,
            infos,
            shape,
            rate: Rate::Intermediate,
            has_sound: false,
        };
        work.run(&places, &file.0, cancel, &mut |_| {})?;
        let samples = fit::Samples {
            path: file.0.clone(),
            duration: to - from,
            sound: sound::is_heard(self.project, from, to),
        };
        Ok(Kind::Drawn(file, samples))
    }

    /// One good intermediate, drawn once, and everything else is up to `fit`, which knows how to spend bits.
    fn fitted(
        &self,
        from: f64,
        end: f64,
        infos: &HashMap<String, snapclutch_media::Info>,
        to: &Path,
        cancel: &Cancel,
        clock: &mut Clock,
    ) -> Result<Vec<Done>> {
        let shape = self.shape_to_fit();
        let file = Temporary::new("intermediate");
        let work = Work {
            export: self,
            infos,
            shape,
            rate: Rate::Intermediate,
            has_sound: true,
        };
        clock.step(0.0, 0.4);
        work.run(&[(from, end)], &file.0, cancel, &mut |share| {
            clock.at(share)
        })?;
        let info = snapclutch_media::probe(self.ffmpeg, &file.0)?;
        let cut = snapclutch_media::Cut::whole(&file.0, &info);
        clock.step(0.4, 1.0);
        fit::fit(
            self.ffmpeg,
            &cut,
            self.output,
            self.settings,
            to,
            cancel,
            &mut |share| clock.at(share),
        )
    }
}

/// What the plans for a project are made from. Its file is gone when this is dropped.
pub struct Sample(Kind);

enum Kind {
    /// Nothing is drawn, so the recording itself can be asked.
    Plain(Cut),
    /// A few short stretches.
    Drawn(
        #[allow(dead_code, reason = "keeps the file")] Temporary,
        fit::Samples,
    ),
}

/// A file that nobody sees and that is gone in the end.
struct Temporary(PathBuf);

impl Temporary {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Relaxed);
        let file = format!("snapclutch-{name}-{}-{number}.mp4", std::process::id());
        Self(std::env::temp_dir().join(file))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// One video that is drawn and encoded.
struct Work<'a> {
    export: &'a Export<'a>,
    infos: &'a HashMap<String, snapclutch_media::Info>,
    shape: Shape,
    rate: Rate,
    has_sound: bool,
}

/// What goes to the encoder, in this order.
enum Packet {
    Drawn(Slot),
    /// A picture that is already what the encoder wants.
    Ready(Arc<Vec<u8>>),
}

/// The picture of a clip as it was last seen. Sources with fewer pictures than the export show it again.
struct Current {
    upload: Upload,
    picture: Option<Picture>,
    bytes: Option<Arc<Vec<u8>>>,
    is_on_card: bool,
}

impl Work<'_> {
    /// Draws stretches of the timeline one after the other into a single file.
    fn run(
        &self,
        places: &[(f64, f64)],
        to: &Path,
        cancel: &Cancel,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Done> {
        let Self { export, shape, .. } = *self;
        let Shape { width, height, fps } = shape;
        let count = |&(from, to): &(f64, f64)| (((to - from) * fps).round() as u64).max(1);
        let total: u64 = places.iter().map(count).sum();
        let heard = self.has_sound
            && places
                .iter()
                .any(|&(from, to)| sound::is_heard(export.project, from, to));
        let settings = EncodeSettings {
            width,
            height,
            fps,
            pixels: Pixels::Nv12,
            codec: export.output.codec,
            effort: export.output.effort,
            rate: self.rate,
        };
        let sound = if heard { Sound::Stream } else { Sound::None };
        let mut renderer = Renderer::new(export.gpu.clone(), width, height);
        let mut readback = Readback::new(&renderer, Format::Nv12, SLOTS);
        let copier = readback.copier();
        let (sender, packets) = sync_channel::<Packet>(SLOTS);
        let (mixed_sound, sounds) = sync_channel::<Vec<f32>>(SOUNDS);
        let (back, returned) = channel::<Slot>();
        thread::scope(|scope| {
            let encoder = scope.spawn(|| {
                let encode = Encode::start(export.ffmpeg, &settings, sound, to, cancel)?;
                write(encode, packets, sounds, &copier, back)
            });
            let mixer = heard.then(|| {
                scope.spawn(move || {
                    places.iter().try_for_each(|place| {
                        // As long as the pictures, to the sample.
                        let (from, to) = (place.0, place.0 + count(place) as f64 / fps);
                        let each = |piece| mixed_sound.send(piece).is_ok();
                        sound::mix(export.project, export.store, from, to, each)
                    })
                })
            });
            let mut drawn = Ok(());
            let mut before = 0;
            let output = Outlet { sender, returned };
            for place in places {
                let frames = count(place);
                drawn = self.draw(
                    place.0,
                    frames,
                    &mut renderer,
                    &mut readback,
                    &output,
                    cancel,
                    &mut |done| progress((before + done) as f32 / total as f32),
                );
                before += frames;
                if drawn.is_err() {
                    break;
                }
            }
            drop(output);
            // If the encoder failed, drawing only noticed that nobody takes its frames. The reason is here.
            let encode = encoder.join().expect("the writer never panics");
            let mixed = mixer.map_or(Ok(()), |mixer| {
                mixer.join().expect("the mixer never panics")
            });
            if cancel.is_cancelled() {
                return Err(MediaError::Cancelled);
            }
            let encode = encode?;
            drawn?;
            mixed?;
            encode.finish()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        from: f64,
        frames: u64,
        renderer: &mut Renderer,
        readback: &mut Readback,
        output: &Outlet,
        cancel: &Cancel,
        progress: &mut dyn FnMut(u64),
    ) -> Result<()> {
        let Self { export, shape, .. } = *self;
        let project = export.project;
        let needs = readers::needs(project, from, shape.fps, frames, shape.height, self.infos);
        let mut readers = Readers::new(needs, export.ffmpeg, cancel);
        readers.go_to(0);
        // While the first decoders start.
        export.gpu.prepare(project);
        let mut current: HashMap<String, Current> = HashMap::new();
        let mut texts: HashMap<*const Raster, Picture> = HashMap::new();
        let mut waiting: VecDeque<Option<Packet>> = VecDeque::new();
        for frame in 0..frames {
            if cancel.is_cancelled() {
                return Err(MediaError::Cancelled);
            }
            readers.go_to(frame);
            current.retain(|clip, _| readers.need(clip).is_some_and(|need| need.last >= frame));
            let at = from + frame as f64 / shape.fps;
            let packet = match self.ready(at, frame, &mut readers, &mut current, renderer)? {
                Some(packet) => Some(packet),
                None => {
                    while !readback.has_room() {
                        self.pass_on(renderer, readback, &mut waiting, output, true)?;
                    }
                    let mut problem = None;
                    readback.draw(renderer, project, at, frame, &mut |renderer, seen| {
                        let picture = self.picture(
                            renderer,
                            seen,
                            frame,
                            &mut readers,
                            &mut current,
                            &mut texts,
                        );
                        picture.unwrap_or_else(|error| {
                            problem.get_or_insert(error);
                            None
                        })
                    });
                    if let Some(problem) = problem {
                        return Err(problem);
                    }
                    None
                }
            };
            waiting.push_back(packet);
            self.pass_on(renderer, readback, &mut waiting, output, false)?;
            progress(frame + 1 - waiting.len().min(frame as usize) as u64);
        }
        while !waiting.is_empty() {
            self.pass_on(renderer, readback, &mut waiting, output, true)?;
        }
        // All memory comes back, so that the next stretch can use it.
        while !readback.is_whole() {
            readback.give_back(output.wait()?);
        }
        progress(frames);
        Ok(())
    }

    /// Hands finished frames to the encoder, in their order. With `wait` at least one moves on, or some memory
    /// comes back.
    fn pass_on(
        &self,
        renderer: &Renderer,
        readback: &mut Readback,
        waiting: &mut VecDeque<Option<Packet>>,
        output: &Outlet,
        mut wait: bool,
    ) -> Result<()> {
        for slot in output.returned() {
            readback.give_back(slot);
            wait = false;
        }
        while let Some(first) = waiting.front_mut() {
            let packet = match first.take() {
                Some(packet) => packet,
                None => match readback.arrived(renderer, wait)? {
                    Some(slot) => Packet::Drawn(slot),
                    None => return Ok(()),
                },
            };
            waiting.pop_front();
            wait = false;
            output.send(packet)?;
        }
        if wait {
            readback.give_back(output.wait()?);
        }
        Ok(())
    }

    /// The picture of a source without drawing anything, if that is all there is to see.
    fn ready(
        &self,
        at: f64,
        frame: u64,
        readers: &mut Readers,
        current: &mut HashMap<String, Current>,
        renderer: &Renderer,
    ) -> Result<Option<Packet>> {
        let Some(clip) = plain::only_clip(self.export.project, at) else {
            return Ok(None);
        };
        let is_same = readers.need(&clip.id).is_some_and(|need| {
            need.is_video() && (need.width, need.height) == (self.shape.width, self.shape.height)
        });
        if !is_same {
            return Ok(None);
        }
        let current = self.read(&clip.id, frame, readers, current, renderer)?;
        let picture = current.and_then(|current| current.bytes.clone());
        Ok(picture.map(Packet::Ready))
    }

    /// Reads on until the picture for this frame, if it is not there already.
    fn read<'c>(
        &self,
        clip: &str,
        frame: u64,
        readers: &mut Readers,
        current: &'c mut HashMap<String, Current>,
        renderer: &Renderer,
    ) -> Result<Option<&'c mut Current>> {
        let Some(need) = readers.need(clip) else {
            return Ok(None);
        };
        let current = current.entry(clip.to_owned()).or_insert_with(|| Current {
            upload: renderer.upload(need.width, need.height, need.is_video(), None),
            picture: None,
            bytes: None,
            is_on_card: false,
        });
        if let Some(picture) = readers.picture(clip, frame)? {
            let old = current.bytes.replace(Arc::new(picture));
            current.is_on_card = false;
            if let Some(old) = old.and_then(Arc::into_inner) {
                readers.give_back(clip, old);
            }
        }
        Ok(Some(current))
    }

    fn picture(
        &self,
        renderer: &mut Renderer,
        seen: &Seen,
        frame: u64,
        readers: &mut Readers,
        current: &mut HashMap<String, Current>,
        texts: &mut HashMap<*const Raster, Picture>,
    ) -> Result<Option<Picture>> {
        match &seen.clip.content {
            Content::Media { .. } => {
                let Some(current) = self.read(&seen.clip.id, frame, readers, current, renderer)?
                else {
                    return Ok(None);
                };
                if !current.is_on_card {
                    if let Some(bytes) = &current.bytes {
                        current.picture = Some(renderer.set(&current.upload, bytes));
                        current.is_on_card = true;
                    }
                }
                Ok(current.picture.clone())
            }
            Content::Text(_) => {
                // Counted in frames of the canvas, whatever the export has.
                let number = seen.at * self.export.project.canvas.fps as f64 + 0.01;
                let Some(raster) = self.export.rasters.at(&seen.clip.id, number as u64) else {
                    return Ok(None);
                };
                let known = Arc::as_ptr(raster);
                if let Some(picture) = texts.get(&known) {
                    return Ok(Some(picture.clone()));
                }
                // An animated text has a new picture for every frame. Old ones do not pile up on the card.
                if texts.len() > 32 {
                    texts.clear();
                }
                let upload =
                    renderer.upload(raster.width, raster.height, false, Some(raster.density));
                let picture = renderer.set(&upload, &raster.rgba);
                texts.insert(known, picture.clone());
                Ok(Some(picture))
            }
            Content::Solid { .. } | Content::Adjust => Ok(None),
        }
    }
}

/// The way to the writer and back.
struct Outlet {
    sender: SyncSender<Packet>,
    returned: Receiver<Slot>,
}

impl Outlet {
    fn ended() -> MediaError {
        MediaError::Other("the encoder has stopped".into())
    }

    fn send(&self, packet: Packet) -> Result<()> {
        self.sender.send(packet).map_err(|_| Self::ended())
    }

    fn returned(&self) -> impl Iterator<Item = Slot> + '_ {
        self.returned.try_iter()
    }

    fn wait(&self) -> Result<Slot> {
        self.returned.recv().map_err(|_| Self::ended())
    }
}

/// Pictures that are copied and wait for the encoder.
const COPIED: usize = 3;
/// Seconds of sound that wait for the encoder.
const SOUNDS: usize = 4;

/// Runs on a thread of its own and feeds the encoder. Copying is done next to it, because each of the two takes
/// about as long as the encoder needs for a picture. The sound has a thread too: pictures that wait behind it
/// lose seconds.
fn write(
    encode: Encode,
    packets: Receiver<Packet>,
    sounds: Receiver<Vec<f32>>,
    copier: &Copier,
    back: Sender<Slot>,
) -> Result<Encode> {
    enum Ready {
        Picture(Arc<Vec<u8>>),
        Copied(Vec<u8>),
    }
    let (sender, ready) = sync_channel(COPIED);
    let (used, empty) = channel::<Vec<u8>>();
    // If one of them fails, the others do not go on until their end.
    let failed = AtomicBool::new(false);
    let watched = |result: Result<()>| {
        if result.is_err() {
            failed.store(true, Relaxed);
        }
        result
    };
    thread::scope(|scope| {
        let copying = scope.spawn(move || -> Result<()> {
            for packet in packets {
                let next = match packet {
                    Packet::Ready(picture) => Ready::Picture(picture),
                    Packet::Drawn(slot) => {
                        let mut frame = empty.try_recv().unwrap_or_default();
                        copier.copy(&slot, &mut frame)?;
                        let _ = back.send(slot);
                        Ready::Copied(frame)
                    }
                };
                if sender.send(next).is_err() {
                    break;
                }
            }
            Ok(())
        });
        let hearing = scope.spawn(|| {
            let mut wanted = sounds.into_iter().take_while(|_| !failed.load(Relaxed));
            watched(wanted.try_for_each(|samples| encode.sound(&samples)))
        });
        // Its end also ends the copying, which would wait for it otherwise.
        let fed = watched(
            ready
                .into_iter()
                .take_while(|_| !failed.load(Relaxed))
                .try_for_each(|next| match next {
                    Ready::Picture(picture) => encode.frame(&picture),
                    Ready::Copied(frame) => {
                        encode.frame(&frame)?;
                        let _ = used.send(frame);
                        Ok(())
                    }
                }),
        );
        let copied = copying.join().expect("copying never panics");
        let heard = hearing.join().expect("the sound never panics");
        fed.and(heard).and(copied)
    })?;
    Ok(encode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_rates_of_the_result() {
        let mut project = Project::default();
        let shape = |project: &Project, lines, fps| {
            let shape = Shape::of(project, lines, fps);
            (shape.width, shape.height, shape.fps)
        };
        assert_eq!(shape(&project, 0, 0), (1920, 1080, 60.0));
        assert_eq!(shape(&project, 720, 30), (1280, 720, 30.0));
        assert_eq!(shape(&project, 2160, 120), (1920, 1080, 60.0));
        (project.canvas.width, project.canvas.height) = (1080, 1920);
        project.canvas.fps = 59.94;
        assert_eq!(shape(&project, 720, 30), (720, 1280, 29.97));
        project.canvas.fps = 144.0;
        assert_eq!(shape(&project, 0, 60).2, 60.0);
        assert_eq!(shape(&project, 0, 72).2, 72.0);
    }
}
