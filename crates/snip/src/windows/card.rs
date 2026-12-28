//! The preview in the corner: what was taken, and what can be done with it.

use super::{
    drop::{ask_for_name, drag_out},
    screen::{monitors, nearest, use_real_pixels, Bitmap},
    text::Font,
    window::Window,
};
use crate::{
    area::{Point, Rect},
    paint::{Canvas, CARD, QUIET, TEXT},
    Card, Choice, Look,
};
use std::{
    io,
    ptr::null_mut,
    sync::atomic::{AtomicIsize, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{HWND, LPARAM, POINT},
        UI::{
            Controls::WM_MOUSELEAVE,
            Input::KeyboardAndMouse::{DragDetect, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

const FRAME_MS: u32 = 16;
const FADE: Duration = Duration::from_millis(140);
const SHOWN: Duration = Duration::from_secs(6);
/// After the pointer has left it.
const SHOWN_AGAIN: Duration = Duration::from_millis(2500);
const TIMER: usize = 1;

/// The one on the screen, which makes room for the next one.
static CURRENT: AtomicIsize = AtomicIsize::new(0);

pub fn close_current() {
    let window = CURRENT.swap(0, SeqCst) as HWND;
    if !window.is_null() {
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// The picture. A click edits it or opens the video, and it can be dragged away.
    Picture,
    Open,
    Edit,
    SaveAs,
    Delete,
    Close,
}

const BUTTONS: [(Part, &str); 5] = [
    (Part::Open, "\u{E768}"),
    (Part::Edit, "\u{E70F}"),
    (Part::SaveAs, "\u{E74E}"),
    (Part::Delete, "\u{E74D}"),
    (Part::Close, "\u{E711}"),
];

/// Where everything is, on the card.
struct Layout {
    size: Rect,
    picture: Rect,
    words: Rect,
    /// The first one is empty for pictures, which have nothing to open.
    buttons: [Rect; 5],
}

impl Layout {
    /// For a picture of this size.
    fn new(width: u32, height: u32, is_video: bool, scale: f32) -> Self {
        let scaled = |size: f32| (size * scale).round() as i32;
        let (most_wide, most_high) = (scaled(256.0), scaled(170.0));
        let shrink = (most_wide as f32 / width as f32)
            .min(most_high as f32 / height as f32)
            .min(1.0);
        let shown = |size: u32| ((size as f32 * shrink) as i32).max(1);
        let (pad, bar, button) = (scaled(8.0), scaled(34.0), scaled(34.0));
        // A narrow or low picture stands in the middle.
        let frame = Rect::sized(
            Point::new(pad, pad),
            most_wide,
            shown(height).max(scaled(48.0)),
        );
        let picture = Point::new(
            frame.left + (frame.width() - shown(width)) / 2,
            frame.top + (frame.height() - shown(height)) / 2,
        );
        let line = Point::new(pad, frame.bottom + pad / 2);
        let first = frame.right - button * if is_video { 5 } else { 4 };
        Self {
            size: Rect::new(0, 0, frame.right + pad, line.y + bar + pad / 2),
            picture: Rect::sized(picture, shown(width), shown(height)),
            words: Rect::new(line.x + pad / 2, line.y, first, line.y + bar),
            buttons: [5, 4, 3, 2, 1].map(|from_right| {
                if from_right == 5 && !is_video {
                    return Rect::default();
                }
                let left = frame.right - from_right * button;
                Rect::sized(Point::new(left, line.y), button, bar)
            }),
        }
    }

    fn part(&self, at: Point) -> Option<Part> {
        let button = self.buttons.iter().position(|area| area.contains(at));
        let button = button.map(|at| BUTTONS[at].0);
        button
            .or_else(|| (at.y < self.words.top && self.size.contains(at)).then_some(Part::Picture))
    }
}

pub fn preview(look: &Look, card: &Card) -> io::Result<Option<Choice>> {
    use_real_pixels();
    let _ole = super::drop::Ole::start()?;
    let monitors = monitors();
    let monitor = nearest(&monitors, card.near.middle()).ok_or(io::ErrorKind::NotFound)?;
    let scale = monitor.scale;
    let layout = Layout::new(
        card.picture.width,
        card.picture.height,
        card.length.is_some(),
        scale,
    );
    let margin = (16.0 * scale) as i32;
    let corner = Point::new(
        monitor.free.right - layout.size.width() - margin,
        monitor.free.bottom - layout.size.height() - margin,
    );
    let place = Rect::sized(corner, layout.size.width(), layout.size.height());
    let mut shown = Shown::new(look, card, layout, scale)?;
    shown.draw();
    let window = Window::new(
        w!("SnapclutchPreview"),
        place,
        WS_EX_LAYERED,
        IDC_HAND,
        true,
    )?;
    let before = CURRENT.swap(window.0 as isize, SeqCst) as HWND;
    if !before.is_null() {
        unsafe { PostMessageW(before, WM_CLOSE, 0, 0) };
    }
    window.put_clear(&shown.bitmap, corner, 0.0);
    window.show();
    let choice = shown.run(&window, corner, card);
    let _ = CURRENT.compare_exchange(window.0 as isize, 0, SeqCst, SeqCst);
    choice
}

struct Shown<'a> {
    look: &'a Look,
    /// Of a video.
    length: Option<&'a str>,
    layout: Layout,
    bitmap: Bitmap,
    small: crate::Picture,
    hovered: Option<Part>,
    /// Where the button of the mouse went down.
    pressed: Option<Part>,
    words: Font,
    icons: Font,
    scale: f32,
}

/// Text leaves a hole in what is transparent. This closes it, where everything is on the full part of a card.
pub fn fill_holes(bitmap: &mut Bitmap, area: Rect) {
    let width = bitmap.width;
    for y in area.top..area.bottom {
        let start = (y * width) as usize;
        let line = &mut bitmap.pixels_mut()[start..start + width as usize];
        for pixel in &mut line[area.left as usize..area.right as usize] {
            pixel[3] = 255;
        }
    }
}

pub fn place_of(about: LPARAM) -> Point {
    Point::new((about as i16).into(), ((about >> 16) as i16).into())
}

impl<'a> Shown<'a> {
    fn new(look: &'a Look, card: &'a Card, layout: Layout, scale: f32) -> io::Result<Self> {
        Ok(Self {
            look,
            length: card.length.as_deref(),
            bitmap: Bitmap::new(layout.size.width(), layout.size.height())?,
            small: card.picture.shrunk(
                layout.picture.width() as u32,
                layout.picture.height() as u32,
            ),
            layout,
            hovered: None,
            pressed: None,
            words: Font::words(12.0 * scale),
            icons: Font::icons(15.0 * scale),
            scale,
        })
    }

    fn run(&mut self, window: &Window, corner: Point, card: &Card) -> io::Result<Option<Choice>> {
        let begun = Instant::now();
        let mut end = begun + SHOWN;
        let wake = |after: Duration| unsafe {
            SetTimer(
                window.0,
                TIMER,
                (after.as_millis() as u32).max(FRAME_MS),
                None,
            );
        };
        wake(Duration::ZERO);
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
            match message.message {
                WM_CLOSE => return Ok(None),
                WM_TIMER if message.wParam == TIMER => {
                    let now = Instant::now();
                    if self.hovered.is_some() {
                        end = now + SHOWN_AGAIN;
                    }
                    let left = end.saturating_duration_since(now);
                    if left.is_zero() {
                        return Ok(None);
                    }
                    let edge = begun.elapsed().min(left).as_secs_f32() / FADE.as_secs_f32();
                    window.put_clear(&self.bitmap, corner, edge.min(1.0));
                    // Nothing moves until it goes again.
                    wake(if edge < 1.0 {
                        Duration::ZERO
                    } else {
                        left.saturating_sub(FADE)
                    });
                }
                WM_MOUSEMOVE => {
                    let part = self.layout.part(place_of(message.lParam));
                    if self.hovered.is_none() {
                        let mut leave = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: window.0,
                            dwHoverTime: 0,
                        };
                        unsafe { TrackMouseEvent(&mut leave) };
                    }
                    if part != self.hovered {
                        self.hovered = part;
                        self.draw();
                        window.put_clear(&self.bitmap, corner, 1.0);
                    }
                }
                WM_MOUSELEAVE => {
                    self.hovered = None;
                    self.draw();
                    end = Instant::now() + SHOWN_AGAIN;
                    wake(Duration::ZERO);
                }
                WM_LBUTTONDOWN => {
                    self.pressed = self.layout.part(place_of(message.lParam));
                    if self.pressed != Some(Part::Picture) {
                        continue;
                    }
                    let mut at: POINT = unsafe { std::mem::zeroed() };
                    unsafe { GetCursorPos(&mut at) };
                    // Waits until it is clear whether this is a click.
                    if unsafe { DragDetect(window.0, at) } == 0 {
                        return Ok(Some(match self.length {
                            Some(_) => Choice::Open,
                            None => Choice::Edit,
                        }));
                    }
                    match drag_out(window.0, &card.file) {
                        Ok(true) => return Ok(None),
                        Ok(false) => {}
                        Err(error) => eprintln!("snip: could not drag the picture: {error}"),
                    }
                    self.hovered = None;
                    end = Instant::now() + SHOWN_AGAIN;
                    wake(Duration::ZERO);
                }
                WM_LBUTTONUP => match self.clicked(place_of(message.lParam)) {
                    Some(Part::Open) => return Ok(Some(Choice::Open)),
                    Some(Part::Edit) => return Ok(Some(Choice::Edit)),
                    Some(Part::Delete) => return Ok(Some(Choice::Delete)),
                    Some(Part::Close) => return Ok(None),
                    Some(Part::SaveAs) => {
                        window.hide();
                        return Ok(ask_for_name(&card.file)?.map(Choice::SaveAs));
                    }
                    Some(Part::Picture) | None => {}
                },
                _ => {
                    unsafe { DispatchMessageW(&message) };
                }
            }
        }
        Ok(None)
    }

    /// The part under the pointer, if the button also went down there. The card appears by itself, and whoever holds
    /// the button in a game at that moment must not delete a clip by letting go.
    fn clicked(&mut self, at: Point) -> Option<Part> {
        let pressed = self.pressed.take();
        self.layout.part(at).filter(|part| pressed == Some(*part))
    }

    fn draw(&mut self) {
        let width = self.bitmap.width;
        let (layout, scale) = (&self.layout, self.scale);
        let mut canvas = Canvas {
            pixels: self.bitmap.pixels_mut(),
            width,
        };
        canvas.pixels.fill([0; 4]);
        canvas.round(layout.size, 12.0 * scale, CARD, 1.0);
        let small = self.small.pixels.as_chunks::<4>().0;
        let lines = small.chunks_exact(self.small.width as usize);
        for (y, line) in (layout.picture.top..).zip(lines) {
            let start = (y * width + layout.picture.left) as usize;
            for (to, from) in canvas.pixels[start..].iter_mut().zip(line) {
                *to = [from[0], from[1], from[2], 255];
            }
        }
        let accent = self.look.accent;
        if self.hovered == Some(Part::Picture) {
            canvas.frame(layout.picture, scale.round().max(1.0) as i32, accent);
        }
        for ((part, _), area) in BUTTONS.iter().zip(layout.buttons) {
            if self.hovered == Some(*part) {
                let inset = (3.0 * scale) as i32;
                canvas.round(area.grown(-inset), 6.0 * scale, TEXT, 0.12);
            }
        }
        for ((part, icon), area) in BUTTONS.iter().zip(layout.buttons) {
            let color = if self.hovered == Some(*part) {
                accent
            } else {
                TEXT
            };
            self.icons.draw(&self.bitmap, icon, area, color, true);
        }
        if let Some(length) = self.length {
            // How long it is, on the picture, which also says that it is a video.
            let (wide, high) = self.words.measure(&self.bitmap, length);
            let pad = (5.0 * scale) as i32;
            let corner = Point::new(
                layout.picture.left + pad,
                layout.picture.bottom - high - pad * 2,
            );
            let label = Rect::sized(corner, wide + pad * 2, high + pad).common(&layout.picture);
            Canvas {
                pixels: self.bitmap.pixels_mut(),
                width,
            }
            .round(label, 4.0 * scale, CARD, 0.8);
            self.words.draw(&self.bitmap, length, label, TEXT, true);
            fill_holes(&mut self.bitmap, label);
        }
        let words = &self.look.words;
        let name = match self.hovered {
            Some(Part::Picture) if self.length.is_some() => &words.open,
            Some(Part::Open) => &words.open,
            Some(Part::Edit | Part::Picture) => &words.edit,
            Some(Part::SaveAs) => &words.save_as,
            Some(Part::Delete) => &words.delete,
            Some(Part::Close) => &words.close,
            None => "",
        };
        self.words
            .draw(&self.bitmap, name, layout.words, QUIET, false);
        let bar = Rect {
            right: layout.buttons[4].right,
            ..layout.words
        };
        fill_holes(&mut self.bitmap, bar);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_place_on_the_card() {
        for (width, height) in [(1920, 1080), (12, 900), (4000, 20), (3, 3)] {
            for is_video in [false, true] {
                let layout = Layout::new(width, height, is_video, 1.5);
                let buttons = &layout.buttons[usize::from(!is_video)..];
                for area in buttons.iter().chain([&layout.picture, &layout.words]) {
                    assert_eq!(area.common(&layout.size), *area, "{width} x {height}");
                    assert!(!area.is_empty());
                }
                assert_eq!(layout.part(layout.picture.middle()), Some(Part::Picture));
                assert_eq!(layout.part(layout.buttons[3].middle()), Some(Part::Delete));
                assert_eq!(layout.part(layout.words.middle()), None);
                assert_eq!(layout.buttons[0].is_empty(), !is_video);
            }
        }
    }

    #[test]
    fn letting_go_of_a_button_pressed_elsewhere_is_no_click() {
        let picture = crate::Picture {
            width: 64,
            height: 36,
            pixels: vec![0; 64 * 36 * 4],
            has_alpha: false,
        };
        let card = Card {
            length: None,
            picture,
            file: Default::default(),
            near: Rect::default(),
        };
        let look = crate::Look::example();
        let mut shown = Shown::new(&look, &card, Layout::new(64, 36, false, 1.0), 1.0).unwrap();
        let delete = shown.layout.buttons[3].middle();
        assert_eq!(shown.clicked(delete), None);
        shown.pressed = Some(Part::Close);
        assert_eq!(shown.clicked(delete), None);
        shown.pressed = Some(Part::Delete);
        assert_eq!(shown.clicked(delete), Some(Part::Delete));
        assert_eq!(shown.clicked(delete), None);
    }

    #[test]
    #[ignore = "writes pictures for somebody to look at"]
    fn looks() {
        let look = crate::Look::example();
        let screen = super::super::screen::invented(1.0);
        for (name, length, hovered) in [
            ("card", None, Part::Edit),
            ("card-video", Some("1:07".to_owned()), Part::Picture),
        ] {
            let area = screen.area;
            let pixels = screen.bitmap.pixels().as_flattened();
            let card = Card {
                length,
                picture: crate::Picture::cut(pixels, area.width() as usize, area),
                file: Default::default(),
                near: area,
            };
            let layout = Layout::new(1280, 720, card.length.is_some(), 1.0);
            let mut shown = Shown::new(&look, &card, layout, 1.0).unwrap();
            shown.hovered = Some(hovered);
            shown.draw();
            shown.bitmap.keep_look(name);
        }
    }
}
