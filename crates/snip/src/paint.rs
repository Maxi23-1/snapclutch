//! Simple shapes with smooth edges, straight into memory. The few that are needed do not pay for a drawing library.

use crate::area::{Point, Rect};

/// Red, green, blue.
pub type Color = [u8; 3];

/// Behind everything that lies over a picture, and what is written on it.
#[cfg(windows)]
pub const CARD: Color = [18, 19, 22];
#[cfg(windows)]
pub const TEXT: Color = [242, 242, 242];
#[cfg(windows)]
pub const QUIET: Color = [165, 168, 175];

/// Pixels as in [`crate::Picture`]. Places outside are left out.
pub struct Canvas<'a> {
    pub pixels: &'a mut [[u8; 4]],
    pub width: i32,
}

/// How much of a pixel at this distance from an edge is covered.
pub fn covered(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// How far the middle of a pixel is outside of a rectangle with round corners. Less than zero inside.
pub fn distance(at: Point, area: Rect, radius: f32) -> f32 {
    let beyond = |at: i32, from: i32, to: i32| {
        let half = (to - from) as f32 / 2.0;
        (at as f32 + 0.5 - from as f32 - half).abs() - half + radius
    };
    let (x, y) = (
        beyond(at.x, area.left, area.right),
        beyond(at.y, area.top, area.bottom),
    );
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius
}

impl Canvas<'_> {
    pub fn area(&self) -> Rect {
        Rect::new(
            0,
            0,
            self.width,
            self.pixels.len() as i32 / self.width.max(1),
        )
    }

    /// A part of one line.
    fn line(&mut self, y: i32, left: i32, right: i32) -> &mut [[u8; 4]] {
        let start = (y * self.width) as usize;
        &mut self.pixels[start + left as usize..start + right as usize]
    }

    pub fn fill(&mut self, area: Rect, color: Color) {
        let area = area.common(&self.area());
        if area.is_empty() {
            return;
        }
        let [red, green, blue] = color;
        for y in area.top..area.bottom {
            self.line(y, area.left, area.right)
                .fill([blue, green, red, 255]);
        }
    }

    /// Lines around `area`, on its outside.
    pub fn frame(&mut self, area: Rect, thickness: i32, color: Color) {
        let outer = area.grown(thickness);
        self.fill(
            Rect {
                bottom: area.top,
                ..outer
            },
            color,
        );
        self.fill(
            Rect {
                top: area.bottom,
                ..outer
            },
            color,
        );
        self.fill(
            Rect {
                left: outer.left,
                right: area.left,
                ..area
            },
            color,
        );
        self.fill(
            Rect {
                left: area.right,
                right: outer.right,
                ..area
            },
            color,
        );
    }

    pub fn round(&mut self, area: Rect, radius: f32, color: Color, opacity: f32) {
        let inside = area.common(&self.area());
        if inside.is_empty() {
            return;
        }
        for y in inside.top..inside.bottom {
            for (x, pixel) in (inside.left..).zip(self.line(y, inside.left, inside.right)) {
                mix(
                    pixel,
                    color,
                    covered(distance(Point::new(x, y), area, radius)) * opacity,
                );
            }
        }
    }
}

/// Puts a color over a pixel. The pixel is as opaque as before or more, and its color counts as it stands.
pub fn mix(pixel: &mut [u8; 4], [red, green, blue]: Color, opacity: f32) {
    let share = (opacity * 256.0) as i32;
    for (part, color) in pixel.iter_mut().zip([blue, green, red, 255]) {
        *part = (i32::from(*part) + (((i32::from(color) - i32::from(*part)) * share) >> 8)) as u8;
    }
}

/// Half as bright, for everything that is not chosen.
pub fn dim(from: &[[u8; 4]], to: &mut [[u8; 4]]) {
    for (from, to) in from.iter().zip(to) {
        *to = (u32::from_ne_bytes(*from) >> 1 & 0x7F7F_7F7F).to_ne_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(paint: impl FnOnce(&mut Canvas)) -> Vec<[u8; 4]> {
        let mut pixels = vec![[0; 4]; 20 * 10];
        paint(&mut Canvas {
            pixels: &mut pixels,
            width: 20,
        });
        pixels
    }

    #[test]
    fn frames_go_around_and_never_outside() {
        let pixels = draw(|canvas| canvas.frame(Rect::new(0, 2, 5, 6), 2, [1, 2, 3]));
        let at = |x: usize, y: usize| pixels[y * 20 + x];
        assert_eq!(at(0, 1), [3, 2, 1, 255]);
        assert_eq!(at(6, 4), [3, 2, 1, 255]);
        assert_eq!((at(0, 2), at(4, 5), at(7, 4)), ([0; 4], [0; 4], [0; 4]));
        assert!(
            draw(|canvas| canvas.fill(Rect::new(30, 30, 40, 40), [9; 3]))
                .iter()
                .all(|p| *p == [0; 4])
        );
    }

    #[test]
    fn round_corners_are_clear_and_the_middle_is_full() {
        let pixels = draw(|canvas| canvas.round(Rect::new(0, 0, 20, 10), 5.0, [255; 3], 1.0));
        assert_eq!(pixels[0], [0; 4]);
        assert!(pixels[5 * 20 + 10][0] > 250);
        assert!(pixels[10][0] > 250);
        assert!((1..250).contains(&pixels[20 + 1][0]), "{:?}", pixels[21]);
    }

    #[test]
    fn dimming_halves_every_color() {
        let mut dimmed = [[0; 4]; 2];
        dim(&[[255, 101, 0, 7], [2, 4, 6, 8]], &mut dimmed);
        assert_eq!(dimmed, [[127, 50, 0, 3], [1, 2, 3, 4]]);
    }
}
