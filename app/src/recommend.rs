//! What *automatic* comes down to on a computer. A pure function of the hardware, so that every kind of
//! computer can be tested here.

use serde::Serialize;
use snapclutch_core::{
    Codec, EncoderInfo, EncoderKind, Gpu, Hardware, Monitor, Quality, RecordSettings,
};

/// Why something was chosen. The window has a text for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The graphics card has an encoder of its own, so the game hardly notices.
    EncoderOnCard,
    /// No graphics card can, so the processor has to.
    NoEncoder,
    #[serde(rename = "h264PlaysEverywhere")]
    PlaysEverywhere,
    /// So many pixels fit better into HEVC or AV1, and this computer can play it.
    EfficientCodec,
    /// As much as the screen shows. More would be wasted.
    ScreenSize,
    SmallerThanScreen,
    ScreenRefresh,
    /// Graphics in the processor share its memory with the game.
    SharedGraphics,
    /// The encoder needs room to breathe.
    SlowEncoder,
    Battery,
    EnoughMemory,
    LittleMemory,
    LittleDisk,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub codec: Codec,
    pub encoder: EncoderKind,
    pub height: u32,
    pub fps: u32,
    /// Kilobits per second.
    pub bitrate: u32,
    /// Most megabytes that the replay should keep in memory.
    pub memory: u32,
    pub reasons: Vec<Reason>,
}

const HEIGHTS: [u32; 5] = [2160, 1440, 1080, 900, 720];
/// 1080p at 60 frames per second, which the bitrates are given for.
const USUAL: f64 = 1920.0 * 1080.0 * 60.0;
/// Beyond this, H.264 needs levels that many players refuse: 1440p at 120.
const MOST_FOR_H264: f64 = 2560.0 * 1440.0 * 121.0;
const WIDEST_FOR_H264: f64 = 4096.0;
/// Share of its speed that an encoder may be asked for. The rest is for the game and for busy moments.
const SHARE: f64 = 0.35;
/// Gigabytes.
const LITTLE_DISK: u32 = 12;

