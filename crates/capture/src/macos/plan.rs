//! What can be decided without asking the system, so that it is tested everywhere.

use crate::{size, CaptureError};
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Codec, EncoderKind, Target};
use snapclutch_replay::Time;

pub const RATE: u32 = 48_000;
/// Samples in one packet of AAC.
pub const BLOCK: usize = 1024;

/// The sound of a track.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Program(u32),
    /// Everything but this program and our own sounds.
    AllBut(Option<u32>),
    /// A program that may start later and more than once.
    App(String),
    Microphone(Option<String>),
}

/// The tracks that make sense: a track for the game only if there is one.
pub fn tracks(config: &CaptureConfig) -> Vec<(AudioTrackConfig, What)> {
    let game = config.game_process.or(match config.target {
        Target::Window { process, .. } if process != 0 => Some(process),
        _ => None,
    });
    let wanted = config.audio.iter().filter(|track| track.enabled);
    wanted
        .filter_map(|track| {
            let what = match track.role {
                AudioRole::Game => What::Program(game?),
                AudioRole::System => What::AllBut(game),
                AudioRole::Mic => {
                    What::Microphone(track.device.clone().filter(|id| !id.is_empty()))
                }
                AudioRole::App => What::App(track.program.clone().filter(|name| !name.is_empty())?),
            };
            Some((track.clone(), what))
        })
        .collect()
}

pub fn title(track: &AudioTrackConfig) -> String {
    match track.role {
        AudioRole::Game => "Game".into(),
        AudioRole::Mic => "Microphone".into(),
        AudioRole::System => "System".into(),
        AudioRole::App => program_name(track.program.as_deref().unwrap_or("App")).into(),
    }
}

/// `Discord.exe`, `/Applications/Discord.app` and `Discord` are the same.
pub fn program_name(name: &str) -> &str {
    let name = name
        .trim_end_matches('/')
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name);
    let name = name.strip_suffix(".app").unwrap_or(name);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// The AudioSpecificConfig for AAC-LC with this many channels and [`RATE`].
pub fn aac_headers(channels: usize) -> Vec<u8> {
    const LOW_COMPLEXITY: u16 = 2;
    const RATE_INDEX: u16 = 3;
    let all = LOW_COMPLEXITY << 11 | RATE_INDEX << 7 | (channels as u16) << 3;
    all.to_be_bytes().to_vec()
}

/// When the first sample of a packet was heard. An encoder first puts out `delay` samples that it made up.
pub fn packet_time(start: Time, packet: i64, delay: i64) -> Time {
    start + (packet * BLOCK as i64 - delay) * 1_000_000_000 / RATE as i64
}

/// Puts channels that come one after the other, or more than two, into pairs. One channel goes to both sides.
pub fn pairs(channels: &[&[f32]], out: &mut Vec<f32>) {
    let (Some(left), Some(right)) = (channels.first(), channels.get(1).or(channels.first())) else {
        return;
    };
    out.extend(
        left.iter()
            .zip(*right)
            .flat_map(|(left, right)| [*left, *right]),
    );
}

/// The same for channels that are mixed already.
pub fn pairs_of_mixed(samples: &[f32], channels: usize, out: &mut Vec<f32>) {
    let second = usize::from(channels > 1);
    out.extend(
        samples
            .chunks_exact(channels.max(1))
            .flat_map(|all| [all[0], all[second]]),
    );
}

/// The largest picture that the encoder takes.
pub fn limit(codec: Codec) -> (u32, u32) {
    match codec {
        Codec::H264 => (4096, 2304),
        Codec::Hevc | Codec::Av1 => (8192, 4320),
    }
}

pub fn recorded_size(config: &CaptureConfig, source: (u32, u32)) -> (u32, u32) {
    let size = size::output(source.0, source.1, config.height, limit(config.codec));
    size::framed(size, size::SMALLEST[0])
}

/// The encoders to try, the best one first.
pub fn encoders(wanted: Option<EncoderKind>) -> &'static [EncoderKind] {
    match wanted {
        Some(EncoderKind::Software) => &[EncoderKind::Software],
        Some(EncoderKind::VideoToolbox) => &[EncoderKind::VideoToolbox],
        // Settings from another computer can ask for one that is never here.
        _ => &[EncoderKind::VideoToolbox, EncoderKind::Software],
    }
}

/// Notices when a window became much larger. Games open with a small window or a picture of their logo, and a
/// replay in that size would be useless.
#[derive(Default)]
pub struct Growth(u32);

impl Growth {
    const LOOKS: u32 = 4;

    /// `true` when the recording should start over with the size `wanted`. Several looks in a row, so that
    /// an animation is over.
    pub fn look(&mut self, now: (u32, u32), wanted: (u32, u32)) -> bool {
        let area = |(width, height): (u32, u32)| width as u64 * height as u64;
        let is_larger = area(wanted) * 2 >= area(now) * 3;
        self.0 = if is_larger { self.0 + 1 } else { 0 };
        if self.0 < Self::LOOKS {
            return false;
        }
        self.0 = 0;
        true
    }
}

/// What an error of ScreenCaptureKit means. The numbers are those of `SCStreamErrorCode`.
pub fn capture_error(code: isize, text: String) -> CaptureError {
    const USER_DECLINED: isize = -3801;
    const MISSING_ENTITLEMENTS: isize = -3803;
    const NO_CAPTURE_SOURCE: isize = -3815;
    const USER_STOPPED: isize = -3817;
    match code {
        USER_DECLINED | MISSING_ENTITLEMENTS | USER_STOPPED => {
            CaptureError::NotAllowed("screen".into())
        }
        NO_CAPTURE_SOURCE => CaptureError::TargetGone,
        _ => CaptureError::Other(format!("{text} ({code})")),
    }
}

