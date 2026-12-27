/// Builds MP4 boxes. A box gets its size when its closure is done.
#[derive(Default)]
pub struct Boxes(pub Vec<u8>);

impl Boxes {
    pub fn nest(&mut self, kind: &[u8; 4], fill: impl FnOnce(&mut Self)) {
        let start = self.0.len();
        self.u32(0);
        self.bytes(kind);
        fill(self);
        let size = (self.0.len() - start) as u32;
        self.0[start..start + 4].copy_from_slice(&size.to_be_bytes());
    }

    /// A box with version and flags.
    pub fn full(&mut self, kind: &[u8; 4], version: u8, flags: u32, fill: impl FnOnce(&mut Self)) {
        self.nest(kind, |b| {
            b.u32((version as u32) << 24 | flags);
            fill(b);
        });
    }

    pub fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    pub fn u16(&mut self, value: u16) {
        self.bytes(&value.to_be_bytes());
    }
    pub fn u32(&mut self, value: u32) {
        self.bytes(&value.to_be_bytes());
    }
    pub fn u64(&mut self, value: u64) {
        self.bytes(&value.to_be_bytes());
    }
    /// 32 bits in version 0 of a box, 64 bits in version 1.
    pub fn sized(&mut self, version: u8, value: u64) {
        if version == 0 {
            self.u32(value as u32);
        } else {
            self.u64(value);
        }
    }
    pub fn bytes(&mut self, value: &[u8]) {
        self.0.extend_from_slice(value);
    }
    pub fn zeros(&mut self, count: usize) {
        self.0.resize(self.0.len() + count, 0);
    }
}

/// The version that a box needs for these times.
pub fn version_for(times: &[u64]) -> u8 {
    times.iter().any(|&t| t > u32::MAX as u64) as u8
}
