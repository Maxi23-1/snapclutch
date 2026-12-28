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

/// Whether other windows are in front of a part of one. `inside` is where it is.
pub fn is_covered(window: HWND, inside: Rect) -> bool {
    struct Search {
        window: HWND,
        inside: Rect,
        is_covered: bool,
    }
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        let search = &mut *(search as *mut Search);
        if window == search.window {
            return 0;
        }
        let covers = |place: Rect| hides(&place, &search.inside);
        search.is_covered = place(window).is_some_and(covers);
        // The first one is enough.
        i32::from(!search.is_covered)
    }
    let mut search = Search {
        window,
        inside,
        is_covered: false,
    };
    unsafe { EnumWindows(Some(look), &mut search as *mut _ as LPARAM) };
    search.is_covered
}

/// Whether a window over another one takes enough of it to spoil a picture. The edge of a neighbour does not.
fn hides(place: &Rect, inside: &Rect) -> bool {
    let common = place.common(inside);
    let area = |rect: &Rect| i64::from(rect.width()) * i64::from(rect.height());
    !common.is_empty() && area(&common) * 100 > area(inside)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neighbour_does_not_cover_a_window() {
        let inside = Rect::new(0, 0, 1000, 1000);
        assert!(hides(&Rect::new(-500, 200, 300, 900), &inside));
        assert!(!hides(&Rect::new(998, 0, 2000, 1000), &inside));
        assert!(!hides(&Rect::new(1000, 0, 2000, 1000), &inside));
    }
}
