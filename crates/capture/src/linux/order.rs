//! Decides what gpu-screen-recorder is told, as functions of plain data.
//!
//! The options are those of `gpu-screen-recorder(1)` and of `src/args_parser.c`, read in version 6.2.4 and
//! in 5.13.8, which Debian and Ubuntu have.

use super::info::{Info, Player, Version};
use crate::{size::Rect, CaptureError};
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Codec, EncoderKind};
use snapclutch_replay::Time;
use std::path::PathBuf;

/// Older ones do not know `-a app:`.
pub const OLDEST: Version = [5, 0, 0];
/// Since then options can be handed on to FFmpeg's muxer.
const MUXER_OPTIONS: Version = [5, 11, 3];
/// Since then all times count from the start of the capture, and no longer from the first packet of a stream.
const COMMON_START: Version = [6, 1, 1];
/// Since then a part of a monitor can be recorded.
pub const REGIONS: Version = [5, 3, 0];

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The first one that the program finds.
    AnyMonitor,
    Monitor(String),
    /// A part of a monitor, as its place on the whole desktop.
    Region {
        place: (i32, i32),
        size: (u32, u32),
    },
    /// A window of X11.
    Window(u32),
    /// The desktop asks the user, and the file remembers the answer.
    Portal(Option<PathBuf>),
}

impl Source {
    fn arguments(&self) -> Vec<String> {
        let name = match self {
            Self::AnyMonitor => "screen".into(),
            Self::Monitor(name) => name.clone(),
            Self::Region { .. } => "region".into(),
            Self::Window(id) => id.to_string(),
            Self::Portal(_) => "portal".into(),
        };
        let mut all = vec!["-w".into(), name];
        if let Self::Region { place, size } = self {
            let region = format!("{}x{}+{}+{}", size.0, size.1, place.0, place.1);
            all.extend(["-region".into(), region]);
        }
        if let Self::Portal(memory) = self {
            all.extend(["-restore-portal-session".into(), "yes".into()]);
            if let Some(memory) = memory {
                let memory = memory.to_string_lossy().into_owned();
                all.extend(["-portal-session-token-filepath".into(), memory]);
            }
        }
        all
    }
}

/// Regions are counted in the pixels of the whole desktop, where a monitor with a scale of 200 % is half as
/// large. `place` is the monitor there.
pub fn region(part: Rect, monitor: (u32, u32), place: Rect) -> Source {
    let scale = place.width() as f64 / monitor.0.max(1) as f64;
    let scaled = |length: f64| (length * scale).round();
    Source::Region {
        place: (
            place.left + scaled(part.left as f64) as i32,
            place.top + scaled(part.top as f64) as i32,
        ),
        size: (
            scaled(part.width() as f64).max(1.0) as u32,
            scaled(part.height() as f64).max(1.0) as u32,
        ),
    }
}

/// One track of sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub role: AudioRole,
    pub title: String,
    /// What `-a` gets.
    pub input: String,
}

/// Which encoder does it, or why none can.
pub fn encoder(config: &CaptureConfig, info: &Info) -> Result<EncoderKind, String> {
    let listed = info.encoders();
    let can = |kind| listed.contains(&(kind, config.codec));
    let found = match config.encoder {
        Some(kind) => can(kind).then_some(kind),
        None => listed
            .iter()
            .find(|(_, codec)| *codec == config.codec)
            .map(|(kind, _)| *kind),
    };
    let codec = word(config.codec);
    found.ok_or_else(|| match config.encoder {
        Some(kind) => format!("{kind:?} does not encode {codec} here"),
        // What most people run into, see the FAQ of gpu-screen-recorder.
        None => format!(
            "the graphics driver encodes no {codec}. Fedora, openSUSE and Manjaro leave out the codecs of \
             AMD and Intel, and a package of theirs or the Flatpak of gpu-screen-recorder brings them back"
        ),
    })
}

fn word(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264",
        Codec::Hevc => "hevc",
        Codec::Av1 => "av1",
    }
}

/// The largest picture that all graphics cards take.
pub fn limit(codec: Codec) -> (u32, u32) {
    match codec {
        Codec::H264 => (4096, 4096),
        _ => (8192, 8192),
    }
}

