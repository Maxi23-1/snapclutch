//! Checking and changing settings, and carrying each change out.

use crate::{
    app::App,
    error::{AppError, Result},
    hotkeys::Combo,
    names, paths,
    store::{self, Document},
    util::lock,
};
use snapclutch_core::{RecordSettings, Settings};
use std::path::{Path, PathBuf};
use tauri_plugin_autostart::ManagerExt;

/// Raise it when saved settings have to be converted, and convert them in [`tidy`].
const VERSION: u32 = 1;
/// Longest replay, in seconds.
const LONGEST: u32 = 60 * 60;

fn within(value: f32, least: f32, most: f32, usual: f32) -> f32 {
    if value.is_finite() {
        value.clamp(least, most)
    } else {
        usual
    }
}

fn is_color(text: &str) -> bool {
    text.len() == 7
        && text.starts_with('#')
        && text[1..].bytes().all(|digit| digit.is_ascii_hexdigit())
}

pub fn tidy_record(record: &mut RecordSettings) {
    record.fps = record.fps.clamp(10, 240);
    if record.height != 0 {
        // Encoders want even numbers.
        record.height = record.height.clamp(240, 4320) & !1;
    }
    record.bitrate = record.bitrate.clamp(500, 300_000);
    record.replay_seconds = record.replay_seconds.clamp(5, LONGEST);
    for track in &mut record.audio {
        track.volume = within(track.volume, 0.0, 4.0, 1.0);
    }
}

/// The saved settings, or those of the first start.
pub fn load(path: &Path) -> Settings {
    tidy(store::find(path).unwrap_or_else(|| Settings {
        // Whoever deletes the portable folder expects that nothing stays behind.
        start_with_system: !paths::is_portable(),
        ..Settings::default()
    }))
}

/// Settings come from a file and from the window, and neither is taken at its word.
pub fn tidy(mut settings: Settings) -> Settings {
    let usual = Settings::default();
    settings.version = VERSION;
    if !is_color(&settings.accent) {
        settings.accent = usual.accent;
    }
    settings.scale = within(settings.scale, 0.75, 1.5, 1.0);
    settings.roundness = within(settings.roundness, 0.0, 1.0, usual.roundness);
    settings.sound_volume = within(settings.sound_volume, 0.0, 1.0, usual.sound_volume);
    settings.voice.confidence = within(settings.voice.confidence, 0.0, 1.0, usual.voice.confidence);
    settings
        .voice
        .phrases
        .retain(|phrase| !phrase.text.trim().is_empty());
    tidy_record(&mut settings.record);
    settings.memory_limit = settings.memory_limit.clamp(64, 16_384);
    if settings.file_name.trim().is_empty() {
        settings.file_name = names::PATTERN.into();
    }
    settings.clips_folder = settings.clips_folder.filter(|folder| folder.is_absolute());
    for hotkey in &mut settings.hotkeys {
        if Combo::parse(&hotkey.keys).is_none() {
            hotkey.keys.clear();
        }
    }
    // Longer than anybody would wait for.
    settings.screenshots.countdown = settings.screenshots.countdown.min(10);
    let export = &mut settings.export;
    export.target_mb = within(export.target_mb, 1.0, 100_000.0, usual.export.target_mb);
    export.margin = within(export.margin, 0.0, 0.3, usual.export.margin);
    export.floor = within(export.floor, 0.0, 100.0, usual.export.floor);
    export
        .presets
        .retain(|preset| preset.mb.is_finite() && preset.mb > 0.0);
    settings
}

impl App {
    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Where clips are saved.
    pub fn clips_folder(&self) -> PathBuf {
        let own = lock(&self.settings).clips_folder.clone();
        own.unwrap_or_else(|| self.paths.videos.clone())
    }

    /// A change made in the window, which already shows it.
    pub fn set_settings(&self, new: Settings) -> Result<()> {
        if let Some(folder) = &new.clips_folder {
            if !folder.is_absolute() {
                return Err(AppError::unsupported("this folder"));
            }
            std::fs::create_dir_all(folder)?;
        }
        let new = tidy(new);
        let old = std::mem::replace(&mut *lock(&self.settings), new.clone());
        if old != new {
            self.saver.mark(Document::Settings);
            self.carry_out(&old, &new);
        }
        Ok(())
    }

    fn carry_out(&self, old: &Settings, new: &Settings) {
        if old.hotkeys != new.hotkeys {
            self.refresh_hotkeys();
        }
        if old.start_with_system != new.start_with_system {
            self.apply_autostart();
        }
        if old.language != new.language {
            self.refresh_tray();
        }
        if old.voice != new.voice {
            self.refresh_voice();
        }
        if old.mode != new.mode {
            self.recorder.forget_switch();
        }
        self.look_at_recording_later();
        if old.clips_folder != new.clips_folder {
            self.scan_library_aside();
        }
        if old.storage_limit != new.storage_limit {
            self.keep_storage_limit_aside();
        }
    }

    /// The first start switches it on, because that is what the settings say.
    pub fn apply_autostart(&self) {
        if paths::is_test() || cfg!(debug_assertions) {
            return;
        }
        let entry = self.handle.autolaunch();
        let result = if self.settings().start_with_system {
            entry.enable()
        } else {
            entry.disable()
        };
        if let Err(error) = result {
            eprintln!("could not change the start with the system: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_tidy() {
        assert_eq!(tidy(Settings::default()), Settings::default());
    }

    #[test]
    fn odd_values_are_put_right() {
        let mut settings = Settings {
            accent: "red; }".into(),
            scale: f32::NAN,
            file_name: "  ".into(),
            memory_limit: 0,
            clips_folder: Some("relative".into()),
            ..Settings::default()
        };
        settings.record.fps = 0;
        settings.record.height = 1081;
        settings.record.replay_seconds = 1_000_000;
        settings.hotkeys[0].keys = "Banana".into();
        settings.voice.phrases[0].text = " ".into();
        let tidied = tidy(settings);
        assert_eq!(tidied.accent, "#e8a401");
        assert_eq!((tidied.scale, tidied.memory_limit), (1.0, 64));
        assert_eq!(tidied.file_name, names::PATTERN);
        assert_eq!(tidied.clips_folder, None);
        assert_eq!((tidied.record.fps, tidied.record.height), (10, 1080));
        assert_eq!(tidied.record.replay_seconds, LONGEST);
        assert_eq!(tidied.hotkeys[0].keys, "");
        assert_eq!(tidied.voice.phrases.len(), 1);
        // A height of 0 keeps the size of the source.
        let mut settings = Settings::default();
        settings.record.height = 0;
        assert_eq!(tidy(settings).record.height, 0);
    }
}
