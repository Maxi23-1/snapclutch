use crate::area::Rect;
use std::io;

/// A picture in memory: blue, green, red and one more byte for each pixel, from the top. That is how Windows has them.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// The last byte says how opaque a pixel is. Otherwise it means nothing.
    pub has_alpha: bool,
}

impl Picture {
    /// The part of a larger picture that `area` covers. It has to be inside.
    pub fn cut(pixels: &[u8], width: usize, area: Rect) -> Self {
        let (left, columns) = (area.left as usize * 4, area.width() as usize * 4);
        let rows = pixels.chunks_exact(width * 4);
        let rows = rows.skip(area.top as usize).take(area.height() as usize);
        let mut part = Vec::with_capacity(columns * area.height() as usize);
        rows.for_each(|row| part.extend_from_slice(&row[left..left + columns]));
        Self {
            width: area.width() as u32,
            height: area.height() as u32,
            pixels: part,
            has_alpha: false,
        }
    }

    /// As a PNG. Somebody waits for it, so it is a little larger and done many times sooner.
    pub fn png(&self) -> io::Result<Vec<u8>> {
        let (color, pixels) = if self.has_alpha {
            let pixels = self.each(|[blue, green, red, alpha]| [red, green, blue, alpha]);
            (png::ColorType::Rgba, pixels)
        } else {
            let pixels = self.each(|[blue, green, red, _]| [red, green, blue]);
            (png::ColorType::Rgb, pixels)
        };
        let mut file = Vec::with_capacity(pixels.len() / 3);
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(file)
    }

    fn each<const N: usize>(&self, turn: impl Fn([u8; 4]) -> [u8; N]) -> Vec<u8> {
        let mut turned = vec![0; self.pixels.len() / 4 * N];
        let pixels = self.pixels.as_chunks::<4>().0;
        for (to, from) in turned.as_chunks_mut::<N>().0.iter_mut().zip(pixels) {
            *to = turn(*from);
        }
        turned
    }

    pub fn from_png(file: &[u8]) -> io::Result<Self> {
        let limits = png::Limits { bytes: 1 << 30 };
        let mut decoder = png::Decoder::new_with_limits(io::Cursor::new(file), limits);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let too_large =
            || io::Error::new(io::ErrorKind::InvalidData, "a picture that is too large");
        let mut data = vec![0; reader.output_buffer_size().ok_or_else(too_large)?];
        let frame = reader.next_frame(&mut data)?;
        data.truncate(frame.buffer_size());
        let channels = frame.color_type.samples();
        let pixels = data.chunks_exact(channels).flat_map(|pixel| match *pixel {
            [grey] => [grey, grey, grey, 255],
            [grey, alpha] => [grey, grey, grey, alpha],
            [red, green, blue] => [blue, green, red, 255],
            [red, green, blue, alpha, ..] => [blue, green, red, alpha],
            [] => [0; 4],
        });
        Ok(Self {
            width: frame.width,
            height: frame.height,
            pixels: pixels.collect(),
            has_alpha: matches!(channels, 2 | 4),
        })
    }

