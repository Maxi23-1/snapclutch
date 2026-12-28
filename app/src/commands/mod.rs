//! What the window can call. Names, arguments and results are fixed by `ui/src/lib/api.ts`.

mod editing;
mod finding;
mod images;
mod library;
mod recording;
mod system;

use crate::{
    app::{self, App},
    error::Result,
};
use tauri::{AppHandle, Builder, State, Wry};

type Snapclutch<'a> = State<'a, App>;

/// Runs slow work where it holds up neither the window nor the network.
async fn slowly<T: Send + 'static>(
    handle: AppHandle,
    work: impl FnOnce(&App) -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || app::with(&handle, work)).await?
}

pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder.invoke_handler(tauri::generate_handler![
        system::start,
        system::page_drawn,
        system::set_settings,
        system::hardware,
        system::recommend,
        system::audio_devices,
        system::watch_levels,
        system::suspend_hotkeys,
        system::open_link,
        system::quit,
        system::stay,
        system::check_update,
        system::install_update,
        recording::set_replay,
        recording::save_clip,
        recording::toggle_recording,
        recording::take_screenshot,
        recording::pause_recording,
        recording::add_marker,
        recording::snip,
        recording::mute_mic,
        recording::set_game,
        recording::forget_game,
        recording::running_programs,
        library::update_clip,
        library::trash_clips,
        library::restore_clips,
        library::delete_clips,
        library::projects_with,
        library::import_clips,
        library::copy_clips,
        library::copy_files,
        library::drag_clips,
        library::reveal_clip,
        library::set_albums,
        library::storage,
        library::clear_cache,
        library::quick_export,
        library::plan_fit,
        library::cancel_job,
        library::dismiss_job,
        images::image_document,
        images::image_save,
        images::image_copy,
        images::image_export,
        images::image_fetch,
        images::search_images,
        editing::catalog,
        editing::projects,
        editing::project_new,
        editing::project_open,
        editing::project_current,
        editing::project_set,
        editing::project_delete,
        editing::project_add,
        editing::project_play,
        editing::project_pause,
        editing::project_raster,
        editing::project_export,
        editing::project_prepare,
        editing::project_plan_fit,
        editing::sound_tool,
        editing::sound_silences,
        editing::sound_beats,
        finding::sources,
        finding::search,
        finding::resolve,
        finding::preview,
        finding::download,
        finding::install_tools,
    ])
}
