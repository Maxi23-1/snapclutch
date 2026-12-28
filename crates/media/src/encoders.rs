//! Which encoders work on this computer, and how each of them is told what to do.

use crate::run::{self, Args};
use crate::{Cancel, Ffmpeg};
use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, Effort, EncoderKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How well an encoder does on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Ability {
    /// With everything that makes pictures better.
    Full,
    /// Older cards refuse some options.
    Plain,
    No,
}

/// An encoder that works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Encoder {
    pub kind: EncoderKind,
    pub codec: Codec,
    pub plain: bool,
}

/// How many bits an encoder may use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Control {
    /// 0 to 100, see [`crate::Rate::Quality`].
    Quality(f32),
    /// Kilobits per second on average over the whole file.
    Size(f64),
    /// The encoder's own scale, if it [`Encoder::has_levels`].
    Level(f64),
}

type Key = (EncoderKind, Codec);

#[derive(Default)]
struct Memory {
    folder: Option<PathBuf>,
    /// Which FFmpeg the answers belong to.
    stamp: String,
    answers: HashMap<Key, Ability>,
}

/// What is kept on the disk.
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    stamp: String,
    /// Seconds since 1970.
    tested: u64,
    answers: Vec<(EncoderKind, Codec, Ability)>,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);
const FILE: &str = "encoders.json";
/// New drivers can make encoders work that did not. A look now and then is enough to notice.
const KEEP: Duration = Duration::from_secs(14 * 24 * 3600);

fn with_memory<T>(run: impl FnOnce(&mut Memory) -> T) -> T {
    let mut memory = MEMORY.lock().unwrap_or_else(PoisonError::into_inner);
    run(memory.get_or_insert_with(Memory::default))
}

/// Keeps the answers in this folder, so that the next start does not have to test again. Call it once.
pub fn remember_encoders_in(folder: &Path) {
    with_memory(|memory| {
        memory.folder = Some(folder.to_owned());
        memory.stamp.clear();
    });
}

/// Tests again next time, such as after a new graphics driver.
pub fn forget_encoders() {
    with_memory(|memory| {
        memory.answers.clear();
        if let Some(folder) = &memory.folder {
            let _ = std::fs::remove_file(folder.join(FILE));
        }
    });
}

/// The best encoder for a codec. Each one is tested once and the answer is remembered. The processor is
/// always the last choice, and always works for H.264.
pub fn best_encoder(ffmpeg: &Ffmpeg, codec: Codec) -> EncoderKind {
    working(ffmpeg, codec)
        .first()
        .map_or(EncoderKind::Software, |encoder| encoder.kind)
}

/// Every encoder that works, best first for each codec.
pub fn test_encoders(ffmpeg: &Ffmpeg) -> Vec<(EncoderKind, Codec)> {
    std::thread::scope(|scope| {
        let tests = [Codec::H264, Codec::Hevc, Codec::Av1]
            .map(|codec| scope.spawn(move || working(ffmpeg, codec)));
        tests
            .into_iter()
            .flat_map(|test| test.join().unwrap_or_default())
            .map(|encoder| (encoder.kind, encoder.codec))
            .collect()
    })
}

/// Kinds that can exist on this system, best first.
fn kinds() -> &'static [EncoderKind] {
    use EncoderKind::*;
    if cfg!(windows) {
        &[Nvenc, Amf, QuickSync, Software]
    } else if cfg!(target_os = "macos") {
        &[VideoToolbox, Software]
    } else {
        &[Nvenc, Vaapi, QuickSync, Software]
    }
}

/// All encoders that work for a codec, best first.
pub(crate) fn working(ffmpeg: &Ffmpeg, codec: Codec) -> Vec<Encoder> {
    std::thread::scope(|scope| {
        let tests: Vec<_> = kinds()
            .iter()
            .map(|&kind| scope.spawn(move || (kind, ability(ffmpeg, kind, codec))))
            .collect();
        tests
            .into_iter()
            .filter_map(|test| test.join().ok())
            .filter(|(_, ability)| *ability != Ability::No)
            .map(|(kind, ability)| Encoder {
                kind,
                codec,
                plain: ability == Ability::Plain,
            })
            .collect()
    })
}

/// It worked in the test but not now. It is not tried again until the program starts anew.
pub(crate) fn mark_broken(encoder: Encoder) {
    with_memory(|memory| {
        memory
            .answers
            .insert((encoder.kind, encoder.codec), Ability::No)
    });
}

