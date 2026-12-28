//! Reading projects. The window sends them and they come from disk, so neither is taken at its word.

use crate::*;
use serde::Deserialize;
use serde_json::Value;
use snapclutch_studio::Track as SoundTrack;
use std::collections::HashSet;

/// Longest project, in seconds. The same as in the sound editor.
const LONGEST: f64 = 12.0 * 3600.0;
const MOST_TRACKS: usize = 32;
const MOST_CLIPS: usize = 2000;
const MOST_EFFECTS: usize = 32;
const MOST_KEYS: usize = 2000;
const LONGEST_TEXT: usize = 10_000;
/// What every graphics card can draw.
pub(crate) const LARGEST: u32 = 8192;

#[derive(Debug)]
pub enum ReadError {
    /// It is not a project at all.
    Broken(String),
    /// A newer version of the app wrote it. Opening it here would lose something.
    TooNew(u32),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Broken(detail) => write!(f, "this is not a project: {detail}"),
            Self::TooNew(version) => write!(f, "a newer version wrote this project ({version})"),
        }
    }
}

impl std::error::Error for ReadError {}

impl Project {
    /// Reads a saved project of any version. What makes no sense in it is left out, so that one broken
    /// clip does not take the rest with it.
    pub fn read(json: &str) -> Result<Self, ReadError> {
        let broken = |error: serde_json::Error| ReadError::Broken(error.to_string());
        let mut value: Value = serde_json::from_str(json).map_err(broken)?;
        if !value.is_object() {
            return Err(ReadError::Broken("no object".into()));
        }
        let version = value["version"].as_u64().unwrap_or(1) as u32;
        if version > VERSION {
            return Err(ReadError::TooNew(version));
        }
        // Version 1 is the first one. A later format converts `value` here, one version after the other,
        // before it is read. Fields that were only added need nothing, they take their default.
        salvage(&mut value);
        let mut project: Project = serde_json::from_value(value).map_err(broken)?;
        project.version = VERSION;
        project.tidy();
        Ok(project)
    }

    /// Puts everything that would break the renderer or the mixer back into range.
    pub fn tidy(&mut self) {
        self.version = VERSION;
        let canvas = &mut self.canvas;
        // Encoders want even sizes.
        canvas.width = canvas.width.clamp(16, LARGEST) & !1;
        canvas.height = canvas.height.clamp(16, LARGEST) & !1;
        canvas.fps = limit(canvas.fps, 1.0, 240.0, 60.0);
        if canvas.background != "blur" {
            tidy_color(&mut canvas.background, "#000000");
        }
        canvas.blur = limit(canvas.blur, 0.0, 1.0, 0.5);
        self.volume = limit(self.volume, 0.0, 10.0, 1.0);

        let mut ids = HashSet::new();
        self.media
            .retain(|media| !media.id.is_empty() && ids.insert(media.id.clone()));
        for media in &mut self.media {
            media.duration = limit(media.duration, 0.0, f64::MAX, 0.0);
            media.fps = limit(media.fps, 0.0, 1000.0, 0.0);
        }

        let mut ids = Names::default();
        self.pictures.truncate(MOST_TRACKS);
        for track in &mut self.pictures {
            ids.make_unique(&mut track.id, "track");
            track.clips.truncate(MOST_CLIPS);
            track.clips.iter_mut().for_each(PictureClip::tidy);
            track.clips.retain(|clip| clip.length > 0.0);
            track.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
            for clip in &mut track.clips {
                ids.make_unique(&mut clip.id, "clip");
            }
        }
        // The sound editor knows best what its mixer can take.
        let mut sound = snapclutch_studio::Project {
            tracks: std::mem::take(&mut self.sounds),
            tempo: self.tempo,
            ..Default::default()
        };
        sound.tidy();
        self.sounds = sound.tracks;
        self.tempo = sound.tempo;
        for track in &mut self.sounds {
            ids.make_unique(&mut track.id, "track");
            for clip in &mut track.clips {
                ids.make_unique(&mut clip.id, "clip");
            }
        }
        self.markers
            .retain(|marker| (0.0..=LONGEST).contains(&marker.at));
        self.markers.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}

impl PictureClip {
    fn tidy(&mut self) {
        self.start = limit(self.start, 0.0, LONGEST, 0.0);
        self.length = limit(self.length, 0.0, LONGEST, 0.0);
        self.from = limit(self.from, 0.0, f64::MAX, 0.0);
        self.speed = limit(self.speed, 0.1, 10.0, 1.0);
        for side in &mut self.crop {
            *side = limit(*side, 0.0, 1.0, 0.0);
        }
        for (one, other) in [(0, 2), (1, 3)] {
            // At least a hundredth stays.
            let both = self.crop[one] + self.crop[other];
            if both > 0.99 {
                self.crop[one] *= 0.99 / both;
                self.crop[other] *= 0.99 / both;
            }
        }
        self.x.tidy(-10.0, 10.0, 0.5);
        self.y.tidy(-10.0, 10.0, 0.5);
        self.scale.tidy(0.0, 50.0, 1.0);
        self.rotation.tidy(-36_000.0, 36_000.0, 0.0);
        self.opacity.tidy(0.0, 1.0, 1.0);
        self.corners = limit(self.corners, 0.0, 1.0, 0.0);
        self.effects.truncate(MOST_EFFECTS);
        for effect in &mut self.effects {
            // Values are brought into the range of the catalog when they are used, see `scene`.
            for value in effect.params.values_mut() {
                value.tidy(f32::MIN, f32::MAX, 0.0);
            }
        }
        for transition in [&mut self.enter, &mut self.leave] {
            if let Some(it) = transition {
                it.length = limit(it.length, 0.0, 60.0, 0.0);
                it.params.retain(|_, value| value.is_finite());
                if it.length < 0.001 || it.kind.is_empty() {
                    *transition = None;
                }
            }
        }
        match &mut self.content {
            Content::Solid { color } => tidy_color(color, "#000000"),
            Content::Text(text) => text.tidy(),
            Content::Media { .. } | Content::Adjust => {}
        }
    }
}

impl Text {
    fn tidy(&mut self) {
        if let Some((end, _)) = self.text.char_indices().nth(LONGEST_TEXT) {
            self.text.truncate(end);
        }
        self.weight = self.weight.clamp(1, 1000);
        self.size = limit(self.size, 0.001, 4.0, 0.08);
        tidy_color(&mut self.color, "#ffffff");
        tidy_color(&mut self.outline_color, "#000000");
        if let Some(color) = &mut self.box_color {
            tidy_color(color, "#000000");
        }
        if !["start", "center", "end"].contains(&self.align.as_str()) {
            self.align = "center".into();
        }
        self.outline = limit(self.outline, 0.0, 1.0, 0.0);
        self.shadow = limit(self.shadow, 0.0, 1.0, 0.0);
        self.letter_spacing = limit(self.letter_spacing, -1.0, 5.0, 0.0);
        self.line_height = limit(self.line_height, 0.2, 5.0, 1.15);
    }
}

impl Animated {
    fn tidy(&mut self, least: f32, most: f32, default: f32) {
        self.value = limit(self.value, least, most, default);
        self.keys
            .retain(|key| key.at.is_finite() && key.value.is_finite());
        self.keys.truncate(MOST_KEYS);
        for key in &mut self.keys {
            key.at = key.at.clamp(0.0, LONGEST);
            key.value = key.value.clamp(least, most);
        }
        self.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
}

fn limit<T: Into<f64> + PartialOrd + Copy>(value: T, least: T, most: T, default: T) -> T {
    if !value.into().is_finite() {
        default
    } else if value < least {
        least
    } else if value > most {
        most
    } else {
        value
    }
}

fn tidy_color(color: &mut String, default: &str) {
    if parse_color(color).is_none() {
        *color = default.into();
    }
}

/// `#rrggbb`, with or without the `#`, and `#rgb`.
pub fn parse_color(text: &str) -> Option<[f32; 3]> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.is_ascii() {
        return None;
    }
    let part = |at: usize, width: usize| u32::from_str_radix(&digits[at..at + width], 16).ok();
    let parts = match digits.len() {
        3 => [part(0, 1)? * 17, part(1, 1)? * 17, part(2, 1)? * 17],
        6 => [part(0, 2)?, part(2, 2)?, part(4, 2)?],
        _ => return None,
    };
    Some(parts.map(|part| part as f32 / 255.0))
}

/// Pictures that belong to a clip are found by its id, so two clips must never share one.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn make_unique(&mut self, id: &mut String, kind: &str) {
        let base = if id.is_empty() {
            kind.to_owned()
        } else {
            id.clone()
        };
        let mut number = 2;
        if id.is_empty() {
            *id = format!("{base}-1");
        }
        while !self.0.insert(id.clone()) {
            *id = format!("{base}-{number}");
            number += 1;
        }
    }
}

