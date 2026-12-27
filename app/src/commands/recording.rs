use super::{slowly, Snapclutch};
use crate::{
    error::Result,
    games::{self, OpenProgram},
    record::Why,
    util::Id,
};
use snapclutch_core::{Clip, GameProfile};
use tauri::{command, AppHandle};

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
