mod card;
mod clipboard;
mod drop;
mod keys;
mod overlay;
mod panel;
mod screen;
mod text;
mod wide;
mod window;
mod windows_below;

pub use card::preview;
pub use clipboard::{copy, paste};
pub use overlay::{cancel, snip};
pub use panel::{panel, refresh_panel};

use crate::{area::Rect, Picture, Shot, Snip};
use screen::{freeze, monitors, nearest, rect, use_real_pixels, Bitmap};
use std::io;
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowRect},
};

#[link(name = "gdi32", kind = "raw-dylib")]
extern "system" {
    /// Whether some program draws to a whole screen without Windows in between.
    fn D3DKMTCheckExclusiveOwnership() -> BOOL;
}

fn is_exclusive() -> bool {
    unsafe { D3DKMTCheckExclusiveOwnership() != 0 }
}

fn front() -> Rect {
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        GetWindowRect(GetForegroundWindow(), &mut area);
        rect(area)
    }
}

pub fn monitor_id(name: &str) -> String {
    let mut letters = [0; 32];
    let own = name.encode_utf16().take(31);
    letters
        .iter_mut()
        .zip(own)
        .for_each(|(to, from)| *to = from);
    screen::id_of(&letters)
}

/// The window in front covers its whole monitor, as games do.
fn is_full_screen() -> bool {
    let front = front();
    nearest(&monitors(), front.middle())
        .is_some_and(|monitor| front.common(&monitor.area) == monitor.area)
}

pub fn is_special_screen() -> bool {
    is_exclusive() || !wide::monitors().is_empty()
}

/// Without its title and border.
fn inside(window: u64) -> Option<Rect> {
    let window = window as usize as HWND;
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        let mut corner: POINT = std::mem::zeroed();
        if GetClientRect(window, &mut area) == 0 || ClientToScreen(window, &mut corner) == 0 {
            return None;
        }
        let area = rect(area).moved(corner.x, corner.y);
        (!area.is_empty()).then_some(area)
    }
}

pub fn is_covered(window: u64) -> bool {
    use_real_pixels();
    let handle = window as usize as HWND;
    let is_in_front = unsafe { GetForegroundWindow() } == handle;
    !is_in_front && inside(window).is_some_and(|inside| windows_below::is_covered(handle, inside))
}

pub fn shoot(shot: Shot) -> io::Result<Snip> {
    use_real_pixels();
    let monitors = monitors();
    let monitor = nearest(&monitors, front().middle())
        .ok_or(io::ErrorKind::NotFound)?
        .area;
    let area = match shot {
        Shot::Screen => monitor,
        Shot::Window(window) => inside(window).ok_or(io::ErrorKind::NotFound)?,
    };
    let whole = |bitmap: &Bitmap, area: Rect| Snip {
        picture: Picture::cut(
            bitmap.pixels().as_flattened(),
            bitmap.width as usize,
            Rect::new(0, 0, area.width(), area.height()),
        ),
        area,
    };
    if is_exclusive() {
        let wide = wide::at(monitor).ok_or(io::ErrorKind::NotFound)?;
        let mut bitmap = Bitmap::new(monitor.width(), monitor.height())?;
        wide.copy_to(
            &mut bitmap,
            Rect::new(0, 0, monitor.width(), monitor.height()),
        )?;
        return Ok(whole(&bitmap, monitor));
    }
    let (screen, ()) = freeze(Some(area), |_| Ok(()))?;
    Ok(whole(&screen.bitmap, screen.area))
}
