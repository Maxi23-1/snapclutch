//! What this computer can do. Encoders are tested once, and again when a graphics driver changes.

use crate::{
    app::App,
    recommend::{self, Choice},
    store,
    util::lock,
};
use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, EncoderInfo, Hardware, Quality};
use std::sync::Mutex;

/// Saved as `hardware.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Tested {
    /// The graphics cards and drivers that it is true for.
    of: String,
    encoders: Vec<EncoderInfo>,
}

#[derive(Default)]
pub struct Machine {
    known: Mutex<Option<Hardware>>,
    /// One test at a time.
    testing: Mutex<()>,
}

/// Changes with every graphics card and driver, and with the tests of a new version.
fn fingerprint(hardware: &Hardware) -> String {
    let mut cards: Vec<String> = hardware
        .gpus
        .iter()
        .map(|gpu| format!("{} {}", gpu.name, gpu.driver))
        .collect();
    cards.sort();
    format!("{} | {}", env!("CARGO_PKG_VERSION"), cards.join(" | "))
}

/// Takes over what was tested. What the system lists now stays in the list.
fn merge(hardware: &mut Hardware, tested: Vec<EncoderInfo>) {
    let is_new = |encoder: &EncoderInfo| {
        !tested.iter().any(|known| {
            (known.kind, known.codec, &known.gpu) == (encoder.kind, encoder.codec, &encoder.gpu)
        })
    };
    let mut encoders: Vec<EncoderInfo> =
        hardware.encoders.drain(..).filter(|e| is_new(e)).collect();
    encoders.splice(0..0, tested);
    hardware.encoders = encoders;
}

impl App {
    /// Quick, and the same for a whole session, except for what [`Self::look_at_hardware`] finds.
    pub fn hardware(&self) -> Hardware {
        let known = lock(&self.machine.known).clone();
        known.unwrap_or_else(|| self.look_at_hardware())
    }

    /// Looks again at everything but the encoders.
    pub fn look_at_hardware(&self) -> Hardware {
        let mut hardware = snapclutch_capture::hardware(&self.clips_folder());
        let tested: Tested = store::load(&self.paths.hardware());
        if tested.of == fingerprint(&hardware) {
            merge(&mut hardware, tested.encoders);
        }
        *lock(&self.machine.known) = Some(hardware.clone());
        hardware
    }

    fn needs_encoder_test(&self) -> bool {
        let tested: Tested = store::load(&self.paths.hardware());
        tested.of != fingerprint(&self.hardware())
    }

    /// Takes seconds.
    pub fn test_encoders(&self) -> Hardware {
        let _one = lock(&self.machine.testing);
        let mut hardware = self.look_at_hardware();
        let encoders = snapclutch_capture::test_encoders();
        let tested = Tested {
            of: fingerprint(&hardware),
            encoders: encoders.clone(),
        };
        if let Err(error) = store::save(&self.paths.hardware(), &tested) {
            eprintln!("could not remember the encoders: {error}");
        }
        merge(&mut hardware, encoders);
        *lock(&self.machine.known) = Some(hardware.clone());
        self.look_at_recording();
        hardware
    }

    /// For the start: tests if this computer is new to us and nothing is being recorded.
    pub fn test_encoders_once(&self) {
        if self.needs_encoder_test() && !self.recorder.is_running() {
            self.test_encoders();
        }
    }

    pub fn recommended(&self, quality: Quality) -> Choice {
        self.recommended_for(&self.hardware(), quality)
    }

    pub fn recommended_for(&self, hardware: &Hardware, quality: Quality) -> Choice {
        recommend::recommend(hardware, quality, playable())
    }
}

/// Codecs that the window shows without a copy, besides H.264.
#[cfg(windows)]
fn playable() -> &'static [Codec] {
    use std::sync::OnceLock;
    static PLAYABLE: OnceLock<Vec<Codec>> = OnceLock::new();
    PLAYABLE.get_or_init(|| {
        let mut codecs = vec![Codec::H264, Codec::Av1];
        if has_hevc_decoder() {
            codecs.push(Codec::Hevc);
        }
        codecs
    })
}

/// WebView2 leaves HEVC to an extension from the Microsoft Store, which many computers bring along.
#[cfg(windows)]
fn has_hevc_decoder() -> bool {
    use windows::Win32::{
        Media::MediaFoundation::{
            IMFActivate, MFMediaType_Video, MFTEnumEx, MFVideoFormat_HEVC,
            MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG_ALL, MFT_REGISTER_TYPE_INFO,
        },
        System::Com::CoTaskMemFree,
    };
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_HEVC,
    };
    let (mut found, mut count) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0);
    unsafe {
        let asked = MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            MFT_ENUM_FLAG_ALL,
            Some(&input),
            None,
            &mut found,
            &mut count,
        );
        if asked.is_err() || found.is_null() {
            return false;
        }
        for index in 0..count as usize {
            drop(found.add(index).read());
        }
        CoTaskMemFree(Some(found.cast()));
    }
    count > 0
}

#[cfg(target_os = "macos")]
fn playable() -> &'static [Codec] {
    &[Codec::H264, Codec::Hevc]
}

/// It depends on what is installed for GStreamer, and H.264 is what one can count on.
#[cfg(target_os = "linux")]
fn playable() -> &'static [Codec] {
    &[Codec::H264]
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapclutch_core::{EncoderKind, Gpu};

    fn encoder(codec: Codec, tested: bool) -> EncoderInfo {
        EncoderInfo {
            kind: EncoderKind::Nvenc,
            codec,
            gpu: "A".into(),
            tested,
            speed: None,
        }
    }

    #[test]
    fn a_new_driver_asks_for_a_new_test() {
        let with = |driver: &str| Hardware {
            gpus: vec![Gpu {
                name: "A".into(),
                driver: driver.into(),
                ..Gpu::default()
            }],
            ..Hardware::default()
        };
        assert_eq!(fingerprint(&with("1")), fingerprint(&with("1")));
        assert_ne!(fingerprint(&with("1")), fingerprint(&with("2")));
    }

    #[test]
    fn tested_encoders_replace_listed_ones() {
        let mut hardware = Hardware {
            encoders: vec![encoder(Codec::H264, false), encoder(Codec::Av1, false)],
            ..Hardware::default()
        };
        merge(&mut hardware, vec![encoder(Codec::H264, true)]);
        assert_eq!(
            hardware.encoders,
            [encoder(Codec::H264, true), encoder(Codec::Av1, false)]
        );
    }
}
