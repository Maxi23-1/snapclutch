//! A small window over the game that nobody can click or focus and that no recording shows. It is
//! painted once, and it and its thread are gone after two seconds.

use super::Look;
use std::{
    ptr::{null, null_mut},
    sync::atomic::{AtomicIsize, Ordering::SeqCst},
    time::Instant,
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
            GdiFlush, GetMonitorInfoW, MonitorFromWindow, SelectObject, SetBkMode, SetTextColor,
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
            BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT,
            DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HDC, MONITORINFO,
            MONITOR_DEFAULTTOPRIMARY, OUT_DEFAULT_PRECIS, TRANSPARENT,
        },
        UI::{
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetMessageW,
                PostMessageW, SetTimer, SetWindowDisplayAffinity, ShowWindow, UpdateLayeredWindow,
                MSG, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_TIMER,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

const WM_REPLACED: u32 = WM_APP;
/// Milliseconds.
const FRAME: u32 = 16;
const FADE: u32 = 140;
const SHOWN: u32 = 2000;
const BACKGROUND: [f32; 3] = [18.0, 19.0, 22.0];
const OPACITY: f32 = 0.94;

/// The notice that is on the screen, which makes room for the next one.
static CURRENT: AtomicIsize = AtomicIsize::new(0);

pub fn show(look: Look) {
    crate::util::aside("notice", move || unsafe { run(&look) });
}

unsafe fn run(look: &Look) {
    let scale = GetDpiForSystem() as f32 / 96.0;
    let Some(picture) = Picture::paint(look, scale) else {
        return;
    };
    let window = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        w!("STATIC"),
        null(),
        WS_POPUP,
        0,
        0,
        picture.size.cx,
        picture.size.cy,
        null_mut(),
        null_mut(),
        null_mut(),
        null(),
    );
    if window.is_null() {
        return;
    }
    SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
    let before = CURRENT.swap(window as isize, SeqCst) as HWND;
    if !before.is_null() {
        PostMessageW(before, WM_REPLACED, 0, 0);
    }
    let place = place(picture.size, scale);
    picture.put(window, place, 0.0);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    let start = Instant::now();
    SetTimer(window, 1, FRAME, None);
    let mut message: MSG = std::mem::zeroed();
    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
        match message.message {
            WM_REPLACED => break,
            WM_TIMER => {
                let now = start.elapsed().as_millis() as u32;
                if now >= SHOWN {
                    break;
                }
                let edge = now.min(SHOWN - now) as f32 / FADE as f32;
                picture.put(window, place, edge.min(1.0));
                // Nothing moves until it goes again.
                let is_still = (FADE..SHOWN - FADE).contains(&now);
                let wait = if is_still { SHOWN - FADE - now } else { FRAME };
                SetTimer(window, 1, wait, None);
            }
            _ => {
                DispatchMessageW(&message);
            }
        }
    }
    let _ = CURRENT.compare_exchange(window as isize, 0, SeqCst, SeqCst);
    DestroyWindow(window);
}

/// The top right corner of the screen with the game.
unsafe fn place(size: SIZE, scale: f32) -> POINT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..std::mem::zeroed()
    };
    let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
    GetMonitorInfoW(monitor, &mut info);
    let margin = (20.0 * scale) as i32;
    POINT {
        x: info.rcMonitor.right - size.cx - margin,
        y: info.rcMonitor.top + margin,
    }
}

/// The finished notice, in a bitmap that Windows can put on the screen.
struct Picture {
    canvas: HDC,
    bitmap: *mut core::ffi::c_void,
    size: SIZE,
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.canvas);
            DeleteObject(self.bitmap);
        }
    }
}

