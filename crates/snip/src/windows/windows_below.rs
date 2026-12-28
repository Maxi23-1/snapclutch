//! The windows on the screen, so that a click can take one.

use super::screen::rect;
use crate::area::Rect;
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
    UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongPtrW, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    },
};

/// Smaller ones are helpers that nobody sees.
const SMALLEST: i32 = 12;

/// Where they are, from the front to the back.
pub fn all() -> Vec<Rect> {
    unsafe extern "system" fn note(window: HWND, found: LPARAM) -> BOOL {
        let found = &mut *(found as *mut Vec<Rect>);
        found.extend(place(window));
        1
    }
    let mut found = Vec::new();
    unsafe { EnumWindows(Some(note), &mut found as *mut _ as LPARAM) };
    found
}

/// Without the invisible border that windows are held at. `None` if the user cannot see or click it.
unsafe fn place(window: HWND) -> Option<Rect> {
    if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
        return None;
    }
    let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
    if style & WS_EX_TRANSPARENT != 0 {
        // Clicks go through it, as with the overlays of chats and graphics drivers.
        return None;
    }
    if style & WS_EX_LAYERED != 0 {
        let (mut color, mut alpha, mut flags) = (0, 255, 0);
        GetLayeredWindowAttributes(window, &mut color, &mut alpha, &mut flags);
        if flags & LWA_ALPHA != 0 && alpha == 0 {
            return None;
        }
    }
    let ask = |what, answer: *mut core::ffi::c_void, size: usize| {
        DwmGetWindowAttribute(window, what as u32, answer, size as u32) >= 0
    };
    // Windows keeps programs from the store and those on other desktops around, but does not show them.
    let mut cloaked = 0u32;
    if ask(DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>()) && cloaked != 0 {
        return None;
    }
    let mut name = [0u16; 32];
    let length = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    if matches!(name.as_str(), "Progman" | "WorkerW") {
        // The desktop itself. A click there takes the monitor.
        return None;
    }
    let mut bounds: RECT = std::mem::zeroed();
    if !ask(
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&raw mut bounds).cast(),
        size_of::<RECT>(),
    ) {
        return None;
    }
    let place = rect(bounds);
    (place.width() >= SMALLEST && place.height() >= SMALLEST).then_some(place)
}
