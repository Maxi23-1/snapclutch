//! Understands what gpu-screen-recorder and PipeWire say about this computer.

use serde_json::Value;
use snapclutch_core::{Codec, EncoderKind};

/// Major, minor and patch.
pub type Version = [u32; 3];

pub fn version(text: &str) -> Version {
    let mut parts = text.trim().split('.').map(|part| part.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

/// The answer to `--info`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub version: Version,
    pub wayland: bool,
    /// PipeWire runs, so the sound of single programs can be recorded.
    pub program_sound: bool,
    pub nvidia: bool,
    /// The words that `-k` understands, and `h264_software`.
    pub codecs: Vec<String>,
    /// Name and size.
    pub monitors: Vec<(String, (u32, u32))>,
    /// The desktop can ask the user for a window.
    pub portal: bool,
}

impl Info {
    pub fn read(text: &str) -> Self {
        let mut info = Self::default();
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("section=") {
                section = name;
                continue;
            }
            match (section, line.split_once('|')) {
                ("system_info", Some(("display_server", server))) => {
                    info.wayland = server == "wayland"
                }
                ("system_info", Some(("supports_app_audio", answer))) => {
                    info.program_sound = answer == "yes"
                }
                ("system_info", Some(("gsr_version", text))) => info.version = version(text),
                ("gpu_info", Some(("vendor", vendor))) => info.nvidia = vendor == "nvidia",
                ("video_codecs", None) if !line.is_empty() => info.codecs.push(line.into()),
                ("capture_options", None) if line == "portal" => info.portal = true,
                // Cameras are in the same list, with a third part.
                ("capture_options", Some((name, shape))) if !name.starts_with('/') => {
                    let shape = shape.split_once('x');
                    let shape = shape.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    info.monitors
                        .extend(shape.map(|shape| (name.to_owned(), shape)));
                }
                _ => {}
            }
        }
        info
    }

    fn hardware(&self) -> EncoderKind {
        if self.nvidia {
            EncoderKind::Nvenc
        } else {
            EncoderKind::Vaapi
        }
    }

    /// Everything that the drivers list, the best way first.
    pub fn encoders(&self) -> Vec<(EncoderKind, Codec)> {
        let has = |word: &str| self.codecs.iter().any(|codec| codec == word);
        let mut found = Vec::new();
        for (codec, word) in [
            (Codec::H264, "h264"),
            (Codec::Hevc, "hevc"),
            (Codec::Av1, "av1"),
        ] {
            if has(word) {
                found.push((self.hardware(), codec));
            }
            if has(&format!("{word}_vulkan")) {
                found.push((EncoderKind::Vulkan, codec));
            }
        }
        if has("h264_software") {
            found.push((EncoderKind::Software, Codec::H264));
        }
        found
    }
}

/// The names in `--list-audio-devices`, with `default_output` and `default_input` if there are any.
pub fn devices(text: &str) -> Vec<String> {
    let names = text.lines().filter_map(|line| line.split_once('|'));
    names.map(|(name, _)| name.trim().to_owned()).collect()
}

/// A program that plays something right now.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// What gpu-screen-recorder calls it.
    pub name: String,
    pub process: Option<u32>,
    pub program: String,
}

/// Reads the answer of `pw-dump`, which comes with PipeWire.
pub fn players(text: &str) -> Vec<Player> {
    let Ok(Value::Array(objects)) = serde_json::from_str(text) else {
        return Vec::new();
    };
    let player = |object: &Value| {
        let about = object.pointer("/info/props")?;
        let word = |name: &str| about.get(name).and_then(Value::as_str);
        if word("media.class")? != "Stream/Output/Audio" {
            return None;
        }
        // The number is written as text by some programs.
        let process = about
            .get("application.process.id")
            .and_then(|id| id.as_u64().or_else(|| id.as_str()?.parse().ok()));
        Some(Player {
            name: word("application.name").or(word("node.name"))?.to_owned(),
            process: process.map(|id| id as u32),
            program: word("application.process.binary")
                .unwrap_or_default()
                .to_owned(),
        })
    };
    objects.iter().filter_map(player).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // In the words of `src/cli/commands.c` of version 6.2.4.
    const INFO: &str = "section=system_info\ndisplay_server|wayland\nsupports_app_audio|yes\n\
        is_steam_deck|no\ngsr_version|6.2.4\nsection=gpu_info\nvendor|amd\ncard_path|/dev/dri/card1\n\
        section=video_codecs\nh264\nh264_software\nhevc\nhevc_hdr\nhevc_10bit\nav1\nh264_vulkan\n\
        section=video_yuv444\nhevc\nsection=image_formats\njpeg\npng\nsection=containers\nmp4\nmkv\n\
        section=capture_options\nDP-1|2560x1440\nHDMI-A-1|1080x1920\nregion\n\
        /dev/video0|1920x1080@30hz|mjpeg\nportal\n";

    #[test]
    fn understands_the_computer() {
        let info = Info::read(INFO);
        assert_eq!(info.version, [6, 2, 4]);
        assert!(info.wayland && info.program_sound && info.portal && !info.nvidia);
        let monitors = [
            ("DP-1".to_owned(), (2560, 1440)),
            ("HDMI-A-1".to_owned(), (1080, 1920)),
        ];
        assert_eq!(info.monitors, monitors);
        let expected = [
            (EncoderKind::Vaapi, Codec::H264),
            (EncoderKind::Vulkan, Codec::H264),
            (EncoderKind::Vaapi, Codec::Hevc),
            (EncoderKind::Vaapi, Codec::Av1),
            (EncoderKind::Software, Codec::H264),
        ];
        assert_eq!(info.encoders(), expected);
        assert_eq!(Info::read(""), Info::default());
    }

    #[test]
    fn versions_can_be_compared() {
        assert!(version("5.13.8\n") < version("6.1.1"));
        assert!(version("5.9.0") < version("5.11.3"));
        assert_eq!(version("unknown"), [0, 0, 0]);
    }

    #[test]
    fn finds_devices_and_players() {
        let text = "default_output|Default output\ndefault_input|Default input\n\
            alsa_input.usb-Blue.analog-stereo|Blue Yeti\n";
        let expected = [
            "default_output",
            "default_input",
            "alsa_input.usb-Blue.analog-stereo",
        ];
        assert_eq!(devices(text), expected);

        let text = r#"[
            {"id": 30, "type": "PipeWire:Interface:Node", "info": {"props": {
                "media.class": "Stream/Output/Audio", "application.name": "Half-Life 2",
                "application.process.id": 4242, "application.process.binary": "hl2_linux", "node.name": "hl2"}}},
            {"id": 31, "info": {"props": {"media.class": "Stream/Output/Audio", "node.name": "loopback",
                "application.process.id": "77"}}},
            {"id": 32, "info": {"props": {"media.class": "Audio/Sink", "node.name": "speakers"}}},
            {"id": 33, "info": null}, {"id": 34}]"#;
        let expected = [
            Player {
                name: "Half-Life 2".into(),
                process: Some(4242),
                program: "hl2_linux".into(),
            },
            Player {
                name: "loopback".into(),
                process: Some(77),
                program: String::new(),
            },
        ];
        assert_eq!(players(text), expected);
        assert!(players("no json").is_empty());
    }
}
