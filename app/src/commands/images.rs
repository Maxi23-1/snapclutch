use super::slowly;
use crate::{app, error::Result, images::From, util::Id};
use snapclutch_core::Clip;
use snapclutch_sources::ImagePage;
use std::path::PathBuf;
use tauri::{command, AppHandle};

#[command]
pub async fn image_document(handle: AppHandle, id: Id) -> Result<Option<String>> {
    slowly(handle, move |app| app.image_document(&id)).await
}

#[command]
pub async fn image_save(
    handle: AppHandle,
    id: Option<Id>,
    png: String,
    document: String,
    as_new: bool,
    title: Option<String>,
) -> Result<Clip> {
    slowly(handle, move |app| {
        app.image_save(id, &png, &document, as_new, title)
    })
    .await
}

#[command]
pub async fn image_copy(handle: AppHandle, png: String) -> Result<()> {
    slowly(handle, move |app| app.image_copy(&png)).await
}

#[command]
pub async fn image_export(
    handle: AppHandle,
    png: String,
    path: PathBuf,
    quality: f32,
) -> Result<()> {
    slowly(handle, move |app| app.image_export(&png, &path, quality)).await
}

#[command]
pub async fn image_fetch(handle: AppHandle, from: From) -> Result<Option<String>> {
    slowly(handle, move |app| app.image_fetch(from)).await
}

#[command]
pub async fn search_images(handle: AppHandle, query: String, page: u32) -> Result<ImagePage> {
    let sources = app::with(&handle, |app| app.sources());
    Ok(sources.search_images(&query, page).await?)
}
