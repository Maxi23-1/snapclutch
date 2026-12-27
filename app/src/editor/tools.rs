//! One-click work on a sound: keep the voice, take noise out, find pauses and beats.

use super::Open;
use crate::{
    app::App,
    error::{AppError, Result},
    util::{lock, new_id},
};
use serde::{Deserialize, Serialize};
use snapclutch_montage::Media;
use snapclutch_playback::NoiseMode;
use snapclutch_studio::{
    tools::{self, Part, Stretch},
    Pcm,
};
use std::{fs, sync::Arc};

/// Shortest pause that can be asked for, in seconds.
const SHORTEST: f64 = 0.05;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolKind {
    /// Only voices stay.
    Voice,
    /// Steady noise goes.
    Noise,
    /// The singer goes.
    Karaoke,
    /// Everything but the singer goes.
    Singer,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Tool {
    #[serde(rename = "type")]
    kind: ToolKind,
    strength: f32,
}

/// The pulse of a sound, at its own speed.
#[derive(Clone, Debug, Serialize)]
pub struct Beats {
    bpm: f32,
    /// Moment of every beat, in seconds.
    beats: Vec<f32>,
}

impl App {
    /// Slow if it is still being decoded.
    fn sound(&self, name: &str) -> Result<(Arc<Open>, Arc<Pcm>)> {
        let open = self.editor.open()?;
        open.settle(name);
        let pcm = open.live.store.get(name);
        let pcm = pcm.ok_or_else(|| AppError::unsupported("it could not be decoded"))?;
        Ok((open, pcm))
    }

    /// Leaves the result in a new recording.
    pub fn run_tool(&self, name: &str, from: f64, to: f64, tool: Tool) -> Result<Media> {
        let (open, pcm) = self.sound(name)?;
        let stretch = Stretch { from, to };
        let strength = tool.strength.clamp(0.0, 1.0);
        let is_split = matches!(tool.kind, ToolKind::Karaoke | ToolKind::Singer);
        if is_split && tools::is_mono(&pcm, stretch) {
            return Err(AppError::unsupported("both sides are the same"));
        }
        let source = name
            .rsplit_once('.')
            .and_then(|(id, _)| open.media(id).ok());
        let id = new_id();
        let made = open
            .live
            .store
            .write(&format!("{id}.0"), |out| match tool.kind {
                ToolKind::Voice => {
                    tools::keep_voice(&pcm, stretch, NoiseMode::Balanced, strength, out)
                }
                ToolKind::Noise => tools::reduce_noise(&pcm, stretch, None, strength, out),
                ToolKind::Karaoke => tools::split_voice(&pcm, stretch, Part::Music, strength, out),
                ToolKind::Singer => tools::split_voice(&pcm, stretch, Part::Voice, strength, out),
            })?;
        fs::create_dir_all(open.files())?;
        let path = open.files().join(format!("{id}.wav"));
        snapclutch_studio::save(&made, &path)?;
        let title = source.map(|media| media.name).unwrap_or_default();
        let media = Media {
            id,
            name: title.clone(),
            path,
            kind: "audio".into(),
            duration: made.duration(),
            sounds: vec![title],
            ..Media::default()
        };
        lock(&open.work).add(media.clone());
        Ok(media)
    }

    pub fn find_silences(
        &self,
        name: &str,
        (from, to): (f64, f64),
        below: f32,
        shortest: f64,
    ) -> Result<Vec<(f64, f64)>> {
        let (_, pcm) = self.sound(name)?;
        let shortest = if shortest.is_finite() {
            shortest.max(SHORTEST)
        } else {
            SHORTEST
        };
        Ok(tools::silences(&pcm, Stretch { from, to }, below, shortest))
    }

    /// Slow: listens to all of it.
    pub fn find_beats(&self, name: &str) -> Result<Beats> {
        let (_, pcm) = self.sound(name)?;
        let song = snapclutch_beat::analyse(pcm.frames(), |at, out| pcm.read(at, out));
        Ok(Beats {
            bpm: song.bpm,
            beats: song.beats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_read_from_the_window() {
        let tool: Tool = serde_json::from_str(r#"{ "type": "karaoke", "strength": 0.5 }"#).unwrap();
        assert!(matches!(tool.kind, ToolKind::Karaoke) && tool.strength == 0.5);
    }
}
