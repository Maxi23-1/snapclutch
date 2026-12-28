//! Places on the screen in real pixels, and what the pointer and the keys make of them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn moved(self, x: i32, y: i32) -> Self {
        Self::new(self.x + x, self.y + y)
    }

    /// The nearest pixel inside.
    pub fn within(self, area: Rect) -> Self {
        Self {
            x: self.x.clamp(area.left, (area.right - 1).max(area.left)),
            y: self.y.clamp(area.top, (area.bottom - 1).max(area.top)),
        }
    }
}

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn sized(at: Point, width: i32, height: i32) -> Self {
        Self::new(at.x, at.y, at.x + width, at.y + height)
    }

    /// Both corners belong to it, so a drag over one pixel is one pixel wide.
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x) + 1,
            bottom: a.y.max(b.y) + 1,
        }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    pub fn contains(&self, at: Point) -> bool {
        (self.left..self.right).contains(&at.x) && (self.top..self.bottom).contains(&at.y)
    }

    pub fn moved(&self, x: i32, y: i32) -> Self {
        Self::new(self.left + x, self.top + y, self.right + x, self.bottom + y)
    }

    pub fn grown(&self, by: i32) -> Self {
        Self::new(
            self.left - by,
            self.top - by,
            self.right + by,
            self.bottom + by,
        )
    }

    pub fn common(&self, other: &Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// The smallest one that holds both. An empty one adds nothing.
    pub fn joined(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn middle(&self) -> Point {
        Point::new(self.left + self.width() / 2, self.top + self.height() / 2)
    }

    /// As much of it as can be recorded: on one monitor, not smaller than encoders take, and with even sides.
    pub fn for_video(&self, monitor: &Self) -> Self {
        const LEAST: (i32, i32) = (160, 120);
        let area = self.common(monitor);
        let side = |length: i32, least: i32, most: i32| length.max(least).min(most) & !1;
        let (width, height) = (
            side(area.width(), LEAST.0, monitor.width()),
            side(area.height(), LEAST.1, monitor.height()),
        );
        Self::sized(Point::new(area.left, area.top), width, height).pushed_into(monitor)
    }

    /// Moved, not cut, until it lies inside of `area`.
    pub fn pushed_into(&self, area: &Self) -> Self {
        let shift =
            |from: i32, to: i32, least: i32, most: i32| (least - from).max(0) + (most - to).min(0);
        self.moved(
            shift(self.left, self.right, area.left, area.right),
            shift(self.top, self.bottom, area.top, area.bottom),
        )
    }
}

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

    #[test]
    fn what_is_recorded_is_even_large_enough_and_on_one_monitor() {
        let monitor = Rect::new(1920, 0, 4480, 1440);
        let of = |left, top, right, bottom| Rect::new(left, top, right, bottom).for_video(&monitor);
        assert_eq!(of(2000, 100, 2401, 401), Rect::new(2000, 100, 2400, 400));
        assert_eq!(
            of(4470, 1430, 4480, 1440),
            Rect::new(4320, 1320, 4480, 1440)
        );
        assert_eq!(of(1000, 0, 3000, 500), Rect::new(1920, 0, 3000, 500));
        assert_eq!(of(0, -500, 9000, 9000), monitor);
    }

    #[test]
    fn rectangles_join_cut_and_move() {
        let (a, b) = (Rect::new(0, 0, 10, 10), Rect::new(5, 5, 20, 8));
        assert_eq!(a.common(&b), Rect::new(5, 5, 10, 8));
        assert_eq!(a.joined(&b), Rect::new(0, 0, 20, 10));
        assert_eq!(Rect::default().joined(&b), b);
        assert!(a.common(&Rect::new(30, 0, 40, 9)).is_empty());
        let screen = Rect::new(0, 0, 100, 100);
        assert_eq!(
            Rect::new(95, -5, 105, 5).pushed_into(&screen),
            Rect::new(90, 0, 100, 10)
        );
    }
}
