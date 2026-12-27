//! Names and icons that Windows programs carry in their file.

use std::{ffi::c_void, path::Path};
use windows::{
    core::{Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP,
        },
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
            SIIGBF_THUMBNAILONLY,
        },
    },
};

const ICON_SIZE: i32 = 128;

/// A picture of a video or of another picture, made by Windows. PNG.
pub fn thumbnail(path: &Path, width: u32) -> Option<Vec<u8>> {
    image(path, width as i32, SIIGBF_THUMBNAILONLY)
}

/// What the program calls itself, such as "Google Chrome".
pub fn description(path: &Path) -> Option<String> {
    unsafe {
        let path = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, info.as_mut_ptr() as *mut c_void).ok()?;
        let query = |name: &str| {
            let (mut value, mut length) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(
                info.as_ptr() as *const c_void,
                &HSTRING::from(name),
                &mut value,
                &mut length,
            );
            (found.as_bool() && length > 0).then_some(value)
        };
        let languages = query(r"\VarFileInfo\Translation")?;
        let [language, page] = (languages as *const [u16; 2]).read_unaligned();
        let text = |name: &str| {
            let text = query(&format!(r"\StringFileInfo\{language:04x}{page:04x}\{name}"))?;
            let text = PCWSTR(text as *const u16).to_string().ok()?;
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        // The product is "Discord" where the file is "Discord Helper (Media Engine)". Only what
        // comes with Windows calls its product Windows.
        text("ProductName")
            .filter(|name| !name.contains("Windows"))
            .or_else(|| text("FileDescription"))
    }
}

/// The program's icon as a PNG file.
pub fn icon(path: &Path) -> Option<Vec<u8>> {
    image(path, ICON_SIZE, SIIGBF_ICONONLY)
}

fn image(path: &Path, size: i32, kind: SIIGBF) -> Option<Vec<u8>> {
    // The shell wants COM, and commands run on threads that may not have it.
    let path = HSTRING::from(path);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let bitmap = shell_bitmap(&path, size, kind).ok()?;
        let picture = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (width, height, pixels) = picture?;
        encode(width, height, &pixels)
    })
    .join()
    .ok()?
}

unsafe fn shell_bitmap(path: &HSTRING, size: i32, kind: SIIGBF) -> Result<HBITMAP> {
    let item: IShellItemImageFactory = SHCreateItemFromParsingName(path, None)?;
    item.GetImage(SIZE { cx: size, cy: size }, kind)
}

/// Width, height and RGBA from the top.
unsafe fn pixels(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut shape = BITMAP::default();
    let read = GetObjectW(
        bitmap.into(),
        size_of::<BITMAP>() as i32,
        Some(&mut shape as *mut _ as *mut c_void),
    );
    if read == 0 {
        return None;
    }
    let (width, height) = (shape.bmWidth, shape.bmHeight.abs());
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let screen = GetDC(None);
    let lines = GetDIBits(
        screen,
        bitmap,
        0,
        height as u32,
        Some(pixels.as_mut_ptr() as *mut c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    if lines == 0 {
        return None;
    }
    let has_alpha = pixels.iter().skip(3).step_by(4).any(|alpha| *alpha != 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [blue, green, red, alpha] = *pixel;
        let alpha = if has_alpha { alpha } else { 255 };
        // The shell multiplies colours by their alpha.
        let plain = |colour: u8| (colour as u32 * 255 / (alpha.max(1) as u32)).min(255) as u8;
        *pixel = [plain(red), plain(green), plain(blue), alpha];
    }
    Some((width as u32, height as u32, pixels))
}

fn encode(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(pixels).ok()?;
    writer.finish().ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_program_every_windows_has() {
        let path = Path::new(r"c:\windows\explorer.exe");
        assert!(description(path).is_some_and(|name| !name.is_empty()));
        assert!(icon(path).is_some_and(|file| file.starts_with(b"\x89PNG")));
    }
}