/// `size` is that of the recording, if the size of the source is known.
pub fn recording(
    config: &CaptureConfig,
    version: Version,
    source: &Source,
    size: Option<(u32, u32)>,
    encoder: EncoderKind,
    sounds: &[Sound],
) -> Vec<String> {
    let mut all = source.arguments();
    let mut add = |name: &str, value: String| all.extend([name.into(), value]);
    match size {
        Some((width, height)) => add("-s", format!("{width}x{height}")),
        // The width is only there to be no limit.
        None if config.height > 0 => {
            add("-s", format!("{}x{}", limit(config.codec).0, config.height))
        }
        None => {}
    }
    add("-f", config.fps.clamp(1, 1000).to_string());
    // The rate that was asked for, less when the graphics card is late, and never pictures to catch up.
    add("-fm", "vfr".into());
    let vulkan = if encoder == EncoderKind::Vulkan {
        "_vulkan"
    } else {
        ""
    };
    add("-k", format!("{}{vulkan}", word(config.codec)));
    if encoder == EncoderKind::Software {
        add("-encoder", "cpu".into());
    }
    add("-bm", "cbr".into());
    add("-q", config.bitrate.max(100).to_string());
    add(
        "-keyint",
        format!("{:.3}", config.key_interval.clamp(0.1, 60.0)),
    );
    add("-cursor", yes(config.cursor));
    for sound in sounds {
        add("-a", sound.input.clone());
    }
    if !sounds.is_empty() {
        add("-ac", "aac".into());
    }
    add("-v", "no".into());
    // Without -o it goes to the standard output.
    add("-c", "mkv".into());
    if version >= MUXER_OPTIONS {
        // The muxer collects a second otherwise, and a clip would end that much too early.
        add("-ffmpeg-opts", "cluster_time_limit=100".into());
    }
    all
}

pub fn screenshot(config: &CaptureConfig, source: &Source, path: &str) -> Vec<String> {
    let mut all = source.arguments();
    all.extend([
        "-cursor".into(),
        yes(config.cursor),
        "-v".into(),
        "no".into(),
    ]);
    all.extend(["-o".into(), path.into()]);
    all
}

fn yes(on: bool) -> String {
    if on { "yes" } else { "no" }.into()
}

/// How much later than it was heard a packet of sound is stamped. FFmpeg's encoder keeps back the first of
/// its blocks and puts another one before the start, but gpu-screen-recorder stamps what comes out with the
/// time of what went in.
pub fn sound_delay(version: Version, rate: u32) -> Time {
    let blocks = if version >= COMMON_START { 2 } else { 1 };
    blocks * 1024 * 1_000_000_000 / rate.max(1) as Time
}

/// What to do after the program ended by itself.
#[derive(Debug, PartialEq)]
pub enum Next {
    Again,
    /// The window closed. Games replace theirs, for example when they switch to full screen.
    LookForWindow,
    GiveUp(CaptureError),
}

/// The codes are in `include/recorder/error.h` and `src/capture/portal.c`.
pub fn next(code: Option<i32>, errors: String, is_window: bool, began: bool) -> Next {
    Next::GiveUp(match code {
        // Everything ended as it should, but nobody asked for it.
        Some(0) if began && is_window => return Next::LookForWindow,
        // The user closed the question of the desktop, or the window that was chosen there.
        Some(60) if began => CaptureError::TargetGone,
        Some(60) => CaptureError::NotAllowed("screen".into()),
        Some(51) => CaptureError::TargetGone,
        Some(11 | 52..=54) => CaptureError::NoEncoder(errors),
        _ => return Next::Again,
    })
}

/// What there is to record sound from.
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub devices: Vec<String>,
    pub players: Vec<Player>,
    /// Names that the game may play under. Empty without a game.
    pub game: Vec<String>,
    /// Single programs can be recorded.
    pub programs: bool,
}

const OUTPUT: &str = "default_output";
const INPUT: &str = "default_input";
/// How our own sounds are called, such as the one after saving.
const OWN: [&str; 2] = ["Snapclutch", "PipeWire ALSA [snapclutch]"];

