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

/// Smaller pictures get a border, because encoders refuse them. No size is written down that all of them take,
/// so the next one is tried when one fails.
pub const SMALLEST: [u32; 3] = [160, 256, 512];

/// The same size with the smallest border that makes both sides this long.
pub fn framed((width, height): (u32, u32), smallest: u32) -> (u32, u32) {
    (width.max(smallest), height.max(smallest))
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

    /// A part of a monitor. Its sides are made even by a pixel more or less, because scaling by one pixel would
    /// blur everything. `None` if nothing of it is on the monitor.
    pub fn part(x: i32, y: i32, width: u32, height: u32, monitor: (u32, u32)) -> Option<Self> {
        let side = |start: i32, length: u32, room: u32| {
            let room = room as i64;
            let end = (start as i64 + length as i64).clamp(0, room);
            let start = (start as i64).clamp(0, room);
            let (start, end) = match (end - start) % 2 {
                0 => (start, end),
                _ if end < room => (start, end + 1),
                _ if start > 0 => (start - 1, end),
                _ => (start, end - 1),
            };
            (end > start).then_some((start as i32, end as i32))
        };
        let (left, right) = side(x, width, monitor.0)?;
        let (top, bottom) = side(y, height, monitor.1)?;
        Some(Self {
            left,
            top,
            right,
            bottom,
        })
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

/// Where a picture goes in a recording whose size cannot change any more: centred, and as large as possible or
/// at most as large as it is.
pub fn fit(source: (u32, u32), into: (u32, u32), enlarge: bool) -> Rect {
    let scale =
        (into.0 as f64 / source.0.max(1) as f64).min(into.1 as f64 / source.1.max(1) as f64);
    let scale = if enlarge { scale } else { scale.min(1.0) };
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
        assert_eq!(fit((1920, 1080), (1920, 1080), true), Rect::of(1920, 1080));
        let tall = fit((1080, 1920), (1920, 1080), true);
        assert_eq!((tall.top, tall.bottom), (0, 1080));
        assert_eq!(tall.left, 1920 - tall.right);
        assert_eq!(tall.width(), 608);
        assert_eq!(fit((1366, 768), (1920, 1080), true), Rect::of(1920, 1080));
    }

    #[test]
    fn a_small_part_gets_a_border_and_stays_sharp() {
        let size = framed((64, 200), SMALLEST[0]);
        assert_eq!(size, (160, 200));
        let place = fit((64, 200), size, false);
        assert_eq!((place.left, place.right), (48, 112));
        assert_eq!((place.top, place.bottom), (0, 200));
        // Smaller than the source is still possible.
        let wide = fit((2560, 1440), (1920, 1080), false);
        assert_eq!(wide, Rect::of(1920, 1080));
    }

    #[test]
    fn a_part_is_even_and_on_the_monitor() {
        let part = |x, y, width, height| {
            Rect::part(x, y, width, height, (1920, 1080))
                .map(|part| (part.left, part.top, part.width(), part.height()))
        };
        assert_eq!(part(100, 50, 640, 360), Some((100, 50, 640, 360)));
        assert_eq!(part(101, 51, 641, 361), Some((101, 51, 642, 362)));
        assert_eq!(part(1819, 979, 101, 101), Some((1818, 978, 102, 102)));
        assert_eq!(part(-20, -20, 100, 100), Some((0, 0, 80, 80)));
        assert_eq!(part(0, 0, 5000, 5000), Some((0, 0, 1920, 1080)));
        assert_eq!(part(1920, 0, 100, 100), None);
        assert_eq!(part(10, 10, 0, 100), None);
        assert_eq!(part(i32::MAX, 0, u32::MAX, 100), None);
    }
}