fn ability(ffmpeg: &Ffmpeg, kind: EncoderKind, codec: Codec) -> Ability {
    let stamp = stamp(ffmpeg);
    let known = with_memory(|memory| {
        if memory.stamp != stamp {
            memory.answers = memory
                .folder
                .as_deref()
                .and_then(|folder| load(folder, &stamp))
                .unwrap_or_default();
            memory.stamp = stamp.clone();
        }
        memory.answers.get(&(kind, codec)).copied()
    });
    if let Some(ability) = known {
        return ability;
    }
    let works = |plain| {
        let encoder = Encoder { kind, codec, plain };
        test(ffmpeg, encoder, 640, 360)
    };
    let ability = if works(false) {
        Ability::Full
    } else if kind != EncoderKind::Software && works(true) {
        Ability::Plain
    } else {
        Ability::No
    };
    with_memory(|memory| {
        memory.answers.insert((kind, codec), ability);
        save(memory);
    });
    ability
}

/// Encodes a few pictures of this size and throws them away.
pub(crate) fn test(ffmpeg: &Ffmpeg, encoder: Encoder, width: u32, height: u32) -> bool {
    let Some(name) = encoder.name() else {
        return false;
    };
    let mut args = Args::new();
    args.join(encoder.device());
    args.add("-f lavfi -i");
    args.one(format!("color=gray:s={width}x{height}:r=30"));
    args.add("-frames:v 4");
    args.pair(
        "-vf",
        format!("format={}{}", encoder.memory_format(), encoder.upload()),
    );
    args.pair("-c:v", name);
    args.join(encoder.options(Effort::Balanced, Control::Size(1000.0), 30.0));
    args.add("-f null -");
    run::output(ffmpeg, &args, &Cancel::default()).is_ok()
}

