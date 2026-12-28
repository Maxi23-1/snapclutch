//! The frozen screen with everything on it. One window over all monitors, drawn by hand: only what changed is drawn
//! again, so it follows the pointer on any computer.

use super::{
    keys::{is_down, Keys, WM_KEY},
    screen::{freeze, id_of, nearest, Bitmap, Monitor, Screen},
    text::Font,
    window::Window,
    windows_below,
};
use crate::{
    area::{Point, Rect},
    drag::{Drag, Release},
    paint::{dim, Canvas, Color, CARD, QUIET, TEXT},
    picture::Picture,
    Look, Mode, Outcome, Part, Snip,
};
use std::{
    io,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{Dwm::DwmFlush, Gdi::ValidateRect},
        System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST},
        UI::{
            Input::{
                GetRawInputData,
                KeyboardAndMouse::{
                    GetDoubleClickTime, ReleaseCapture, SetCapture, VK_DOWN, VK_ESCAPE, VK_LEFT,
                    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
                },
                RegisterRawInputDevices, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE,
                RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
            },
            WindowsAndMessaging::*,
        },
    },
};

/// The second click of a double click has to come within this time. A window is taken only after it.
const LONGEST_WAIT_MS: u32 = 260;
const TIMER: usize = 1;
const KEY_C: u16 = b'C' as u16;
/// Icons of the modes.
const PHOTO: &str = "\u{E722}";
const VIDEO: &str = "\u{E714}";

static IS_OPEN: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        WINDOW.store(0, SeqCst);
        IS_OPEN.store(false, SeqCst);
    }
}

pub fn cancel() {
    let window = WINDOW.load(SeqCst) as HWND;
    if !window.is_null() {
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    }
}

pub fn snip(look: &Look, mode: Mode, opened: &dyn Fn(Duration)) -> io::Result<Outcome> {
    let asked = Instant::now();
    if IS_OPEN.swap(true, SeqCst) {
        return Ok(Outcome::Busy);
    }
    let _open = Open;
    // A game may keep all processors busy.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    if super::is_exclusive() {
        return Ok(Outcome::Exclusive);
    }
    super::card::close_current();
    let mut overlay = Overlay::open(look, mode)?;
    opened(asked.elapsed());
    let chosen = overlay.run();
    // It goes before the picture is cut out, so that nobody waits for that.
    overlay.window.take();
    let Some(area) = chosen else {
        return Ok(Outcome::Left);
    };
    let frozen = &overlay.screen;
    let cut = |area: Rect| {
        let part = area.moved(-frozen.area.left, -frozen.area.top);
        let pixels = frozen.bitmap.pixels().as_flattened();
        Picture::cut(pixels, frozen.bitmap.width as usize, part)
    };
    if overlay.mode == Mode::Photo {
        let picture = cut(area);
        return Ok(Outcome::Taken(Snip { picture, area }));
    }
    let monitor = nearest(&frozen.monitors, area.middle()).ok_or(io::ErrorKind::NotFound)?;
    let area = area.for_video(&monitor.area);
    Ok(Outcome::Video(Part {
        picture: cut(area),
        area,
        monitor: id_of(&monitor.name),
        monitor_area: monitor.area,
    }))
}

/// Where the pointer comes from.
#[derive(Clone, Copy, PartialEq)]
enum Hand {
    /// The pointer of the system.
    System,
    /// A game hides the pointer or keeps it in one place. It is followed by what the mouse says, so that the game
    /// neither has to lose the focus nor gets its pointer moved.
    Mouse,
}

struct Overlay<'a> {
    look: &'a Look,
    mode: Mode,
    /// The switch between the modes, on the bitmap: photo and video. Empty while a region is drawn.
    switch: [Rect; 2],
    screen: Screen,
    /// What is on the screen: the dimmed picture with everything drawn over it.
    shown: Bitmap,
    /// `None` when it is over.
    window: Option<Window>,
    windows: Vec<Rect>,
    drag: Drag,
    hand: Hand,
    shift: bool,
    /// A window that was clicked, while it is not clear whether another click follows.
    clicked: Option<Rect>,
    /// Said once, and gone with the first drag.
    hint: bool,
    color_copied: bool,
    /// Places that are not only dimmed, on the bitmap.
    drawn: Vec<Rect>,
    font: (f32, Font),
}

