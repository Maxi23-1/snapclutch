//! Writes a picture from the graphics card as PNG.

use super::{d3d::describe, system::other, video::Shot};
use crate::CaptureError;
use std::{fs::File, io::BufWriter, path::Path, time::Duration};
use windows::Win32::Graphics::{
    Direct3D11::{D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ},
    Dxgi::{Common::DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_ERROR_WAS_STILL_DRAWING},
};

pub fn write(shot: &Shot, path: &Path) -> Result<(), CaptureError> {
    let size = describe(&shot.texture);
    let pixels = unsafe { read(shot) }.map_err(other)?;
    let failed = |error: String| CaptureError::Other(error);
    let file = File::create(path).map_err(|error| failed(error.to_string()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), size.Width, size.Height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // The player presses a key in the middle of a game. A fifth less would take twice as long.
    encoder.set_compression(png::Compression::Fastest);
    let write = |mut encoder: png::Writer<BufWriter<File>>| {
        encoder.write_image_data(&pixels)?;
        encoder.finish()
    };
    encoder
        .write_header()
        .and_then(write)
        .map_err(|error| failed(error.to_string()))
}

/// Red, green and blue from the top. Transparency is left out, because windows sometimes fill it with nonsense.
unsafe fn read(shot: &Shot) -> windows::core::Result<Vec<u8>> {
    let size = describe(&shot.texture);
    let context = &shot.device.context;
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
        std::thread::sleep(Duration::from_millis(1));
    }
    let (width, height) = (size.Width as usize, size.Height as usize);
    let mut pixels = vec![0; width * height * 3];
    for (row, pixels) in pixels.chunks_exact_mut(width * 3).enumerate() {
        let pixels = pixels.as_chunks_mut::<3>().0;
        let start = (map.pData as *const u8).add(row * map.RowPitch as usize);
        if size.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            let line = std::slice::from_raw_parts(start as *const [u16; 4], width);
            let white = 80.0 / shot.white.max(80.0);
            for (pixel, source) in pixels.iter_mut().zip(line) {
                *pixel = tone(source, white);
            }
        } else {
            let line = std::slice::from_raw_parts(start as *const [u8; 4], width);
            for (pixel, [blue, green, red, _]) in pixels.iter_mut().zip(line) {
                *pixel = [*red, *green, *blue];
            }
        }
    }
    context.Unmap(&shot.texture, 0);
    Ok(pixels)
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
