//! Encodes a clip in parts and steers them to the wanted size while they are made.
//!
//! The card is the limit, so two processes at once are not faster than one. But they hide the time that each one
//! needs to start, and what the first parts took says how the others have to be made.

use super::budget;
use super::pace::{Pace, Verdict};
use super::packets::Part;
use super::task::{Task, Track};
use crate::encoders::Control;
use crate::run::{self, Args, Unfinished};
use crate::trim::{ending, Cut, Done};
use crate::video::{Look, Way};
use crate::{Cancel, MediaError, Result, VideoInfo};
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

/// Processes at once. More only take memory.
const TOGETHER: usize = 2;
const PATIENCE: Duration = Duration::from_millis(40);

/// What to make.
pub struct Order<'a> {
    pub cut: &'a Cut,
    pub way: Way,
    pub look: Look,
    pub parts: &'a [Part],
    /// Bytes that each part would take at the usual level.
    pub guesses: Vec<f64>,
}

pub enum Made {
    /// The file, and the average level of its pictures.
    Done(Done, f64),
    /// The news were bad, so another format may be better.
    Stopped,
    /// No level makes it small enough.
    TooLarge,
}

/// Something that is found out while the first parts are made, and what follows from it: better guesses, or
/// nothing if the work should stop.
pub struct News<'a, T> {
    pub find: &'a (dyn Fn(&Cancel) -> Result<T> + Sync),
    pub judge: &'a mut dyn FnMut(T) -> Option<Vec<f64>>,
    /// The work is in vain if nothing can be found out.
    pub needed: bool,
}

enum Event<T> {
    Progress(usize, f64, u64),
    Part(usize, Result<u64>),
    News(Result<T>),
    Sound(Result<Track>),
}

pub fn make<T: Send>(
    task: &Task,
    order: &Order,
    mut news: Option<News<T>>,
    to: &Path,
    progress: &mut dyn FnMut(f64),
) -> Result<Made> {
    let stop = Cancel::default();
    let find = news.as_ref().map(|news| news.find);
    std::thread::scope(|scope| {
        let (sender, events) = channel::<Event<T>>();
        let (sounds, stopped) = (sender.clone(), stop.clone());
        let length = order.cut.length();
        let rate = task.sound_rate_for(length);
        scope.spawn(move || {
            let _ = sounds.send(Event::Sound(task.sound(order.cut, rate, to, &stopped)));
        });
        if let Some(find) = find {
            let (sender, stopped) = (sender.clone(), stop.clone());
            scope.spawn(move || {
                let _ = sender.send(Event::News(find(&stopped)));
            });
        }
        let mut work = Work {
            task,
            order,
            files: order.parts.iter().map(|_| None).collect(),
            shares: vec![0.0; order.parts.len()],
            shown: 0.0,
        };
        let tables = budget::container(length, order.look.fps(), task.heard);
        let room = |sound: u64| {
            let bytes = task.limit.saturating_sub(sound + tables) as f64;
            bytes.min(task.ceiling() * 125.0 * length)
        };
        let nominal = match task.heard {
            true => (f64::from(rate) * 125.0 * length) as u64,
            false => 0,
        };
        let mut pace = Pace::new(&order.guesses, room(nominal));
        let mut sound: Option<Track> = None;
        let (mut running, mut together, mut trouble) = (0, TOGETHER, 0);
        let result = loop {
            if task.cancel.is_cancelled() {
                break Err(MediaError::Cancelled);
            }
            while running < together {
                let Some((index, level)) = pace.next() else {
                    break;
                };
                work.shares[index] = 0.0;
                match work.start(index, level, to) {
                    Ok((args, pictures)) => {
                        running += 1;
                        let (sender, stopped) = (sender.clone(), stop.clone());
                        scope
                            .spawn(move || encode(task, &args, index, pictures, &stopped, &sender));
                    }
                    Err(error) => return fail(&stop, error),
                }
            }
            if running == 0 && sound.is_some() && news.is_none() {
                match pace.judge() {
                    Verdict::Again => continue,
                    Verdict::TooLarge => break Ok(Made::TooLarge),
                    Verdict::Good => {}
                }
                match work.join(sound.as_ref(), to) {
                    Ok(file) => {
                        let bytes =
                            std::fs::metadata(&file.path).map_or(u64::MAX, |data| data.len());
                        if bytes > task.limit {
                            // The tables were larger than expected.
                            pace.set_room(pace.total() - (bytes - task.limit) as f64);
                            continue;
                        }
                        break file
                            .finish()
                            .map(|bytes| Made::Done(work.done(bytes, to), pace.level()));
                    }
                    Err(error) => break Err(error),
                }
            }
            match events.recv_timeout(PATIENCE) {
                Ok(Event::Progress(index, share, bytes)) => {
                    work.shares[index] = share;
                    pace.progress(index, share, bytes);
                    progress(work.shown());
                }
                Ok(Event::Part(index, Ok(bytes))) => {
                    running -= 1;
                    work.shares[index] = 1.0;
                    pace.finished(index, bytes);
                    progress(work.shown());
                }
                Ok(Event::Part(index, Err(error))) => {
                    running -= 1;
                    trouble += 1;
                    let hopeless = matches!(
                        error,
                        MediaError::Cancelled | MediaError::DiskFull | MediaError::NeedsFfmpeg
                    );
                    if hopeless || trouble > 2 {
                        break Err(error);
                    }
                    // Some cards make only one video at a time, and memory can be short.
                    together = 1;
                    pace.failed(index);
                }
                Ok(Event::Sound(Ok(track))) => {
                    pace.set_room(room(track.bytes));
                    sound = Some(track);
                }
                Ok(Event::News(found)) => {
                    let judged = news.take().map(|news| match found {
                        Ok(found) => (news.judge)(found),
                        // Then the parts themselves have to be enough.
                        Err(_) if !news.needed => Some(Vec::new()),
                        Err(_) => None,
                    });
                    match judged {
                        Some(Some(guesses)) => pace.learn(&guesses),
                        Some(None) => break Ok(Made::Stopped),
                        None => {}
                    }
                }
                Ok(Event::Sound(Err(error))) => break Err(error),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(MediaError::Other("the work ended early".into()))
                }
            }
        };
        stop.cancel();
        result
    })
}

