//! Turns the wide colors of an HDR screen into those of a picture. The same curve as `tone` in
//! `crates/capture/src/windows/convert.hlsl`, so that a snip looks like a recording, but from tables: the user waits.

/// A half precision number. HDR pictures have nothing below zero that a normal screen could show.
fn half(bits: u16) -> f32 {
    let (exponent, fraction) = (bits >> 10 & 31, (bits & 1023) as f32 / 1024.0);
    match (bits >> 15, exponent) {
        (1, _) => 0.0,
        (_, 0) => fraction * 2f32.powi(-14),
        _ => (1.0 + fraction) * 2f32.powi(exponent as i32 - 15),
    }
}

/// Finer than one step of the result in every part of the curve.
const STEPS: usize = 1 << 14;
/// Every number that is not below zero and not infinite.
const NUMBERS: usize = 31 << 10;

pub struct Tone {
    /// Each number in the light of normal programs, by its bits.
    light: Vec<f32>,
    /// What a pixel is multiplied with, by the bits of its brightest part.
    scale: Vec<f32>,
    /// From light to the value in a picture.
    curve: Vec<u8>,
}

impl Tone {
    /// `white` is how bright the screen shows the white of normal programs, in nits.
    pub fn new(white: f32) -> Self {
        const KNEE: f32 = 0.75;
        let white = 80.0 / white.max(80.0);
        let light: Vec<f32> = (0..NUMBERS).map(|bits| half(bits as u16) * white).collect();
        let squeeze = |peak: &f32| {
            if *peak > KNEE {
                (KNEE + (1.0 - KNEE) * (1.0 - ((KNEE - peak) / (1.0 - KNEE)).exp())) / peak
            } else {
                1.0
            }
        };
        let curve = |at: usize| {
            let light = at as f32 / STEPS as f32;
            let value = if light < 0.0031308 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
            (value * 255.0).round() as u8
        };
        Self {
            scale: light.iter().map(squeeze).collect(),
            light,
            curve: (0..=STEPS).map(curve).collect(),
        }
    }

    /// Red, green, blue and alpha as half precision numbers into blue, green and red.
    pub fn line(&self, from: &[[u16; 4]], to: &mut [[u8; 4]]) {
        for ([red, green, blue, _], to) in from.iter().zip(to) {
            let [blue, green, red] = [*blue, *green, *red].map(|bits| {
                let is_negative = bits >> 15 == 1;
                if is_negative {
                    0
                } else {
                    usize::from(bits).min(NUMBERS - 1)
                }
            });
            // Larger numbers have larger bits.
            let scale = self.scale[blue.max(green).max(red)] * STEPS as f32;
            let part =
                |bits: usize| self.curve[((self.light[bits] * scale + 0.5) as usize).min(STEPS)];
            *to = [part(blue), part(green), part(red), 255];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(pixel: [u16; 4], white: f32) -> [u8; 3] {
        let mut to = [[0; 4]];
        Tone::new(white).line(&[pixel], &mut to);
        let [blue, green, red, _] = to[0];
        [red, green, blue]
    }

    #[test]
    fn normal_programs_keep_their_colors_and_the_sun_is_white() {
        assert_eq!(half(0x3C00), 1.0);
        // Half of white, on a screen that shows white as bright as the format says.
        assert_eq!(tone([0x3800, 0x3800, 0, 0], 80.0), [188, 188, 0]);
        // The same on a brighter screen, where 1.0 is half of white.
        assert_eq!(tone([0x3C00, 0, 0x3C00, 0], 160.0), [188, 0, 188]);
        assert_eq!(tone([0x4900; 4], 80.0), [255; 3]);
        assert_eq!(tone([0x7C00, 0x7C00, 0x7C00, 0], 80.0), [255; 3]);
        assert_eq!(tone([0x8000 | 0x3C00, 0, 0, 0], 80.0), [0; 3]);
    }

    #[test]
    fn brighter_never_gets_darker() {
        let steps = (0..NUMBERS as u16).step_by(97).map(tone_grey);
        let steps: Vec<u8> = steps.collect();
        assert!(steps.is_sorted());
    }

    fn tone_grey(bits: u16) -> u8 {
        thread_local!(static TONE: Tone = Tone::new(200.0));
        TONE.with(|tone| {
            let mut to = [[0; 4]];
            tone.line(&[[bits; 4]], &mut to);
            to[0][0]
        })
    }
}
