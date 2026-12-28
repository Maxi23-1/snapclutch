use super::{slowly, Snapclutch};
use crate::{
    editor::{AddFrom, Beats, ProjectInfo, Tool},
    error::{AppError, Result},
    util::Id,
};
use serde::Serialize;
use serde_json::Value;
use snapclutch_dsp::EffectConfig;
use snapclutch_media::{FitPlan, Output};
use snapclutch_montage::{Media, PicturePreset, Project, ShaderSpec, Stages};
use snapclutch_studio::Region;
use tauri::{command, AppHandle};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    sounds: Value,
    sound_presets: Vec<SoundPreset>,
    pictures: &'static [ShaderSpec],
    transitions: &'static [ShaderSpec],
    picture_presets: Vec<PicturePreset>,
    prelude: String,
    vertex: &'static str,
    stages: Stages,
}

#[derive(Serialize)]
struct SoundPreset {
    id: String,
    name: String,
    group: &'static str,
    effects: Vec<EffectConfig>,
}

#[command]
pub fn catalog() -> Result<Catalog> {
    Ok(Catalog {
        sounds: serde_json::to_value(snapclutch_dsp::catalog())?,
        sound_presets: snapclutch_dsp::clip_presets()
            .iter()
            .filter(|preset| !preset.edit.effects.is_empty())
            .map(|preset| SoundPreset {
                id: preset.id.clone(),
                name: preset.name.clone(),
                group: "",
                effects: preset.edit.effects.clone(),
            })
            .collect(),
        pictures: snapclutch_montage::picture_catalog(),
        transitions: snapclutch_montage::transition_catalog(),
        picture_presets: snapclutch_montage::picture_presets(),
        prelude: snapclutch_montage::prelude(),
        vertex: snapclutch_montage::vertex(),
        stages: snapclutch_montage::stages(),
    })
}

#[command]
pub async fn projects(handle: AppHandle) -> Result<Vec<ProjectInfo>> {
    slowly(handle, |app| Ok(app.list_projects())).await
}

#[command]
pub async fn project_new(handle: AppHandle, clip: Option<Id>) -> Result<Project> {
    slowly(handle, move |app| app.new_project(clip.as_deref())).await
}

#[command]
pub async fn project_open(handle: AppHandle, id: Id) -> Result<Project> {
    slowly(handle, move |app| app.open_project(&id)).await
}

#[command]
pub async fn project_current(handle: AppHandle) -> Result<Option<Project>> {
    slowly(handle, |app| app.current_project()).await
}

/// On the main thread, so that changes arrive in the order in which they were made.
#[command]
pub fn project_set(app: Snapclutch, project: Value) -> Result<()> {
    let project = Project::read(&project.to_string()).map_err(AppError::unsupported)?;
    app.set_project(project)
}

#[command]
pub async fn project_delete(handle: AppHandle, id: Id) -> Result<()> {
    slowly(handle, move |app| app.delete_project(&id)).await
}

#[command]
pub async fn project_add(handle: AppHandle, from: AddFrom) -> Result<Media> {
    slowly(handle, move |app| app.add_media(from)).await
}

#[command]
pub async fn project_play(
    handle: AppHandle,
    at: f64,
    from: Option<f64>,
    to: Option<f64>,
    looped: bool,
) -> Result<()> {
    let region = from.zip(to).map(|(from, to)| Region { from, to, looped });
    slowly(handle, move |app| app.play_project(at, region)).await
}

#[command]
pub async fn project_pause(handle: AppHandle) -> Result<()> {
    slowly(handle, |app| {
        app.stop_playing();
        Ok(())
    })
    .await
}

#[command]
pub fn project_raster(
    app: Snapclutch,
    clip: Id,
    frame: u64,
    density: f32,
    png: String,
) -> Result<()> {
    app.set_raster(&clip, frame, density, &png)
}

#[command]
pub async fn project_export(
    handle: AppHandle,
    from: Option<f64>,
    to: Option<f64>,
    output: Output,
) -> Result<Id> {
    slowly(handle, move |app| app.export_project(from, to, output)).await
}

#[command]
pub async fn project_prepare(handle: AppHandle) -> Result<()> {
    slowly(handle, |app| app.prepare_export()).await
}

#[command]
pub async fn project_plan_fit(
    handle: AppHandle,
    from: Option<f64>,
    to: Option<f64>,
    target_mb: f32,
) -> Result<FitPlan> {
    slowly(handle, move |app| app.plan_project(from, to, target_mb)).await
}

#[command]
pub async fn sound_tool(
    handle: AppHandle,
    media: String,
    from: f64,
    to: f64,
    tool: Tool,
) -> Result<Media> {
    slowly(handle, move |app| app.run_tool(&media, from, to, tool)).await
}

#[command]
pub async fn sound_silences(
    handle: AppHandle,
    media: String,
    from: f64,
    to: f64,
    below: f32,
    shortest: f64,
) -> Result<Vec<(f64, f64)>> {
    slowly(handle, move |app| {
        app.find_silences(&media, (from, to), below, shortest)
    })
    .await
}

#[command]
pub async fn sound_beats(handle: AppHandle, media: String) -> Result<Beats> {
    slowly(handle, move |app| app.find_beats(&media)).await
}
