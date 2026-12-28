use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    paths::is_portable,
    util::lock,
};
use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

/// Where the portable version sends the user, because there the installer would make a second one.
const DOWNLOADS: &str = "https://github.com/Maxi23-1/snapclutch/releases/latest";
const FIRST_LOOK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, Serialize)]
pub struct Available {
    version: String,
    notes: String,
}

/// What the last look found. Kept because the window is closed most of the time.
#[derive(Default)]
pub struct Updates(Mutex<Option<Available>>);

impl Updates {
    pub fn found(&self) -> Option<Available> {
        lock(&self.0).clone()
    }
}

impl From<&Update> for Available {
    fn from(update: &Update) -> Self {
        Self {
            version: update.version.clone(),
            notes: update.body.clone().unwrap_or_default(),
        }
    }
}

/// The newer version, if there is one.
async fn find(handle: &AppHandle) -> Result<Option<Update>> {
    let closing = handle.clone();
    // On Windows the installer starts and this process ends without the usual farewell.
    let updater = handle
        .updater_builder()
        .on_before_exit(move || app::with(&closing, App::shut_down))
        .build()
        .map_err(AppError::other)?;
    updater.check().await.map_err(AppError::other)
}

pub async fn check(handle: &AppHandle) -> Result<Option<Available>> {
    let found = find(handle).await?.as_ref().map(Available::from);
    app::with(handle, |app| *lock(&app.updates.0) = found.clone());
    Ok(found)
}

pub async fn install(handle: &AppHandle) -> Result<()> {
    if is_portable() {
        return tauri_plugin_opener::open_url(DOWNLOADS, None::<&str>).map_err(AppError::other);
    }
    // The installer ends this process.
    if app::with(handle, |app| app.loss().is_some()) {
        return Err(Kind::Busy.into());
    }
    let update = find(handle).await?.ok_or_else(AppError::not_found)?;
    update
        .download_and_install(|_, _| (), || ())
        .await
        .map_err(AppError::other)?;
    handle.restart()
}

/// Looks a few times a day while the user wants that.
pub fn watch(handle: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_LOOK).await;
        loop {
            let wanted = app::with(&handle, |app| app.settings().check_updates);
            // Without a connection there will be another chance later.
            if wanted {
                if let Ok(Some(found)) = check(&handle).await {
                    app::with(&handle, |app| app.tell_window("update", || found));
                }
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}
