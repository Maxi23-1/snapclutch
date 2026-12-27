//! Where a picture lies on the canvas. `PREVIEW.md` has the same rules in words.

use crate::{Fit, PictureClip};
use serde::Serialize;

/// A rectangle on the canvas, in shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Place {
    /// The middle.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Radians, clockwise.
    pub turn: f32,
}

impl Place {
    pub const WHOLE: Self = Self {
        x: 0.5,
        y: 0.5,
        width: 1.0,
        height: 1.0,
        turn: 0.0,
    };
}

/// How large the picture of a clip is before it is placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Natural {
    /// Pixels of a source, which `fit` then brings to the canvas.
    Pixels(f64, f64),
    /// Shares of the canvas, for text that the window drew. `fit` does not apply.
    Share(f64, f64),
}

/// A bar that would be thinner than this share of the canvas is left out, by stretching the picture a
/// little. Sources like 1366x768 are not exactly 16:9.
const THIN: f64 = 0.005;

impl PictureClip {
    /// `at` is in seconds after the start of the clip.
    pub fn place(&self, at: f64, natural: Natural, canvas: (u32, u32)) -> Place {
        let (width, height) = self.size(natural, (canvas.0 as f64, canvas.1 as f64));
        let scale = self.scale.at(at) as f64;
        Place {
            x: self.x.at(at),
            y: self.y.at(at),
            width: (width * scale) as f32,
            height: (height * scale) as f32,
            turn: self.rotation.at(at).to_radians(),
        }
    }

    fn size(&self, natural: Natural, canvas: (f64, f64)) -> (f64, f64) {
        let [left, top, right, bottom] = self.crop.map(f64::from);
        let (across, down) = (1.0 - left - right, 1.0 - top - bottom);
        let (width, height) = match natural {
            Natural::Share(width, height) => return (width * across, height * down),
            Natural::Pixels(width, height) => (width * across / canvas.0, height * down / canvas.1),
        };
        if width <= 0.0 || height <= 0.0 {
            return (1.0, 1.0);
        }
        let by = match self.fit {
            Fit::Stretch => return (1.0, 1.0),
            Fit::Contain => (1.0 / width).min(1.0 / height),
            Fit::Cover => (1.0 / width).max(1.0 / height),
        };
        let snap = |size: f64| if (size - 1.0).abs() < THIN { 1.0 } else { size };
        (snap(width * by), snap(height * by))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Animated;

    fn size(clip: &PictureClip, natural: Natural) -> (f32, f32) {
        let place = clip.place(0.0, natural, (1920, 1080));
        (place.width, place.height)
    }

    #[test]
    fn fits_bring_a_source_to_the_canvas() {
        let mut clip = PictureClip::default();
        let tall = Natural::Pixels(1080.0, 1920.0);
        let (width, height) = size(&clip, tall);
        assert!((width - 0.316_406).abs() < 1e-5 && height == 1.0);
        clip.fit = Fit::Cover;
        let (width, height) = size(&clip, tall);
        assert!(width == 1.0 && (height - 3.160_494).abs() < 1e-5);
        clip.fit = Fit::Stretch;
        assert_eq!(size(&clip, tall), (1.0, 1.0));
    }

    #[test]
    fn what_is_cut_away_changes_the_shape() {
        let clip = PictureClip {
            crop: [0.25, 0.0, 0.25, 0.0],
            ..Default::default()
        };
        assert_eq!(size(&clip, Natural::Pixels(1920.0, 1080.0)), (0.5, 1.0));
    }

    #[test]
    fn almost_the_same_shape_leaves_no_bars() {
        let clip = PictureClip::default();
        assert_eq!(size(&clip, Natural::Pixels(1366.0, 768.0)), (1.0, 1.0));
        let (width, _) = size(&clip, Natural::Pixels(1900.0, 1080.0));
        assert!(width < 0.99);
    }

    #[test]
    fn text_keeps_its_own_size() {
        let clip = PictureClip {
            scale: Animated::still(2.0),
            ..Default::default()
        };
        assert_eq!(size(&clip, Natural::Share(0.25, 0.1)), (0.5, 0.2));
    }
}