/// Changes when somebody puts another FFmpeg there.
fn stamp(ffmpeg: &Ffmpeg) -> String {
    let data = std::fs::metadata(&ffmpeg.path).ok();
    let changed = data
        .as_ref()
        .and_then(|data| data.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    format!(
        "{}|{}|{}",
        ffmpeg.path.display(),
        data.map_or(0, |data| data.len()),
        changed.map_or(0, |time| time.as_secs())
    )
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn load(folder: &Path, stamp: &str) -> Option<HashMap<Key, Ability>> {
    let text = std::fs::read(folder.join(FILE)).ok()?;
    let saved: Saved = serde_json::from_slice(&text).ok()?;
    let fresh = now().abs_diff(saved.tested) < KEEP.as_secs();
    (saved.stamp == stamp && fresh).then(|| {
        saved
            .answers
            .into_iter()
            .map(|(kind, codec, ability)| ((kind, codec), ability))
            .collect()
    })
}

fn save(memory: &Memory) {
    let Some(folder) = &memory.folder else { return };
    let saved = Saved {
        stamp: memory.stamp.clone(),
        tested: now(),
        answers: memory
            .answers
            .iter()
            .map(|(&(kind, codec), &ability)| (kind, codec, ability))
            .collect(),
    };
    // Without the file it is only tested again.
    if let Ok(text) = serde_json::to_vec(&saved) {
        let _ = std::fs::create_dir_all(folder);
        let _ = std::fs::write(folder.join(FILE), text);
    }
}

impl Encoder {
    pub const X264: Self = Self {
        kind: EncoderKind::Software,
        codec: Codec::H264,
        plain: false,
    };

    pub fn name(self) -> Option<&'static str> {
        use Codec::*;
        use EncoderKind::*;
        Some(match (self.kind, self.codec) {
            (Nvenc, H264) => "h264_nvenc",
            (Nvenc, Hevc) => "hevc_nvenc",
            (Nvenc, Av1) => "av1_nvenc",
            (Amf, H264) => "h264_amf",
            (Amf, Hevc) => "hevc_amf",
            (Amf, Av1) => "av1_amf",
            (QuickSync, H264) => "h264_qsv",
            (QuickSync, Hevc) => "hevc_qsv",
            (QuickSync, Av1) => "av1_qsv",
            (VideoToolbox, H264) => "h264_videotoolbox",
            (VideoToolbox, Hevc) => "hevc_videotoolbox",
            (Vaapi, H264) => "h264_vaapi",
            (Vaapi, Hevc) => "hevc_vaapi",
            (Vaapi, Av1) => "av1_vaapi",
            (Software, H264) => "libx264",
            (Software, Hevc) => "libx265",
            (Software, Av1) => "libsvtav1",
            (VideoToolbox, Av1) | (Vulkan, _) => return None,
        })
    }

    /// To reach a size, this encoder is better told how good every picture should be, and tried again if the size is
    /// wrong. NVENC spreads bits badly when it follows a rate: with as many bits, the worst tenth of the pictures
    /// was 4 to 5 points of VMAF worse, and the size moved in steps of more than a tenth. The others were not
    /// measured, so they follow a rate.
    pub fn has_levels(self) -> bool {
        self.kind == EncoderKind::Nvenc && self.codec != Codec::Av1
    }

    pub fn hardware(self) -> bool {
        self.kind != EncoderKind::Software
    }

    /// Goes before the inputs. Only some encoders have to be told which card to use.
    pub fn device(self) -> Args {
        let mut args = Args::new();
        if self.kind == EncoderKind::Vaapi {
            args.add("-init_hw_device vaapi=va -filter_hw_device va");
        }
        args
    }

    /// Goes at the end of the filters when the pictures are in normal memory.
    pub fn upload(self) -> &'static str {
        match self.kind {
            EncoderKind::Vaapi => ",hwupload",
            _ => "",
        }
    }

    /// How pictures in normal memory have to be.
    pub fn memory_format(self) -> &'static str {
        match self.kind {
            EncoderKind::Software => "yuv420p",
            _ => "nv12",
        }
    }

    /// Everything that comes after `-c:v name`.
    pub fn options(self, effort: Effort, control: Control, fps: f64) -> Args {
        let mut args = Args::new();
        match self.kind {
            EncoderKind::Nvenc => self.nvenc(&mut args, effort, control),
            EncoderKind::Amf => self.amf(&mut args, effort, control),
            EncoderKind::QuickSync => self.quick_sync(&mut args, effort, control),
            EncoderKind::VideoToolbox => self.video_toolbox(&mut args, control),
            EncoderKind::Vaapi => self.vaapi(&mut args, control),
            EncoderKind::Software | EncoderKind::Vulkan => {
                self.software(&mut args, effort, control)
            }
        }
        // Long groups save bits. Jumping is still quick, because the files are small.
        args.pair("-g", ((fps * 5.0).round() as u32).max(1).to_string());
        if self.codec == Codec::Hevc {
            // Without this name Apple's players refuse the file.
            args.add("-tag:v hvc1");
        }
        args
    }

    /// An average, and room for moments that need more.
    fn rate(args: &mut Args, control: Control) {
        if let Control::Size(rate) = control {
            args.pair("-b:v", format!("{rate:.0}k"));
            args.pair("-maxrate", format!("{:.0}k", rate * 3.0));
            args.pair("-bufsize", format!("{:.0}k", rate * 6.0));
        }
    }

    fn nvenc(self, args: &mut Args, effort: Effort, control: Control) {
        // Looking ahead and encoding twice only help to follow a rate. With a level they cost a third of the
        // speed, and games came out up to 15% larger at the same VMAF.
        let passes = matches!(control, Control::Size(_));
        args.add(match (effort, passes) {
            // As fast as the card decodes, and 3 to 4 points of VMAF worse than p4 at the same size.
            (Effort::Fast, false) => "-preset p2",
            // p5 takes half as long again, for files that are at most 4% smaller.
            (Effort::Balanced, false) => "-preset p4",
            (Effort::Fast, true) => "-preset p4 -multipass qres -rc-lookahead 32",
            // Beyond this it takes twice as long for a gain that nobody can see.
            (Effort::Balanced, true) => "-preset p5 -multipass fullres -rc-lookahead 32",
            (Effort::Best, _) => "-preset p7 -multipass fullres -rc-lookahead 32",
        });
        // Spatial AQ is left out. It lost up to a point of VMAF and made files larger than asked.
        args.add("-tune hq -rc vbr");
        if !self.plain {
            args.add("-temporal-aq 1 -bf 3 -b_ref_mode middle");
        }
        if self.codec == Codec::H264 {
            args.add("-profile:v high");
        }
        match control {
            Control::Quality(quality) => {
                let level = match self.codec {
                    Codec::Av1 => crf(quality) * 1.3,
                    _ => crf(quality) + 2.0,
                };
                args.pair("-cq", format!("{level:.1}")).add("-b:v 0");
            }
            Control::Level(level) => {
                args.pair("-cq", format!("{:.2}", level.clamp(15.0, 51.0)))
                    .add("-b:v 0");
            }
            Control::Size(_) => Self::rate(args, control),
        }
    }

    fn amf(self, args: &mut Args, effort: Effort, control: Control) {
        args.add("-usage transcoding");
        args.add(match effort {
            Effort::Fast => "-quality balanced",
            _ => "-quality quality",
        });
        if !self.plain {
            args.add("-preanalysis 1");
            if self.codec != Codec::Av1 {
                args.add("-vbaq 1");
            }
        }
        match control {
            Control::Quality(quality) => {
                // AV1 counts to 255.
                let scale = if self.codec == Codec::Av1 { 5.0 } else { 1.0 };
                let level = format!("{:.0}", crf(quality) * scale);
                args.add("-rc cqp")
                    .pair("-qp_i", &level)
                    .pair("-qp_p", &level);
                if self.codec != Codec::Hevc {
                    args.pair("-qp_b", &level);
                }
            }
            _ => {
                args.add("-rc vbr_peak");
                Self::rate(args, control);
            }
        }
    }

    fn quick_sync(self, args: &mut Args, effort: Effort, control: Control) {
        args.add(match effort {
            Effort::Fast => "-preset fast",
            Effort::Balanced => "-preset slow",
            Effort::Best => "-preset veryslow",
        });
        if !self.plain {
            args.add("-extbrc 1 -look_ahead_depth 40 -bf 3");
        }
        match control {
            Control::Quality(quality) => {
                args.pair("-global_quality", format!("{:.0}", crf(quality)));
            }
            _ => Self::rate(args, control),
        }
    }

    fn video_toolbox(self, args: &mut Args, control: Control) {
        args.add("-allow_sw 0 -realtime 0");
        if !self.plain {
            args.add("-prio_speed 0");
        }
        match control {
            // Only Apple's own chips know this. The others fall back to the processor.
            Control::Quality(quality) => {
                args.pair("-q:v", format!("{:.0}", 25.0 + quality * 0.5));
            }
            Control::Size(rate) => {
                args.pair("-b:v", format!("{rate:.0}k"));
            }
            Control::Level(_) => {}
        }
    }

    fn vaapi(self, args: &mut Args, control: Control) {
        if !self.plain {
            args.add("-bf 2");
        }
        match control {
            Control::Quality(quality) => {
                let scale = if self.codec == Codec::Av1 { 5.0 } else { 1.0 };
                args.add("-rc_mode CQP");
                args.pair("-global_quality", format!("{:.0}", crf(quality) * scale));
            }
            _ => {
                args.add("-rc_mode VBR");
                Self::rate(args, control);
            }
        }
    }

    fn software(self, args: &mut Args, effort: Effort, control: Control) {
        args.add(match (self.codec, effort) {
            (Codec::Av1, Effort::Fast) => "-preset 10",
            (Codec::Av1, Effort::Balanced) => "-preset 8",
            (Codec::Av1, Effort::Best) => "-preset 6",
            (_, Effort::Fast) => "-preset veryfast",
            (_, Effort::Balanced) => "-preset medium",
            (_, Effort::Best) => "-preset slow",
        });
        if self.codec == Codec::H264 {
            args.add("-profile:v high");
        }
        match (control, self.codec) {
            (Control::Quality(quality), Codec::Av1) => {
                args.pair("-crf", format!("{:.0}", crf(quality) * 1.4));
            }
            (Control::Quality(quality), _) => {
                args.pair("-crf", format!("{:.1}", crf(quality)));
            }
            // It has no upper limit when it follows an average.
            (Control::Size(rate), Codec::Av1) => {
                args.pair("-b:v", format!("{rate:.0}k"));
            }
            _ => Self::rate(args, control),
        }
    }
}

