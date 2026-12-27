//! Desktop Duplication: whole monitors, also while a program has them in exclusive full screen. It draws no
//! border on Windows 10, but leaves the mouse pointer to us.

use super::{Frame, Hold, Missing, Pointer, Source};
use crate::{
    size::Rect,
    windows::{
        d3d::{describe, output_of, Device},
        system::{from_ticks, now, Event},
    },
};
use std::sync::Arc;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{E_FAIL, POINT},
        Graphics::{
            Direct3D11::*,
            Dxgi::{
                Common::{
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
                    DXGI_MODE_ROTATION_IDENTITY, DXGI_SAMPLE_DESC,
                },
                IDXGIOutput1, IDXGIOutput5, IDXGIOutputDuplication, DXGI_ERROR_WAIT_TIMEOUT,
                DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
                DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR,
                DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR,
                DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME,
            },
            Gdi::HMONITOR,
        },
    },
};

pub struct Duplication {
    device: Device,
    duplication: IDXGIOutputDuplication,
    cursor: bool,
    holds: bool,
    shape: Option<ID3D11Texture2D>,
    position: POINT,
    visible: bool,
    /// Used again for every new shape.
    shape_data: Vec<u8>,
}

impl Duplication {
    /// Fails if the monitor belongs to another graphics card than the device.
    pub fn new(device: &Device, monitor: HMONITOR, cursor: bool, hdr: bool) -> Result<Self> {
        let output = output_of(&device.adapter.adapter, monitor).ok_or(E_FAIL)?;
        let duplication = unsafe {
            match output.cast::<IDXGIOutput5>() {
                Ok(output) => {
                    let formats = if hdr {
                        [DXGI_FORMAT_R16G16B16A16_FLOAT]
                    } else {
                        [DXGI_FORMAT_B8G8R8A8_UNORM]
                    };
                    output.DuplicateOutput1(&device.device, 0, &formats)
                }
                Err(_) => output
                    .cast::<IDXGIOutput1>()?
                    .DuplicateOutput(&device.device),
            }
        }?;
        // A turned monitor comes unturned. The other way to capture does that work already.
        let rotation = unsafe { duplication.GetDesc() }.Rotation;
        if rotation.0 > DXGI_MODE_ROTATION_IDENTITY.0 {
            return Err(E_FAIL.into());
        }
        Ok(Self {
            device: device.clone(),
            duplication,
            cursor,
            holds: false,
            shape: None,
            position: POINT::default(),
            visible: false,
            shape_data: Vec::new(),
        })
    }

    fn give_back(&mut self) {
        if std::mem::take(&mut self.holds) {
            let _ = unsafe { self.duplication.ReleaseFrame() };
        }
    }

    fn follow_pointer(&mut self, info: &DXGI_OUTDUPL_FRAME_INFO) -> Result<()> {
        if info.LastMouseUpdateTime == 0 {
            return Ok(());
        }
        self.visible = info.PointerPosition.Visible.as_bool();
        self.position = info.PointerPosition.Position;
        if info.PointerShapeBufferSize == 0 {
            return Ok(());
        }
        self.shape_data
            .resize(info.PointerShapeBufferSize as usize, 0);
        let mut shape = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
        let mut needed = 0;
        unsafe {
            self.duplication.GetFramePointerShape(
                self.shape_data.len() as u32,
                self.shape_data.as_mut_ptr().cast(),
                &mut needed,
                &mut shape,
            )
        }?;
        let (width, height, pixels) = draw_pointer(&shape, &self.shape_data);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: width * 4,
            ..Default::default()
        };
        self.shape = None;
        unsafe {
            self.device
                .device
                .CreateTexture2D(&desc, Some(&data), Some(&mut self.shape))
        }
    }
}

