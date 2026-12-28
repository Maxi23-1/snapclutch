//! What is there from the click on, while the browser engine takes half a second to start: the empty window in its
//! colours, drawn by hand on a thread of its own. The real window comes up below it at the same place, and the cover
//! goes as soon as the page has drawn itself.

use crate::{timing, util::lock};
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
        Arc, Mutex,
    },
};
use windows_sys::{
    core::PCWSTR,
    w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            },
            Gdi::{
                BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetMonitorInfoW,
                MonitorFromPoint, SetDIBitsToDevice, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER,
                DIB_RGB_COLORS, HDC, MONITORINFO, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
                PAINTSTRUCT,
            },
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        },
        UI::{
            HiDpi::{
                GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi,
                SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                MDT_EFFECTIVE_DPI,
            },
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: PCWSTR = w!("SnapclutchCover");
const WM_REMOVE: u32 = WM_APP;

/// From `ui/src/app.css`.
struct Colors {
    chrome: Color,
    /// Where the clips lie.
    stage: Color,
    text: Color,
    dim: Color,
}
const DARK: Colors = Colors {
    chrome: [0x12, 0x13, 0x14],
    stage: [0x06, 0x06, 0x07],
    text: [0xf0, 0xf1, 0xf1],
    dim: [0xa7, 0xab, 0xb0],
};
const LIGHT: Colors = Colors {
    chrome: [0xe8, 0xeb, 0xec],
    stage: [0xf3, 0xf5, 0xf5],
    text: [0x16, 0x18, 0x1a],
    dim: [0x50, 0x56, 0x5c],
};

type Color = [u8; 3];

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub light: bool,
    pub accent: Color,
    /// How much larger than usual the user wants everything.
    pub scale: f32,
    /// 0 to 1.
    pub roundness: f32,
    /// Everything is on the other side, for languages that are read from the right.
    pub mirrored: bool,
}

/// Where the window will be, in real pixels, as it is remembered. Without a width it is put into the middle.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    /// The size without a remembered one, in pixels of a normal screen.
    pub usual: (f64, f64),
}

#[derive(Default)]
struct Shared {
    window: AtomicIsize,
    is_over: AtomicBool,
}

#[derive(Default)]
pub struct Cover(Mutex<Option<Arc<Shared>>>);

impl Cover {
    /// Returns at once. Does nothing while there is one.
    pub fn show(&self, look: Look, place: Place) {
        let mut shown = lock(&self.0);
        if shown.is_some() {
            return;
        }
        let shared = Arc::new(Shared::default());
        *shown = Some(shared.clone());
        crate::util::aside("cover", move || unsafe { run(look, place, &shared) });
    }

    fn window(&self) -> Option<HWND> {
        let window = lock(&self.0).as_ref()?.window.load(SeqCst) as HWND;
        (!window.is_null()).then_some(window)
    }

    /// Stays in front of the real window, which is about to be shown at the same place.
    pub fn lie_on(&self, real: HWND) {
        let Some(window) = self.window() else {
            return;
        };
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            GetWindowRect(real, &mut area);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let same = if IsZoomed(real) != 0 {
                SWP_NOMOVE | SWP_NOSIZE
            } else {
                0
            };
            SetWindowPos(
                window,
                HWND_TOPMOST,
                area.left,
                area.top,
                width,
                height,
                SWP_NOACTIVATE | same,
            );
        }
    }

    pub fn remove(&self) {
        let Some(shared) = lock(&self.0).take() else {
            return;
        };
        // The other thread notes its window first and looks at this after that, so one of the two sees the other.
        shared.is_over.store(true, SeqCst);
        let window = shared.window.load(SeqCst) as HWND;
        if !window.is_null() {
            unsafe { PostMessageW(window, WM_REMOVE, 0, 0) };
        }
    }
}

/// Windows shows and hides this window at once instead of fading it.
pub fn without_fading(window: HWND, on: bool) {
    attribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, i32::from(on));
}

fn attribute(window: HWND, name: i32, value: i32) {
    let size = size_of::<i32>() as u32;
    // Older versions of Windows do not know all of them, which only changes the look a little.
    unsafe { DwmSetWindowAttribute(window, name as u32, (&raw const value).cast(), size) };
}

/// Whether the programs of this user are light.
pub fn system_is_light() -> bool {
    let (mut light, mut size) = (0u32, size_of::<u32>() as u32);
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut light).cast(),
            &mut size,
        )
    };
    found == 0 && light != 0
}

