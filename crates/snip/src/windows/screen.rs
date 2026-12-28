//! Takes the picture of all screens.

use super::wide;
use crate::area::{Point, Rect};
#[cfg(test)]
use crate::Picture;
use std::{io, ptr::null_mut};
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::{LPARAM, RECT},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayDevicesW,
        EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, DIB_RGB_COLORS, DISPLAY_DEVICEW, HBITMAP, HDC, HGDIOBJ, HMONITOR,
        MONITORINFOEXW, SRCCOPY,
    },
    UI::HiDpi::{
        GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        MDT_EFFECTIVE_DPI,
    },
    UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
};

/// A bitmap that both GDI and we can draw on.
pub struct Bitmap {
    pub canvas: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut [u8; 4],
    pub width: i32,
    pub height: i32,
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.canvas, self.before);
            DeleteDC(self.canvas);
            DeleteObject(self.bitmap);
        }
    }
}

impl Bitmap {
    pub fn new(width: i32, height: i32) -> io::Result<Self> {
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Less than zero puts the first line on top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let canvas = CreateCompatibleDC(null_mut());
            let mut pixels = null_mut();
            let bitmap =
                CreateDIBSection(canvas, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() {
                let error = io::Error::last_os_error();
                DeleteDC(canvas);
                return Err(error);
            }
            Ok(Self {
                canvas,
                bitmap,
                before: SelectObject(canvas, bitmap),
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        unsafe {
            // GDI collects its work, and what it was told before has to be there now.
            GdiFlush();
            std::slice::from_raw_parts(self.pixels, (self.width * self.height) as usize)
        }
    }

    pub fn pixels_mut(&mut self) -> &mut [[u8; 4]] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, (self.width * self.height) as usize)
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub area: Rect,
    /// Without the taskbar.
    pub free: Rect,
    /// 1.0 is 96 dots per inch.
    pub scale: f32,
    /// Such as `\\.\DISPLAY1`, with zeros behind it.
    pub name: [u16; 32],
}

/// All screens at one moment.
pub struct Screen {
    /// Around all monitors. The main one starts at 0, so this can start below that.
    pub area: Rect,
    pub monitors: Vec<Monitor>,
    pub bitmap: Bitmap,
}

pub fn rect(rect: RECT) -> Rect {
    Rect::new(rect.left, rect.top, rect.right, rect.bottom)
}

/// Windows tells and takes real pixels on this thread from now on, on every monitor.
pub fn use_real_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        let found = &mut *(found as *mut Vec<Monitor>);
        let mut all: MONITORINFOEXW = std::mem::zeroed();
        all.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut all).cast()) != 0 {
            let info = all.monitorInfo;
            let (mut dpi, mut same) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            found.push(Monitor {
                area: rect(info.rcMonitor),
                free: rect(info.rcWork),
                scale: dpi as f32 / 96.0,
                name: all.szDevice,
            });
        }
        1
    }
    let mut found: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(note),
            &mut found as *mut _ as LPARAM,
        )
    };
    found
}

/// The path of the monitor behind a name such as `\\.\DISPLAY1`, which stays the same after a restart. The recorder takes
/// it as its id. The name itself if there is none.
pub fn id_of(name: &[u16; 32]) -> String {
    let text = |letters: &[u16]| {
        let end = letters.iter().position(|letter| *letter == 0);
        String::from_utf16_lossy(&letters[..end.unwrap_or(letters.len())])
    };
    unsafe {
        let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let found =
            EnumDisplayDevicesW(name.as_ptr(), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME);
        let path = text(&device.DeviceID);
        if found != 0 && !path.is_empty() {
            path
        } else {
            text(name)
        }
    }
}

pub fn nearest(monitors: &[Monitor], at: Point) -> Option<&Monitor> {
    let away = |monitor: &&Monitor| {
        let near = at.within(monitor.area);
        i64::from(near.x - at.x).pow(2) + i64::from(near.y - at.y).pow(2)
    };
    monitors.iter().min_by_key(away)
}