/// Makes blue, green, red and alpha of the three kinds of pointers. Some old ones turn the picture below them
/// around, which transparency cannot do. Black is close enough for a text cursor.
fn draw_pointer(shape: &DXGI_OUTDUPL_POINTER_SHAPE_INFO, data: &[u8]) -> (u32, u32, Vec<u8>) {
    let kind = shape.Type as i32;
    let one_bit = kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0;
    // Two masks are stacked.
    let height = if one_bit {
        shape.Height / 2
    } else {
        shape.Height
    };
    let (width, pitch) = (shape.Width as usize, shape.Pitch as usize);
    let mut pixels = Vec::with_capacity(width * height as usize * 4);
    for row in 0..height as usize {
        for column in 0..width {
            let pixel = if one_bit {
                let bit = |row: usize| {
                    let byte = data.get(row * pitch + column / 8).copied().unwrap_or(0);
                    byte >> (7 - column % 8) & 1 == 1
                };
                match (bit(row), bit(row + height as usize)) {
                    (false, false) => [0, 0, 0, 255],
                    (false, true) => [255; 4],
                    (true, false) => [0; 4],
                    (true, true) => [0, 0, 0, 255],
                }
            } else {
                let at = row * pitch + column * 4;
                let read = data.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
                let [blue, green, red, alpha] = read.unwrap_or([0u8; 4]);
                if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 {
                    match (alpha, blue | green | red) {
                        (0, _) => [blue, green, red, 255],
                        (_, 0) => [0; 4],
                        _ => [0, 0, 0, 255],
                    }
                } else {
                    debug_assert_eq!(kind, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0);
                    [blue, green, red, alpha]
                }
            };
            pixels.extend_from_slice(&pixel);
        }
    }
    (shape.Width, height, pixels)
}

impl Source for Duplication {
    fn arrival(&self) -> Option<Arc<Event>> {
        None
    }

    fn take(&mut self, milliseconds: u32) -> std::result::Result<Frame, Missing> {
        // Held until now, because while it is held Windows does not copy what comes in between.
        self.give_back();
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        let taken = unsafe {
            self.duplication
                .AcquireNextFrame(milliseconds, &mut info, &mut resource)
        };
        match taken {
            Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Err(Missing::Nothing),
            taken => taken?,
        }
        self.holds = true;
        if self.cursor {
            self.follow_pointer(&info)?;
        }
        // Only the pointer moved, which is worth a picture if it is seen.
        if info.LastPresentTime == 0 && !self.cursor {
            return Err(Missing::Nothing);
        }
        let texture: ID3D11Texture2D =
            resource.ok_or(windows::core::Error::from(E_FAIL))?.cast()?;
        let size = describe(&texture);
        let pointer = match (&self.shape, self.cursor && self.visible) {
            (Some(shape), true) => Some(Pointer {
                texture: shape.clone(),
                left: self.position.x,
                top: self.position.y,
            }),
            _ => None,
        };
        let ticks = info.LastPresentTime.max(info.LastMouseUpdateTime);
        Ok(Frame {
            texture,
            crop: Rect::of(size.Width, size.Height),
            time: if ticks > 0 { from_ticks(ticks) } else { now() },
            pointer,
            _hold: Hold::Source,
        })
    }
}

impl Drop for Duplication {
    fn drop(&mut self) {
        self.give_back();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_cursor_becomes_visible() {
        // 8 by 1 pixels: black, white, transparent, turned around, and four times transparent.
        let shape = DXGI_OUTDUPL_POINTER_SHAPE_INFO {
            Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 as u32,
            Width: 8,
            Height: 2,
            Pitch: 1,
            ..Default::default()
        };
        let (width, height, pixels) = draw_pointer(&shape, &[0b0011_1111, 0b0101_0000]);
        assert_eq!((width, height), (8, 1));
        let pixels: Vec<[u8; 4]> = pixels.as_chunks::<4>().0.to_vec();
        assert_eq!(pixels[0], [0, 0, 0, 255]);
        assert_eq!(pixels[1], [255; 4]);
        assert_eq!(pixels[2], [0; 4]);
        assert_eq!(pixels[3], [0, 0, 0, 255]);
        assert_eq!(pixels[4], [0; 4]);
    }
}