/// `plays` are the codecs that the window can show without a copy.
pub fn recommend(hardware: &Hardware, quality: Quality, plays: &[Codec]) -> Choice {
    let mut reasons = Vec::new();
    let encoder = best(hardware, Codec::H264);
    let software = encoder.is_none();
    let card = encoder.and_then(|encoder| hardware.gpus.iter().find(|gpu| gpu.name == encoder.gpu));
    let kind = encoder.map_or(EncoderKind::Software, |encoder| encoder.kind);
    reasons.push(if software {
        Reason::NoEncoder
    } else {
        Reason::EncoderOnCard
    });

    let mut level = level(quality);
    let is_weak = software || card.is_some_and(is_weak);
    if is_weak {
        level = level.saturating_sub(1);
        if !software {
            reasons.push(Reason::SharedGraphics);
        }
    }
    if hardware.on_battery {
        level = level.saturating_sub(1);
        reasons.push(Reason::Battery);
    }
    // The numbers for 1080p at 60 frames per second, in kilobits per second.
    let (most_height, most_fps, base) = [
        (720, 30, 15_000.0),
        if is_weak {
            (720, 60, 18_000.0)
        } else {
            (1080, 60, 20_000.0)
        },
        (1440, 60, 28_000.0),
        (2160, 120, 40_000.0),
    ][level];

    // A locked or remote session may list monitors without a size.
    let known = |monitor: &&Monitor| monitor.width > 0 && monitor.height > 0;
    let mut monitors = hardware.monitors.iter().filter(known);
    let first = monitors.clone().next();
    let monitor = monitors.find(|monitor| monitor.primary).or(first);
    let (across, down, refresh) = monitor.map_or((1920.0, 1080, 60.0), |monitor| {
        let refresh = f64::from(monitor.refresh);
        let refresh = if refresh > 0.0 { refresh } else { 60.0 };
        (f64::from(monitor.width), monitor.height, refresh)
    });
    let shape = across / f64::from(down);
    let mut height = most_height.min(down);
    let mut fps = most_fps;
    // A monitor of 119.88 Hz counts as one of 120.
    if refresh + 1.5 < f64::from(fps) {
        fps = if refresh >= 58.0 { 60 } else { 30 };
        reasons.push(Reason::ScreenRefresh);
    }

    let speed = encoder.map_or_else(
        || f64::from(hardware.threads.max(2)) * 9.0,
        |encoder| encoder_speed(encoder, card),
    );
    let most = speed * SHARE * 1920.0 * 1080.0;
    let rate =
        |height: u32, fps: u32| f64::from(height) * f64::from(height) * shape * f64::from(fps);
    let before = (height, fps);
    while rate(height, fps) > most {
        let lower = HEIGHTS.iter().copied().find(|lower| *lower < height);
        match lower {
            _ if fps > 60 => fps = 60,
            Some(lower) => height = lower,
            None if fps > 30 => fps = 30,
            None => break,
        }
    }
    if (height, fps) != before {
        reasons.push(Reason::SlowEncoder);
    }

    let is_much = |height: u32, fps: u32| {
        rate(height, fps) > MOST_FOR_H264 || f64::from(height) * shape > WIDEST_FOR_H264
    };
    let mut codec = Codec::H264;
    let mut kind = kind;
    if is_much(height, fps) {
        let efficient = [Codec::Hevc, Codec::Av1]
            .into_iter()
            .filter(|codec| plays.contains(codec))
            .find_map(|codec| Some((codec, best(hardware, codec)?.kind)));
        match efficient {
            Some(found) => (codec, kind) = found,
            None => {
                while is_much(height, fps) {
                    match HEIGHTS.iter().copied().find(|lower| *lower < height) {
                        _ if fps > 60 => fps = 60,
                        Some(lower) => height = lower,
                        None => break,
                    }
                }
            }
        }
    }
    reasons.push(if codec == Codec::H264 {
        Reason::PlaysEverywhere
    } else {
        Reason::EfficientCodec
    });

    // Twice the pixels need less than twice the bits.
    let pixels = (rate(height, fps) / USUAL).powf(0.8);
    let share = match codec {
        Codec::H264 => 1.0,
        Codec::Hevc => 0.65,
        Codec::Av1 => 0.6,
    };
    let mut bitrate = base * pixels * share;
    if (1..LITTLE_DISK).contains(&hardware.free_disk) {
        bitrate *= 0.7;
        reasons.push(Reason::LittleDisk);
    }
    let bitrate = ((bitrate / 500.0).round() * 500.0).clamp(4_000.0, 120_000.0) as u32;

    if height == down {
        reasons.push(Reason::ScreenSize);
    } else if height == 1080 {
        reasons.push(Reason::SmallerThanScreen);
    }
    Choice {
        codec,
        encoder: kind,
        height,
        fps,
        bitrate,
        memory: memory_for_replay(hardware.memory),
        reasons,
    }
}

impl Choice {
    /// Whether the replay stays in memory.
    pub fn memory_reason(&self, seconds: u32, limit: u32) -> Reason {
        // Sound and busy moments come on top.
        let needed = u64::from(self.bitrate) * u64::from(seconds) * 115 / 100 / 8000;
        if needed <= u64::from(self.memory.min(limit)) {
            Reason::EnoughMemory
        } else {
            Reason::LittleMemory
        }
    }
}

/// The settings with everything that is chosen automatically replaced.
pub fn apply(record: &RecordSettings, choice: &Choice) -> RecordSettings {
    RecordSettings {
        codec: choice.codec,
        encoder: Some(choice.encoder),
        height: choice.height,
        fps: choice.fps,
        bitrate: choice.bitrate,
        ..record.clone()
    }
}

fn level(quality: Quality) -> usize {
    match quality {
        Quality::Light => 0,
        Quality::Balanced | Quality::Custom => 1,
        Quality::High => 2,
        Quality::Ultra => 3,
    }
}

/// A sixteenth of the memory, all in megabytes. An unknown computer gets what is usual.
fn memory_for_replay(memory: u32) -> u32 {
    match memory {
        0 => 512,
        memory => (memory / 16).clamp(128, 2048),
    }
}