/// The sequence header from the `av1C` box, which starts with four bytes of its own.
pub fn av1_header(config: &[u8]) -> &[u8] {
    config.get(4..).unwrap_or_default()
}

/// Whether a key frame brings its sequence header along.
pub fn has_av1_header(data: &[u8]) -> bool {
    const SEQUENCE_HEADER: u8 = 1;
    const DELIMITER: u8 = 2;
    let kind = |data: &[u8]| data.first().map(|first| first >> 3 & 15);
    match kind(data) {
        // It is always two bytes long.
        Some(DELIMITER) => kind(&data[2.min(data.len())..]) == Some(SEQUENCE_HEADER),
        kind => kind == Some(SEQUENCE_HEADER),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whats(config: &CaptureConfig) -> Vec<What> {
        tracks(config).into_iter().map(|(_, what)| what).collect()
    }

    #[test]
    fn a_track_for_the_game_needs_a_game() {
        let mut config = CaptureConfig::default();
        assert_eq!(whats(&config), [What::Microphone(None), What::AllBut(None)]);
        config.target = Target::Window {
            window: 0,
            process: 7,
        };
        let expected = [
            What::Program(7),
            What::Microphone(None),
            What::AllBut(Some(7)),
        ];
        assert_eq!(whats(&config), expected);
        config.game_process = Some(8);
        assert_eq!(whats(&config)[0], What::Program(8));
    }

    #[test]
    fn programs_go_by_their_name() {
        let app = |program: Option<&str>| AudioTrackConfig {
            role: AudioRole::App,
            program: program.map(Into::into),
            ..Default::default()
        };
        let config = CaptureConfig {
            audio: vec![app(None), app(Some("")), app(Some("Discord.exe"))],
            ..Default::default()
        };
        assert_eq!(whats(&config), [What::App("Discord.exe".into())]);
        assert_eq!(title(&config.audio[2]), "Discord");
        assert_eq!(program_name("/Applications/Discord.app/"), "Discord");
        assert_eq!(program_name("com.hnc.Discord"), "com.hnc.Discord");
    }

    #[test]
    fn describes_aac() {
        assert_eq!(aac_headers(2), [0x11, 0x90]);
        assert_eq!(aac_headers(1), [0x11, 0x88]);
        assert_eq!(packet_time(0, 0, 2112), -44_000_000);
        assert_eq!(packet_time(5, 48, 1024) - 5, 1_002_666_666);
    }

    #[test]
    fn all_layouts_become_two_channels() {
        let mut out = Vec::new();
        pairs(&[&[1.0, 2.0], &[3.0, 4.0]], &mut out);
        pairs(&[&[5.0]], &mut out);
        pairs(&[], &mut out);
        assert_eq!(out, [1.0, 3.0, 2.0, 4.0, 5.0, 5.0]);
        out.clear();
        pairs_of_mixed(&[1.0, 2.0], 1, &mut out);
        pairs_of_mixed(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3, &mut out);
        assert_eq!(out, [1.0, 1.0, 2.0, 2.0, 1.0, 2.0, 4.0, 5.0]);
    }

    #[test]
    fn a_window_has_to_stay_larger() {
        let mut growth = Growth::default();
        let (logo, game) = ((640, 360), (1920, 1080));
        for _ in 0..2 {
            for _ in 1..Growth::LOOKS {
                assert!(!growth.look(logo, game));
            }
            assert!(!growth.look(logo, logo));
        }
        let looks: Vec<bool> = (0..Growth::LOOKS)
            .map(|_| growth.look(logo, game))
            .collect();
        assert_eq!(looks, [false, false, false, true]);
        assert!(!growth.look(game, game));
        assert!(!growth.look(game, logo));
    }

    #[test]
    fn errors_say_what_to_do() {
        let not_allowed = CaptureError::NotAllowed("screen".into());
        assert_eq!(capture_error(-3801, String::new()), not_allowed);
        assert_eq!(capture_error(-3817, String::new()), not_allowed);
        assert_eq!(
            capture_error(-3815, String::new()),
            CaptureError::TargetGone
        );
        let other = capture_error(-3821, "It stopped".into());
        assert_eq!(other, CaptureError::Other("It stopped (-3821)".into()));
    }

    #[test]
    fn finds_the_header_of_av1() {
        assert_eq!(av1_header(&[0x81, 8, 12, 0, 0x0A, 1]), [0x0A, 1]);
        assert!(av1_header(&[0x81]).is_empty());
        assert!(has_av1_header(&[0x0A, 1, 0]));
        assert!(has_av1_header(&[0x12, 0, 0x0A, 1, 0]));
        assert!(!has_av1_header(&[0x12, 0, 0x32, 1, 0]));
        assert!(!has_av1_header(&[0x12]));
        assert!(!has_av1_header(&[]));
    }

    #[test]
    fn only_encoders_that_exist_here() {
        assert_eq!(encoders(Some(EncoderKind::Nvenc)), encoders(None));
        assert_eq!(
            encoders(Some(EncoderKind::Software)),
            [EncoderKind::Software]
        );
        let config = CaptureConfig {
            height: 0,
            ..Default::default()
        };
        assert_eq!(recorded_size(&config, (5120, 2880)), (4096, 2304));
    }
}