/// Width of the frame around a window that Windows does not draw, and of the line above it. The same as the real
/// window has, see `calculate_insets_for_dpi` in tao.
unsafe fn insets(dpi: u32) -> RECT {
    let side = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
    RECT {
        left: side,
        top: (dpi as f32 / 96.0).round() as i32,
        right: side,
        bottom: side,
    }
}

/// Left, top, width and height of the window with its frame.
unsafe fn area(place: &Place) -> [i32; 4] {
    let at = POINT {
        x: place.x + place.width / 2,
        y: place.y + 10,
    };
    let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONULL);
    let is_remembered = place.width > 0 && !monitor.is_null();
    let monitor = if is_remembered {
        monitor
    } else {
        MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
    };
    let (mut dpi, mut same) = (96, 96);
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    let frame = insets(dpi);
    let with_frame = |width: i32, height: i32| {
        (
            width + frame.left + frame.right,
            height + frame.top + frame.bottom,
        )
    };
    if is_remembered {
        let (width, height) = with_frame(place.width, place.height);
        return [place.x, place.y, width, height];
    }
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut info);
    let scale = f64::from(dpi) / 96.0;
    let size = |length: f64| (length * scale).round() as i32;
    let (width, height) = (size(place.usual.0), size(place.usual.1));
    let free = info.rcWork;
    let (x, y) = (
        free.left + (free.right - free.left - width) / 2,
        free.top + (free.bottom - free.top - height) / 2,
    );
    let (width, height) = with_frame(width, height);
    [x, y, width, height]
}

unsafe fn run(look: Look, place: Place, shared: &Shared) {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let module = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(respond),
        hInstance: module,
        hCursor: LoadCursorW(null_mut(), IDC_APPSTARTING),
        lpszClassName: CLASS,
        ..std::mem::zeroed()
    };
    // Fails from the second time on, because the class exists.
    RegisterClassW(&class);
    let [x, y, width, height] = area(&place);
    // A tool window has no button in the taskbar, which would only flicker. The browser knows as well that these do not
    // hide what is below, and draws there.
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS,
        w!("Snapclutch"),
        WS_OVERLAPPEDWINDOW,
        x,
        y,
        width,
        height,
        null_mut(),
        null_mut(),
        module,
        (&raw const look).cast(),
    );
    if window.is_null() {
        return;
    }
    without_fading(window, true);
    attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    shared.window.store(window as isize, SeqCst);
    if shared.is_over.load(SeqCst) {
        DestroyWindow(window);
        return;
    }
    // Nobody sees it before it is drawn.
    attribute(window, DWMWA_CLOAK, 1);
    ShowWindow(
        window,
        if place.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOW
        },
    );
    UpdateWindow(window);
    attribute(window, DWMWA_CLOAK, 0);
    SetForegroundWindow(window);
    timing::mark("cover shown");
    let mut message: MSG = std::mem::zeroed();
    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
        DispatchMessageW(&message);
    }
}

