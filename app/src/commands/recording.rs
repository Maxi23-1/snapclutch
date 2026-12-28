use super::{slowly, Snapclutch};
use crate::{
    error::Result,
    games::{self, OpenProgram},
    record::Why,
    util::Id,
};
use serde::Deserialize;
use snapclutch_core::{Clip, GameProfile};
use snapclutch_snip::Mode;
use tauri::{command, AppHandle};

/// What the window calls the modes.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SnipMode {
    Photo,
    Video,
}

#[command]
pub fn set_replay(app: Snapclutch, on: bool) {
    app.set_replay(on);
}

#[command]
pub async fn save_clip(handle: AppHandle, seconds: Option<u32>) -> Result<Clip> {
    slowly(handle, move |app| app.save_clip(seconds, Why::Asked)).await
}

#[command]
pub async fn toggle_recording(handle: AppHandle) -> Result<()> {
    slowly(handle, |app| app.toggle_full_recording()).await
}

#[command]
pub async fn take_screenshot(handle: AppHandle) -> Result<Clip> {
    slowly(handle, |app| app.take_screenshot()).await
}

#[command]
pub async fn pause_recording(handle: AppHandle, paused: bool) -> Result<()> {
    slowly(handle, move |app| app.pause_recording(paused)).await
}

#[command]
pub fn add_marker(app: Snapclutch, label: String) -> Result<()> {
    app.mark_moment(label.trim())
}

#[command]
pub async fn snip(handle: AppHandle, mode: Option<SnipMode>) -> Result<()> {
    let mode = match mode {
        Some(SnipMode::Video) => Mode::Video,
        Some(SnipMode::Photo) | None => Mode::Photo,
    };
    slowly(handle, move |app| app.snip(mode)).await
}

#[command]
pub fn mute_mic(app: Snapclutch, muted: bool) {
    app.mute_mic(muted);
}

#[command]
pub async fn set_game(handle: AppHandle, game: GameProfile) -> Result<()> {
    slowly(handle, move |app| app.set_game(game)).await
}

#[command]
pub async fn forget_game(handle: AppHandle, id: Id) -> Result<()> {
    slowly(handle, move |app| {
        app.forget_game(&id);
        Ok(())
    })
    .await
}

#[command]
pub async fn running_programs(handle: AppHandle) -> Result<Vec<OpenProgram>> {
    slowly(handle, |_| Ok(games::running_programs())).await
}