/// The encoder for a codec that disturbs a game least. The processor is not among them.
fn best(hardware: &Hardware, codec: Codec) -> Option<&EncoderInfo> {
    let was_tested = hardware.encoders.iter().any(|encoder| encoder.tested);
    let usable = hardware.encoders.iter().filter(|encoder| {
        encoder.codec == codec
            && encoder.kind != EncoderKind::Software
            && (encoder.tested || !was_tested)
    });
    usable.min_by_key(|encoder| {
        let gpu = hardware.gpus.iter().find(|gpu| gpu.name == encoder.gpu);
        // Games run on the card with memory of its own, and pictures should stay where they are.
        let is_integrated = gpu.is_some_and(|gpu| gpu.integrated);
        let order = [
            EncoderKind::VideoToolbox,
            EncoderKind::Nvenc,
            EncoderKind::Amf,
            EncoderKind::QuickSync,
            EncoderKind::Vaapi,
            EncoderKind::Vulkan,
        ];
        let place = order.iter().position(|kind| *kind == encoder.kind);
        (is_integrated, place)
    })
}

/// Graphics that a game already takes all of.
fn is_weak(gpu: &Gpu) -> bool {
    const STRONG: [&str; 9] = [
        "Iris Xe", "Arc", "680M", "760M", "780M", "880M", "890M", "8060S", "Apple",
    ];
    gpu.integrated && !STRONG.iter().any(|name| gpu.name.contains(name))
}

