//! Pictures in and out of FFmpeg, for the renderer of the editor.

use crate::encoders::{self, Control, Encoder};
use crate::probe::{calculated_rate, pictures_of};
use crate::run::{self, Args, Process, Unfinished};
use crate::trim::ending;
use crate::video::{card_decoder, Look};
use crate::{Cancel, Done, Ffmpeg, MediaError, Result};
use snapclutch_core::{Codec, Effort};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

/// How a picture lies in memory, without gaps between the lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pixels {
    /// Four bytes for each pixel, with alpha that is not multiplied in.
    #[default]
    Rgba,
    /// A plane of brightness and then one of colors at half the size. BT.709, limited range. A third of the
    /// size of `Rgba`, so prefer it for videos.
    Nv12,
}

impl Pixels {
    pub fn bytes(self, width: u32, height: u32) -> usize {
        let pixels = width as usize * height as usize;
        match self {
            Self::Rgba => pixels * 4,
            Self::Nv12 => pixels + 2 * width.div_ceil(2) as usize * height.div_ceil(2) as usize,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramesSettings {
    /// Seconds in the file where the first picture is taken.
    pub from: f64,
    /// The picture is scaled to exactly this. For `Nv12` both must be even.
    pub width: u32,
    pub height: u32,
    /// Pictures per second to give. They are repeated or left out to match the time.
    pub fps: f64,
    pub pixels: Pixels,
}

/// Longer than any picture of a normal video stays, in seconds.
const SHOWN: f64 = 0.12;

/// Reads a video from one place on. Going back or jumping means opening it again.
pub struct Frames {
    process: Process,
    stdout: ChildStdout,
    bytes: usize,
    cancel: Cancel,
}

impl Frames {
    /// Gives what a player shows at `settings.from`, and then what it shows at the time of every next picture.
    pub fn open(
        ffmpeg: &Ffmpeg,
        path: &Path,
        settings: FramesSettings,
        cancel: &Cancel,
    ) -> Result<Self> {
        let FramesSettings {
            from,
            width,
            height,
            fps,
            pixels,
        } = settings;
        // Seeking leaves out pictures that started before that time, but one of them may still be on screen.
        let early = SHOWN.min(from);
        let rate = calculated_rate(fps);
        let mut args = Args::new();
        // On an RTX 3070 this is a quarter to a third faster, and it leaves the processor to the renderer.
        args.add(card_decoder(encoders::best_encoder(ffmpeg, Codec::H264)));
        args.add("-an -sn -dn");
        args.input(path, from - early, None);
        // Every picture stays until the next one starts. The extra millisecond forgives rounded times.
        // A cover can come before the video.
        let (map, video) = match pictures_of(ffmpeg, path) {
            Some(video) => (format!("0:{}", video.stream), video),
            None => ("0:v:0".into(), Default::default()),
        };
        let matrix = match video.guess_bt709 {
            true => ":in_color_matrix=bt709",
            false => "",
        };
        let mut filters = format!(
            "setpts=PTS-{:.6}/TB,fps={}/{}:start_time=0:round=up,scale={width}:{height}{matrix}",
            early + 0.001,
            rate.0,
            rate.1
        );
        if video.hdr {
            // The same as for exports and preview copies, or it would be darker here.
            filters += ":out_primaries=bt709:out_transfer=bt709";
        }
        filters += match pixels {
            // Without this flag white becomes a greenish grey, because the quick way to RGBA counts in few bits.
            Pixels::Rgba => ":flags=bicubic+full_chroma_int,format=rgba",
            Pixels::Nv12 => ":flags=bicubic:out_color_matrix=bt709:out_range=tv,format=nv12",
        };
        args.pair("-map", map);
        args.pair("-vf", filters);
        args.add("-fps_mode passthrough -f rawvideo pipe:1");
        let mut process = Process::start(ffmpeg, &mut run::command(ffmpeg, &args))?;
        let stdout = process.child.stdout.take().expect("stdout is piped");
        Ok(Self {
            process,
            stdout,
            bytes: pixels.bytes(width, height),
            cancel: cancel.clone(),
        })
    }

    /// Puts the next picture into `picture`, which is made as large as needed. `false` after the last one.
    pub fn next(&mut self, picture: &mut Vec<u8>) -> Result<bool> {
        if self.cancel.is_cancelled() {
            self.process.kill();
            return Err(MediaError::Cancelled);
        }
        picture.resize(self.bytes, 0);
        let mut filled = 0;
        while filled < self.bytes {
            match self.stdout.read(&mut picture[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
        if filled == self.bytes {
            return Ok(true);
        }
        let status = self.process.child.wait()?;
        if status.success() {
            Ok(false)
        } else {
            Err(run::explain(&self.process.take_log()))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    /// 0 to 100. 75 looks the same as the source to most people.
    Quality(f32),
    /// Kilobits per second.
    Bitrate(u32),
    /// Large and nearly without loss, made fast. For a file that [`fit`](crate::fit::fit) shrinks afterwards.
    Intermediate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EncodeSettings {
    /// Of the pictures that come in. Odd sizes lose one line or column.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub pixels: Pixels,
    pub codec: Codec,
    pub effort: Effort,
    pub rate: Rate,
}

/// Where the sound of an encoded video comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    None,
    /// All audio streams of a file.
    File(PathBuf),
    /// Stereo at 48 kHz through [`Encode::sound`], before, between or after the pictures.
    Stream,
}

/// An FFmpeg that gets something through its input.
struct Sink(Mutex<Open>);

struct Open {
    process: Process,
    stdin: Option<ChildStdin>,
}

impl Sink {
    fn start(ffmpeg: &Ffmpeg, args: &Args) -> Result<Self> {
        let mut command = run::command(ffmpeg, args);
        command.stdin(Stdio::piped()).stdout(Stdio::null());
        let mut process = Process::start(ffmpeg, &mut command)?;
        let stdin = process.child.stdin.take();
        Ok(Self(Mutex::new(Open { process, stdin })))
    }

    fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(stdin) = &mut open.stdin else {
            return Err(MediaError::Other("the encoder has ended".into()));
        };
        if stdin.write_all(bytes).is_ok() {
            return Ok(());
        }
        // It ended by itself. Its log knows why.
        open.stdin = None;
        let _ = open.process.child.wait();
        Err(run::explain(&open.process.take_log()))
    }

    fn finish(self) -> Result<()> {
        let mut open = self.0.into_inner().unwrap_or_else(PoisonError::into_inner);
        open.stdin = None;
        open.process.finish().map(|_| ())
    }
}

/// Makes an MP4 out of pictures and sound. Dropping it before `finish` leaves nothing behind.
///
/// Pictures and sound may come from two threads. That is faster, because neither waits for the other's FFmpeg.
pub struct Encode {
    ffmpeg: Ffmpeg,
    video: Sink,
    sound: Option<(Sink, Unfinished)>,
    file: Unfinished,
    to: PathBuf,
    encoder: Encoder,
    look: Look,
    bytes: usize,
    pictures: AtomicU64,
    cancel: Cancel,
}

impl Encode {
    pub fn start(
        ffmpeg: &Ffmpeg,
        settings: &EncodeSettings,
        sound: Sound,
        to: &Path,
        cancel: &Cancel,
    ) -> Result<Self> {
        let look = Look {
            width: settings.width / 2 * 2,
            height: settings.height / 2 * 2,
            rate: calculated_rate(settings.fps),
        };
        let encoder = choose(ffmpeg, settings.codec, &look);
        let file = Unfinished::next_to(to)?;
        let mut args = encoder.device();
        args.add("-f rawvideo -pixel_format");
        args.one(match settings.pixels {
            Pixels::Rgba => "rgba",
            Pixels::Nv12 => "nv12",
        });
        args.pair(
            "-video_size",
            format!("{}x{}", settings.width, settings.height),
        );
        args.pair("-framerate", format!("{}/{}", look.rate.0, look.rate.1));
        args.add("-i pipe:0");
        if let Sound::File(path) = &sound {
            args.input(path, 0.0, None)
                .add("-map 0:v -map 1:a? -c:a aac -b:a 192k");
        }
        let mut filters = String::new();
        if (look.width, look.height) != (settings.width, settings.height) {
            filters += &format!("crop={}:{}:0:0,", look.width, look.height);
        }
        if settings.pixels == Pixels::Rgba {
            filters += "scale=out_color_matrix=bt709:out_range=tv:flags=bicubic,";
        }
        filters += &format!(
            "format={},setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709{}",
            encoder.memory_format(),
            encoder.upload()
        );
        args.pair("-vf", filters);
        args.pair("-c:v", encoder.name().unwrap_or("libx264"));
        let (effort, control) = match settings.rate {
            Rate::Quality(quality) => (settings.effort, Control::Quality(quality)),
            Rate::Bitrate(rate) => (settings.effort, Control::Size(rate.into())),
            Rate::Intermediate => (Effort::Fast, Control::Quality(96.0)),
        };
        args.join(encoder.options(effort, control, look.fps()));
        match sound {
            // It is only a part of the result, which gets its table at the front when both are joined.
            Sound::Stream => args.add("-f mp4").path(&file.path),
            _ => args.join(ending(&file.path)),
        };
        let sound = match sound {
            Sound::Stream => {
                let file = Unfinished::next_to(to)?;
                let mut args = Args::new();
                args.add("-f f32le -ar 48000 -ac 2 -i pipe:0 -c:a aac -b:a 192k -f mp4");
                args.path(&file.path);
                Some((Sink::start(ffmpeg, &args)?, file))
            }
            _ => None,
        };
        Ok(Self {
            video: Sink::start(ffmpeg, &args)?,
            ffmpeg: ffmpeg.clone(),
            sound,
            file,
            to: to.to_owned(),
            encoder,
            look,
            bytes: settings.pixels.bytes(settings.width, settings.height),
            pictures: AtomicU64::new(0),
            cancel: cancel.clone(),
        })
    }

    /// Takes the next picture. If the encoder of the graphics card gives up in the middle, this fails, and a new
    /// `Encode` will use another one.
    pub fn frame(&self, picture: &[u8]) -> Result<()> {
        self.check()?;
        if picture.len() != self.bytes {
            return Err(MediaError::Other("the picture has the wrong size".into()));
        }
        self.pictures.fetch_add(1, Relaxed);
        blame(self.encoder, self.video.write(picture))
    }

    /// Takes the next samples, left and right in turn.
    pub fn sound(&self, samples: &[f32]) -> Result<()> {
        self.check()?;
        let Some((sound, _)) = &self.sound else {
            return Err(MediaError::Other(
                "this video has no stream of sound".into(),
            ));
        };
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        sound.write(&bytes)
    }

    pub fn finish(self) -> Result<Done> {
        self.check()?;
        let Self {
            ffmpeg,
            video,
            sound,
            mut file,
            to,
            encoder,
            look,
            pictures,
            cancel,
            ..
        } = self;
        blame(encoder, video.finish())?;
        if let Some((sink, sound)) = sound {
            sink.finish()?;
            let joined = Unfinished::next_to(&to)?;
            join(
                &ffmpeg,
                &file.path,
                Some(&sound.path),
                &joined.path,
                &cancel,
            )?;
            file = joined;
        }
        Ok(Done {
            bytes: file.finish()?,
            path: to,
            duration: pictures.into_inner() as f64 / look.fps(),
            width: look.width,
            height: look.height,
            fps: look.fps(),
            codec: encoder.codec,
            encoder: Some(encoder.kind),
            quality: None,
        })
    }

    fn check(&self) -> Result<()> {
        match self.cancel.is_cancelled() {
            true => Err(MediaError::Cancelled),
            false => Ok(()),
        }
    }
}

/// An encoder that worked in the test but fails now is not used again.
fn blame<T>(encoder: Encoder, result: Result<T>) -> Result<T> {
    if encoder.hardware()
        && matches!(
            result,
            Err(MediaError::Other(_) | MediaError::Unsupported(_))
        )
    {
        encoders::mark_broken(encoder);
    }
    result
}

/// The best encoder that takes pictures of this size.
fn choose(ffmpeg: &Ffmpeg, codec: Codec, look: &Look) -> Encoder {
    let usual = (256..=4096).contains(&look.width) && (256..=4096).contains(&look.height);
    let mut all = encoders::working(ffmpeg, codec);
    all.extend(encoders::working(ffmpeg, Codec::H264));
    all.into_iter()
        .find(|&encoder| {
            let sure = usual || !encoder.hardware();
            sure || encoders::test(ffmpeg, encoder, look.width, look.height)
        })
        .unwrap_or(Encoder::X264)
}

/// Puts pictures and sound that are ready into one file.
pub(crate) fn join(
    ffmpeg: &Ffmpeg,
    video: &Path,
    sound: Option<&Path>,
    to: &Path,
    cancel: &Cancel,
) -> Result<()> {
    let mut args = Args::new();
    args.input(video, 0.0, None);
    if let Some(sound) = sound {
        args.input(sound, 0.0, None).add("-map 0:v -map 1:a");
    }
    args.add("-c copy").join(ending(to));
    run::output(ffmpeg, &args, cancel).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_have_the_right_number_of_bytes() {
        assert_eq!(Pixels::Rgba.bytes(4, 2), 32);
        assert_eq!(Pixels::Nv12.bytes(4, 2), 12);
        assert_eq!(Pixels::Nv12.bytes(3, 3), 9 + 8);
    }
}