impl Picture {
    unsafe fn paint(look: &Look, scale: f32) -> Option<Self> {
        let canvas = CreateCompatibleDC(null_mut());
        let font = CreateFontW(
            -(15.0 * scale) as i32,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            ANTIALIASED_QUALITY.into(),
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(canvas, font);
        let mut text: Vec<u16> = look.text.encode_utf16().collect();
        let mut bounds: RECT = std::mem::zeroed();
        let style = DT_SINGLELINE | DT_NOPREFIX | DT_LEFT;
        let count = text.len() as i32;
        DrawTextW(
            canvas,
            text.as_mut_ptr(),
            count,
            &mut bounds,
            style | DT_CALCRECT,
        );
        let size = SIZE {
            cx: bounds.right + (56.0 * scale) as i32,
            cy: (44.0 * scale) as i32,
        };
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(canvas, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        if bitmap.is_null() {
            DeleteObject(font);
            DeleteDC(canvas);
            return None;
        }
        SelectObject(canvas, bitmap);
        SetBkMode(canvas, TRANSPARENT as i32);
        SetTextColor(canvas, 0x00FF_FFFF as COLORREF);
        let mut area = RECT {
            left: (40.0 * scale) as i32,
            top: 0,
            right: size.cx,
            bottom: size.cy,
        };
        DrawTextW(
            canvas,
            text.as_mut_ptr(),
            count,
            &mut area,
            style | DT_VCENTER,
        );
        GdiFlush();
        SelectObject(canvas, old);
        SelectObject(canvas, bitmap);
        DeleteObject(font);
        let count = (size.cx * size.cy) as usize;
        let pixels = std::slice::from_raw_parts_mut(pixels.cast::<[u8; 4]>(), count);
        compose(pixels, size.cx as usize, scale, look);
        Some(Self {
            canvas,
            bitmap,
            size,
        })
    }

    unsafe fn put(&self, window: HWND, place: POINT, opacity: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let origin = POINT { x: 0, y: 0 };
        UpdateLayeredWindow(
            window,
            null_mut(),
            &place,
            &self.size,
            self.canvas,
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        );
    }
}

/// How much of a pixel at this distance from an edge is covered.
fn covered(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Puts a rounded background and a dot under the white text that is there. Windows wants blue, green
/// and red multiplied by the opacity, and then the opacity.
fn compose(pixels: &mut [[u8; 4]], width: usize, scale: f32, look: &Look) {
    let height = pixels.len() / width;
    let radius = 12.0 * scale;
    let (across, down) = (width as f32 / 2.0, height as f32 / 2.0);
    let dot = if look.is_problem {
        [0xE5, 0x54, 0x4B]
    } else {
        look.accent
    };
    for (at, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = ((at % width) as f32 + 0.5, (at / width) as f32 + 0.5);
        let beyond = |place: f32, half: f32| ((place - half).abs() - half + radius).max(0.0);
        let corner = beyond(x, across).hypot(beyond(y, down)) - radius;
        let box_alpha = covered(corner) * OPACITY;
        let in_dot = covered((x - 22.0 * scale).hypot(y - down) - 5.0 * scale);
        let text = f32::from(pixel[1]) / 255.0;
        for (channel, value) in pixel.iter_mut().take(3).enumerate() {
            let mut color = BACKGROUND[2 - channel];
            color += (f32::from(dot[2 - channel]) - color) * in_dot;
            color += (242.0 - color) * text;
            *value = (color * box_alpha).round() as u8;
        }
        pixel[3] = (box_alpha * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> Look {
        Look {
            text: "Clip saved · 0:30".into(),
            accent: [0xE8, 0xA4, 0x01],
            is_problem: false,
        }
    }

    #[test]
    fn corners_are_clear_and_the_dot_has_the_accent() {
        let mut pixels = vec![[0u8; 4]; 200 * 44];
        compose(&mut pixels, 200, 1.0, &look());
        assert_eq!(pixels[0], [0; 4]);
        let dot = pixels[22 * 200 + 22];
        assert!(dot[2] > 200 && dot[0] < 20, "{dot:?}");
        assert!(pixels
            .iter()
            .all(|p| p[..3].iter().all(|c| *c <= p[3].max(1))));
    }

    #[test]
    fn it_can_be_painted() {
        let picture = unsafe { Picture::paint(&look(), 1.5) }.unwrap();
        assert!(picture.size.cx > 120 && picture.size.cy == 66);
    }
}
