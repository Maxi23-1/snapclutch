//! The number of a frame, drawn into the picture so that a recording can be compared with what the game showed.
//!
//! 32 black or white blocks in a row: 24 bits of the number and 8 bits that prove it was read correctly. The row is
//! drawn twice, because some recorders put a notice into a corner.

/// Side of a block in a picture of 1080 lines. Large enough to survive any sensible compression.
pub const BLOCK: usize = 16;
pub const WIDTH: usize = BLOCK * 32;
pub const LEFT: usize = 64;
/// Upper edges of the two rows.
pub const ROWS: [usize; 2] = [0, 1024];

const NUMBER: u32 = 0x00ff_ffff;

fn check(number: u32) -> u32 {
    // Any mix does, as long as neighbours differ and an all black or all white row is wrong.
    (number.wrapping_mul(0x9e37_79b1) >> 24) ^ 0x5a
}

pub fn encode(number: u32) -> u32 {
    let number = number & NUMBER;
    check(number) << 24 | number
}

pub fn decode(bits: u32) -> Option<u32> {
    let number = bits & NUMBER;
    (bits >> 24 == check(number)).then_some(number)
}

/// Reads a row of blocks from its brightness, `WIDTH` by `BLOCK` pixels.
pub fn read(pixels: &[u8]) -> Option<u32> {
    let mut bits = 0;
    for block in 0..32 {
        // The edges are blurred by compression.
        let mut sum = 0;
        for y in 4..BLOCK - 4 {
            for x in 4..BLOCK - 4 {
                sum += u32::from(pixels[y * WIDTH + block * BLOCK + x]);
            }
        }
        let mean = sum / ((BLOCK - 8) * (BLOCK - 8)) as u32;
        bits |= u32::from(mean > 127) << block;
    }
    decode(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(bits: u32) -> Vec<u8> {
        let one = |at: usize| match bits >> (at % WIDTH / BLOCK) & 1 {
            // Not quite black and white, as in a video.
            0 => 30,
            _ => 220,
        };
        (0..WIDTH * BLOCK).map(one).collect()
    }

    #[test]
    fn a_number_survives_drawing() {
        for number in [0, 1, 2, 1234, 65_535, 9_999_999] {
            assert_eq!(read(&draw(encode(number))), Some(number));
        }
    }

    #[test]
    fn other_pictures_are_not_a_number() {
        assert_eq!(decode(0), None);
        assert_eq!(decode(u32::MAX), None);
        assert_eq!(decode(encode(77) ^ 1), None);
        assert_eq!(read(&vec![128; WIDTH * BLOCK]), None);
    }
}
