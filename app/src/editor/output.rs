//! Videos made from the project.

use super::Open;
use crate::{
    app::App,
    error::{AppError, Kind, Result},
    jobs::JobKind,
    util::{lock, Id},
};
use base64::{prelude::BASE64_STANDARD, Engine};
use snapclutch_media::{FitPlan, Output};
use snapclutch_montage::{
    render::{Gpu, Raster},
    Export,
};
use std::sync::{Arc, Mutex};

/// The graphics card, kept while the editor is open because it takes a moment to start.
#[derive(Default)]
pub struct Card(Mutex<Option<Arc<Gpu>>>);

impl Card {
    fn get(&self) -> Result<Arc<Gpu>> {
        let mut card = lock(&self.0);
        // After a crash of the driver only a new one helps.
        if let Some(gpu) = card.as_ref().filter(|gpu| gpu.check().is_ok()) {
            return Ok(gpu.clone());
        }
        let gpu = Arc::new(Gpu::open().map_err(AppError::other)?);
        *card = Some(gpu.clone());
        Ok(gpu)
    }

    pub fn rest(&self) {
        lock(&self.0).take();
    }
}

impl App {
    /// A text that the window drew. The first picture of a clip replaces all it had before.
    pub fn set_raster(&self, clip: &str, frame: u64, density: f32, png: &str) -> Result<()> {
        let png = BASE64_STANDARD.decode(png).map_err(AppError::unsupported)?;
        let raster = Raster::from_png(&png, density).map_err(AppError::unsupported)?;
        let open = self.editor.open()?;
        let mut rasters = lock(&open.rasters);
        if frame == 0 {
            rasters.forget(clip);
        }
        rasters.set(clip, frame, raster);
        Ok(())
    }

    pub fn export_project(&self, from: Option<f64>, to: Option<f64>, output: Output) -> Result<Id> {
        let open = self.editor.open()?;
        let project = open.project();
        if project.length() <= 0.0 {
            return Err(AppError::unsupported("there is nothing in it"));
        }
        for media in &project.media {
            self.check_output(&output, Some(&media.path))?;
        }
        // Everything as it is now, because the user goes on working.
        let rasters = lock(&open.rasters).clone();
        let store = open.live.store.clone();
        let of = project.clip.as_ref().and_then(|id| self.clip(id).ok());
        let kind = if output.target_mb.is_some() {
            JobKind::Fit
        } else {
            JobKind::Export
        };
        Ok(
            self.start_job(kind, project.name.clone(), move |app, tracker| {
                let (ffmpeg, gpu) = (app.ffmpeg()?, app.editor.gpu.get()?);
                let settings = app.settings().export;
                let export = Export {
                    project: &project,
                    from,
                    to,
                    output: &output,
                    settings: &settings,
                    rasters: &rasters,
                    store: &store,
                    ffmpeg: &ffmpeg,
                    gpu: &gpu,
                };
                let result = app.finish_output(
                    &output,
                    of.as_ref(),
                    &project.name,
                    Some(&project.id),
                    |to| {
                        let mut progress =
                            |now: snapclutch_montage::Progress| tracker.progress(now.share);
                        Ok(export.run(to, &tracker.cancel, &mut progress)?)
                    },
                );
                if !app.editor.is_open() {
                    app.editor.gpu.rest();
                }
                result
            }),
        )
    }

    pub fn plan_project(
        &self,
        from: Option<f64>,
        to: Option<f64>,
        target_mb: f32,
    ) -> Result<FitPlan> {
        let open: Arc<Open> = self.editor.open()?;
        let project = open.project();
        if project.length() <= 0.0 {
            return Err(Kind::NotFound.into());
        }
        let cancel = self.planning.next();
        let rasters = lock(&open.rasters).clone();
        let settings = self.settings().export;
        let output = Output {
            target_mb: Some(target_mb),
            ..Output::default()
        };
        let export = Export {
            project: &project,
            from,
            to,
            output: &output,
            settings: &settings,
            rasters: &rasters,
            store: &open.live.store,
            ffmpeg: &self.ffmpeg()?,
            gpu: &self.editor.gpu.get()?,
        };
        Ok(export.plan(target_mb, &cancel)?)
    }
}