/// Frames per second at 1080p: measured, or what such an encoder usually manages.
fn encoder_speed(encoder: &EncoderInfo, gpu: Option<&Gpu>) -> f64 {
    if let Some(speed) = encoder.speed.filter(|speed| *speed > 1.0) {
        return f64::from(speed);
    }
    let is_weak = gpu.is_some_and(is_weak);
    match encoder.kind {
        EncoderKind::Nvenc => 600.0,
        EncoderKind::VideoToolbox => 450.0,
        EncoderKind::QuickSync | EncoderKind::Amf if is_weak => 180.0,
        EncoderKind::QuickSync => 450.0,
        EncoderKind::Amf => 400.0,
        _ if is_weak => 150.0,
        _ => 300.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Codec; 3] = [Codec::H264, Codec::Hevc, Codec::Av1];
    const PLAIN: [Codec; 2] = [Codec::H264, Codec::Av1];

    #[test]
    fn a_monitor_without_a_size_does_not_count() {
        let unknown = recommend(&Hardware::default(), Quality::Balanced, &ALL);
        let hardware = Hardware {
            monitors: vec![Monitor::default()],
            ..Hardware::default()
        };
        assert_eq!(recommend(&hardware, Quality::Balanced, &ALL), unknown);
        assert!(unknown.height >= 480);
    }

    struct Computer(Hardware);

    impl Computer {
        fn new(threads: u32, gigabytes: u32) -> Self {
            Self(Hardware {
                threads,
                memory: gigabytes * 1024,
                free_disk: 300,
                ..Hardware::default()
            })
        }

        fn monitor(mut self, width: u32, height: u32, refresh: f32) -> Self {
            self.0.monitors.push(Monitor {
                width,
                height,
                refresh,
                primary: self.0.monitors.is_empty(),
                ..Monitor::default()
            });
            self
        }

        fn card(
            mut self,
            name: &str,
            integrated: bool,
            kind: EncoderKind,
            codecs: &[Codec],
            speed: Option<f32>,
        ) -> Self {
            self.0.gpus.push(Gpu {
                name: name.into(),
                integrated,
                ..Gpu::default()
            });
            let encoders = codecs.iter().map(|codec| EncoderInfo {
                kind,
                codec: *codec,
                gpu: name.into(),
                tested: true,
                speed,
            });
            self.0.encoders.extend(encoders);
            self
        }

        fn at(&self, quality: Quality) -> Choice {
            recommend(&self.0, quality, &PLAIN)
        }
    }

    fn picture(choice: &Choice) -> (u32, u32) {
        (choice.height, choice.fps)
    }

    fn rtx_3070() -> Computer {
        let codecs = [Codec::H264, Codec::Hevc];
        Computer::new(16, 16).monitor(1920, 1080, 180.0).card(
            "NVIDIA GeForce RTX 3070",
            false,
            EncoderKind::Nvenc,
            &codecs,
            Some(560.0),
        )
    }

    #[test]
    fn an_old_laptop_is_spared() {
        let laptop = Computer::new(4, 8).monitor(1920, 1080, 60.0).card(
            "Intel(R) HD Graphics 620",
            true,
            EncoderKind::QuickSync,
            &[Codec::H264],
            None,
        );
        let choice = laptop.at(Quality::Balanced);
        assert_eq!(picture(&choice), (720, 30));
        assert!(choice.bitrate <= 6_000);
        assert_eq!(choice.memory, 512);
        assert!(choice.reasons.contains(&Reason::SharedGraphics));
        assert_eq!(choice.memory_reason(60, 512), Reason::EnoughMemory);
        assert_eq!(choice.memory_reason(3600, 512), Reason::LittleMemory);
        // More is possible for whoever asks for it.
        assert_eq!(picture(&laptop.at(Quality::High)), (720, 60));
        assert_eq!(picture(&laptop.at(Quality::Ultra)), (1080, 60));
    }

    #[test]
    fn a_laptop_on_battery_does_less() {
        let mut computer = rtx_3070();
        computer.0.on_battery = true;
        let choice = computer.at(Quality::Balanced);
        assert_eq!(picture(&choice), (720, 30));
        assert!(choice.reasons.contains(&Reason::Battery));
    }

    #[test]
    fn an_rtx_3070_at_1080p180() {
        let computer = rtx_3070();
        let choice = computer.at(Quality::Balanced);
        assert_eq!(
            (choice.codec, choice.encoder),
            (Codec::H264, EncoderKind::Nvenc)
        );
        assert_eq!(picture(&choice), (1080, 60));
        assert_eq!((choice.bitrate, choice.memory), (20_000, 1024));
        assert_eq!(picture(&computer.at(Quality::High)), (1080, 60));
        let best = computer.at(Quality::Ultra);
        assert_eq!((best.codec, picture(&best)), (Codec::H264, (1080, 120)));
        assert!((60_000..80_000).contains(&best.bitrate), "{}", best.bitrate);
    }

    #[test]
    fn an_rx_6700_at_1440p() {
        let codecs = [Codec::H264, Codec::Hevc];
        let computer = Computer::new(12, 32).monitor(2560, 1440, 144.0).card(
            "AMD Radeon RX 6700 XT",
            false,
            EncoderKind::Amf,
            &codecs,
            None,
        );
        assert_eq!(picture(&computer.at(Quality::Balanced)), (1080, 60));
        let choice = computer.at(Quality::High);
        assert_eq!(
            (choice.encoder, picture(&choice)),
            (EncoderKind::Amf, (1440, 60))
        );
        // Its encoder could not keep up with 1440p at 120 next to a game.
        let best = computer.at(Quality::Ultra);
        assert_eq!(picture(&best), (1440, 60));
        assert!(best.reasons.contains(&Reason::SlowEncoder));
    }

    #[test]
    fn an_arc_card_with_another_one_in_the_processor() {
        let computer = Computer::new(20, 32)
            .monitor(3840, 2160, 60.0)
            .card(
                "Intel(R) UHD Graphics 770",
                true,
                EncoderKind::QuickSync,
                &ALL[..2],
                Some(300.0),
            )
            .card(
                "Intel(R) Arc(TM) A770",
                false,
                EncoderKind::QuickSync,
                &ALL,
                Some(800.0),
            );
        let choice = computer.at(Quality::Ultra);
        assert_eq!((choice.codec, picture(&choice)), (Codec::Av1, (2160, 60)));
        assert!(!choice.reasons.contains(&Reason::SharedGraphics));
        assert!(choice.reasons.contains(&Reason::EfficientCodec));
        assert_eq!(computer.at(Quality::High).codec, Codec::H264);
    }

    #[test]
    fn an_apple_m1() {
        let codecs = [Codec::H264, Codec::Hevc];
        let computer = Computer::new(8, 8).monitor(2560, 1600, 60.0).card(
            "Apple M1",
            true,
            EncoderKind::VideoToolbox,
            &codecs,
            None,
        );
        let choice = computer.at(Quality::Balanced);
        assert_eq!(choice.encoder, EncoderKind::VideoToolbox);
        assert_eq!(picture(&choice), (1080, 60));
        assert!(!choice.reasons.contains(&Reason::SharedGraphics));
    }

    #[test]
    fn a_4k_monitor_takes_hevc_only_where_it_plays() {
        let codecs = [Codec::H264, Codec::Hevc];
        let computer = Computer::new(16, 32).monitor(3840, 2160, 144.0).card(
            "NVIDIA GeForce RTX 3080",
            false,
            EncoderKind::Nvenc,
            &codecs,
            Some(700.0),
        );
        let choice = recommend(&computer.0, Quality::Ultra, &ALL);
        assert_eq!((choice.codec, choice.height), (Codec::Hevc, 2160));
        assert!(choice.bitrate <= 120_000);
        // Without a player for HEVC, fewer pixels are better than a clip nobody can watch.
        let choice = computer.at(Quality::Ultra);
        assert_eq!((choice.codec, choice.height), (Codec::H264, 1440));
        assert_eq!(picture(&computer.at(Quality::Balanced)), (1080, 60));
    }

    #[test]
    fn a_very_wide_monitor_stays_within_h264() {
        let computer = Computer::new(16, 32).monitor(5120, 1440, 120.0).card(
            "NVIDIA GeForce RTX 2080",
            false,
            EncoderKind::Nvenc,
            &[Codec::H264],
            None,
        );
        let choice = computer.at(Quality::High);
        assert_eq!((choice.codec, choice.height), (Codec::H264, 1080));
    }

    #[test]
    fn without_an_encoder_the_processor_does_what_it_can() {
        let small = Computer::new(4, 16).monitor(1920, 1080, 60.0);
        let choice = small.at(Quality::High);
        assert_eq!(choice.encoder, EncoderKind::Software);
        assert_eq!(picture(&choice), (720, 30));
        assert!(choice.reasons.contains(&Reason::NoEncoder));
        let large = Computer::new(32, 64).monitor(1920, 1080, 60.0);
        assert_eq!(picture(&large.at(Quality::High)), (720, 60));
    }

    #[test]
    fn encoders_that_failed_the_test_are_left_alone() {
        let mut computer = rtx_3070();
        for encoder in &mut computer.0.encoders {
            encoder.tested = false;
        }
        // Nothing was tested yet, so the list has to do.
        assert_eq!(computer.at(Quality::Balanced).encoder, EncoderKind::Nvenc);
        computer.0.encoders.push(EncoderInfo {
            kind: EncoderKind::Vulkan,
            codec: Codec::H264,
            gpu: "NVIDIA GeForce RTX 3070".into(),
            tested: true,
            speed: None,
        });
        assert_eq!(computer.at(Quality::Balanced).encoder, EncoderKind::Vulkan);
    }

    #[test]
    fn little_disk_and_unknown_computers() {
        let mut computer = rtx_3070();
        computer.0.free_disk = 5;
        let choice = computer.at(Quality::Balanced);
        assert_eq!(choice.bitrate, 14_000);
        assert!(choice.reasons.contains(&Reason::LittleDisk));
        let unknown = recommend(&Hardware::default(), Quality::Balanced, &PLAIN);
        assert_eq!(
            (unknown.encoder, unknown.memory),
            (EncoderKind::Software, 512)
        );
    }

    #[test]
    fn a_60_hz_monitor_gets_60_frames() {
        let codecs = [Codec::H264];
        let computer = Computer::new(16, 16).monitor(1920, 1080, 59.94).card(
            "NVIDIA GeForce RTX 3060",
            false,
            EncoderKind::Nvenc,
            &codecs,
            None,
        );
        let choice = computer.at(Quality::Ultra);
        assert_eq!(picture(&choice), (1080, 60));
        assert!(choice.reasons.contains(&Reason::ScreenRefresh));
    }
}
