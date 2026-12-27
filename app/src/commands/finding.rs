use super::{slowly, Snapclutch};
use crate::{downloads::Resolved, error::Result, util::Id};
use snapclutch_sources::{Hit, SearchPage, SourceId, SourceInfo};
use tauri::{command, AppHandle};

#[command]
pub fn sources() -> Vec<SourceInfo> {
    snapclutch_sources::sources()
}

#[command]
pub async fn search(
    app: Snapclutch<'_>,
    source: SourceId,
    query: String,
    page: u32,
) -> Result<SearchPage> {
    app.search(source, &query, page).await
}

#[command]
pub async fn resolve(app: Snapclutch<'_>, url: String) -> Result<Resolved> {
    app.resolve(&url).await
}

#[command]
pub async fn preview(handle: AppHandle, hit: Hit, video: bool) -> Result<String> {
    slowly(handle, move |app| app.look_at(&hit, video)).await
}

#[command]
pub fn download(app: Snapclutch, hit: Hit, video: bool) -> Id {
    app.download(hit, video)
}

#[command]
pub fn install_tools(app: Snapclutch) -> Id {
    app.install_tools()
}