/// The tracks that are possible, and what the user has to know about the others.
pub fn sounds(tracks: &[AudioTrackConfig], inputs: &Inputs) -> (Vec<Sound>, Vec<String>) {
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    let has = |device: &str| inputs.devices.iter().any(|known| known == device);
    let has_game = inputs.programs && !inputs.game.is_empty();
    for track in tracks.iter().filter(|track| track.enabled) {
        let (title, input) = match track.role {
            AudioRole::Game => {
                if inputs.game.is_empty() {
                    continue;
                }
                let input = has_game.then(|| programs("app:", &inputs.game));
                if input.is_none() {
                    warnings.push(
                        "The sound of the game has no track of its own, because that needs PipeWire".into(),
                    );
                }
                ("Game".to_owned(), input)
            }
            AudioRole::System if has_game => {
                let mut names = inputs.game.clone();
                names.extend(OWN.map(str::to_owned));
                ("System".into(), Some(programs("app-inverse:", &names)))
            }
            AudioRole::System => {
                let input = has(OUTPUT).then(|| OUTPUT.to_owned());
                if input.is_none() {
                    warnings.push("System is not recorded: there is no output for sound".into());
                }
                ("System".into(), input)
            }
            AudioRole::Mic => {
                let chosen = track.device.as_deref().filter(|name| !name.is_empty());
                let own = chosen
                    .filter(|name| has(name))
                    .map(|name| format!("device:{name}"));
                let input = own.or_else(|| {
                    let other = has(INPUT).then(|| INPUT.to_owned());
                    if other.is_none() {
                        warnings.push("Microphone is not recorded: there is none".into());
                    } else if chosen.is_some() {
                        warnings.push(
                            "The chosen microphone is missing, so the usual one is recorded".into(),
                        );
                    }
                    other
                });
                ("Microphone".into(), input)
            }
            AudioRole::App => {
                let Some(program) = track.program.as_deref().filter(|name| !name.is_empty()) else {
                    continue;
                };
                let names = names_of(program, &inputs.players);
                let title = names.first().cloned().unwrap_or_default();
                let input = inputs.programs.then(|| programs("app:", &names));
                if input.is_none() {
                    warnings.push(format!(
                        "{title} is not recorded, because that needs PipeWire"
                    ));
                }
                (title, input)
            }
        };
        if let Some(input) = input {
            if (track.volume - 1.0).abs() > 0.01 {
                warnings.push(format!(
                    "{title} is recorded with its own volume, which cannot be changed here"
                ));
            }
            found.push(Sound {
                role: track.role,
                title,
                input,
            });
        }
    }
    (found, warnings)
}

/// Several inputs of one track have `|` between them, so a name with that cannot be asked for.
fn programs(way: &str, names: &[String]) -> String {
    let names = names.iter().filter(|name| !name.contains('|'));
    names
        .map(|name| format!("{way}{name}"))
        .collect::<Vec<_>>()
        .join("|")
}

fn push(names: &mut Vec<String>, name: &str) {
    if !name.is_empty() && !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
        names.push(name.to_owned());
    }
}

/// The name of a program without a folder and without `.exe`.
fn stem(program: &str) -> &str {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    match file
        .len()
        .checked_sub(4)
        .and_then(|at| file.split_at_checked(at))
    {
        Some((stem, end)) if end.eq_ignore_ascii_case(".exe") => stem,
        _ => file,
    }
}

/// How a program may be called where sound is played. It starts with the name for people.
pub fn names_of(program: &str, players: &[Player]) -> Vec<String> {
    let mut names = Vec::new();
    let own = stem(program);
    push(&mut names, own);
    push(
        &mut names,
        program.rsplit(['/', '\\']).next().unwrap_or(program),
    );
    for player in players {
        if stem(&player.program).eq_ignore_ascii_case(own) {
            push(&mut names, &player.name);
        }
    }
    names
}

