//! Tells a player what happened without taking them out of the game: a quiet sound and a small notice.

mod sound;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(not(windows))]
#[path = "none.rs"]
mod system;

use crate::{app::App, util::aside};
use sound::Tune;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    /// Seconds.
    ClipSaved(f64),
    RecordingStarted,
    /// Seconds that are in the file, here and in the next two.
    RecordingPaused(f64),
    RecordingResumed(f64),
    RecordingSaved(f64),
    /// It ended before the user wanted it to, as when the disk is full. What there was is kept.
    RecordingCut,
    ScreenshotSaved,
    PictureCopied,
    Marked,
    ReplayOn,
    ReplayOff,
    MicOn,
    MicOff,
    NothingRecorded,
    Failed,
    /// Saved, but not where the user wants it, because that did not work.
    SavedElsewhere,
    MicSilent,
    SoundSilent,
    /// The recorder has given up.
    ReplayEnded,
    /// The game has more rights than we do, and then Windows does not tell us about keys.
    KeysBlocked,
}

impl Notice {
    /// The name of its text in `app/tray`.
    fn word(self) -> &'static str {
        match self {
            Self::ClipSaved(_) => "clipSaved",
            Self::RecordingStarted => "recordingStarted",
            Self::RecordingPaused(_) => "recordingPaused",
            Self::RecordingResumed(_) => "recordingResumed",
            Self::RecordingSaved(_) => "recordingSaved",
            Self::RecordingCut => "recordingCut",
            Self::ScreenshotSaved => "screenshotSaved",
            Self::PictureCopied => "pictureCopied",
            Self::Marked => "marked",
            Self::ReplayOn => "replayOn",
            Self::ReplayOff => "replayOff",
            Self::MicOn => "micOn",
            Self::MicOff => "micOff",
            Self::NothingRecorded => "nothingRecorded",
            Self::Failed => "failed",
            Self::SavedElsewhere => "savedElsewhere",
            Self::MicSilent => "micSilent",
            Self::SoundSilent => "soundSilent",
            Self::ReplayEnded => "replayEnded",
            Self::KeysBlocked => "keysBlocked",
        }
    }

    /// What was saved or is in the file so far, in seconds.
    fn length(self) -> Option<f64> {
        match self {
            Self::ClipSaved(length)
            | Self::RecordingPaused(length)
            | Self::RecordingResumed(length)
            | Self::RecordingSaved(length) => Some(length),
            _ => None,
        }
    }

    fn tune(self) -> Tune {
        match self {
            Self::NothingRecorded
            | Self::Failed
            | Self::RecordingCut
            | Self::SavedElsewhere
            | Self::MicSilent
            | Self::SoundSilent
            | Self::ReplayEnded
            | Self::KeysBlocked => Tune::Sorry,
            Self::ReplayOff | Self::MicOff | Self::RecordingPaused(_) => Tune::Down,
            Self::ClipSaved(_)
            | Self::RecordingSaved(_)
            | Self::ScreenshotSaved
            | Self::PictureCopied => Tune::Saved,
            _ => Tune::Up,
        }
    }
}

/// `0:30`, `2:05`, `1:00:09`
pub fn length(seconds: f64) -> String {
    let seconds = seconds.round().max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What the notice looks like.
#[derive(Clone, Debug)]
// Elsewhere nothing is drawn.
#[cfg_attr(not(windows), allow(dead_code))]
struct Look {
    text: String,
    /// Red, green, blue.
    accent: [u8; 3],
    is_problem: bool,
}

/// `#rrggbb` as numbers.
pub fn color(text: &str) -> [u8; 3] {
    let part = |at: usize| {
        let digits = text.get(at..at + 2)?;
        u8::from_str_radix(digits, 16).ok()
    };
    match (part(1), part(3), part(5)) {
        (Some(red), Some(green), Some(blue)) => [red, green, blue],
        _ => [0xE8, 0xA4, 0x01],
    }
}

impl App {
    /// Only the sound, for what shows itself in another way.
    pub fn sound_notice(&self, notice: Notice) {
        let settings = self.settings();
        if settings.sound && settings.sound_volume > 0.0 {
            let volume = settings.sound_volume;
            aside("sound", move || sound::play(notice.tune(), volume));
        }
    }

    pub fn give_notice(&self, notice: Notice) {
        self.sound_notice(notice);
        let settings = self.settings();
        // A window that is in front says it by itself.
        if settings.notice && !self.is_window_in_front() {
            let mut text = self.word(notice.word());
            if let Some(seconds) = notice.length() {
                text = format!("{text} · {}", length(seconds));
            }
            let is_problem = notice.tune() == Tune::Sorry;
            system::show(Look {
                text,
                accent: color(&settings.accent),
                is_problem,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_colors_are_read() {
        assert_eq!(length(29.97), "0:30");
        assert_eq!(length(125.2), "2:05");
        assert_eq!(length(3609.0), "1:00:09");
        assert_eq!(color("#e8a401"), [0xE8, 0xA4, 0x01]);
        assert_eq!(color("#00ff7f"), [0, 255, 127]);
        assert_eq!(color("nonsense"), [0xE8, 0xA4, 0x01]);
    }
}
