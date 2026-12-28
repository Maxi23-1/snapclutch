use super::{slowly, Snapclutch};
use crate::{
    error::{AppError, Kind, Result},
    games::GameInfo,
    jobs::Job,
    leave::Loss,
    levels::{self, SoundProgram},
    library::Album,
    recommend::{self, Reason},
    record::RecordingInfo,
    timing,
    updates::{self, Available},
    voice,
};
use serde::Serialize;
use snapclutch_core::{Clip, Hardware, Quality, RecordSettings, Settings};
use snapclutch_playback::{list_devices, raw_id, Direction};
use tauri::{command, AppHandle};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    settings: Settings,
    recording: RecordingInfo,
    clips: Vec<Clip>,
    albums: Vec<Album>,
    games: Vec<GameInfo>,
    jobs: Vec<Job>,
    version: &'static str,
    platform: &'static str,
    missing: Vec<&'static str>,
    tools_ready: bool,
    update: Option<Available>,
    /// The window opened to ask whether to quit.
    leaving: Option<Loss>,
}

/// What this system cannot do.
fn missing() -> Vec<&'static str> {
    let mut missing = Vec::new();
    if !voice::is_supported() {
        missing.push("voice");
    }
    if cfg!(target_os = "linux") {
        // A Wayland desktop asks its user what to record, and only for a whole screen or window.
        missing.push("windowCapture");
    }
    missing
}

/// Everything the window needs to draw itself.
#[command]
pub async fn start(handle: AppHandle) -> Result<Start> {
    slowly(handle, |app| {
        timing::mark("page asks");
        let (clips, albums) = app.clips_and_albums()?;
        let start = Start {
            settings: app.settings(),
            recording: app.recording(),
            // Counts clips, so it comes after them.
            games: app.list_games(),
            clips,
            albums,
            jobs: app.jobs.list(),
            version: env!("CARGO_PKG_VERSION"),
            platform: match std::env::consts::OS {
                "windows" => "windows",
                "macos" => "macos",
                _ => "linux",
            },
            missing: missing(),
            tools_ready: app.seems_to_have_tools(),
            update: app.updates.found(),
            leaving: app.open_question(),
        };
        app.scan_library_aside();
        app.page_is_ready();
        timing::mark("page answered");
        Ok(start)
    })
    .await
}

#[command]
pub fn page_drawn(app: Snapclutch) {
    app.page_is_drawn();
}

#[command]
pub async fn set_settings(handle: AppHandle, settings: Settings) -> Result<()> {
    slowly(handle, move |app| app.set_settings(settings)).await
}

#[command]
pub async fn hardware(handle: AppHandle, test: bool) -> Result<Hardware> {
    slowly(handle, move |app| {
        Ok(if test {
            app.test_encoders()
        } else {
            app.look_at_hardware()
        })
    })
    .await
}

#[derive(Serialize)]
pub struct Recommendation {
    record: RecordSettings,
    reasons: Vec<Reason>,
}

#[command]
pub async fn recommend(handle: AppHandle, quality: Quality) -> Result<Recommendation> {
    slowly(handle, move |app| {
        let settings = app.settings();
        let choice = app.recommended(quality);
        let mut reasons = choice.reasons.clone();
        let seconds = settings.record.replay_seconds;
        reasons.push(choice.memory_reason(seconds, settings.memory_limit));
        Ok(Recommendation {
            record: recommend::apply(&settings.record, &choice),
            reasons,
        })
    })
    .await
}

#[derive(Serialize)]
pub struct Input {
    id: String,
    name: String,
}

#[derive(Serialize)]
pub struct AudioDevices {
    inputs: Vec<Input>,
    programs: Vec<SoundProgram>,
}

#[command]
pub async fn audio_devices(handle: AppHandle) -> Result<AudioDevices> {
    slowly(handle, |_| {
        let inputs = list_devices().inputs.into_iter();
        Ok(AudioDevices {
            // The recorder wants the id that the system itself uses.
            inputs: inputs
                .filter_map(|device| {
                    Some(Input {
                        id: raw_id(Some(&device.id), Direction::Input)?,
                        name: device.name,
                    })
                })
                .collect(),
            programs: levels::programs(),
        })
    })
    .await
}

#[command]
pub fn watch_levels(app: Snapclutch, on: bool) {
    app.watch_levels(on);
}

#[command]
pub fn suspend_hotkeys(app: Snapclutch, on: bool) {
    app.suspend_hotkeys(on);
}

/// Only web pages: anything else could start a program.
#[command]
pub async fn open_link(handle: AppHandle, url: String) -> Result<()> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(Kind::Unsupported.into());
    }
    slowly(handle, move |_| {
        tauri_plugin_opener::open_url(url, None::<&str>).map_err(AppError::other)
    })
    .await
}

/// The user knows what is lost.
#[command]
pub fn quit(app: Snapclutch) {
    app.handle.exit(0);
}

/// The user was asked and does not want to.
#[command]
pub fn stay(app: Snapclutch) {
    app.leaving.answered();
}

#[command]
pub async fn check_update(handle: AppHandle) -> Result<Option<Available>> {
    updates::check(&handle).await
}

#[command]
pub async fn install_update(handle: AppHandle) -> Result<()> {
    updates::install(&handle).await
}
