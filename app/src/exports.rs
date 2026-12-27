//! Clips that were only trimmed: written again, or made to fit into a size.

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    jobs::{Finished, JobKind},
    names, share,
    util::{lock, new_id, Id},
};
use snapclutch_core::{Clip, ClipKind};
use snapclutch_media::{fit, Cancel, Cut, Done, FitPlan, Mix, Output};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// Shortest cut, in seconds.
const SHORTEST: f64 = 0.05;

/// The estimate that is being made for the window.
#[derive(Default)]
pub struct Planning(Mutex<Cancel>);

impl Planning {
    /// Ends the one before, whose answer nobody waits for any more.
    pub fn next(&self) -> Cancel {
        let fresh = Cancel::default();
        std::mem::replace(&mut *lock(&self.0), fresh.clone()).cancel();
        fresh
    }
}

fn cut(clip: &Clip, from: f64, to: f64, volumes: Option<&[f32]>) -> Result<Cut> {
    let from = if from.is_finite() { from.max(0.0) } else { 0.0 };
    let to = if to.is_finite() {
        to.min(clip.duration)
    } else {
        clip.duration
    };
    if to - from < SHORTEST {
        return Err(AppError::unsupported("nothing is left"));
    }
    let volume = |index: u32| {
        let volume = volumes.and_then(|volumes| volumes.get(index as usize));
        volume
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
            .clamp(0.0, 10.0)
    };
    Ok(Cut {
        path: clip.path.clone(),
        from,
        to,
        sounds: clip
            .tracks
            .iter()
            .map(|track| Mix {
                stream: track.index,
                volume: volume(track.index),
            })
            .filter(|mix| mix.volume > 0.0)
            .collect(),
        separate: false,
        exact: false,
    })
}

impl App {
    pub fn plan_fit(
        &self,
        id: &str,
        from: Option<f64>,
        to: Option<f64>,
        target_mb: f32,
    ) -> Result<FitPlan> {
        let clip = self.clip(id)?;
        let cut = cut(
            &clip,
            from.unwrap_or(0.0),
            to.unwrap_or(clip.duration),
            None,
        )?;
        let cancel = self.planning.next();
        let settings = self.settings().export;
        Ok(fit::plan(
            &self.ffmpeg()?,
            &cut,
            target_mb,
            &settings,
            &cancel,
        )?)
    }

    pub fn quick_export(
        &self,
        id: &str,
        from: f64,
        to: f64,
        output: Output,
        volumes: Option<Vec<f32>>,
    ) -> Result<Id> {
        let clip = self.clip(id)?;
        let cut = cut(&clip, from, to, volumes.as_deref())?;
        self.check_output(&output, Some(&clip.path))?;
        let kind = if output.target_mb.is_some() {
            JobKind::Fit
        } else {
            JobKind::Export
        };
        Ok(
            self.start_job(kind, clip.title.clone(), move |app, tracker| {
                let ffmpeg = app.ffmpeg()?;
                let settings = app.settings().export;
                app.finish_output(&output, Some(&clip), &clip.title, None, |to| {
                    let mut progress = |done| tracker.progress(done);
                    if output.target_mb.is_some() {
                        let cancel = &tracker.cancel;
                        Ok(fit::fit(
                            &ffmpeg,
                            &cut,
                            &output,
                            &settings,
                            to,
                            cancel,
                            &mut progress,
                        )?)
                    } else {
                        let cancel = &tracker.cancel;
                        let done = snapclutch_media::trim(
                            &ffmpeg,
                            &cut,
                            &output,
                            to,
                            cancel,
                            &mut progress,
                        )?;
                        Ok(vec![done])
                    }
                })
            }),
        )
    }

