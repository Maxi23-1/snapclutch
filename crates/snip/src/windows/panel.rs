//! What stays on the screen while a part of it is recorded: a thin frame around that part, and a bar next to it.

use super::{
    card::{fill_holes, place_of},
    screen::{monitors, nearest, use_real_pixels, Bitmap},
    text::Font,
    window::Window,
};
use crate::{
    area::{Point, Rect},
    paint::{Canvas, Color, CARD, QUIET, TEXT},
    Look, Part, Press, Status,
};
use std::{
    io,
    ptr::{null, null_mut},
    sync::atomic::{AtomicIsize, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{
            CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC,
            SetWindowRgn, ValidateRect, RGN_DIFF,
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
            },
            WindowsAndMessaging::*,
        },
    },
};

/// The time is only drawn when it says something new.
const LOOK_EVERY_MS: u32 = 200;
const TIMER: usize = 1;
const RECORDING: Color = [0xE5, 0x3E, 0x3E];

static PANEL: AtomicIsize = AtomicIsize::new(0);

pub fn refresh_panel() {
    let bar = PANEL.load(SeqCst) as HWND;
    if !bar.is_null() {
        unsafe { PostMessageW(bar, WM_TIMER, TIMER, 0) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Pause,
    Stop,
    Microphone,
    Sound,
    Cancel,
}

const BUTTONS: [Button; 5] = [
    Button::Pause,
    Button::Stop,
    Button::Microphone,
    Button::Sound,
    Button::Cancel,
];

impl Button {
    fn icon(self, status: &Status) -> &'static str {
        match self {
            Self::Pause if status.paused => "\u{E768}",
            Self::Pause => "\u{E769}",
            Self::Stop => "\u{E71A}",
            Self::Microphone if status.microphone => "\u{E720}",
            Self::Microphone => "\u{EC54}",
            Self::Sound if status.sound => "\u{E767}",
            Self::Sound => "\u{E74F}",
            Self::Cancel => "\u{E711}",
        }
    }

    fn press(self) -> Press {
        match self {
            Self::Pause => Press::Pause,
            Self::Stop => Press::Stop,
            Self::Microphone => Press::Microphone,
            Self::Sound => Press::Sound,
            Self::Cancel => Press::Cancel,
        }
    }
}

/// Where the bar goes: below the region, above it, or inside if the region takes the whole monitor.
/// `usual` is how wide it is while no button is pointed at, and `size` the most it can take.
fn bar_place(area: Rect, usual: i32, size: (i32, i32), monitor: Rect, gap: i32) -> Rect {
    let (width, height) = size;
    let left = area.left + (area.width() - usual) / 2;
    let top = if area.bottom + gap * 2 + height <= monitor.bottom {
        area.bottom + gap
    } else if area.top - gap * 2 - height >= monitor.top {
        area.top - gap - height
    } else {
        area.bottom - gap * 2 - height
    };
    Rect::sized(Point::new(left, top), width, height).pushed_into(&monitor)
}

/// A frame that clicks go through. Only the frame is a window, and not what it goes around.
struct Frame {
    window: Window,
    thickness: i32,
}

impl Frame {
    fn new(area: Rect, scale: f32) -> io::Result<Self> {
        let thickness = (2.0 * scale).round().max(2.0) as i32;
        let place = area.grown(thickness);
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let window = Window::new(w!("SnapclutchFrame"), place, style, IDC_ARROW, true)?;
        unsafe {
            SetLayeredWindowAttributes(window.0, 0, 255, LWA_ALPHA);
            let (width, height) = (place.width(), place.height());
            let whole = CreateRectRgn(0, 0, width, height);
            let inside = CreateRectRgn(thickness, thickness, width - thickness, height - thickness);
            CombineRgn(whole, whole, inside, RGN_DIFF);
            DeleteObject(inside);
            // From here on the region belongs to the window.
            SetWindowRgn(window.0, whole, 0);
        }
        Ok(Self { window, thickness })
    }

    fn paint(&self, [red, green, blue]: Color) {
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            GetClientRect(self.window.0, &mut area);
            let brush =
                CreateSolidBrush(u32::from(blue) << 16 | u32::from(green) << 8 | u32::from(red));
            let canvas = GetDC(self.window.0);
            FillRect(canvas, &area, brush);
            ReleaseDC(self.window.0, canvas);
            DeleteObject(brush);
            ValidateRect(self.window.0, null());
        }
    }

    fn move_to(&self, area: Rect) {
        let place = area.grown(self.thickness);
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER;
        unsafe {
            SetWindowPos(
                self.window.0,
                null_mut(),
                place.left,
                place.top,
                0,
                0,
                flags,
            )
        };
    }
}

struct Bar<'a> {
    look: &'a Look,
    bitmap: Bitmap,
    scale: f32,
    /// Where the time is, and then the buttons.
    time: Rect,
    buttons: [Rect; 5],
    /// What the button below the pointer does.
    words: Rect,
    text: Font,
    small: Font,
    icons: Font,
    hovered: Option<Button>,
    /// What it shows right now.
    shown: Option<(String, Status, Option<Button>)>,
}

