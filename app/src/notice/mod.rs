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
    RecordingSaved,
    ScreenshotSaved,
    Marked,
    ReplayOn,
    ReplayOff,
    MicOn,
    MicOff,
    NothingRecorded,
    Failed,
}

impl Notice {
    /// The name of its text in `app/tray`.
    fn word(self) -> &'static str {
        match self {
            Self::ClipSaved(_) => "clipSaved",
            Self::RecordingStarted => "recordingStarted",
            Self::RecordingSaved => "recordingSaved",
            Self::ScreenshotSaved => "screenshotSaved",
            Self::Marked => "marked",
            Self::ReplayOn => "replayOn",
            Self::ReplayOff => "replayOff",
            Self::MicOn => "micOn",
            Self::MicOff => "micOff",
            Self::NothingRecorded => "nothingRecorded",
            Self::Failed => "failed",
        }
    }

    fn tune(self) -> Tune {
        match self {
            Self::NothingRecorded | Self::Failed => Tune::Sorry,
            Self::ReplayOff | Self::MicOff => Tune::Down,
            Self::ClipSaved(_) | Self::RecordingSaved | Self::ScreenshotSaved => Tune::Saved,
            _ => Tune::Up,
        }
    }
}

/// `0:30`, `2:05`
fn length(seconds: f64) -> String {
    let seconds = seconds.round().max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// What the notice looks like.
#[derive(Clone, Debug)]
struct Look {
    text: String,
    /// Red, green, blue.
    accent: [u8; 3],
    is_problem: bool,
}

fn color(text: &str) -> [u8; 3] {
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
    pub fn give_notice(&self, notice: Notice) {
        let settings = self.settings();
        if settings.sound && settings.sound_volume > 0.0 {
            let volume = settings.sound_volume;
            aside("sound", move || sound::play(notice.tune(), volume));
        }
        // A window that is in front says it by itself.
        if settings.notice && !self.is_window_in_front() {
            let mut text = self.word(notice.word());
            if let Notice::ClipSaved(seconds) = notice {
                text = format!("{text} · {}", length(seconds));
            }
            let is_problem = matches!(notice, Notice::NothingRecorded | Notice::Failed);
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
        assert_eq!(color("#e8a401"), [0xE8, 0xA4, 0x01]);
        assert_eq!(color("#00ff7f"), [0, 255, 127]);
        assert_eq!(color("nonsense"), [0xE8, 0xA4, 0x01]);
    }
}
