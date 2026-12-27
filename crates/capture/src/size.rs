//! Sizes and places of pictures.

/// Size of the recording for a source. Never larger than the source, always even, and never beyond `limit`,
/// which is what the encoder can take.
pub fn output(width: u32, height: u32, wanted_height: u32, limit: (u32, u32)) -> (u32, u32) {
    let (width, height) = (width.max(1) as f64, height.max(1) as f64);
    let mut scale: f64 = 1.0;
    if wanted_height > 0 {
        scale = scale.min(wanted_height as f64 / height);
    }
    scale = scale
        .min(limit.0 as f64 / width)
        .min(limit.1 as f64 / height);
    let even = |size: f64| ((size / 2.0).round() as u32 * 2).max(2);
    (even(width * scale), even(height * scale))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn of(width: u32, height: u32) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        }
    }

    pub fn width(&self) -> u32 {
        (self.right - self.left).max(0) as u32
    }

    pub fn height(&self) -> u32 {
        (self.bottom - self.top).max(0) as u32
    }

    pub fn within(&self, width: u32, height: u32) -> Self {
        Self {
            left: self.left.clamp(0, width as i32),
            top: self.top.clamp(0, height as i32),
            right: self.right.clamp(0, width as i32),
            bottom: self.bottom.clamp(0, height as i32),
        }
    }
}

/// Where a picture goes in a recording whose size cannot change any more: as large as possible and centred.
pub fn fit(source: (u32, u32), into: (u32, u32)) -> Rect {
    let scale =
        (into.0 as f64 / source.0.max(1) as f64).min(into.1 as f64 / source.1.max(1) as f64);
    let size = |length: u32, room: u32| {
        let length = ((length as f64 * scale / 2.0).round() as i32 * 2).clamp(2, room as i32);
        // Colour has half the resolution, so an odd edge would bleed.
        let start = (room as i32 - length) / 4 * 2;
        // A line of black from rounding looks like a mistake.
        if room as i32 - length <= 2 {
            (0, room as i32)
        } else {
            (start, start + length)
        }
    };
    let (left, right) = size(source.0, into.0);
    let (top, bottom) = size(source.1, into.1);
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: (u32, u32) = (4096, 4096);

    #[test]
    fn follows_the_shape_and_never_enlarges() {
        assert_eq!(output(1920, 1080, 1080, LIMIT), (1920, 1080));
        assert_eq!(output(2560, 1440, 1080, LIMIT), (1920, 1080));
        assert_eq!(output(1280, 720, 1080, LIMIT), (1280, 720));
        assert_eq!(output(5120, 1440, 1080, LIMIT), (3840, 1080));
        assert_eq!(output(1279, 719, 0, LIMIT), (1280, 720));
        assert_eq!(output(1281, 721, 0, LIMIT).0 % 2, 0);
    }

    #[test]
    fn stays_within_the_encoder() {
        let (width, height) = output(5120, 1440, 0, LIMIT);
        assert_eq!((width, height), (4096, 1152));
    }

    #[test]
    fn another_shape_gets_black_bars() {
        assert_eq!(fit((1920, 1080), (1920, 1080)), Rect::of(1920, 1080));
        let tall = fit((1080, 1920), (1920, 1080));
        assert_eq!((tall.top, tall.bottom), (0, 1080));
        assert_eq!(tall.left, 1920 - tall.right);
        assert_eq!(tall.width(), 608);
        assert_eq!(fit((1366, 768), (1920, 1080)), Rect::of(1920, 1080));
    }
}