impl<'a> Bar<'a> {
    fn new(look: &'a Look, scale: f32) -> io::Result<Self> {
        let scaled = |size: f32| (size * scale).round() as i32;
        let (height, time, button, pad) = (scaled(40.0), scaled(84.0), scaled(38.0), scaled(8.0));
        let small = Font::words(12.0 * scale);
        // As wide as the longest word, so that the bar does not change its size.
        let names = {
            let measure = Bitmap::new(1, 1)?;
            let words = &look.words;
            let all = [
                &words.pause,
                &words.resume,
                &words.stop,
                &words.microphone,
                &words.sound,
                &words.cancel,
            ];
            let widths = all.map(|word| small.measure(&measure, word).0);
            widths.into_iter().max().unwrap_or(0) + pad
        };
        let first = pad + time;
        let words = first + button * 5 + pad / 2;
        Ok(Self {
            look,
            bitmap: Bitmap::new(words + names + pad, height)?,
            scale,
            time: Rect::new(pad, 0, first, height),
            buttons: [0, 1, 2, 3, 4]
                .map(|at| Rect::sized(Point::new(first + at * button, 0), button, height)),
            words: Rect::new(words, 0, words + names, height),
            text: Font::words(15.0 * scale),
            small,
            icons: Font::icons(15.0 * scale),
            hovered: None,
            shown: None,
        })
    }

    fn button(&self, at: Point) -> Option<Button> {
        let button = self.buttons.iter().position(|area| area.contains(at));
        button.map(|at| BUTTONS[at])
    }

    fn name(&self, button: Button, status: &Status) -> &'a str {
        let words = &self.look.words;
        match button {
            Button::Pause if status.paused => &words.resume,
            Button::Pause => &words.pause,
            Button::Stop => &words.stop,
            Button::Microphone => &words.microphone,
            Button::Sound => &words.sound,
            Button::Cancel => &words.cancel,
        }
    }

    /// `false` if it looks like that already. `left` is what is left of the count down.
    fn draw(&mut self, status: &Status, left: Option<u64>) -> bool {
        let time = left.map_or_else(|| time(status.time), |left| left.to_string());
        let seen = Status {
            time: 0.0,
            ..*status
        };
        let now = Some((time.clone(), seen, self.hovered));
        if self.shown == now {
            return false;
        }
        self.shown = now;
        let scale = self.scale;
        let width = self.bitmap.width;
        // It is only longer while there is a name to show.
        let end = match self.hovered {
            Some(_) => width,
            None => self.words.left,
        };
        let whole = Rect::new(0, 0, end, self.bitmap.height);
        let accent = self.look.accent;
        let mut canvas = Canvas {
            pixels: self.bitmap.pixels_mut(),
            width,
        };
        canvas.pixels.fill([0; 4]);
        canvas.round(whole, 12.0 * scale, CARD, 1.0);
        let dot = (5.0 * scale) as i32;
        let middle = Point::new(
            self.time.left + dot + (4.0 * scale) as i32,
            whole.height() / 2,
        );
        let color = match left {
            Some(_) => accent,
            None if status.paused => QUIET,
            None => RECORDING,
        };
        canvas.round(Rect::sized(middle, 0, 0).grown(dot), dot as f32, color, 1.0);
        for (button, area) in BUTTONS.iter().zip(self.buttons) {
            if self.hovered == Some(*button) {
                canvas.round(area.grown(-(4.0 * scale) as i32), 7.0 * scale, TEXT, 0.12);
            }
        }
        for (button, area) in BUTTONS.iter().zip(self.buttons) {
            let is_off = match button {
                Button::Microphone => !status.microphone,
                Button::Sound => !status.sound,
                _ => false,
            };
            let color = match self.hovered {
                Some(hovered) if hovered == *button => accent,
                _ if is_off => QUIET,
                _ => TEXT,
            };
            self.icons
                .draw(&self.bitmap, button.icon(status), area, color, true);
        }
        let words = Rect {
            left: middle.x + dot + (7.0 * scale) as i32,
            ..self.time
        };
        self.text.draw(&self.bitmap, &time, words, TEXT, false);
        if let Some(button) = self.hovered {
            let name = self.name(button, status);
            self.small
                .draw(&self.bitmap, name, self.words, QUIET, false);
        }
        let full = Rect {
            left: self.time.left + dot,
            right: end - self.time.left - dot,
            top: (2.0 * scale) as i32,
            bottom: whole.height() - (2.0 * scale) as i32,
        };
        fill_holes(&mut self.bitmap, full);
        true
    }
}

