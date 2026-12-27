//! Writes a picture from the graphics card as PNG, with the encoder that Windows has.

use super::{d3d::describe, video::Shot};
use std::{path::Path, time::Duration};
use windows::{
    core::{Interface, Result, HSTRING},
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::{
            Direct3D11::{D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ},
            Dxgi::{Common::DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_ERROR_WAS_STILL_DRAWING},
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};

/// Needs COM on the calling thread.
pub fn write(shot: &Shot, path: &Path) -> Result<()> {
    let size = describe(&shot.texture);
    let context = &shot.device.context;
    let mut pixels = Vec::with_capacity((size.Width * size.Height * 3) as usize);
    unsafe {
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // Waiting inside of the call would hold up the recording, which shares the device.
        while let Err(error) = context.Map(
            &shot.texture,
            0,
            D3D11_MAP_READ,
            D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
            Some(&mut map),
        ) {
            if error.code() != DXGI_ERROR_WAS_STILL_DRAWING {
                return Err(error);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // Without transparency, which windows sometimes fill with nonsense.
        for row in 0..size.Height as usize {
            let start = (map.pData as *const u8).add(row * map.RowPitch as usize);
            if size.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                let line =
                    std::slice::from_raw_parts(start as *const [u16; 4], size.Width as usize);
                for pixel in line {
                    let [red, green, blue] = tone(pixel, 80.0 / shot.white.max(80.0));
                    pixels.extend_from_slice(&[blue, green, red]);
                }
            } else {
                let line = std::slice::from_raw_parts(start as *const [u8; 4], size.Width as usize);
                for pixel in line {
                    pixels.extend_from_slice(&pixel[..3]);
                }
            }
        }
        context.Unmap(&shot.texture, 0);

        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = factory.CreateStream()?;
        file.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&file, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame: IWICBitmapFrameEncode = frame.unwrap().cast()?;
        frame.Initialize(None)?;
        frame.SetSize(size.Width, size.Height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(size.Height, size.Width * 3, &pixels)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// A half precision number. HDR pictures have nothing below zero that a normal screen could show.
fn half(bits: u16) -> f32 {
    let (exponent, fraction) = (bits >> 10 & 31, (bits & 1023) as f32 / 1024.0);
    match (bits >> 15, exponent) {
        (1, _) => 0.0,
        (_, 0) => fraction * 2f32.powi(-14),
        _ => (1.0 + fraction) * 2f32.powi(exponent as i32 - 15),
    }
}

/// The same as `tone` in `convert.hlsl`, so that a screenshot looks like the recording.
fn tone(pixel: &[u16; 4], white: f32) -> [u8; 3] {
    const KNEE: f32 = 0.75;
    let colour = [pixel[0], pixel[1], pixel[2]].map(|bits| half(bits) * white);
    let peak = colour.iter().fold(0.0f32, |peak, part| peak.max(*part));
    let scale = if peak > KNEE {
        (KNEE + (1.0 - KNEE) * (1.0 - ((KNEE - peak) / (1.0 - KNEE)).exp())) / peak
    } else {
        1.0
    };
    colour.map(|part| {
        let part = part * scale;
        let part = if part < 0.0031308 {
            part * 12.92
        } else {
            1.055 * part.powf(1.0 / 2.4) - 0.055
        };
        (part * 255.0).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_pixels_become_normal_ones() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0x3800), 0.5);
        assert_eq!(half(0xbc00), 0.0);
        // Half of the white of normal programs stays, and ten times white is white.
        assert_eq!(tone(&[0x3800, 0x3800, 0, 0], 1.0), [188, 188, 0]);
        assert_eq!(tone(&[0x4900; 4], 1.0), [255; 3]);
    }
}
