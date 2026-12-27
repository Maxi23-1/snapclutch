//! Pictures that the window drew: text, because it has the fonts.

use std::{collections::HashMap, io::Cursor, sync::Arc};

/// Straight alpha, four bytes for each pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// Its pixels for each pixel of the canvas.
    pub density: f32,
    pub rgba: Vec<u8>,
}

impl Raster {
    pub fn from_png(png: &[u8], density: f32) -> Result<Self, String> {
        let wrong = |error: png::DecodingError| error.to_string();
        let mut decoder = png::Decoder::new(Cursor::new(png));
        decoder.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        let mut reader = decoder.read_info().map_err(wrong)?;
        let (width, height) = reader.info().size();
        if width.max(height) > crate::tidy::LARGEST {
            return Err(format!("{width}x{height} is too large"));
        }
        let mut bytes = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or("the picture is too large")?
        ];
        let frame = reader.next_frame(&mut bytes).map_err(wrong)?;
        bytes.truncate(frame.buffer_size());
        let rgba = match frame.color_type {
            png::ColorType::Rgba => bytes,
            png::ColorType::GrayscaleAlpha => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[grey, alpha]| [grey, grey, grey, alpha])
                .collect(),
            other => return Err(format!("{other:?} has no alpha")),
        };
        Ok(Self {
            width,
            height,
            density: if density.is_finite() {
                density.clamp(0.05, 20.0)
            } else {
                1.0
            },
            rgba,
        })
    }
}

/// All pictures that the window left for an export, by the id of the clip and the frame of the clip.
#[derive(Clone, Default)]
pub struct Rasters {
    clips: HashMap<String, Vec<(u64, Arc<Raster>)>>,
}

impl Rasters {
    pub fn set(&mut self, clip: &str, frame: u64, raster: Raster) {
        let frames = self.clips.entry(clip.to_owned()).or_default();
        let raster = Arc::new(raster);
        match frames.binary_search_by_key(&frame, |it| it.0) {
            Ok(at) => frames[at].1 = raster,
            Err(at) => frames.insert(at, (frame, raster)),
        }
    }

    /// The pictures of a clip are old once its text has changed.
    pub fn forget(&mut self, clip: &str) {
        self.clips.remove(clip);
    }

    pub fn clear(&mut self) {
        self.clips.clear();
    }

    /// Each picture is shown until the next one.
    pub fn at(&self, clip: &str, frame: u64) -> Option<&Arc<Raster>> {
        let frames = self.clips.get(clip)?;
        let next = frames.partition_point(|it| it.0 <= frame);
        frames.get(next.saturating_sub(1)).map(|it| &it.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_shown_until_the_next_one() {
        let raster = |width| Raster {
            width,
            height: 1,
            density: 1.0,
            rgba: vec![0; width as usize * 4],
        };
        let mut rasters = Rasters::default();
        rasters.set("a", 10, raster(2));
        rasters.set("a", 0, raster(1));
        let width = |frame| rasters.at("a", frame).map(|raster| raster.width);
        assert_eq!(
            [width(0), width(9), width(10), width(99)],
            [Some(1), Some(1), Some(2), Some(2)]
        );
        assert!(rasters.at("b", 0).is_none());
    }

    #[test]
    fn broken_pictures_are_no_crash() {
        assert!(Raster::from_png(b"not a png", 1.0).is_err());
        assert!(Raster::from_png(&[], f32::NAN).is_err());
    }
}