fn time(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn panel(
    look: &Look,
    part: &Part,
    countdown: Duration,
    status: &dyn Fn() -> Option<Status>,
    press: &dyn Fn(Press),
) -> io::Result<()> {
    use_real_pixels();
    let monitors = monitors();
    let monitor = nearest(&monitors, part.area.middle()).ok_or(io::ErrorKind::NotFound)?;
    let (scale, edge) = (monitor.scale, part.monitor_area);
    let mut area = part.area;
    let mut bar = Bar::new(look, scale)?;
    let size = (bar.bitmap.width, bar.bitmap.height);
    let gap = (10.0 * scale) as i32;
    let mut place = bar_place(area, bar.words.left, size, edge, gap);
    let frame = Frame::new(area, scale)?;
    let window = Window::new(w!("SnapclutchPanel"), place, WS_EX_LAYERED, IDC_ARROW, true)?;
    PANEL.store(window.0 as isize, SeqCst);
    let begun = Instant::now();
    let left = || {
        let left = countdown.saturating_sub(begun.elapsed());
        (!left.is_zero()).then(|| left.as_secs_f32().ceil() as u64)
    };
    let mut started = countdown.is_zero();
    if started {
        press(Press::Start(area));
    }
    frame.window.show();
    let mut color = look.accent;
    frame.paint(color);
    if let Some(now) = status() {
        bar.draw(&now, left());
    }
    window.put_clear(&bar.bitmap, Point::new(place.left, place.top), 1.0);
    window.show();
    unsafe { SetTimer(window.0, TIMER, LOOK_EVERY_MS, None) };

    // Where the pointer took hold of the bar.
    let mut held: Option<Point> = None;
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.hwnd == frame.window.0 {
            if message.message == WM_PAINT {
                frame.paint(color);
            } else {
                unsafe { DispatchMessageW(&message) };
            }
            continue;
        }
        match message.message {
            WM_CLOSE => break,
            WM_TIMER if message.wParam == TIMER => {
                if !started && left().is_none() {
                    started = true;
                    press(Press::Start(area));
                }
            }
            WM_MOUSEMOVE => {
                if let Some(from) = held {
                    let mut at: POINT = unsafe { std::mem::zeroed() };
                    unsafe { GetCursorPos(&mut at) };
                    let to = Point::new(at.x - from.x, at.y - from.y);
                    if started {
                        place = Rect::sized(to, size.0, size.1).pushed_into(&edge);
                    } else {
                        // Until it begins, the region goes along.
                        area = area
                            .moved(to.x - place.left, to.y - place.top)
                            .pushed_into(&edge);
                        place = bar_place(area, bar.words.left, size, edge, gap);
                        frame.move_to(area);
                    }
                    window.put_clear(&bar.bitmap, Point::new(place.left, place.top), 1.0);
                    continue;
                }
                if bar.hovered.is_none() {
                    let mut leave = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window.0,
                        dwHoverTime: 0,
                    };
                    unsafe { TrackMouseEvent(&mut leave) };
                }
                bar.hovered = bar.button(place_of(message.lParam));
            }
            WM_MOUSELEAVE => bar.hovered = None,
            WM_LBUTTONDOWN => {
                let at = place_of(message.lParam);
                if bar.button(at).is_none() {
                    held = Some(at);
                    unsafe { SetCapture(window.0) };
                }
            }
            WM_LBUTTONUP => {
                if held.take().is_some() {
                    unsafe { ReleaseCapture() };
                } else if let Some(button) = bar.button(place_of(message.lParam)) {
                    // Before it has begun, there is only one thing to do with it.
                    if started || button == Button::Cancel {
                        press(button.press());
                    }
                }
            }
            _ => {
                unsafe { DispatchMessageW(&message) };
                continue;
            }
        }
        let Some(now) = status() else {
            break;
        };
        if bar.draw(&now, left()) {
            window.put_clear(&bar.bitmap, Point::new(place.left, place.top), 1.0);
        }
        let wanted = if now.paused { QUIET } else { look.accent };
        if wanted != color {
            color = wanted;
            frame.paint(color);
        }
    }
    let _ = PANEL.compare_exchange(window.0 as isize, 0, SeqCst, SeqCst);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_finds_a_place_next_to_the_region() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let of = |area| bar_place(area, 300, (380, 40), monitor, 10);
        assert_eq!(
            of(Rect::new(500, 200, 900, 500)),
            Rect::new(550, 510, 930, 550)
        );
        // No room below.
        assert_eq!(of(Rect::new(500, 200, 900, 1070)).bottom, 190);
        // Nor above.
        let inside = of(monitor);
        assert_eq!(inside.bottom, 1060);
        // In the corner it does not leave the screen.
        assert_eq!(of(Rect::new(0, 0, 160, 120)).left, 0);
    }

    #[test]
    fn times_are_short() {
        assert_eq!(time(0.9), "0:00");
        assert_eq!(time(75.0), "1:15");
        assert_eq!(time(3725.0), "1:02:05");
    }

    #[test]
    #[ignore = "writes pictures for somebody to look at"]
    fn looks() {
        let look = Look::example();
        let mut status = Status {
            time: 75.0,
            paused: false,
            microphone: false,
            sound: true,
        };
        for (name, scale, left, hovered) in [
            ("bar", 1.0, None, None),
            ("bar-paused", 1.5, None, Some(Button::Pause)),
            ("bar-countdown", 1.0, Some(3), Some(Button::Cancel)),
        ] {
            status.paused = name == "bar-paused";
            let mut bar = Bar::new(&look, scale).unwrap();
            bar.hovered = hovered;
            assert!(bar.draw(&status, left));
            assert!(!bar.draw(&status, left));
            bar.bitmap.keep_look(name);
        }
    }
}
