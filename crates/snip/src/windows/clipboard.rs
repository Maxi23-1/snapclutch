//! Pictures on the clipboard, as programs expect them: as PNG, which keeps everything, and as a bitmap, which the rest
//! understands. Windows makes the other old forms out of that one.

use super::screen::Bitmap;
use crate::{picture::Picture, Pasted};
use std::{
    io,
    ptr::{null, null_mut},
    thread::sleep,
    time::Duration,
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{GlobalFree, HANDLE, HWND},
        Graphics::Gdi::{
            GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
        },
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_BITMAP, CF_DIB, CF_HDROP, CF_UNICODETEXT},
        },
        UI::{
            Shell::DragQueryFileW,
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
        },
    },
};

/// Other programs look at every change and keep it closed for a moment.
const TRIES: u32 = 40;
const BREAK: Duration = Duration::from_millis(5);

/// The clipboard, while it is ours. It only takes things from somebody with a window.
struct Clipboard(HWND);

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
            DestroyWindow(self.0);
        }
    }
}

fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

impl Clipboard {
    fn open() -> io::Result<Self> {
        unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            for attempt in 1.. {
                if OpenClipboard(window) != 0 {
                    break;
                }
                if attempt == TRIES {
                    let error = io::Error::last_os_error();
                    DestroyWindow(window);
                    return Err(error);
                }
                sleep(BREAK);
            }
            Ok(Self(window))
        }
    }

    fn empty(&self) -> io::Result<()> {
        if unsafe { EmptyClipboard() } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn set(&self, format: u32, bytes: &[u8]) -> io::Result<()> {
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
            let place = GlobalLock(memory).cast::<u8>();
            if place.is_null() {
                return Err(io::Error::last_os_error());
            }
            place.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            GlobalUnlock(memory);
            // From here on it belongs to the system.
            if SetClipboardData(format, memory).is_null() {
                let error = io::Error::last_os_error();
                GlobalFree(memory);
                return Err(error);
            }
        }
        Ok(())
    }

    fn get(&self, format: u32) -> Option<HANDLE> {
        let found = unsafe { GetClipboardData(format) };
        (!found.is_null()).then_some(found)
    }

    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        let memory = self.get(format)?;
        unsafe {
            let place = GlobalLock(memory).cast::<u8>();
            if place.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(place, GlobalSize(memory)).to_vec();
            GlobalUnlock(memory);
            Some(bytes)
        }
    }

    /// Windows makes this one out of whatever kind of bitmap there is.
    fn bitmap(&self) -> Option<Picture> {
        let bitmap = self.get(CF_BITMAP.into())?;
        unsafe {
            let mut about: BITMAP = std::mem::zeroed();
            if GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&raw mut about).cast()) == 0 {
                return None;
            }
            let (width, height) = (about.bmWidth, about.bmHeight.abs());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let canvas = Bitmap::new(1, 1).ok()?;
            let lines = GetDIBits(
                canvas.canvas,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            (lines == height && height > 0).then_some(Picture {
                width: width as u32,
                height: height as u32,
                pixels,
                has_alpha: false,
            })
        }
    }

    /// The file, if exactly one was copied.
    fn file(&self) -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        let files = self.get(CF_HDROP.into())?;
        unsafe {
            if DragQueryFileW(files, u32::MAX, null_mut(), 0) != 1 {
                return None;
            }
            let mut name = vec![0; DragQueryFileW(files, 0, null_mut(), 0) as usize + 1];
            let length = DragQueryFileW(files, 0, name.as_mut_ptr(), name.len() as u32);
            Some(std::ffi::OsString::from_wide(&name[..length as usize]).into())
        }
    }
}

pub fn copy(picture: &Picture, png: &[u8]) -> io::Result<()> {
    // Made before, so that others wait for the clipboard as short as possible.
    let bitmap = picture.dib();
    let clipboard = Clipboard::open()?;
    clipboard.empty()?;
    // Programs take the first form that they know.
    clipboard.set(png_format(), png)?;
    clipboard.set(CF_DIB.into(), &bitmap)
}

pub fn copy_text(text: &str) -> io::Result<()> {
    let text: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let clipboard = Clipboard::open()?;
    clipboard.empty()?;
    clipboard.set(CF_UNICODETEXT.into(), &text)
}

pub fn paste() -> io::Result<Option<Pasted>> {
    let has = |format: u32| unsafe { IsClipboardFormatAvailable(format) } != 0;
    let png = png_format();
    if !has(png) && !has(CF_BITMAP.into()) && !has(CF_HDROP.into()) {
        return Ok(None);
    }
    let (found, bitmap) = {
        let clipboard = Clipboard::open()?;
        let found = clipboard
            .bytes(png)
            .filter(|bytes| bytes.starts_with(b"\x89PNG"))
            .map(Pasted::Png);
        let found = found.or_else(|| clipboard.file().map(Pasted::File));
        let bitmap = if found.is_none() {
            clipboard.bitmap()
        } else {
            None
        };
        (found, bitmap)
    };
    match bitmap {
        Some(bitmap) => Ok(Some(Pasted::Png(bitmap.png()?))),
        None => Ok(found),
    }
}