    /// A bitmap as Windows programs exchange it: a header, then blue, green and red from the bottom. What is
    /// transparent becomes white, because most of them would show it black.
    pub fn dib(&self) -> Vec<u8> {
        const HEADER: usize = 40;
        let (width, height) = (self.width as usize, self.height as usize);
        let line = (width * 3).next_multiple_of(4);
        let mut dib = vec![0; HEADER + line * height];
        let (header, body) = dib.split_at_mut(HEADER);
        header[0..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
        header[4..8].copy_from_slice(&self.width.to_le_bytes());
        header[8..12].copy_from_slice(&self.height.to_le_bytes());
        header[12..14].copy_from_slice(&1u16.to_le_bytes());
        header[14..16].copy_from_slice(&24u16.to_le_bytes());
        header[20..24].copy_from_slice(&((line * height) as u32).to_le_bytes());
        let rows = self.pixels.chunks_exact(width.max(1) * 4).rev();
        for (to, from) in body.chunks_exact_mut(line.max(1)).zip(rows) {
            let from = from.as_chunks::<4>().0;
            for (to, from) in to.as_chunks_mut::<3>().0.iter_mut().zip(from) {
                *to = if self.has_alpha {
                    let alpha = u32::from(from[3]);
                    let over =
                        |part: u8| ((u32::from(part) * alpha + 255 * (255 - alpha)) / 255) as u8;
                    [over(from[0]), over(from[1]), over(from[2])]
                } else {
                    [from[0], from[1], from[2]]
                };
            }
        }
        dib
    }

    /// Smaller, by the average of what falls together, so that text stays readable. Never larger.
    pub fn shrunk(&self, width: u32, height: u32) -> Self {
        let (width, height) = (width.clamp(1, self.width), height.clamp(1, self.height));
        let edge = |at: u32, of: u32, from: u32| {
            (u64::from(at) * u64::from(from) / u64::from(of)) as usize
        };
        let source = self.pixels.as_chunks::<4>().0;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let rows = edge(y, height, self.height)..edge(y + 1, height, self.height);
            for x in 0..width {
                let columns = edge(x, width, self.width)..edge(x + 1, width, self.width);
                let mut sum = [0u64; 4];
                for row in rows.clone() {
                    let start = row * self.width as usize;
                    for pixel in &source[start + columns.start..start + columns.end] {
                        sum.iter_mut()
                            .zip(pixel)
                            .for_each(|(sum, part)| *sum += u64::from(*part));
                    }
                }
                let count = (rows.len() * columns.len()) as u64;
                pixels.extend(sum.map(|sum| (sum / count) as u8));
            }
        }
        Self {
            width,
            height,
            pixels,
            has_alpha: self.has_alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pixel is different.
    fn picture(width: u32, height: u32) -> Picture {
        let pixels = (0..width * height)
            .flat_map(|at| [at as u8, (at / 3) as u8, 200 - (at % 90) as u8, 255]);
        Picture {
            width,
            height,
            pixels: pixels.collect(),
            has_alpha: false,
        }
    }

    #[test]
    fn a_part_is_cut_out() {
        let whole = picture(7, 5);
        let part = Picture::cut(&whole.pixels, 7, Rect::new(2, 1, 5, 3));
        assert_eq!((part.width, part.height), (3, 2));
        assert_eq!(part.pixels[..4], whole.pixels[(7 + 2) * 4..][..4]);
        assert_eq!(part.pixels[12..16], whole.pixels[(14 + 2) * 4..][..4]);
    }

    #[test]
    fn png_keeps_every_pixel() {
        let before = picture(33, 9);
        assert_eq!(Picture::from_png(&before.png().unwrap()).unwrap(), before);
        let mut clear = picture(5, 4);
        clear.has_alpha = true;
        clear.pixels[3] = 40;
        assert_eq!(Picture::from_png(&clear.png().unwrap()).unwrap(), clear);
        assert!(Picture::from_png(b"no picture").is_err());
    }

    #[test]
    fn bitmaps_stand_on_their_head_and_fill_up_lines() {
        let picture = picture(3, 2);
        let dib = picture.dib();
        assert_eq!(dib.len(), 40 + 2 * 12);
        assert_eq!(dib[14], 24);
        // The last line comes first.
        assert_eq!(dib[40..43], picture.pixels[12..15]);
        assert_eq!(dib[52..55], picture.pixels[0..3]);
    }

    #[test]
    fn transparent_parts_become_white_in_bitmaps() {
        let clear = Picture {
            width: 2,
            height: 1,
            pixels: vec![0, 0, 0, 0, 10, 20, 30, 255],
            has_alpha: true,
        };
        assert_eq!(clear.dib()[40..46], [255, 255, 255, 10, 20, 30]);
    }

    #[test]
    fn shrinking_takes_the_average() {
        let mut picture = picture(4, 2);
        picture.pixels.fill(0);
        picture.pixels[..8].fill(200);
        let small = picture.shrunk(2, 1);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.pixels, [100, 100, 100, 100, 0, 0, 0, 0]);
        assert_eq!(picture.shrunk(100, 100), picture);
    }
}