/// The same for the game, from its processes and what they were started with.
pub fn names_of_game(processes: &[u32], programs: &[String], players: &[Player]) -> Vec<String> {
    let mut names = Vec::new();
    for player in players {
        if player.process.is_some_and(|id| processes.contains(&id)) {
            push(&mut names, &player.name);
        }
    }
    // It may not have played anything yet. Then these are good guesses: Wine takes the file name, and SDL
    // and FMOD take the name of the program.
    for program in programs {
        push(&mut names, stem(program));
        push(
            &mut names,
            program.rsplit(['/', '\\']).next().unwrap_or(program),
        );
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_is_counted_on_the_whole_desktop() {
        let part = Rect::part(200, 100, 1000, 500, (3840, 2160)).unwrap();
        // To the right of another monitor, with a scale of 200 %.
        let place = Rect {
            left: 1920,
            ..Rect::of(1920 + 1920, 1080)
        };
        let expected = Source::Region {
            place: (2020, 50),
            size: (500, 250),
        };
        assert_eq!(region(part, (3840, 2160), place), expected);
    }

    fn info() -> Info {
        Info {
            version: [6, 2, 4],
            codecs: ["h264", "h264_software", "hevc", "h264_vulkan"]
                .map(Into::into)
                .into(),
            ..Info::default()
        }
    }

    fn track(role: AudioRole) -> AudioTrackConfig {
        AudioTrackConfig {
            role,
            ..AudioTrackConfig::default()
        }
    }

    fn inputs() -> Inputs {
        Inputs {
            devices: [OUTPUT, INPUT, "alsa_input.blue"].map(Into::into).into(),
            players: Vec::new(),
            game: vec!["hl2_linux".into()],
            programs: true,
        }
    }

    #[test]
    fn a_whole_order() {
        let config = CaptureConfig {
            height: 1080,
            ..CaptureConfig::default()
        };
        let (sounds, warnings) = sounds(&config.audio, &inputs());
        assert!(warnings.is_empty());
        let encoder = encoder(&config, &info()).unwrap();
        let source = Source::Monitor("DP-1".into());
        let all = recording(
            &config,
            [6, 2, 4],
            &source,
            Some((1920, 1080)),
            encoder,
            &sounds,
        );
        assert_eq!(
            all.join(" "),
            "-w DP-1 -s 1920x1080 -f 60 -fm vfr -k h264 -bm cbr -q 20000 -keyint 1.000 -cursor yes \
             -a app:hl2_linux -a default_input -a app-inverse:hl2_linux|app-inverse:Snapclutch|\
             app-inverse:PipeWire ALSA [snapclutch] -ac aac -v no -c mkv -ffmpeg-opts cluster_time_limit=100"
        );
    }

    #[test]
    fn an_older_program_gets_only_what_it_knows() {
        let config = CaptureConfig::default();
        let all = recording(
            &config,
            [5, 9, 0],
            &Source::AnyMonitor,
            None,
            EncoderKind::Vaapi,
            &[],
        );
        assert!(!all
            .iter()
            .any(|word| word == "-ffmpeg-opts" || word == "-ac"));
        assert!(sound_delay([5, 13, 8], 48_000) < sound_delay([6, 2, 4], 48_000));
    }

    #[test]
    fn windows_and_portals() {
        let config = CaptureConfig {
            cursor: false,
            ..CaptureConfig::default()
        };
        let all = screenshot(&config, &Source::Window(0x3a0_0007), "/tmp/a.png");
        assert_eq!(all.join(" "), "-w 60817415 -cursor no -v no -o /tmp/a.png");
        let region = Source::Region {
            place: (-1920, 40),
            size: (640, 360),
        };
        let all = screenshot(&config, &region, "/tmp/a.png").join(" ");
        assert!(
            all.starts_with("-w region -region 640x360+-1920+40 "),
            "{all}"
        );
        let portal = Source::Portal(Some("/home/me/token".into()));
        let all = screenshot(&config, &portal, "/tmp/a.png").join(" ");
        assert!(all.starts_with(
            "-w portal -restore-portal-session yes -portal-session-token-filepath /home/me/token -cursor"
        ));
    }

    #[test]
    fn the_encoder_is_one_that_is_listed() {
        let ask = |codec, encoder| {
            let config = CaptureConfig {
                codec,
                encoder,
                ..CaptureConfig::default()
            };
            super::encoder(&config, &info())
        };
        assert_eq!(ask(Codec::H264, None), Ok(EncoderKind::Vaapi));
        assert_eq!(
            ask(Codec::H264, Some(EncoderKind::Vulkan)),
            Ok(EncoderKind::Vulkan)
        );
        assert_eq!(
            ask(Codec::H264, Some(EncoderKind::Software)),
            Ok(EncoderKind::Software)
        );
        assert!(ask(Codec::Av1, None).is_err());
        assert!(ask(Codec::Hevc, Some(EncoderKind::Software)).is_err());

        let config = CaptureConfig::default();
        let of = |encoder| {
            recording(&config, [6, 2, 4], &Source::AnyMonitor, None, encoder, &[]).join(" ")
        };
        assert!(of(EncoderKind::Vulkan).contains("-k h264_vulkan"));
        assert!(of(EncoderKind::Software).contains("-k h264 -encoder cpu"));
    }

    #[test]
    fn sound_without_pipewire_goes_to_one_track() {
        let tracks = [AudioRole::Game, AudioRole::System, AudioRole::Mic].map(track);
        let inputs = Inputs {
            programs: false,
            ..inputs()
        };
        let (found, warnings) = sounds(&tracks, &inputs);
        let found: Vec<_> = found.iter().map(|sound| sound.input.as_str()).collect();
        assert_eq!(found, [OUTPUT, INPUT]);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn a_missing_microphone_is_replaced_or_left_out() {
        let mut mic = track(AudioRole::Mic);
        mic.device = Some("alsa_input.blue".into());
        let mut inputs = inputs();
        assert_eq!(
            sounds(&[mic.clone()], &inputs).0[0].input,
            "device:alsa_input.blue"
        );
        inputs.devices.pop();
        let (found, warnings) = sounds(&[mic.clone()], &inputs);
        assert_eq!((found[0].input.as_str(), warnings.len()), (INPUT, 1));
        inputs.devices.pop();
        let (found, warnings) = sounds(&[mic], &inputs);
        assert_eq!((found.len(), warnings.len()), (0, 1));
    }

    #[test]
    fn programs_are_found_by_what_they_play_as() {
        let player = |name: &str, process, program: &str| Player {
            name: name.into(),
            process: Some(process),
            program: program.into(),
        };
        let players = [
            player("WEBRTC VoiceEngine", 5, "Discord"),
            player("Half-Life 2", 42, "hl2_linux"),
            player("a|b", 42, "hl2_linux"),
        ];
        let names = names_of("Discord.exe", &players);
        assert_eq!(names, ["Discord", "Discord.exe", "WEBRTC VoiceEngine"]);
        let names = names_of_game(&[41, 42], &[r"C:\Games\hl2.exe".into()], &players);
        assert_eq!(names, ["Half-Life 2", "a|b", "hl2", "hl2.exe"]);
        assert_eq!(
            programs("app:", &names),
            "app:Half-Life 2|app:hl2|app:hl2.exe"
        );
    }

    #[test]
    fn some_ends_are_final() {
        let next = |code, is_window, began| super::next(code, String::new(), is_window, began);
        assert_eq!(next(Some(0), true, true), Next::LookForWindow);
        assert_eq!(next(Some(0), false, true), Next::Again);
        let no = Next::GiveUp(CaptureError::NotAllowed("screen".into()));
        assert_eq!(next(Some(60), false, false), no);
        assert_eq!(
            next(Some(51), false, false),
            Next::GiveUp(CaptureError::TargetGone)
        );
        assert!(matches!(
            next(Some(54), false, false),
            Next::GiveUp(CaptureError::NoEncoder(_))
        ));
        // It crashed.
        assert_eq!(next(None, true, true), Next::Again);
    }

    #[test]
    fn a_volume_is_not_ignored_in_silence() {
        let mut system = track(AudioRole::System);
        system.volume = 0.5;
        assert_eq!(sounds(&[system], &inputs()).1.len(), 1);
    }
}