/// What happens after an event.
enum Next {
    GoOn,
    Leave,
    Take(Rect),
}

impl<'a> Overlay<'a> {
    fn new(screen: Screen, shown: Bitmap, look: &'a Look, mode: Mode, pointer: Point) -> Self {
        let scale = nearest(&screen.monitors, pointer).map_or(1.0, |monitor| monitor.scale);
        Self {
            look,
            mode,
            switch: [Rect::default(); 2],
            drag: Drag::new(screen.area, pointer),
            screen,
            shown,
            window: None,
            windows: Vec::new(),
            hand: Hand::System,
            shift: is_down(VK_SHIFT),
            clicked: None,
            hint: true,
            color_copied: false,
            drawn: Vec::new(),
            font: (scale, Font::words(14.0 * scale)),
        }
    }

    fn open(look: &'a Look, mode: Mode) -> io::Result<Self> {
        let prepare = |area: Rect| {
            let windows = windows_below::all();
            let window = Window::new(w!("SnapclutchSnip"), area, 0, IDC_CROSS, look.hidden)?;
            let shown = Bitmap::new(area.width(), area.height())?;
            // The first letters take the longest, because Windows has to find the fonts.
            Font::words(14.0).measure(&shown, &look.words.hint);
            Font::icons(14.0).measure(&shown, PHOTO);
            Ok((windows, window, shown))
        };
        let (screen, (windows, window, mut shown)) = freeze(None, prepare)?;
        dim(screen.bitmap.pixels(), shown.pixels_mut());
        let (pointer, hand) = pointer(screen.area);
        let mut overlay = Self::new(screen, shown, look, mode, pointer);
        overlay.hand = hand;
        overlay.windows = windows;
        overlay.draw();
        window.cloak(true);
        unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
        window.put(
            &overlay.shown,
            Rect::new(0, 0, overlay.shown.width, overlay.shown.height),
        );
        unsafe { ValidateRect(window.0, null()) };
        window.cloak(false);
        // Until the next picture of the monitor, which is the one that the user sees.
        unsafe { DwmFlush() };
        WINDOW.store(window.0 as isize, SeqCst);
        overlay.window = Some(window);
        Ok(overlay)
    }