/// Takes the picture. `area` is what is needed of it, or everything. Copying is mostly waiting for the graphics card, so
/// `meanwhile` does what else has to be done until then. It hears the area.
pub fn freeze<T>(
    area: Option<Rect>,
    meanwhile: impl FnOnce(Rect) -> io::Result<T>,
) -> io::Result<(Screen, T)> {
    use_real_pixels();
    let monitors = monitors();
    let desktop = monitors
        .iter()
        .fold(Rect::default(), |all, monitor| all.joined(&monitor.area));
    let area = area.map_or(desktop, |area| area.common(&desktop));
    if area.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "there is no screen",
        ));
    }
    // This thread owns it, because it goes with the thread that made it.
    let mut bitmap = Bitmap::new(area.width(), area.height())?;
    let canvas = bitmap.canvas as usize;
    let (made, wide) = std::thread::scope(|threads| {
        // Asking takes a few milliseconds as well.
        let wide = threads.spawn(|| match wants_invented() {
            true => Vec::new(),
            false => wide::monitors(),
        });
        let copied = threads.spawn(move || copy_screen(canvas as HDC, area));
        let made = meanwhile(area);
        copied.join().map_err(|_| io::ErrorKind::Other)??;
        Ok::<_, io::Error>((made?, wide.join().unwrap_or_default()))
    })?;
    if wants_invented() {
        invent(&mut bitmap);
    }
    // The usual way shows the colors of an HDR screen far too bright.
    for monitor in wide {
        let place = monitor.area.moved(-area.left, -area.top);
        if let Err(error) = monitor.copy_to(&mut bitmap, place) {
            eprintln!("snip: an HDR screen keeps its raw colors: {error}");
        }
    }
    let screen = Screen {
        area,
        monitors,
        bitmap,
    };
    Ok((screen, made))
}

/// Whoever tries out a whole program with `SNAPCLUTCH_SOURCE=drawn` never gets a picture of the real screen. The recorder
/// knows this too.
fn wants_invented() -> bool {
    std::env::var("SNAPCLUTCH_SOURCE").is_ok_and(|way| way == "drawn")
}

/// A pattern of large squares.
fn invent(bitmap: &mut Bitmap) {
    let width = bitmap.width as usize;
    for (at, pixel) in bitmap.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (at % width, at / width);
        let light = if (x / 80 + y / 80) % 2 == 0 { 40 } else { 0 };
        *pixel = [
            (x / 16 % 200) as u8 + light,
            (y / 8 % 200) as u8 + light,
            120 + light,
            255,
        ];
    }
}

fn copy_screen(to: HDC, area: Rect) -> io::Result<()> {
    if wants_invented() {
        return Ok(());
    }
    let (width, height) = (area.width(), area.height());
    unsafe {
        let screen = GetDC(null_mut());
        let copied = BitBlt(
            to, 0, 0, width, height, screen, area.left, area.top, SRCCOPY,
        );
        let error = io::Error::last_os_error();
        ReleaseDC(null_mut(), screen);
        if copied == 0 {
            return Err(error);
        }
        // Whatever this thread still has to do belongs to the picture.
        GdiFlush();
    }
    Ok(())
}

/// A desktop that nobody has, for tests. Tests must not take pictures of the real one. `SNAPCLUTCH_DESKTOP` can name a
/// file with the pixels of a nicer one, for the pictures of the guides (`scripts/pictures/snips.ts`).
#[cfg(test)]
pub fn invented(scale: f32) -> Screen {
    let area = Rect::new(0, 0, 1280, 720);
    let mut bitmap = Bitmap::new(area.width(), area.height()).unwrap();
    match std::env::var_os("SNAPCLUTCH_DESKTOP") {
        Some(file) => bitmap
            .pixels_mut()
            .as_flattened_mut()
            .copy_from_slice(&std::fs::read(file).unwrap()),
        None => invent(&mut bitmap),
    }
    let monitor = Monitor {
        area,
        free: area,
        scale,
        name: [0; 32],
    };
    Screen {
        area,
        monitors: vec![monitor],
        bitmap,
    }
}

#[cfg(test)]
impl Bitmap {
    /// Writes it down in the folder for temporary files.
    pub fn keep_look(&self, name: &str) {
        let area = Rect::new(0, 0, self.width, self.height);
        let mut picture = Picture::cut(self.pixels().as_flattened(), self.width as usize, area);
        picture.has_alpha = false;
        let folder = std::env::temp_dir().join("snapclutch-looks");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{name}.png")), picture.png().unwrap()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_monitor_is_found_also_from_outside() {
        let monitor = |area| Monitor {
            area,
            free: area,
            scale: 1.0,
            name: [0; 32],
        };
        let monitors = [
            monitor(Rect::new(0, 0, 1920, 1080)),
            monitor(Rect::new(1920, -300, 4480, 1140)),
        ];
        let left = |x, y| nearest(&monitors, Point::new(x, y)).unwrap().area.left;
        assert_eq!(
            (left(5, 5), left(1920, 0), left(2000, -900), left(-40, 2000)),
            (0, 1920, 1920, 0)
        );
    }

    #[test]
    fn bitmaps_can_be_drawn_on() {
        let mut bitmap = Bitmap::new(4, 3).unwrap();
        bitmap.pixels_mut()[5] = [1, 2, 3, 4];
        assert_eq!(bitmap.pixels()[5], [1, 2, 3, 4]);
        assert_eq!(bitmap.pixels().len(), 12);
    }
}
