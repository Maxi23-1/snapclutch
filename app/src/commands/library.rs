use super::{slowly, Snapclutch};
use crate::{
    error::{AppError, Result},
    library::{Album, ClipChange, Storage},
    share,
    util::Id,
};
use snapclutch_core::Clip;
use snapclutch_media::{FitPlan, Output};
use std::path::PathBuf;
use tauri::{command, AppHandle};

#[command]
pub async fn update_clip(handle: AppHandle, id: Id, change: ClipChange) -> Result<Clip> {
    slowly(handle, move |app| app.update_clip(&id, change)).await
}

#[command]
pub async fn trash_clips(handle: AppHandle, ids: Vec<Id>) -> Result<()> {
    slowly(handle, move |app| app.trash_clips(&ids)).await
}

#[command]
pub async fn restore_clips(handle: AppHandle, ids: Vec<Id>) -> Result<()> {
    slowly(handle, move |app| app.restore_clips(&ids)).await
}

#[command]
pub async fn delete_clips(handle: AppHandle, ids: Vec<Id>) -> Result<()> {
    slowly(handle, move |app| app.delete_clips(&ids)).await
}

/// Names of the projects that need one of these clips.
#[command]
pub async fn projects_with(handle: AppHandle, ids: Vec<Id>) -> Result<Vec<String>> {
    slowly(handle, move |app| app.projects_with(&ids)).await
}

#[command]
pub async fn import_clips(handle: AppHandle, paths: Vec<PathBuf>) -> Result<Vec<Clip>> {
    slowly(handle, move |app| app.import_clips(&paths)).await
}

#[command]
pub async fn copy_clips(handle: AppHandle, ids: Vec<Id>, raw: bool) -> Result<()> {
    slowly(handle, move |app| {
        share::copy(&app.files_to_share(&ids, raw)?)
    })
    .await
}

#[command]
pub async fn copy_files(handle: AppHandle, paths: Vec<PathBuf>) -> Result<()> {
    slowly(handle, move |_| share::copy(&paths)).await
}

#[command]
pub async fn drag_clips(handle: AppHandle, ids: Vec<Id>, raw: bool) -> Result<bool> {
    let files = slowly(handle.clone(), move |app| app.files_to_share(&ids, raw)).await?;
    share::drag(&handle, files).await
}

#[command]
pub async fn reveal_clip(handle: AppHandle, id: Id) -> Result<()> {
    slowly(handle, move |app| {
        let path = app.clip(&id)?.path;
        if !path.exists() {
            return Err(AppError::not_found());
        }
        tauri_plugin_opener::reveal_item_in_dir(path).map_err(AppError::other)
    })
    .await
}

#[command]
pub async fn set_albums(handle: AppHandle, albums: Vec<Album>) -> Result<()> {
    slowly(handle, move |app| app.set_albums(albums)).await
}

#[command]
pub async fn storage(handle: AppHandle) -> Result<Storage> {
    slowly(handle, |app| app.storage()).await
}

#[command]
pub async fn clear_cache(handle: AppHandle) -> Result<()> {
    slowly(handle, |app| app.clear_cache()).await
}

#[command]
pub async fn quick_export(
    handle: AppHandle,
    id: Id,
    from: f64,
    to: f64,
    output: Output,
    volumes: Option<Vec<f32>>,
) -> Result<Id> {
    slowly(handle, move |app| {
        app.quick_export(&id, from, to, output, volumes)
    })
    .await
}

#[command]
pub async fn plan_fit(
    handle: AppHandle,
    id: Id,
    from: Option<f64>,
    to: Option<f64>,
    target_mb: f32,
) -> Result<FitPlan> {
    slowly(handle, move |app| app.plan_fit(&id, from, to, target_mb)).await
}

#[command]
pub fn cancel_job(app: Snapclutch, id: Id) {
    app.cancel_job(&id);
}

#[command]
pub fn dismiss_job(app: Snapclutch, id: Id) {
    app.dismiss_job(&id);
}
