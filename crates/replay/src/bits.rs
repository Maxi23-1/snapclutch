/// Reads bits from the front, highest first. Behind the end there are only zeros, and [`Bits::overrun`] tells.
pub struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn bit(&mut self) -> bool {
        let byte = self.data.get(self.at / 8).copied().unwrap_or(0);
        let bit = byte >> (7 - self.at % 8) & 1;
        self.at += 1;
        bit == 1
    }

    /// At most 32 bits.
    pub fn read(&mut self, count: u32) -> u32 {
        (0..count).fold(0, |value, _| value << 1 | self.bit() as u32)
    }

    pub fn skip(&mut self, count: usize) {
        self.at += count;
    }

    /// Exp-Golomb code, `ue(v)` in H.264 and HEVC.
    pub fn golomb(&mut self) -> u32 {
        let mut zeros = 0;
        while !self.bit() {
            zeros += 1;
            if zeros == 32 {
                return u32::MAX;
            }
        }
        ((1u64 << zeros) - 1 + self.read(zeros) as u64) as u32
    }

    pub fn overrun(&self) -> bool {
        self.at > self.data.len() * 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_golomb_codes() {
        // 1, 010, 011, 00100, 00101 and one bit left
        let mut bits = Bits::new(&[0b1010_0110, 0b0100_0010, 0b1000_0000]);
        assert_eq!([0; 5].map(|_| bits.golomb()), [0, 1, 2, 3, 4]);
        assert!(!bits.overrun());
        bits.read(8);
        assert!(bits.overrun());
    }
}