fn fail(stop: &Cancel, error: MediaError) -> Result<Made> {
    stop.cancel();
    Err(error)
}

fn encode<T>(
    task: &Task,
    (args, path): &(Args, std::path::PathBuf),
    index: usize,
    seconds: f64,
    stop: &Cancel,
    events: &Sender<Event<T>>,
) {
    let result = run::convert(task.ffmpeg, args, stop, &mut |at| {
        let share = (at.at / seconds).clamp(0.0, 1.0);
        let _ = events.send(Event::Progress(index, share, at.bytes));
        Ok(())
    });
    let bytes = result.and_then(|_| Ok(std::fs::metadata(path)?.len()));
    let _ = events.send(Event::Part(index, bytes));
}

struct Work<'a> {
    task: &'a Task<'a>,
    order: &'a Order<'a>,
    files: Vec<Option<Unfinished>>,
    /// How much of each part is done.
    shares: Vec<f64>,
    /// How much of everything was said to be done.
    shown: f64,
}

impl Work<'_> {
    /// How much is done. It stands still while parts are made again, because it must never go back.
    fn shown(&mut self) -> f64 {
        let length = |part: &Part| part.end - part.start;
        let all: f64 = self.order.parts.iter().map(length).sum();
        let done = self.order.parts.iter().zip(&self.shares);
        let done: f64 = done.map(|(part, share)| length(part) * share).sum();
        self.shown = self.shown.max(0.97 * done / all.max(1e-6)).min(1.0);
        self.shown
    }

    /// The call that encodes one part, and its length in seconds.
    #[allow(clippy::type_complexity)]
    fn start(
        &mut self,
        index: usize,
        level: f64,
        to: &Path,
    ) -> Result<((Args, std::path::PathBuf), f64)> {
        let Order { way, look, .. } = *self.order;
        let part = &self.order.parts[index];
        let video = self.task.video;
        let file = Unfinished::next_to(&to.with_extension("mp4"))?;
        let mut args = way.decoder(video);
        args.add("-an -sn -dn");
        // The first picture must not get lost when times are rounded, but a time before the key frame would mean to
        // decode everything since the one before.
        let picture = 1.0 / video.fps;
        let (from, shift) = match part.exact {
            true => (part.at - 0.25 * picture, 0.0),
            false => {
                args.add("-noaccurate_seek");
                (part.at + 0.1 * picture, 0.2 * picture)
            }
        };
        args.input(&self.order.cut.path, from, None);
        args.pair("-map", format!("0:{}", video.stream));
        // Every part has a fixed number of pictures, so that they stay in step with the sound.
        let even = VideoInfo {
            rate: look.rate,
            ..video.clone()
        };
        let (over, under) = look.rate;
        args.pair(
            "-vf",
            format!(
                "setpts=PTS+{shift:.6}/TB,fps={over}/{under}:start_time=0,{}",
                way.filters(&even, &look)
            ),
        );
        args.pair("-frames:v", part.pictures(look.fps()).max(1).to_string());
        args.join(way.encoder(self.task.output.effort, Control::Level(level), look.fps()));
        args.add("-f mp4").path(&file.path);
        let path = file.path.clone();
        self.files[index] = Some(file);
        Ok(((args, path), part.end - part.start))
    }

    fn join(&self, sound: Option<&Track>, to: &Path) -> Result<Unfinished> {
        let fps = self.order.look.fps();
        let mut text = String::from("ffconcat version 1.0\n");
        for (file, part) in self.files.iter().flatten().zip(self.order.parts) {
            // The list lies in the same folder.
            let name = file.path.file_name().unwrap_or_default().to_string_lossy();
            let seconds = f64::from(part.pictures(fps).max(1)) / fps;
            text += &format!("file '{name}'\nduration {seconds:.6}\n");
        }
        let list = Unfinished::next_to(&to.with_extension("txt"))?;
        std::fs::write(&list.path, text)?;
        let file = Unfinished::next_to(to)?;
        let mut args = Args::new();
        args.add("-f concat -safe 0").input(&list.path, 0.0, None);
        if let Some(sound) = sound.and_then(|sound| sound.file.as_ref()) {
            args.input(&sound.path, 0.0, None).add("-map 0:v -map 1:a");
        }
        args.add("-c copy");
        if self.order.way.encoder.codec == snapclutch_core::Codec::Hevc {
            args.add("-tag:v hvc1");
        }
        args.join(ending(&file.path));
        run::output(self.task.ffmpeg, &args, self.task.cancel)?;
        Ok(file)
    }

    fn done(&self, bytes: u64, to: &Path) -> Done {
        let Order { way, look, .. } = *self.order;
        Done {
            path: to.to_owned(),
            bytes,
            duration: self.order.cut.length(),
            width: look.width,
            height: look.height,
            fps: look.fps(),
            codec: way.encoder.codec,
            encoder: Some(way.encoder.kind),
            quality: None,
        }
    }
}
