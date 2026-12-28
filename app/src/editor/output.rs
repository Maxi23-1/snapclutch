//! Videos made from the project.

use super::Open;
use crate::{
    app::App,
    error::{AppError, Kind, Result},
    jobs::JobKind,
    util::{lock, Id},
};
use base64::{prelude::BASE64_STANDARD, Engine};
use snapclutch_media::{best_encoder, FitPlan, Output};
use snapclutch_montage::{
    render::{Gpu, Raster},
    Export, Project, Sample,
};
use std::sync::{Arc, Mutex};

/// What takes a moment to make, kept while the editor is open.
#[derive(Default)]
pub struct Card {
    /// The graphics card.
    gpu: Mutex<Option<Arc<Gpu>>>,
    /// For the sizes in the export window.
    sample: Mutex<Option<Kept>>,
}

struct Kept {
    /// Every change makes a new one.
    project: Arc<Project>,
    stretch: Stretch,
    sample: Arc<Sample>,
}

type Stretch = (Option<f64>, Option<f64>);

impl Card {
    fn get(&self) -> Result<Arc<Gpu>> {
        let mut card = lock(&self.gpu);
        // After a crash of the driver only a new one helps.
        if let Some(gpu) = card.as_ref().filter(|gpu| gpu.check().is_ok()) {
            return Ok(gpu.clone());
        }
        let gpu = Arc::new(Gpu::open().map_err(AppError::other)?);
        *card = Some(gpu.clone());
        Ok(gpu)
    }

    pub fn rest(&self) {
        lock(&self.gpu).take();
        lock(&self.sample).take();
    }

    fn sample(
        &self,
        project: &Arc<Project>,
        stretch: Stretch,
        make: impl FnOnce() -> Result<Sample>,
    ) -> Result<Arc<Sample>> {
        if let Some(kept) = &*lock(&self.sample) {
            if Arc::ptr_eq(&kept.project, project) && kept.stretch == stretch {
                return Ok(kept.sample.clone());
            }
        }
        let sample = Arc::new(make()?);
        *lock(&self.sample) = Some(Kept {
            project: project.clone(),
            stretch,
            sample: sample.clone(),
        });
        Ok(sample)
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

    /// Starts the graphics card, translates the effects of this project for it and finds the encoder, so that the first
    /// export does not wait for that. Blocks for a second or two the first time.
    pub fn prepare_export(&self) -> Result<()> {
        let project = self.editor.open()?.project();
        let (ffmpeg, codec) = (self.ffmpeg()?, self.settings().export.codec);
        std::thread::scope(|scope| {
            scope.spawn(|| best_encoder(&ffmpeg, codec));
            let gpu = self.editor.gpu.get()?;
            gpu.prepare(&project);
            Ok(())
        })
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
        // A change of the project makes it another question.
        let about = format!("{} {from:?} {to:?} {:?}", project.id, Arc::as_ptr(&project));
        let cancel = self.planning.next(&about);
        let rasters = lock(&open.rasters).clone();
        let settings = self.settings().export;
        let output = Output {
            target_mb: Some(target_mb),
            ..Output::default()
        };
        let ffmpeg = self.ffmpeg()?;
        self.planning.make(&cancel, || {
            let export = Export {
                project: &project,
                from,
                to,
                output: &output,
                settings: &settings,
                rasters: &rasters,
                store: &open.live.store,
                ffmpeg: &ffmpeg,
                gpu: &self.editor.gpu.get()?,
            };
            let card = &self.editor.gpu;
            let sample = card.sample(&project, (from, to), || Ok(export.sample(&cancel)?))?;
            Ok(export.plan_with(&sample, target_mb, &cancel)?)
        })
    }
}
