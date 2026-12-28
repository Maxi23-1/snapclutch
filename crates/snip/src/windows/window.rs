//! A window that never gets the focus and has no look of its own.

use super::screen::Bitmap;
use crate::area::{Point, Rect};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::PCWSTR,
    w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK},
            Gdi::{BitBlt, GetDC, ReleaseDC, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, SRCCOPY},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

/// Goes with everything that belongs to it. Only for the thread that made it.
pub struct Window(pub HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        _ => DefWindowProcW(window, message, w, l),
    }
}

impl Window {
    /// `hidden` keeps it out of recordings and shared screens.
    pub fn new(
        class: PCWSTR,
        area: Rect,
        style: u32,
        pointer: PCWSTR,
        hidden: bool,
    ) -> io::Result<Self> {
        unsafe {
            let module = GetModuleHandleW(null());
            let about = WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), pointer),
                lpszClassName: class,
                ..std::mem::zeroed()
            };
            // Fails if it is there already, which is just as well.
            RegisterClassW(&about);
            let window = CreateWindowExW(
                style | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Snapclutch"),
                WS_POPUP,
                area.left,
                area.top,
                area.width(),
                area.height(),
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error());
            }
            if hidden {
                SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            }
            Ok(Self(window))
        }
    }

    pub fn show(&self) {
        unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    /// Windows shows nothing of it until this ends, so there is never an empty one.
    pub fn cloak(&self, on: bool) {
        let on = i32::from(on);
        unsafe {
            DwmSetWindowAttribute(
                self.0,
                DWMWA_CLOAK as u32,
                (&raw const on).cast(),
                size_of::<i32>() as u32,
            )
        };
    }

    pub fn put(&self, bitmap: &Bitmap, area: Rect) {
        unsafe {
            let canvas = GetDC(self.0);
            let (width, height) = (area.width(), area.height());
            BitBlt(
                canvas,
                area.left,
                area.top,
                width,
                height,
                bitmap.canvas,
                area.left,
                area.top,
                SRCCOPY,
            );
            ReleaseDC(self.0, canvas);
        }
    }

    /// For a layered window: the whole picture, with what is transparent in it.
    pub fn put_clear(&self, bitmap: &Bitmap, at: Point, opacity: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (at, start) = (POINT { x: at.x, y: at.y }, POINT { x: 0, y: 0 });
        let size = SIZE {
            cx: bitmap.width,
            cy: bitmap.height,
        };
        unsafe {
            UpdateLayeredWindow(
                self.0,
                null_mut(),
                &at,
                &size,
                bitmap.canvas,
                &start,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }
}