unsafe extern "system" fn respond(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCCREATE => {
            let about = &*(lparam as *const CREATESTRUCTW);
            // It lives as long as the thread, on whose stack it is.
            SetWindowLongPtrW(window, GWLP_USERDATA, about.lpCreateParams as isize);
            DefWindowProcW(window, message, wparam, lparam)
        }
        WM_NCCALCSIZE => {
            let area = &mut *(lparam as *mut RECT);
            let frame = insets(GetDpiForWindow(window));
            area.left += frame.left;
            area.right -= frame.right;
            area.bottom -= frame.bottom;
            // A maximised window reaches over the edges of its monitor by its frame.
            area.top += if IsZoomed(window) != 0 {
                frame.bottom
            } else {
                frame.top
            };
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let look = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Look;
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let canvas = BeginPaint(window, &mut paint);
            if !look.is_null() {
                let mut area: RECT = std::mem::zeroed();
                GetClientRect(window, &mut area);
                let scale = GetDpiForWindow(window) as f32 / 96.0 * (*look).scale;
                draw(canvas, &*look, area.right, area.bottom, scale);
            }
            EndPaint(window, &paint);
            0
        }
        // It is gone in a moment, and nothing on it can be used.
        WM_CLOSE | WM_SYSCOMMAND => 0,
        WM_NCHITTEST => HTCLIENT as LRESULT,
        WM_REMOVE => {
            DestroyWindow(window);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

unsafe fn draw(canvas: HDC, look: &Look, width: i32, height: i32, scale: f32) {
    let Colors {
        chrome,
        stage,
        text,
        dim,
    } = if look.light { LIGHT } else { DARK };
    let fill = |start: i32, top: i32, color: Color| {
        let [red, green, blue] = color.map(u32::from);
        let (left, right) = if look.mirrored {
            (0, width - start)
        } else {
            (start, width)
        };
        let area = RECT {
            left,
            top,
            right,
            bottom: height,
        };
        let brush = CreateSolidBrush(blue << 16 | green << 8 | red);
        FillRect(canvas, &area, brush);
        DeleteObject(brush);
    };
    // Sizes and places are those of `Titlebar.svelte`, `Rail.svelte` and `Library.svelte`.
    let (bar, rail, side) = (54.0, 60.0, 236.0);
    let is_narrow = (width as f32) < 900.0 * scale;
    let clips = if is_narrow { rail } else { rail + side };
    fill(0, 0, chrome);
    fill(
        (clips * scale).round() as i32,
        (bar * scale).round() as i32,
        stage,
    );
    let put = |start: f32, top: f32, size: f32, shape: &dyn Fn(f32, f32) -> Vec<(Color, f32)>| {
        let picture = piece(chrome, size, scale, shape);
        let at = |place: f32| (place * scale).round() as i32;
        let left = if look.mirrored {
            width - at(start) - picture.side
        } else {
            at(start)
        };
        blit(canvas, left, at(top), &picture);
    };
    put((rail - 24.0) / 2.0, (bar - 24.0) / 2.0, 24.0, &|x, y| {
        let (x, y) = (x * 32.0 / 24.0, y * 32.0 / 24.0);
        let unit = 24.0 / 32.0;
        vec![
            (text, logo_ring(x, y) * unit),
            (look.accent, (away(x, y, 16.0, 16.0) - 4.9) * unit),
        ]
    });
    let corner = look.roundness * 24.0;
    if corner >= 1.0 {
        let size = corner.ceil();
        put(clips, bar, size, &|x, y| {
            let x = if look.mirrored { size - x } else { x };
            vec![(stage, away(x, y, corner, corner) - corner)]
        });
    }
    let chosen = mixed(chrome, look.accent, 0.15);
    put(9.0, bar + 6.0, 42.0, &|x, y| {
        vec![(chosen, rounded(x, y, 42.0, look.roundness * 14.0))]
    });
    let end = width as f32 / scale;
    for (place, icon) in [minimize as fn(f32, f32) -> f32, maximize, close]
        .into_iter()
        .enumerate()
    {
        let start = end - 46.0 * (3 - place) as f32 + 15.0;
        put(start, (bar - 16.0) / 2.0, 16.0, &|x, y| {
            // They are drawn on a grid of 20.
            vec![(dim, icon(x / 0.8, y / 0.8) * 0.8)]
        });
    }
}

struct Piece {
    side: i32,
    /// Blue, green, red and nothing.
    pixels: Vec<[u8; 4]>,
}

/// Draws shapes over each other, with smooth edges. `shapes` says for a place how far away the edge of each one is, below
/// zero inside of it.
fn piece(
    ground: Color,
    size: f32,
    scale: f32,
    shapes: &dyn Fn(f32, f32) -> Vec<(Color, f32)>,
) -> Piece {
    let side = (size * scale).ceil() as i32;
    let pixels = (0..side * side).map(|at| {
        let place = |pixel: i32| (pixel as f32 + 0.5) / scale;
        let shapes = shapes(place(at % side), place(at / side));
        let [red, green, blue] = shapes.into_iter().fold(ground, |below, (color, edge)| {
            mixed(below, color, (0.5 - edge * scale).clamp(0.0, 1.0))
        });
        [blue, green, red, 0]
    });
    Piece {
        side,
        pixels: pixels.collect(),
    }
}

unsafe fn blit(canvas: HDC, x: i32, y: i32, piece: &Piece) {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: piece.side,
        // Less than zero puts the first line on top.
        biHeight: -piece.side,
        biPlanes: 1,
        biBitCount: 32,
        ..std::mem::zeroed()
    };
    let side = piece.side as u32;
    SetDIBitsToDevice(
        canvas,
        x,
        y,
        side,
        side,
        0,
        0,
        0,
        side,
        piece.pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
    );
}

fn mixed(from: Color, to: Color, share: f32) -> Color {
    std::array::from_fn(|part| {
        let (from, to) = (f32::from(from[part]), f32::from(to[part]));
        (from + (to - from) * share).round() as u8
    })
}

fn away(x: f32, y: f32, from_x: f32, from_y: f32) -> f32 {
    (x - from_x).hypot(y - from_y)
}

/// The edge of an upright rectangle.
fn block(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    (left - x).max(x - right).max(top - y).max(y - bottom)
}

fn rounded(x: f32, y: f32, size: f32, radius: f32) -> f32 {
    let inner = size / 2.0 - radius;
    let (x, y) = (
        (x - size / 2.0).abs() - inner,
        (y - size / 2.0).abs() - inner,
    );
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius
}

/// The two halves of the ring in `Logo.svelte`, on its grid of 32.
fn logo_ring(x: f32, y: f32) -> f32 {
    let half = |x: f32, y: f32| {
        let bow = if x <= 16.0 && y <= 16.0 {
            (away(x, y, 16.0, 16.0) - 11.0).abs() - 2.3
        } else {
            f32::MAX
        };
        bow.min(block(x, y, 16.0, 2.7, 23.5, 7.3))
            .min(block(x, y, 2.7, 16.0, 7.3, 19.5))
    };
    half(x, y).min(half(32.0 - x, 32.0 - y))
}

/// Half the width of the lines in `Icon.svelte`.
const LINE: f32 = 0.8;

fn minimize(x: f32, y: f32) -> f32 {
    block(x, y, 4.5, 10.0 - LINE, 15.5, 10.0 + LINE)
}

fn maximize(x: f32, y: f32) -> f32 {
    block(x, y, 4.8, 4.8, 15.2, 15.2).abs() - LINE
}

fn close(x: f32, y: f32) -> f32 {
    let (x, y) = (x - 10.0, y - 10.0);
    // Turned by an eighth it is a plus.
    let (along, across) = (
        (x + y).abs() * std::f32::consts::FRAC_1_SQRT_2,
        (x - y).abs() * std::f32::consts::FRAC_1_SQRT_2,
    );
    let length = 5.3 * std::f32::consts::SQRT_2;
    let line = |along: f32, across: f32| (along - length).max(across - LINE);
    line(along, across).min(line(across, along))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_has_a_ring_with_two_gaps() {
        assert!(logo_ring(5.0, 16.0) < 0.0 && logo_ring(27.0, 16.0) < 0.0);
        assert!(logo_ring(20.0, 5.0) < 0.0 && logo_ring(12.0, 27.0) < 0.0);
        assert!(logo_ring(16.0, 16.0) > 0.0);
        // Where it opens, and outside.
        assert!(logo_ring(25.5, 5.0) > 0.0 && logo_ring(5.0, 22.0) > 0.0);
        assert!(logo_ring(1.0, 1.0) > 0.0);
    }

    #[test]
    fn edges_are_smooth_and_the_rest_is_plain() {
        let (ground, color) = ([0, 0, 0], [255, 0, 100]);
        let disc = piece(ground, 10.0, 1.5, &|x, y| {
            vec![(color, away(x, y, 5.0, 5.0) - 4.0)]
        });
        assert_eq!(disc.side, 15);
        let at = |x: usize, y: usize| disc.pixels[y * 15 + x];
        assert_eq!((at(0, 0), at(7, 7)), ([0, 0, 0, 0], [100, 0, 255, 0]));
        let reds = disc.pixels.iter().map(|pixel| pixel[2]);
        assert!(reds.into_iter().any(|red| (60..200).contains(&red)));
    }

    #[test]
    fn corners_are_as_round_as_asked() {
        assert!(rounded(0.5, 0.5, 42.0, 0.0) < 0.0);
        assert!(rounded(0.5, 0.5, 42.0, 14.0) > 0.0);
        assert!(rounded(21.0, 0.5, 42.0, 14.0) < 0.0);
    }

    #[test]
    fn signs_are_where_the_page_has_them() {
        for sign in [maximize, close] {
            assert!(sign(5.0, 5.0) < 0.0 && sign(15.0, 15.0) < 0.0);
        }
        assert!(close(10.0, 10.0) < 0.0 && maximize(10.0, 10.0) > 0.0);
        assert!(minimize(10.0, 10.0) < 0.0 && minimize(10.0, 5.0) > 0.0);
    }
}