    /// Refuses a place that would destroy something.
    pub fn check_output(&self, output: &Output, source: Option<&Path>) -> Result<()> {
        let Some(path) = &output.path else {
            return Ok(());
        };
        let is_source = source.is_some_and(|source| {
            source == path
                || (path.exists() && path.canonicalize().ok() == source.canonicalize().ok())
        });
        if !path.is_absolute() || is_source {
            return Err(AppError::unsupported("this place"));
        }
        Ok(())
    }

    /// Finds the place for a finished video, has it made, and does what the user wants with it.
    pub fn finish_output(
        &self,
        output: &Output,
        of: Option<&Clip>,
        title: &str,
        project: Option<&str>,
        make: impl FnOnce(&Path) -> Result<Vec<Done>>,
    ) -> Result<Finished> {
        let game = of.and_then(|clip| clip.game.as_ref());
        // Without a place, a video that is only meant for the clipboard stays out of the library.
        let is_kept = output.path.is_none() && !output.copy;
        let to = match &output.path {
            Some(path) => path.clone(),
            None if output.copy => {
                let folder = self.paths.shared().join(new_id());
                fs::create_dir_all(&folder)?;
                let name = names::safe(title);
                folder.join(if name.is_empty() {
                    "Clip.mp4".into()
                } else {
                    format!("{name}.mp4")
                })
            }
            None => {
                let name = game.and_then(|game| self.games.name_of(game));
                let name = name.unwrap_or_else(|| title.to_owned());
                self.new_path(&name, title, "mp4")?
            }
        };
        let made = make(&to);
        if is_kept {
            self.path_is_finished(&to);
        }
        let made = made?;
        if made.is_empty() {
            return Err(Kind::Other.into());
        }
        let mut finished = Finished {
            files: made.iter().map(|done| done.path.clone()).collect(),
            quality: made.iter().filter_map(|done| done.quality).reduce(f32::min),
            ..Finished::default()
        };
        if is_kept {
            for (at, file) in finished.files.iter().enumerate() {
                let clip = self.adopt(file, |clip| {
                    clip.kind = ClipKind::Export;
                    clip.title = if finished.files.len() > 1 {
                        format!("{title} {}", at + 1)
                    } else {
                        title.to_owned()
                    };
                    clip.game = game.cloned();
                    clip.project = project.map(str::to_owned);
                })?;
                finished.clips.push(clip.id);
            }
            self.keep_storage_limit_aside();
        }
        if output.copy {
            let files: Vec<PathBuf> = finished.files.clone();
            if let Err(error) = share::copy(&files) {
                // The video is there, and the window offers to copy it again.
                eprintln!("could not copy the video: {error:?}");
            }
        }
        Ok(finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapclutch_core::TrackInfo;

    fn clip() -> Clip {
        let track = |index| TrackInfo {
            index,
            role: None,
            name: String::new(),
        };
        Clip {
            duration: 30.0,
            tracks: vec![track(0), track(1), track(2)],
            ..Clip::default()
        }
    }

    #[test]
    fn cuts_stay_within_the_clip() {
        let made = cut(&clip(), -5.0, 99.0, None).unwrap();
        assert_eq!((made.from, made.to), (0.0, 30.0));
        assert_eq!(made.sounds.len(), 3);
        assert!(cut(&clip(), 10.0, 10.0, None).is_err());
        assert_eq!(cut(&clip(), f64::NAN, f64::NAN, None).unwrap().to, 30.0);
    }

    #[test]
    fn silent_sounds_are_left_out() {
        let made = cut(&clip(), 0.0, 5.0, Some(&[1.0, 0.0])).unwrap();
        let streams: Vec<_> = made
            .sounds
            .iter()
            .map(|mix| (mix.stream, mix.volume))
            .collect();
        assert_eq!(streams, [(0, 1.0), (2, 1.0)]);
    }

    #[test]
    fn a_new_estimate_ends_the_last_one() {
        let planning = Planning::default();
        let first = planning.next();
        let second = planning.next();
        assert!(first.is_cancelled() && !second.is_cancelled());
    }
}
