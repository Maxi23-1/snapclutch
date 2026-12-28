use crate::{AudioTrackConfig, CaptureConfig, Codec, EncoderKind};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Megabytes that the presets for Discord mean. Discord changes these, so they are only a starting point
/// that the user can edit, and `docs/research/competitors.md` says when they were last checked.
pub const DEFAULT_TARGET_MB: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordMode {
    /// The replay runs while a known game does.
    #[default]
    Games,
    /// The replay always runs, and records the screen when there is no game.
    Always,
    /// Only when it is switched on by hand.
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Light on old computers.
    Light,
    #[default]
    Balanced,
    High,
    Ultra,
    /// The numbers below are used as they are.
    Custom,
}

/// How things are recorded. The settings hold one, and each game can replace parts of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordSettings {
    /// Follow what [`Hardware`](crate::Hardware) can do. Then everything but `quality` and the replay is
    /// chosen automatically.
    pub automatic: bool,
    pub quality: Quality,
    pub codec: Codec,
    pub encoder: Option<EncoderKind>,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub cursor: bool,
    pub replay_seconds: u32,
    pub audio: Vec<AudioTrackConfig>,
}

impl Default for RecordSettings {
    fn default() -> Self {
        let base = CaptureConfig::default();
        Self {
            automatic: true,
            quality: Quality::Balanced,
            codec: base.codec,
            encoder: None,
            height: base.height,
            fps: base.fps,
            bitrate: base.bitrate,
            cursor: base.cursor,
            replay_seconds: base.replay_seconds,
            audio: base.audio,
        }
    }
}

/// What a game does differently. `None` follows the general settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameProfile {
    /// Stable and safe as a file name, such as `counter-strike-2` or `exe-mygame`.
    pub id: String,
    pub name: String,
    /// File names of the program, lower case.
    pub programs: Vec<String>,
    /// Added by the user, so it is never replaced by the built-in list.
    pub custom: bool,
    /// Never record it.
    pub ignored: bool,
    pub record: Option<RecordSettings>,
    /// Save clips by themselves when the game reports one of these. Empty unless the user asked for it.
    pub events: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// Save the last `seconds` of the replay, or all of it.
    #[default]
    Clip,
    ToggleRecording,
    /// Let the running recording wait, or go on.
    PauseRecording,
    /// Mark this moment in the running recording, or in the next clip.
    Bookmark,
    Screenshot,
    /// Choose a part of the frozen screen.
    Snip,
    /// Choose a part of the screen and record only that.
    SnipVideo,
    ToggleReplay,
    ToggleMic,
    OpenWindow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gesture {
    #[default]
    Tap,
    DoubleTap,
    Hold,
}

/// A global shortcut. One action can have several, such as 15 seconds on one key and 2 minutes on another.
/// Keys are watched, never taken away from the game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkey {
    pub action: Action,
    /// Such as `Alt+F7`, or several normal keys at once as in `KeyQ+KeyE`. At most 4 besides the modifiers. Empty
    /// means not set.
    pub keys: String,
    pub gesture: Gesture,
    /// For [`Action::Clip`]. `None` saves the whole replay.
    pub seconds: Option<u32>,
}

