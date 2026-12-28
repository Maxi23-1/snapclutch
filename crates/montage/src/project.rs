//! What the user arranges. Times are in seconds, places and sizes are shares of the canvas.

use serde::{Deserialize, Serialize};
use snapclutch_studio::{Tempo, Track as SoundTrack};
use std::collections::BTreeMap;

/// Raise it when a saved project needs to be converted, and convert it in `Project::read`.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub version: u32,
    pub id: String,
    pub name: String,
    /// The library clip that it was started from.
    pub clip: Option<String>,
    pub canvas: Canvas,
    /// From the bottom to the top.
    pub pictures: Vec<PictureTrack>,
    /// Exactly the tracks of the sound editor, so everything it can do works here. Their media is called
    /// `<media id>.<audio stream>`.
    pub sounds: Vec<SoundTrack>,
    pub media: Vec<Media>,
    /// Level of the whole mix, and effects on it.
    pub volume: f32,
    pub effects: Vec<snapclutch_dsp::EffectConfig>,
    pub markers: Vec<snapclutch_core::Marker>,
    /// What the window draws beats and bars by.
    pub tempo: Option<Tempo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    /// `#rrggbb`, or `blur` for a blurred copy of the lowest picture.
    pub background: String,
    /// How strong that blur is, 0 to 1.
    pub blur: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PictureTrack {
    pub id: String,
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub clips: Vec<PictureClip>,
}

/// Something that is seen for a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PictureClip {
    pub id: String,
    /// Clips with the same link, pictures or sounds, are moved, trimmed and split together.
    pub link: Option<String>,
    pub name: String,
    pub content: Content,
    pub start: f64,
    /// As seen, so after the change of speed.
    pub length: f64,
    /// Where it begins in the source, at the source's own speed.
    pub from: f64,
    pub speed: f64,
    pub reverse: bool,
    /// Shows one picture of the source, the one at `from`, all the time.
    pub freeze: bool,
    /// Parts that are cut away: left, top, right, bottom, as shares of the source.
    pub crop: [f32; 4],
    pub fit: Fit,
    /// The middle, as a share of the canvas from its top left corner.
    pub x: Animated,
    pub y: Animated,
    /// 1.0 is the size that `fit` gives.
    pub scale: Animated,
    /// Degrees, clockwise.
    pub rotation: Animated,
    /// 0 to 1.
    pub opacity: Animated,
    pub flip_x: bool,
    pub flip_y: bool,
    /// Rounded corners, 0 to 1.
    pub corners: f32,
    pub blend: Blend,
    pub effects: Vec<PictureEffect>,
    /// How it comes in and goes. If it overlaps its neighbour on the same track, `enter` mixes the two.
    pub enter: Option<Transition>,
    pub leave: Option<Transition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Content {
    /// A video or a picture.
    #[serde(rename_all = "camelCase")]
    Media { media: String },
    /// The window draws it, because it has the fonts, and leaves a picture for the export.
    Text(Text),
    /// `#rrggbb`
    Solid { color: String },
    /// The picture of everything below it. It is placed like any other, so its effects and its zoom apply
    /// to all of it.
    Adjust,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Text {
    pub text: String,
    pub font: String,
    pub weight: u32,
    pub italic: bool,
    /// Share of the canvas height.
    pub size: f32,
    pub color: String,
    /// `start`, `center` or `end`.
    pub align: String,
    pub outline: f32,
    pub outline_color: String,
    pub shadow: f32,
    /// Behind the letters. `None` is transparent.
    pub box_color: Option<String>,
    pub letter_spacing: f32,
    pub line_height: f32,
    /// Name of a ready-made animation, such as `typewriter`, `pop` or `wave`.
    pub animation: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// All of it is seen.
    #[default]
    Contain,
    /// The canvas is filled.
    Cover,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    Lighten,
    Darken,
    Difference,
}

/// A number that can change over time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animated {
    /// Used while there are no keys.
    pub value: f32,
    /// By time. Before the first and after the last one the value stays.
    pub keys: Vec<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Seconds after the start of the clip.
    pub at: f64,
    pub value: f32,
    /// How it goes on from here to the next key.
    #[serde(default)]
    pub ease: Ease,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ease {
    Hold,
    Linear,
    In,
    Out,
    #[default]
    InOut,
    /// Goes a little too far and comes back.
    Back,
    Bounce,
    /// Swings around the next value before it rests.
    Elastic,
}

/// Parameters that are not listed use the default of the catalog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureEffect {
    pub kind: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub params: BTreeMap<String, Animated>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: String,
    /// Seconds.
    pub length: f64,
    #[serde(default)]
    pub ease: Ease,
    /// What is not listed uses the default of the catalog.
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
}

/// A file that clips are cut from. It stays where it is; only downloads and drops from the clipboard are
/// kept in the project's folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Media {
    pub id: String,
    pub name: String,
    pub path: std::path::PathBuf,
    /// The library clip that it is the file of, so that it is found again after it moved.
    pub clip: Option<String>,
    /// `video`, `image` or `audio`.
    pub kind: String,
    pub duration: f64,
    /// 0 if it is not known, or if there is nothing to see.
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    /// One name for each audio stream.
    pub sounds: Vec<String>,
}

fn yes() -> bool {
    true
}

impl Animated {
    pub fn still(value: f32) -> Self {
        Self {
            value,
            keys: Vec::new(),
        }
    }
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: VERSION,
            id: String::new(),
            name: String::new(),
            clip: None,
            canvas: Canvas::default(),
            pictures: Vec::new(),
            sounds: Vec::new(),
            media: Vec::new(),
            volume: 1.0,
            effects: Vec::new(),
            markers: Vec::new(),
            tempo: None,
        }
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60.0,
            background: "#000000".into(),
            blur: 0.5,
        }
    }
}

impl Default for PictureClip {
    fn default() -> Self {
        Self {
            id: String::new(),
            link: None,
            name: String::new(),
            content: Content::Adjust,
            start: 0.0,
            length: 0.0,
            from: 0.0,
            speed: 1.0,
            reverse: false,
            freeze: false,
            crop: [0.0; 4],
            fit: Fit::Contain,
            x: Animated::still(0.5),
            y: Animated::still(0.5),
            scale: Animated::still(1.0),
            rotation: Animated::still(0.0),
            opacity: Animated::still(1.0),
            flip_x: false,
            flip_y: false,
            corners: 0.0,
            blend: Blend::Normal,
            effects: Vec::new(),
            enter: None,
            leave: None,
        }
    }
}

impl Default for Text {
    fn default() -> Self {
        Self {
            text: String::new(),
            font: "Inter Variable".into(),
            weight: 700,
            italic: false,
            size: 0.08,
            color: "#ffffff".into(),
            align: "center".into(),
            outline: 0.0,
            outline_color: "#000000".into(),
            shadow: 0.35,
            box_color: None,
            letter_spacing: 0.0,
            line_height: 1.15,
            animation: None,
        }
    }
}