/// The scale of x264: 14 has no visible loss, 21 looks like the source, 28 is fine on a phone.
fn crf(quality: f32) -> f32 {
    14.0 + (100.0 - quality.clamp(0.0, 100.0)) * 0.28
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_last_resort() {
        assert_eq!(kinds().last(), Some(&EncoderKind::Software));
        assert_eq!(Encoder::X264.name(), Some("libx264"));
    }

    #[test]
    fn answers_survive_a_restart_but_not_another_ffmpeg() {
        let folder = std::env::temp_dir().join(format!("snapclutch-enc-{}", std::process::id()));
        let mut memory = Memory {
            folder: Some(folder.clone()),
            stamp: "one".into(),
            ..Default::default()
        };
        let key = (EncoderKind::Nvenc, Codec::Hevc);
        memory.answers.insert(key, Ability::Plain);
        save(&memory);
        assert_eq!(load(&folder, "one").unwrap()[&key], Ability::Plain);
        assert!(load(&folder, "two").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_ffmpeg_means_the_processor() {
        let ffmpeg = Ffmpeg {
            path: "/nowhere/ffmpeg".into(),
        };
        assert_eq!(best_encoder(&ffmpeg, Codec::H264), EncoderKind::Software);
    }

    #[test]
    fn better_quality_means_a_lower_level() {
        assert!(crf(100.0) < crf(75.0) && crf(75.0) < crf(0.0));
        assert_eq!(crf(75.0), 21.0);
    }
}