fn for_each_clip(project: &mut Value, mut each: impl FnMut(&mut Value)) {
    let tracks = project.get_mut("pictures").and_then(Value::as_array_mut);
    for track in tracks.into_iter().flatten() {
        let clips = track.get_mut("clips").and_then(Value::as_array_mut);
        clips.into_iter().flatten().for_each(&mut each);
    }
}

/// Removes the parts of a project that cannot be read, as small as possible.
fn salvage(project: &mut Value) {
    fn keep<T: serde::de::DeserializeOwned>(list: Option<&mut Value>) {
        if let Some(list) = list {
            match list.as_array_mut() {
                Some(items) => items.retain(|item| T::deserialize(item).is_ok()),
                None => *list = Value::Array(Vec::new()),
            }
        }
    }
    for_each_clip(project, |clip| {
        keep::<PictureEffect>(clip.get_mut("effects"));
        for side in ["enter", "leave"] {
            if let Some(side) = clip.get_mut(side) {
                if Option::<Transition>::deserialize(&*side).is_err() {
                    *side = Value::Null;
                }
            }
        }
    });
    for (tracks, is_sound) in [("pictures", false), ("sounds", true)] {
        for track in project
            .get_mut(tracks)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if is_sound {
                keep::<snapclutch_studio::Clip>(track.get_mut("clips"));
            } else {
                keep::<PictureClip>(track.get_mut("clips"));
            }
        }
    }
    keep::<PictureTrack>(project.get_mut("pictures"));
    keep::<SoundTrack>(project.get_mut("sounds"));
    keep::<Media>(project.get_mut("media"));
    keep::<snapclutch_core::Marker>(project.get_mut("markers"));
    keep::<snapclutch_dsp::EffectConfig>(project.get_mut("effects"));
    // Single values: whatever does not fit falls back to the default.
    type Check = fn(&Value) -> bool;
    let checks: [(&str, Check); 6] = [
        ("canvas", |value| Canvas::deserialize(value).is_ok()),
        ("tempo", |value| {
            Option::<snapclutch_studio::Tempo>::deserialize(value).is_ok()
        }),
        ("volume", Value::is_number),
        ("clip", |value| value.is_string() || value.is_null()),
        ("id", Value::is_string),
        ("name", Value::is_string),
    ];
    if let Some(fields) = project.as_object_mut() {
        for (name, is_fine) in checks {
            if fields.get(name).is_some_and(|value| !is_fine(value)) {
                fields.remove(name);
            }
        }
    }
}
