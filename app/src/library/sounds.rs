//! The sounds of clips by themselves, because a web view only plays the first one, and what their waves
//! are drawn from. Both are small, so that a recording of hours costs little.

use crate::{
    app::App,
    error::{Kind, Result},
};
use snapclutch_media::{Cancel, MediaError};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Steps of a wave for each second, which is finer than anybody trims.
const STEPS: f64 = 200.0;
/// Frames of sound in each step.
const FRAMES: usize = 240;

/// Lowest and highest sample of every step.
#[derive(Default)]
struct Peaks {
    steps: Vec<[i16; 2]>,
    low: f32,
    high: f32,
    count: usize,
}

impl Peaks {
    fn push(&mut self, samples: &[f32]) {
        for frame in samples.as_chunks::<2>().0 {
            self.low = self.low.min(frame[0]).min(frame[1]);
            self.high = self.high.max(frame[0]).max(frame[1]);
            self.count += 1;
            if self.count == FRAMES {
                self.close();
            }
        }
    }

    fn close(&mut self) {
        if self.count > 0 {
            let whole = |value: f32| (value.clamp(-1.0, 1.0) * 32767.0) as i16;
            self.steps.push([whole(self.low), whole(self.high)]);
            (self.low, self.high, self.count) = (0.0, 0.0, 0);
        }
    }

    fn bytes(mut self) -> Vec<u8> {
        self.close();
        self.steps
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }
}

/// `count` pairs for a stretch in seconds. What lies outside is silent.
fn draw(bytes: &[u8], from: f64, to: f64, count: usize) -> Vec<i16> {
    let steps = bytes.as_chunks::<4>().0;
    let width = (to - from).max(0.0) * STEPS / count.max(1) as f64;
    (0..count)
        .flat_map(|at| {
            let first = (from * STEPS + at as f64 * width).max(0.0) as usize;
            let last = ((from * STEPS + (at + 1) as f64 * width).max(0.0) as usize).max(first + 1);
            let part = steps.get(first.min(steps.len())..last.min(steps.len()));
            part.unwrap_or_default()
                .iter()
                .fold([0, 0], |[low, high], &[a, b, c, d]| {
                    [
                        low.min(i16::from_le_bytes([a, b])),
                        high.max(i16::from_le_bytes([c, d])),
                    ]
                })
        })
        .collect()
}

impl App {
    fn sound_file(&self, id: &str, stream: u32, ending: &str) -> PathBuf {
        self.paths
            .clip_sounds()
            .join(format!("{id}.{stream}.{ending}"))
    }

    fn sound_source(&self, id: &str, stream: u32) -> Result<PathBuf> {
        let clip = self.clip(id)?;
        if clip.tracks.iter().any(|track| track.index == stream) {
            Ok(clip.path)
        } else {
            Err(Kind::NotFound.into())
        }
    }

    /// Makes a file once, however many ask for it. `name` tells it apart from everything else.
    pub fn once(&self, name: &str, file: &Path, make: impl FnOnce() -> Result<()>) -> Result<()> {
        if file.exists() {
            return Ok(());
        }
        let _turn = self.library.pictures.begin(name);
        if file.exists() {
            return Ok(());
        }
        make()
    }

    /// A file with only this sound.
    pub fn clip_sound(&self, id: &str, stream: u32) -> Result<PathBuf> {
        let source = self.sound_source(id, stream)?;
        let file = self.sound_file(id, stream, "m4a");
        self.once(&format!("{id}.{stream}.m4a"), &file, || {
            fs::create_dir_all(self.paths.clip_sounds())?;
            let (ffmpeg, cancel) = (self.ffmpeg()?, Cancel::default());
            Ok(snapclutch_media::separate_sound(
                &ffmpeg, &source, stream, &file, &cancel,
            )?)
        })?;
        Ok(file)
    }

    pub fn clip_wave(
        &self,
        id: &str,
        stream: u32,
        stretch: (f64, Option<f64>),
        count: usize,
    ) -> Result<Vec<i16>> {
        let source = self.sound_source(id, stream)?;
        let file = self.sound_file(id, stream, "peaks");
        self.once(&format!("{id}.{stream}.peaks"), &file, || {
            fs::create_dir_all(self.paths.clip_sounds())?;
            let ffmpeg = self.ffmpeg()?;
            let mut peaks = Peaks::default();
            let mut take = |samples: &[f32]| -> std::result::Result<(), MediaError> {
                peaks.push(samples);
                Ok(())
            };
            let cancel = Cancel::default();
            snapclutch_media::extract_sound(
                &ffmpeg, &source, stream, 0.0, None, &cancel, &mut take,
            )?;
            Ok(save(&file, &peaks.bytes())?)
        })?;
        let bytes = fs::read(&file)?;
        let end = bytes.len() as f64 / 4.0 / STEPS;
        let (from, to) = stretch;
        Ok(draw(&bytes, from, to.unwrap_or(end), count))
    }

    pub(super) fn forget_sounds(&self, id: &str) {
        for file in fs::read_dir(self.paths.clip_sounds())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name();
            let rest = name.to_str().and_then(|name| name.strip_prefix(id));
            if rest.is_some_and(|rest| rest.starts_with('.')) {
                let _ = fs::remove_file(file.path());
            }
        }
    }
}

fn save(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let fresh = file.with_extension("new");
    fs::write(&fresh, bytes)?;
    fs::rename(fresh, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_show_the_loud_places() {
        let mut peaks = Peaks::default();
        // One quiet second, then a loud one.
        peaks.push(&vec![0.1; 48_000 * 2]);
        peaks.push(&vec![-0.5; 48_000 * 2]);
        let bytes = peaks.bytes();
        assert_eq!(bytes.len(), 2 * 200 * 4);
        let wave = draw(&bytes, 0.0, 2.0, 2);
        assert_eq!(wave, [0, 3276, -16383, 0]);
        // Closer than there are steps, and past the end.
        assert_eq!(draw(&bytes, 1.0, 1.001, 4), [-16383, 0].repeat(4));
        assert_eq!(draw(&bytes, 5.0, 6.0, 2), [0; 4]);
        assert_eq!(draw(&[], 0.0, 1.0, 1), [0, 0]);
    }
}
