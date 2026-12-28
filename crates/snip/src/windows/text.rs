//! Text on a bitmap, in the font of the system.

use super::screen::Bitmap;
use crate::{area::Rect, paint::Color};
use windows_sys::{
    core::PCWSTR,
    w,
    Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            CreateFontW, DeleteObject, DrawTextW, SelectObject, SetBkMode, SetTextColor,
            CLEARTYPE_NATURAL_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CALCRECT,
            DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD,
            HDC, HFONT, OUT_DEFAULT_PRECIS, TRANSPARENT,
        },
    },
};

pub struct Font(HFONT);

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

impl Font {
    /// For words. The system finds other fonts for what this one does not have.
    pub fn words(size: f32) -> Self {
        Self::new(w!("Segoe UI"), size, FW_SEMIBOLD)
    }

    /// Small pictures for buttons, which Windows 10 and 11 both have.
    pub fn icons(size: f32) -> Self {
        Self::new(w!("Segoe MDL2 Assets"), size, FW_NORMAL)
    }

    fn new(name: PCWSTR, size: f32, weight: u32) -> Self {
        Self(unsafe {
            CreateFontW(
                -size.round() as i32,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                // The other kind of smooth letters is not smooth in small sizes.
                CLEARTYPE_NATURAL_QUALITY,
                0,
                name,
            )
        })
    }

    fn with(&self, canvas: HDC, text: &str, area: &mut RECT, style: u32) {
        if text.is_empty() {
            // Windows would look at the first letter anyway.
            return;
        }
        let mut text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let before = SelectObject(canvas, self.0);
            SetBkMode(canvas, TRANSPARENT as i32);
            let style = style | DT_SINGLELINE | DT_NOPREFIX;
            DrawTextW(canvas, text.as_mut_ptr(), text.len() as i32, area, style);
            SelectObject(canvas, before);
        }
    }

    /// Width and height.
    pub fn measure(&self, bitmap: &Bitmap, text: &str) -> (i32, i32) {
        let mut area: RECT = unsafe { std::mem::zeroed() };
        self.with(bitmap.canvas, text, &mut area, DT_LEFT | DT_CALCRECT);
        (area.right, area.bottom)
    }

    pub fn draw(&self, bitmap: &Bitmap, text: &str, area: Rect, color: Color, centered: bool) {
        let [red, green, blue] = color.map(u32::from);
        unsafe { SetTextColor(bitmap.canvas, blue << 16 | green << 8 | red) };
        let mut area = RECT {
            left: area.left,
            top: area.top,
            right: area.right,
            bottom: area.bottom,
        };
        let side = if centered { DT_CENTER } else { DT_LEFT };
        self.with(bitmap.canvas, text, &mut area, side | DT_VCENTER);
    }
}
