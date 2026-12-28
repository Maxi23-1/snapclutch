//! What the pointer and the keys make of a region.

use crate::area::{Point, Rect};

/// A drag starts after this many pixels. Before that it is a click.
const SLACK: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    /// Nothing is pressed.
    None,
    /// The button is down and has hardly moved.
    Pressed {
        from: Point,
    },
    Dragging {
        from: Point,
    },
}

/// What letting go of the button means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Release {
    Nothing,
    Click,
    Region(Rect),
}

/// The pointer and the region that it draws. All places are pixels of the whole desktop.
#[derive(Clone, Debug)]
pub struct Drag {
    /// Where the pointer can go.
    bounds: Rect,
    pub pointer: Point,
    hold: Hold,
    /// The region moves with the pointer instead of growing.
    moves: bool,
}

impl Drag {
    pub fn new(bounds: Rect, pointer: Point) -> Self {
        Self {
            bounds,
            pointer: pointer.within(bounds),
            hold: Hold::None,
            moves: false,
        }
    }

    pub fn region(&self) -> Option<Rect> {
        match self.hold {
            Hold::Dragging { from } => Some(Rect::between(from, self.pointer)),
            _ => None,
        }
    }

    /// Where the pointer can go from now on.
    #[cfg(windows)]
    pub fn keep_within(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn press(&mut self, at: Point) {
        self.pointer = at.within(self.bounds);
        self.hold = Hold::Pressed { from: self.pointer };
    }

    pub fn move_to(&mut self, to: Point) {
        let to = to.within(self.bounds);
        match self.hold {
            Hold::Pressed { from } => {
                if (to.x - from.x).abs().max((to.y - from.y).abs()) >= SLACK {
                    self.hold = Hold::Dragging { from };
                }
            }
            Hold::Dragging { from } if self.moves => {
                let (x, y) = (to.x - self.pointer.x, to.y - self.pointer.y);
                let moved = from.moved(x, y);
                // At the edge it stops as a whole and keeps its size.
                if moved.within(self.bounds) != moved {
                    let kept = Rect::between(moved, to).pushed_into(&self.bounds);
                    let before = Rect::between(from, self.pointer);
                    let (x, y) = (kept.left - before.left, kept.top - before.top);
                    self.hold = Hold::Dragging {
                        from: from.moved(x, y),
                    };
                    self.pointer = self.pointer.moved(x, y);
                    return;
                }
                self.hold = Hold::Dragging { from: moved };
            }
            _ => {}
        }
        self.pointer = to;
    }

    /// Held, Space moves the region.
    pub fn set_moves(&mut self, on: bool) {
        self.moves = on;
    }

    pub fn release(&mut self) -> Release {
        let region = self.region();
        match (std::mem::replace(&mut self.hold, Hold::None), region) {
            (Hold::None, _) => Release::Nothing,
            (_, Some(region)) => Release::Region(region),
            _ => Release::Click,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Rect = Rect {
        left: -1920,
        top: -200,
        right: 2560,
        bottom: 1440,
    };

    fn at(x: i32, y: i32) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_drag_holds_both_corners_in_any_direction() {
        let mut drag = Drag::new(DESKTOP, at(0, 0));
        drag.press(at(100, 80));
        drag.move_to(at(-50, 20));
        let region = Rect::new(-50, 20, 101, 81);
        assert_eq!(drag.region(), Some(region));
        assert_eq!(drag.release(), Release::Region(region));
        assert_eq!((drag.region(), drag.release()), (None, Release::Nothing));
    }

    #[test]
    fn a_shaky_click_is_still_a_click() {
        let mut drag = Drag::new(DESKTOP, at(0, 0));
        drag.press(at(10, 10));
        drag.move_to(at(12, 9));
        assert_eq!(drag.region(), None);
        assert_eq!(drag.release(), Release::Click);
        // Once it is a drag, coming back does not undo that.
        drag.press(at(10, 10));
        drag.move_to(at(30, 10));
        drag.move_to(at(11, 10));
        assert_eq!(drag.region().unwrap().width(), 2);
    }

    #[test]
    fn space_moves_the_region_and_edges_keep_its_size() {
        let mut drag = Drag::new(DESKTOP, at(0, 0));
        drag.press(at(100, 100));
        drag.move_to(at(199, 149));
        drag.set_moves(true);
        drag.move_to(at(209, 139));
        assert_eq!(drag.region(), Some(Rect::new(110, 90, 210, 140)));
        drag.move_to(at(-5000, 139));
        let region = drag.region().unwrap();
        assert_eq!(
            (region.left, region.width(), region.height()),
            (-1920, 100, 50)
        );
        drag.set_moves(false);
        drag.move_to(at(-1900, 300));
        assert_eq!(drag.region().unwrap().left, -1920);
    }

    #[test]
    fn the_pointer_stays_on_the_desktop() {
        let mut drag = Drag::new(DESKTOP, at(9999, 0));
        assert_eq!(drag.pointer, at(2559, 0));
        drag.press(at(0, 0));
        drag.move_to(at(9999, 9999));
        assert_eq!(drag.region(), Some(Rect::new(0, 0, 2560, 1440)));
    }
}
