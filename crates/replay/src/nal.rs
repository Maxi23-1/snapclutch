//! Takes the stream formats of encoders apart: Annex B for H.264 and HEVC, OBUs for AV1.

use snapclutch_core::Codec;
use std::ops::Range;

/// Calls `found` with each unit between start codes, without zeros at its end.
fn annex_b(data: &[u8], mut found: impl FnMut(Range<usize>)) {
    let Some(mut start) = start_code(data, 0) else {
        return;
    };
    loop {
        start += 3;
        let next = start_code(data, start);
        let mut end = next.unwrap_or(data.len());
        while end > start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > start {
            found(start..end);
        }
        match next {
            Some(next) => start = next,
            None => return,
        }
    }
}

/// Position of the next `00 00 01` from `at` on.
fn start_code(data: &[u8], mut at: usize) -> Option<usize> {
    // Compressed data has few zeros, and the compiler turns the inner test into vector instructions.
    const STEP: usize = 32;
    while at + 3 <= data.len() {
        if let Some(chunk) = data.get(at..at + STEP) {
            if !chunk.iter().fold(false, |zero, &b| zero | (b == 0)) {
                at += STEP;
                continue;
            }
        }
        let end = (at + STEP).min(data.len() - 2);
        if let Some(i) = (at..end).find(|&i| data[i..i + 3] == [0, 0, 1]) {
            return Some(i);
        }
        at = end;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// VPS, SPS or PPS, or an AV1 sequence header.
    Parameters,
    /// Access unit delimiters and filler, which mean nothing in an MP4.
    Useless,
    Other,
}

fn kind(codec: Codec, unit: &[u8]) -> Kind {
    match (
        codec,
        unit[0] & 0x1f,
        unit[0] >> 1 & 0x3f,
        unit[0] >> 3 & 0xf,
    ) {
        (Codec::H264, 7 | 8, ..) => Kind::Parameters,
        (Codec::H264, 9 | 12, ..) => Kind::Useless,
        (Codec::Hevc, _, 32..=34, _) => Kind::Parameters,
        (Codec::Hevc, _, 35 | 38, _) => Kind::Useless,
        (Codec::Av1, _, _, 1) => Kind::Parameters,
        (Codec::Av1, _, _, 2 | 15) => Kind::Useless,
        _ => Kind::Other,
    }
}

/// Calls `found` with each OBU, header included. Stops at damaged data.
fn obus(data: &[u8], mut found: impl FnMut(Range<usize>)) {
    let mut start = 0;
    while start < data.len() {
        let Some(payload) = obu_payload(&data[start..]) else {
            return;
        };
        found(start..start + payload.end);
        start += payload.end;
    }
}

/// Where the payload of the OBU at the start of `data` lies.
pub fn obu_payload(data: &[u8]) -> Option<Range<usize>> {
    let header = *data.first()?;
    let mut at = 1 + (header >> 2 & 1) as usize;
    if header & 2 == 0 {
        return (at <= data.len()).then_some(at..data.len());
    }
    let mut size = 0;
    for i in 0..8 {
        let byte = *data.get(at)?;
        at += 1;
        size |= ((byte & 0x7f) as u64) << (7 * i);
        if byte & 0x80 == 0 {
            break;
        }
    }
    let end = at.checked_add(usize::try_from(size).ok()?)?;
    (end <= data.len()).then_some(at..end)
}

/// A unit of the same type with its size and without layers.
fn sized_obu(header: u8, payload: &[u8]) -> Vec<u8> {
    let mut unit = vec![header & 0x78 | 2];
    let mut rest = payload.len();
    while rest > 0x7f {
        unit.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    unit.push(rest as u8);
    unit.extend_from_slice(payload);
    unit
}

/// The parameter sets of a stream, each without start code.
#[derive(Clone, Debug, PartialEq)]
pub struct Headers {
    pub codec: Codec,
    pub sets: Vec<Vec<u8>>,
}

impl Headers {
    /// Finds them in the encoder's headers or in a key frame. `None` when one is missing.
    pub fn find(codec: Codec, data: &[u8]) -> Option<Self> {
        // An AV1 header may leave out its size, but only the last unit of a picture may do that.
        let own = |unit: &[u8]| match codec {
            Codec::Av1 => obu_payload(unit).map_or(Vec::new(), |p| sized_obu(unit[0], &unit[p])),
            _ => unit.to_vec(),
        };
        let mut sets: Vec<Vec<u8>> = Vec::new();
        let mut add = |range: Range<usize>| {
            let unit = &data[range];
            if kind(codec, unit) == Kind::Parameters {
                let unit = own(unit);
                if !sets.contains(&unit) {
                    sets.push(unit);
                }
            }
        };
        let needed: &[u8] = match codec {
            Codec::H264 => &[7, 8],
            Codec::Hevc => &[32, 33, 34],
            Codec::Av1 => &[1],
        };
        match codec {
            Codec::Av1 => obus(data, &mut add),
            _ => annex_b(data, &mut add),
        }
        let headers = Self { codec, sets };
        let complete = needed.iter().all(|&t| headers.of_type(t).next().is_some());
        complete.then_some(headers)
    }

    /// The sets whose unit type is `wanted`.
    pub fn of_type(&self, wanted: u8) -> impl Iterator<Item = &[u8]> {
        let codec = self.codec;
        self.sets.iter().map(|s| &s[..]).filter(move |s| {
            wanted
                == match codec {
                    Codec::H264 => s[0] & 0x1f,
                    Codec::Hevc => s[0] >> 1 & 0x3f,
                    Codec::Av1 => s[0] >> 3 & 0xf,
                }
        })
    }
}

/// What an MP4 keeps of one encoded picture.
#[derive(Default)]
pub struct Units {
    /// Goes in front of everything else.
    first: Vec<u8>,
    ranges: Vec<Range<usize>>,
    prefixes: Vec<[u8; 4]>,
}

impl Units {
    /// Leaves out what the headers already say. Parameter sets that differ from them stay, because decoders
    /// need them.
    pub fn split(&mut self, headers: &Headers, data: &[u8], key: bool) {
        self.first.clear();
        self.ranges.clear();
        self.prefixes.clear();
        let codec = headers.codec;
        let keep = |unit: &[u8]| match kind(codec, unit) {
            Kind::Useless => false,
            // AV1 wants its sequence header in front of every key frame.
            Kind::Parameters => codec == Codec::Av1 || !headers.sets.iter().any(|s| s == unit),
            Kind::Other => true,
        };
        if codec == Codec::Av1 {
            let mut described = false;
            obus(data, |range| {
                let unit = &data[range.clone()];
                described |= kind(codec, unit) == Kind::Parameters;
                if keep(unit) {
                    self.ranges.push(range);
                }
            });
            if key && !described && !self.ranges.is_empty() {
                self.first.extend_from_slice(&headers.sets[0]);
            }
        } else {
            annex_b(data, |range| {
                if keep(&data[range.clone()]) {
                    self.prefixes.push((range.len() as u32).to_be_bytes());
                    self.ranges.push(range);
                }
            });
        }
    }

    pub fn len(&self) -> usize {
        self.first.len()
            + self.prefixes.len() * 4
            + self.ranges.iter().map(|r| r.len()).sum::<usize>()
    }

    /// The data in the form that goes into the file.
    pub fn pieces<'a>(&'a self, data: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
        let units = self.ranges.iter().enumerate().flat_map(move |(i, range)| {
            let prefix = self.prefixes.get(i).map_or(&[][..], |p| &p[..]);
            [prefix, &data[range.clone()]]
        });
        std::iter::once(&self.first[..]).chain(units)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(codec: Codec, headers: &[u8], data: &[u8]) -> Vec<u8> {
        let mut units = Units::default();
        units.split(&Headers::find(codec, headers).unwrap(), data, true);
        let out = units.pieces(data).flatten().copied().collect::<Vec<_>>();
        assert_eq!(out.len(), units.len());
        out
    }

    #[test]
    fn finds_start_codes_everywhere() {
        for at in 0..100 {
            for tail in [0, 1, 40] {
                let mut data = vec![7; at + 3 + tail];
                data[at..at + 3].copy_from_slice(&[0, 0, 1]);
                assert_eq!(start_code(&data, 0), Some(at), "{at} {tail}");
                assert_eq!(start_code(&data, at + 1), None);
            }
        }
        assert_eq!(start_code(&[0, 0], 0), None);
        assert_eq!(start_code(&[0; 100], 0), None);
    }

    #[test]
    fn packs_h264() {
        let headers = [0, 0, 0, 1, 0x67, 5, 0, 0, 1, 0x68, 6];
        // Delimiter, known sets, a changed picture set, a slice with a zero-heavy inside and trailing zeros.
        let data = [
            &[0, 0, 0, 1, 9, 0x10][..],
            &headers,
            &[0, 0, 1, 0x68, 9],
            &[0, 0, 1, 0x65, 0, 0, 3, 1, 0, 0],
        ]
        .concat();
        assert_eq!(
            packed(Codec::H264, &headers, &data),
            [0, 0, 0, 2, 0x68, 9, 0, 0, 0, 5, 0x65, 0, 0, 3, 1]
        );
        assert!(Headers::find(Codec::H264, &headers[..6]).is_none());
        assert!(Headers::find(Codec::H264, &[]).is_none());
    }

    #[test]
    fn packs_av1() {
        let sequence = [0x0a, 2, 1, 2];
        let data = [
            &[0x12, 0][..],
            &sequence,
            &[0x32, 1, 9],
            &[0x7a, 1, 0],
            &[0x30, 8],
        ]
        .concat();
        let expected = [&sequence[..], &[0x32, 1, 9], &[0x30, 8]].concat();
        assert_eq!(packed(Codec::Av1, &sequence, &data), expected);
        // A key frame without a sequence header gets one, and the size that was left out there.
        let bare = [&[0x08][..], &sequence[2..]].concat();
        let expected = [&sequence[..], &[0x32, 1, 9]].concat();
        assert_eq!(packed(Codec::Av1, &bare, &[0x32, 1, 9]), expected);
        // A size beyond the end is not trusted.
        assert_eq!(packed(Codec::Av1, &sequence, &[0x32, 50, 1]), []);
    }
}
