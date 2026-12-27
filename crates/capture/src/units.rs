//! Containers and Apple's encoder write the length of a unit where the replay expects a start code.

/// Replaces the length of four bytes before each unit with a start code of four bytes. `false` when the
/// lengths make no sense.
pub fn start_codes(data: &mut [u8]) -> bool {
    let mut at = 0;
    while let Some(length) = data.get(at..at + 4) {
        let length = u32::from_be_bytes([length[0], length[1], length[2], length[3]]) as usize;
        data[at..at + 4].copy_from_slice(&[0, 0, 0, 1]);
        at += 4 + length;
    }
    at == data.len()
}

/// Adds a unit with a start code, which is how the replay wants SPS, PPS and VPS.
pub fn add_unit(headers: &mut Vec<u8>, unit: &[u8]) {
    headers.extend([0, 0, 0, 1]);
    headers.extend(unit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_become_start_codes() {
        let mut data = [0, 0, 0, 2, 9, 8, 0, 0, 0, 1, 7];
        assert!(start_codes(&mut data));
        assert_eq!(data, [0, 0, 0, 1, 9, 8, 0, 0, 0, 1, 7]);
        assert!(!start_codes(&mut [0, 0, 0, 9, 1]));
        assert!(!start_codes(&mut [0, 0, 0, 1, 1, 0]));
    }
}