    fn run(&mut self) -> Option<Rect> {
        let window = self.window.as_ref()?.0;
        // Without it there is still the mouse.
        let _keys = Keys::listen().inspect_err(|error| eprintln!("snip: no keys: {error}"));
        let _mouse = (self.hand == Hand::Mouse).then(|| RawMouse::listen(window));
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
            let next = match message.message {
                WM_CLOSE => Next::Leave,
                WM_KEY => self.key(message.wParam as u16, message.lParam != 0),
                WM_TIMER if message.wParam == TIMER => {
                    unsafe { KillTimer(window, TIMER) };
                    self.clicked.take().map_or(Next::GoOn, Next::Take)
                }
                WM_INPUT => self.raw(message.lParam as HRAWINPUT),
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
                    if self.hand == Hand::Mouse =>
                {
                    Next::GoOn
                }
                WM_MOUSEMOVE => self.mouse_moved(self.place_of(message.lParam)),
                WM_LBUTTONDOWN => {
                    unsafe { SetCapture(window) };
                    self.pressed(self.place_of(message.lParam))
                }
                WM_LBUTTONUP => {
                    unsafe { ReleaseCapture() };
                    self.drag.move_to(self.place_of(message.lParam));
                    self.released()
                }
                WM_RBUTTONUP => Next::Leave,
                WM_PAINT => {
                    if let Some(window) = &self.window {
                        window.put(
                            &self.shown,
                            Rect::new(0, 0, self.shown.width, self.shown.height),
                        );
                    }
                    unsafe { ValidateRect(window, null()) };
                    Next::GoOn
                }
                _ => {
                    unsafe { DispatchMessageW(&message) };
                    Next::GoOn
                }
            };
            match next {
                Next::GoOn => {}
                Next::Leave => return None,
                Next::Take(area) => return Some(area),
            }
        }
        None
    }

    /// Of a mouse message, on the desktop.
    fn place_of(&self, about: LPARAM) -> Point {
        let (x, y) = (about as i16, (about >> 16) as i16);
        Point::new(x.into(), y.into()).moved(self.screen.area.left, self.screen.area.top)
    }

    fn monitor(&self) -> Option<&Monitor> {
        nearest(&self.screen.monitors, self.drag.pointer)
    }

    /// What a click takes: the window below the pointer, or the monitor if there is only the desktop.
    fn below(&self) -> Option<Rect> {
        let pointer = self.drag.pointer;
        let window = self.windows.iter().find(|window| window.contains(pointer));
        let window = window.map(|window| window.common(&self.screen.area));
        window.or_else(|| Some(self.monitor()?.area))
    }

    fn mouse_moved(&mut self, to: Point) -> Next {
        if to != self.drag.pointer {
            self.drag.move_to(to);
            self.color_copied = false;
            self.hint &= self.drag.region().is_none();
            self.refresh();
        }
        Next::GoOn
    }

    /// The mode whose button is below the pointer.
    fn button_below(&self) -> Option<Mode> {
        let at = self
            .drag
            .pointer
            .moved(-self.screen.area.left, -self.screen.area.top);
        let button = self.switch.iter().position(|button| button.contains(at))?;
        Some([Mode::Photo, Mode::Video][button])
    }

    fn pressed(&mut self, at: Point) -> Next {
        self.drag.move_to(at);
        if let Some(mode) = self.button_below() {
            self.mode = mode;
            self.clicked = None;
            self.refresh();
            return Next::GoOn;
        }
        if self.clicked.take().is_some() {
            // The second click of two. All of the monitor.
            return self
                .monitor()
                .map_or(Next::GoOn, |monitor| Next::Take(monitor.area));
        }
        if self.mode == Mode::Video {
            // A recording shows one monitor.
            if let Some(monitor) = self.monitor().copied() {
                self.drag.keep_within(monitor.area);
            }
        }
        self.drag.press(at);
        Next::GoOn
    }

    fn released(&mut self) -> Next {
        let release = self.drag.release();
        self.drag.keep_within(self.screen.area);
        match release {
            Release::Nothing => Next::GoOn,
            Release::Region(area) => Next::Take(area),
            Release::Click => {
                self.clicked = self.below();
                self.refresh();
                if let Some(window) = &self.window {
                    let wait = unsafe { GetDoubleClickTime() }.min(LONGEST_WAIT_MS);
                    unsafe { SetTimer(window.0, TIMER, wait, None) };
                }
                Next::GoOn
            }
        }
    }

    fn key(&mut self, key: u16, down: bool) -> Next {
        match key {
            VK_SHIFT => self.shift = down,
            VK_SPACE => self.drag.set_moves(down),
            VK_ESCAPE if down => return Next::Leave,
            VK_RETURN if down => {
                return self
                    .monitor()
                    .map_or(Next::GoOn, |monitor| Next::Take(monitor.area))
            }
            KEY_C if down => self.copy_color(),
            VK_TAB if down => {
                self.mode = match self.mode {
                    Mode::Photo => Mode::Video,
                    Mode::Video => Mode::Photo,
                };
                self.refresh();
            }
            VK_LEFT if down => self.step(-1, 0),
            VK_RIGHT if down => self.step(1, 0),
            VK_UP if down => self.step(0, -1),
            VK_DOWN if down => self.step(0, 1),
            _ => {}
        }
        Next::GoOn
    }

    fn step(&mut self, x: i32, y: i32) {
        let by = if self.shift { 10 } else { 1 };
        let to = self
            .drag
            .pointer
            .moved(x * by, y * by)
            .within(self.screen.area);
        self.mouse_moved(to);
        if self.hand == Hand::System {
            unsafe { SetCursorPos(self.drag.pointer.x, self.drag.pointer.y) };
        }
    }

    fn raw(&mut self, input: HRAWINPUT) -> Next {
        let Some((x, y, buttons)) = RawMouse::read(input) else {
            return Next::GoOn;
        };
        let pressed = |button: u32| buttons & button != 0;
        if (x, y) != (0, 0) {
            self.mouse_moved(self.drag.pointer.moved(x, y).within(self.screen.area));
        }
        if pressed(RI_MOUSE_LEFT_BUTTON_DOWN) {
            return self.pressed(self.drag.pointer);
        }
        if pressed(RI_MOUSE_LEFT_BUTTON_UP) {
            return self.released();
        }
        if pressed(RI_MOUSE_RIGHT_BUTTON_UP) {
            return Next::Leave;
        }
        Next::GoOn
    }

    /// Of the pixel below the pointer. Red, green, blue.
    fn color(&self) -> Color {
        let at = self
            .drag
            .pointer
            .moved(-self.screen.area.left, -self.screen.area.top);
        let [blue, green, red, _] =
            self.screen.bitmap.pixels()[(at.y * self.screen.bitmap.width + at.x) as usize];
        [red, green, blue]
    }

    fn copy_color(&mut self) {
        let [red, green, blue] = self.color();
        match super::clipboard::copy_text(&format!("#{red:02X}{green:02X}{blue:02X}")) {
            Ok(()) => self.color_copied = true,
            Err(error) => eprintln!("snip: the color was not copied: {error}"),
        }
        self.refresh();
    }

    /// Draws everything again that changed, and shows it.
    fn refresh(&mut self) {
        let before = std::mem::take(&mut self.drawn);
        let width = self.shown.width as usize;
        let whole = Rect::new(0, 0, self.shown.width, self.shown.height);
        let (from, to) = (self.screen.bitmap.pixels(), self.shown.pixels_mut());
        for area in &before {
            for y in area.top..area.bottom {
                let line = y as usize * width;
                let part = line + area.left as usize..line + area.right as usize;
                dim(&from[part.clone()], &mut to[part]);
            }
        }
        self.draw();
        if let Some(window) = &self.window {
            for area in before.iter().chain(&self.drawn) {
                window.put(&self.shown, area.common(&whole));
            }
        }
    }

    /// Takes note of a place that has to be cleaned up later.
    fn note(&mut self, area: Rect) {
        let area = area.common(&Rect::new(0, 0, self.shown.width, self.shown.height));
        if !area.is_empty() {
            self.drawn.push(area);
        }
    }

    fn canvas(&mut self) -> Canvas<'_> {
        let width = self.shown.width;
        Canvas {
            pixels: self.shown.pixels_mut(),
            width,
        }
    }

    /// Everything that is not only dimmed.
    fn draw(&mut self) {
        let Some(monitor) = self.monitor().copied() else {
            return;
        };
        if monitor.scale != self.font.0 {
            self.font = (monitor.scale, Font::words(14.0 * monitor.scale));
        }
        let (scale, origin) = (monitor.scale, self.screen.area);
        let on_bitmap = |area: Rect| area.moved(-origin.left, -origin.top);
        let edge = on_bitmap(monitor.area);

        let region = self.drag.region();
        let chosen = region.or(self.clicked);
        self.switch = if chosen.is_some() {
            [Rect::default(); 2]
        } else {
            self.place_switch(edge, scale)
        };
        let is_on_switch = self.button_below().is_some();
        if is_on_switch {
            // A click changes the mode and takes nothing.
        } else if let Some(bright) = chosen.or_else(|| self.below()).map(on_bitmap) {
            let thickness = if chosen.is_some() { 2.0 } else { 1.5 } * scale;
            self.brighten(bright, thickness.round().max(1.0) as i32);
        }
        if let Some(region) = region {
            let text = format!("{} × {}", region.width(), region.height());
            self.label(&text, on_bitmap(region), edge, scale);
        }
        let pointer = self.drag.pointer.moved(-origin.left, -origin.top);
        if chosen.is_none() {
            self.draw_switch(scale);
            if self.hint && !self.look.words.hint.is_empty() {
                self.hint(edge, scale);
            }
        }
        if self.look.magnifier && self.clicked.is_none() && !is_on_switch {
            self.magnify(pointer, edge, scale);
        }
        if self.hand == Hand::Mouse {
            self.cross(pointer, scale);
        }
    }

    fn brighten(&mut self, area: Rect, thickness: i32) {
        self.note(area.grown(thickness));
        let width = self.shown.width as usize;
        let inside = area.common(&Rect::new(0, 0, self.shown.width, self.shown.height));
        let (from, to) = (self.screen.bitmap.pixels(), self.shown.pixels_mut());
        for y in inside.top..inside.bottom {
            let line = y as usize * width;
            let part = line + inside.left as usize..line + inside.right as usize;
            to[part.clone()].copy_from_slice(&from[part]);
        }
        let accent = self.look.accent;
        let whole = self.canvas().area();
        // At the edge of the desktop the frame would be outside, so it goes inside there.
        let framed = area.common(&whole.grown(-thickness));
        self.canvas().frame(framed, thickness, accent);
    }

    fn card(&mut self, area: Rect, radius: f32) {
        self.note(area);
        self.canvas().round(area, radius, CARD, 0.94);
    }

    /// The size of the region, above its corner or inside if there is no room.
    fn label(&mut self, text: &str, region: Rect, edge: Rect, scale: f32) {
        let (width, height) = self.font.1.measure(&self.shown, text);
        let pad = (8.0 * scale) as i32;
        let (width, height) = (width + pad * 2, height + pad);
        let above = Point::new(region.left, region.top - height - pad);
        let area = Rect::sized(above, width, height).pushed_into(&edge);
        self.card(area, 6.0 * scale);
        self.font.1.draw(&self.shown, text, area, TEXT, true);
    }

    fn mode_names(&self) -> [&'a str; 2] {
        let words = &self.look.words;
        [&words.photo, &words.video]
    }

    /// Two buttons in the middle of the upper edge, as wide as the longer word needs.
    fn place_switch(&self, edge: Rect, scale: f32) -> [Rect; 2] {
        let sizes = self
            .mode_names()
            .map(|name| self.font.1.measure(&self.shown, name));
        let (icon, pad) = ((22.0 * scale) as i32, (14.0 * scale) as i32);
        let width = sizes[0].0.max(sizes[1].0) + icon + pad * 2;
        let height = sizes[0].1 + (12.0 * scale) as i32;
        let start = Point::new(
            edge.left + edge.width() / 2 - width,
            edge.top + (22.0 * scale) as i32,
        );
        [0, 1].map(|at| Rect::sized(start.moved(width * at, 0), width, height))
    }

    fn draw_switch(&mut self, scale: f32) {
        let buttons = self.switch;
        let (inset, icon) = ((4.0 * scale) as i32, (22.0 * scale) as i32);
        let whole = buttons[0].joined(&buttons[1]).grown(inset);
        self.card(whole, whole.height() as f32 / 2.0);
        let icons = Font::icons(15.0 * scale);
        let accent = self.look.accent;
        for (at, (button, name)) in buttons.into_iter().zip(self.mode_names()).enumerate() {
            let is_on = (at == 1) == (self.mode == Mode::Video);
            if is_on {
                self.canvas()
                    .round(button, button.height() as f32 / 2.0, accent, 1.0);
            }
            let color = if is_on { CARD } else { TEXT };
            let (width, _) = self.font.1.measure(&self.shown, name);
            let left = button.left + (button.width() - width - icon) / 2;
            let picture = [PHOTO, VIDEO][at];
            icons.draw(&self.shown, picture, Rect { left, ..button }, color, false);
            let left = left + icon;
            self.font
                .1
                .draw(&self.shown, name, Rect { left, ..button }, color, false);
        }
    }

    fn hint(&mut self, edge: Rect, scale: f32) {
        let look = self.look;
        let (width, height) = self.font.1.measure(&self.shown, &look.words.hint);
        let pad = (12.0 * scale) as i32;
        let (width, height) = (width + pad * 3, height + pad * 2);
        let at = Point::new(
            edge.left + (edge.width() - width) / 2,
            self.switch[0].bottom + pad,
        );
        let area = Rect::sized(at, width, height);
        self.card(area, height as f32 / 2.0);
        self.font
            .1
            .draw(&self.shown, &look.words.hint, area, TEXT, true);
    }

    fn magnify(&mut self, pointer: Point, edge: Rect, scale: f32) {
        const CELLS: i32 = 13;
        let look = self.look;
        let cell = (9.0 * scale).round() as i32;
        let (pad, gap) = ((8.0 * scale) as i32, (24.0 * scale) as i32);
        let (_, line) = self.font.1.measure(&self.shown, "0");
        let side = CELLS * cell;
        let (width, height) = (side + pad * 2, side + pad * 3 + line * 2);
        // Next to the pointer, on the side where there is room.
        let beside = |at: i32, size: i32, end: i32| {
            if at + gap + size <= end {
                at + gap
            } else {
                at - gap - size
            }
        };
        let at = Point::new(
            beside(pointer.x, width, edge.right),
            beside(pointer.y, height, edge.bottom),
        );
        let area = Rect::sized(at, width, height).pushed_into(&edge);
        self.card(area, 10.0 * scale);

        let lens = Point::new(area.left + pad, area.top + pad);
        let bounds = Rect::new(0, 0, self.shown.width, self.shown.height);
        for y in 0..CELLS {
            for x in 0..CELLS {
                let from = pointer.moved(x - CELLS / 2, y - CELLS / 2);
                if bounds.contains(from) {
                    let [blue, green, red, _] =
                        self.screen.bitmap.pixels()[(from.y * self.shown.width + from.x) as usize];
                    let to = Rect::sized(lens.moved(x * cell, y * cell), cell, cell);
                    self.canvas().fill(to, [red, green, blue]);
                }
            }
        }
        let color = self.color();
        let middle = Rect::sized(lens.moved(CELLS / 2 * cell, CELLS / 2 * cell), cell, cell);
        // Seen on every color.
        self.canvas().frame(middle, 1, [0; 3]);
        self.canvas().frame(middle.grown(1), 1, [255; 3]);

        let [red, green, blue] = color;
        let words = Rect::sized(Point::new(lens.x, lens.y + side + pad / 2), side, line);
        let swatch = Rect::sized(words_start(words, line), line * 2 / 3, line * 2 / 3);
        self.canvas().round(swatch, 3.0 * scale, color, 1.0);
        let beside_swatch = Rect {
            left: swatch.right + pad / 2,
            ..words
        };
        let name = format!("#{red:02X}{green:02X}{blue:02X}");
        self.font
            .1
            .draw(&self.shown, &name, beside_swatch, TEXT, false);
        let place = if self.color_copied {
            look.words.color_copied.clone()
        } else {
            format!("{}, {}", self.drag.pointer.x, self.drag.pointer.y)
        };
        let color = if self.color_copied {
            look.accent
        } else {
            QUIET
        };
        self.font
            .1
            .draw(&self.shown, &place, words.moved(0, line), color, false);
    }

    /// Our own pointer, where the system has none.
    fn cross(&mut self, at: Point, scale: f32) {
        let (long, gap) = ((12.0 * scale) as i32, (3.0 * scale) as i32);
        self.note(Rect::sized(at, 1, 1).grown(long + 1));
        for (color, more) in [([0; 3], 1), ([255; 3], 0)] {
            let mut canvas = self.canvas();
            let bar = |left: i32, top: i32, right: i32, bottom: i32| {
                Rect::new(at.x + left, at.y + top, at.x + right + 1, at.y + bottom + 1).grown(more)
            };
            for bar in [
                bar(-long, 0, -gap, 0),
                bar(gap, 0, long, 0),
                bar(0, -long, 0, -gap),
                bar(0, gap, 0, long),
            ] {
                canvas.fill(bar, color);
            }
        }
    }
}