/// What happens after a screenshot or a snip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AfterScreenshot {
    Nothing,
    /// A small preview in the corner that opens the image editor.
    #[default]
    Preview,
    Editor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PictureFormat {
    #[default]
    Png,
    Jpg,
    Webp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenshotSettings {
    /// Put every screenshot and snip on the clipboard as a picture.
    pub copy: bool,
    /// Keep them in the library too.
    pub save: bool,
    pub after: AfterScreenshot,
    pub format: PictureFormat,
    /// The snipping tool shows a magnifier with the colour under the pointer.
    pub magnifier: bool,
    /// Seconds between choosing a part of the screen and recording it.
    pub countdown: u32,
}

impl Default for ScreenshotSettings {
    fn default() -> Self {
        Self {
            copy: true,
            save: true,
            after: AfterScreenshot::Preview,
            format: PictureFormat::Png,
            magnifier: true,
            countdown: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportSettings {
    /// Megabytes that a clip for chats may take.
    pub target_mb: f32,
    /// Share of the target that stays free, because chats count in different ways. 0.03 is 3%.
    pub margin: f32,
    /// H.264 plays everywhere. The others are smaller but not every chat shows them.
    pub codec: Codec,
    /// Lowest quality that still counts as watchable, 0 to 100.
    pub floor: f32,
    /// `fast` uses the graphics card, `best` takes longer and looks better at the same size.
    pub effort: Effort,
    /// Size presets that the user can edit: name and megabytes.
    pub presets: Vec<SizePreset>,
    /// Copy to the clipboard as soon as it is done.
    pub copy_when_done: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Fast,
    #[default]
    Balanced,
    Best,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizePreset {
    /// `discordFree`, `discordBasic`, `discordNitro`, `discordServer2` and `discordServer3` have translated names. Others show as
    /// they are.
    pub name: String,
    pub mb: f32,
}

impl Default for ExportSettings {
    fn default() -> Self {
        let preset = |name: &str, mb| SizePreset {
            name: name.into(),
            mb,
        };
        Self {
            target_mb: DEFAULT_TARGET_MB,
            margin: 0.03,
            codec: Codec::H264,
            floor: 45.0,
            effort: Effort::Balanced,
            presets: vec![
                preset("discordFree", DEFAULT_TARGET_MB),
                preset("discordBasic", 50.0),
                preset("discordNitro", 1000.0),
                preset("discordServer2", 50.0),
                preset("discordServer3", 100.0),
            ],
            copy_when_done: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    /// `None` follows the system.
    pub language: Option<String>,
    pub theme: Theme,
    /// `#rrggbb`
    pub accent: String,
    /// 0.85 to 1.25.
    pub scale: f32,
    pub animations: bool,
    /// Corner radius of the interface, 0 to 1.
    pub roundness: f32,
    pub compact: bool,
    pub start_with_system: bool,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    /// Hide a closed window instead of ending it, so that it opens at once. A game that runs gets the memory anyway.
    pub keep_window_ready: bool,
    pub check_updates: bool,

    pub mode: RecordMode,
    pub record: RecordSettings,
    /// Record the whole screen instead of the game's window.
    pub prefer_screen: bool,
    pub memory_limit: u32,
    pub spill_to_disk: bool,

    /// `None` is `Videos/Snapclutch`.
    pub clips_folder: Option<PathBuf>,
    /// Made of `{game}`, `{date}`, `{time}` and `{title}`.
    pub file_name: String,
    pub folder_per_game: bool,
    /// Gigabytes that clips may take before the oldest ones that are not favourites go to the bin. 0 is
    /// without limit.
    pub storage_limit: u32,

    pub hotkeys: Vec<Hotkey>,
    /// Play a sound when a clip was saved.
    pub sound: bool,
    pub sound_volume: f32,
    /// Show a small notice over the game.
    pub notice: bool,
    pub screenshots: ScreenshotSettings,
    pub voice: VoiceSettings,

    pub export: ExportSettings,
    /// Names of the tours and hints that were already shown.
    pub seen: Vec<String>,
    pub welcomed: bool,
}

/// Saving a clip by saying a phrase. Off until somebody asks for it, because it listens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    pub enabled: bool,
    pub phrases: Vec<Phrase>,
    /// 0 to 1. Higher asks for a clearer voice.
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Phrase {
    pub text: String,
    /// `None` saves the whole replay.
    pub seconds: Option<u32>,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            phrases: ["clip that", "clip it"]
                .map(|text| Phrase {
                    text: text.into(),
                    seconds: Some(30),
                })
                .into(),
            confidence: 0.5,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let key = |action, keys: &str, seconds| Hotkey {
            action,
            keys: keys.into(),
            seconds,
            ..Hotkey::default()
        };
        Self {
            version: 1,
            language: None,
            theme: Theme::Dark,
            accent: "#e8a401".into(),
            scale: 1.0,
            animations: true,
            roundness: 0.6,
            compact: false,
            start_with_system: true,
            start_hidden: true,
            close_to_tray: true,
            keep_window_ready: false,
            check_updates: true,
            mode: RecordMode::Games,
            record: RecordSettings::default(),
            prefer_screen: false,
            memory_limit: 512,
            spill_to_disk: true,
            clips_folder: None,
            file_name: "{game} {date} {time}".into(),
            folder_per_game: true,
            storage_limit: 0,
            hotkeys: vec![
                key(Action::Clip, "F8", Some(30)),
                key(Action::ToggleRecording, "Alt+F7", None),
                key(Action::Screenshot, "F7", None),
                key(Action::Bookmark, "Alt+F8", None),
                key(Action::Snip, "Shift+Alt+KeyS", None),
                key(Action::PauseRecording, "", None),
                key(Action::SnipVideo, "", None),
            ],
            sound: true,
            sound_volume: 0.6,
            notice: true,
            screenshots: ScreenshotSettings::default(),
            voice: VoiceSettings::default(),
            export: ExportSettings::default(),
            seen: Vec::new(),
            welcomed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_still_load() {
        let settings: Settings =
            serde_json::from_str(r#"{"theme":"light","record":{"fps":30}}"#).unwrap();
        assert_eq!(settings.theme, Theme::Light);
        assert_eq!(settings.record.fps, 30);
        assert_eq!(settings.record.height, 1080);
        assert_eq!(settings.hotkeys[0].keys, "F8");
        assert_eq!(settings.screenshots, ScreenshotSettings::default());
    }

    #[test]
    fn listening_and_event_capture_are_opt_in() {
        assert!(!Settings::default().voice.enabled);
        assert!(GameProfile::default().events.is_empty());
    }
}