/// In the middle of the line that the words are on.
fn words_start(words: Rect, line: i32) -> Point {
    Point::new(words.left, words.top + line / 6)
}

/// Where the pointer is, and whether it can be used.
fn pointer(desktop: Rect) -> (Point, Hand) {
    unsafe {
        let mut at: POINT = std::mem::zeroed();
        GetCursorPos(&mut at);
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = size_of::<CURSORINFO>() as u32;
        let is_hidden = GetCursorInfo(&mut info) != 0 && info.flags == 0;
        let mut bounds: RECT = std::mem::zeroed();
        GetClipCursor(&mut bounds);
        let bounds = super::screen::rect(bounds);
        let is_kept = bounds.width() < desktop.width() || bounds.height() < desktop.height();
        // Some programs hide it while somebody types. Only games do it on a whole screen.
        let hand = if is_kept || is_hidden && super::is_full_screen() {
            Hand::Mouse
        } else {
            Hand::System
        };
        (Point::new(at.x, at.y), hand)
    }
}

/// Movements of the mouse itself.
struct RawMouse;

impl RawMouse {
    fn register(window: HWND, flags: u32) {
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: flags,
            hwndTarget: window,
        };
        if unsafe { RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
            eprintln!("snip: no mouse: {}", io::Error::last_os_error());
        }
    }

    fn listen(window: HWND) -> Self {
        Self::register(window, RIDEV_INPUTSINK);
        Self
    }

    /// How far it went, and which buttons changed.
    fn read(input: HRAWINPUT) -> Option<(i32, i32, u32)> {
        unsafe {
            let mut raw: RAWINPUT = std::mem::zeroed();
            let mut size = size_of::<RAWINPUT>() as u32;
            let header = size_of::<RAWINPUTHEADER>() as u32;
            let read = GetRawInputData(input, RID_INPUT, (&raw mut raw).cast(), &mut size, header);
            if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE {
                return None;
            }
            let mouse = raw.data.mouse;
            let buttons = mouse.Anonymous.Anonymous.usButtonFlags.into();
            // Tablets and remote screens tell places instead of movements.
            let is_place = mouse.usFlags & MOUSE_MOVE_ABSOLUTE != 0;
            Some(if is_place {
                (0, 0, buttons)
            } else {
                (mouse.lLastX, mouse.lLastY, buttons)
            })
        }
    }
}

impl Drop for RawMouse {
    fn drop(&mut self) {
        Self::register(null_mut(), RIDEV_REMOVE);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::screen::invented, *};

    #[test]
    #[ignore = "writes pictures for somebody to look at"]
    fn looks() {
        let look = Look::example();
        for (name, scale, mode, region) in [
            ("open", 1.0, Mode::Photo, None),
            ("video", 1.5, Mode::Video, None),
            ("drag", 1.0, Mode::Photo, Some(Point::new(900, 520))),
        ] {
            let screen = invented(scale);
            let mut shown = Bitmap::new(screen.area.width(), screen.area.height()).unwrap();
            dim(screen.bitmap.pixels(), shown.pixels_mut());
            let mut overlay = Overlay::new(screen, shown, &look, mode, Point::new(400, 300));
            overlay.windows = vec![Rect::new(200, 200, 1000, 600)];
            if let Some(to) = region {
                overlay.pressed(Point::new(400, 300));
                overlay.drag.move_to(to);
            }
            overlay.draw();
            overlay.shown.keep_look(name);
        }
    }
}
