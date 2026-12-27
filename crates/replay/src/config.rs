//! The boxes that tell a decoder how to start: `avcC`, `hvcC`, `av1C`, `esds` and `dOps`.

use crate::{bits::Bits, boxes::Boxes, nal, nal::Headers};
use snapclutch_core::Codec;

/// `None` when the headers make no sense.
pub fn video(headers: &Headers) -> Option<Boxes> {
    let mut out = Boxes::default();
    match headers.codec {
        Codec::H264 => avc(headers, &mut out)?,
        Codec::Hevc => hevc(headers, &mut out)?,
        Codec::Av1 => av1(headers, &mut out)?,
    }
    Some(out)
}

/// Without the bytes that keep start codes out of the data.
fn unescape(unit: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(unit.len());
    for (i, &byte) in unit.iter().enumerate() {
        if byte != 3 || i < 2 || unit[i - 2..i] != [0, 0] {
            out.push(byte);
        }
    }
    out
}

fn set(out: &mut Boxes, unit: &[u8]) {
    out.u16(unit.len() as u16);
    out.bytes(unit);
}

fn avc(headers: &Headers, out: &mut Boxes) -> Option<()> {
    let sequences: Vec<_> = headers.of_type(7).collect();
    let pictures: Vec<_> = headers.of_type(8).collect();
    let plain = unescape(sequences.first()?);
    let [_, profile, compatible, level, rest @ ..] = &plain[..] else {
        return None;
    };
    out.nest(b"avcC", |b| {
        b.bytes(&[1, *profile, *compatible, *level]);
        // Lengths have four bytes.
        b.u8(0xff);
        b.u8(0xe0 | sequences.len() as u8);
        sequences.iter().for_each(|s| set(b, s));
        b.u8(pictures.len() as u8);
        pictures.iter().for_each(|s| set(b, s));
        if matches!(profile, 100 | 110 | 122 | 144 | 244) {
            let mut bits = Bits::new(rest);
            bits.golomb();
            let chroma = bits.golomb();
            if chroma == 3 {
                bits.bit();
            }
            b.u8(0xfc | chroma as u8);
            b.u8(0xf8 | bits.golomb() as u8);
            b.u8(0xf8 | bits.golomb() as u8);
            b.u8(0);
        }
    });
    Some(())
}

fn hevc(headers: &Headers, out: &mut Boxes) -> Option<()> {
    let plain = unescape(headers.of_type(33).next()?);
    let profile_and_level = plain.get(3..15)?;
    let mut bits = Bits::new(&plain[2..]);
    bits.skip(4);
    let more_layers = bits.read(3);
    let nested = bits.bit();
    bits.skip(96);
    let present: Vec<_> = (0..more_layers).map(|_| (bits.bit(), bits.bit())).collect();
    if more_layers > 0 {
        bits.skip(2 * (8 - more_layers as usize));
    }
    for (profile, level) in present {
        bits.skip(profile as usize * 88 + level as usize * 8);
    }
    bits.golomb();
    let chroma = bits.golomb();
    if chroma == 3 {
        bits.bit();
    }
    bits.golomb();
    bits.golomb();
    if bits.bit() {
        (0..4).for_each(|_| _ = bits.golomb());
    }
    let (luma_depth, chroma_depth) = (bits.golomb(), bits.golomb());
    if bits.overrun() {
        return None;
    }
    out.nest(b"hvcC", |b| {
        b.u8(1);
        b.bytes(profile_and_level);
        b.u16(0xf000);
        b.u8(0xfc);
        b.u8(0xfc | chroma as u8);
        b.u8(0xf8 | luma_depth as u8);
        b.u8(0xf8 | chroma_depth as u8);
        b.u16(0);
        b.u8((more_layers as u8 + 1) << 3 | (nested as u8) << 2 | 3);
        b.u8(3);
        for kind in [32, 33, 34] {
            let sets: Vec<_> = headers.of_type(kind).collect();
            b.u8(0x80 | kind);
            b.u16(sets.len() as u16);
            sets.iter().for_each(|s| set(b, s));
        }
    });
    Some(())
}

fn av1(headers: &Headers, out: &mut Boxes) -> Option<()> {
    let unit = headers.of_type(1).next()?;
    let payload = &unit[nal::obu_payload(unit)?];
    let mut b = Bits::new(payload);
    let profile = b.read(3);
    b.bit();
    let reduced = b.bit();
    let (mut level, mut tier) = (0, false);
    if reduced {
        level = b.read(5);
    } else {
        let mut delay_bits = None;
        if b.bit() {
            b.skip(64);
            if b.bit() {
                b.golomb();
            }
            if b.bit() {
                delay_bits = Some(b.read(5) as usize + 1);
                b.skip(42);
            }
        }
        let display_delay = b.bit();
        for point in 0..=b.read(5) {
            b.skip(12);
            let this_level = b.read(5);
            let this_tier = this_level > 7 && b.bit();
            if point == 0 {
                (level, tier) = (this_level, this_tier);
            }
            if let Some(count) = delay_bits {
                if b.bit() {
                    b.skip(2 * count + 1);
                }
            }
            if display_delay && b.bit() {
                b.skip(4);
            }
        }
    }
    let (width_bits, height_bits) = (b.read(4) as usize + 1, b.read(4) as usize + 1);
    b.skip(width_bits + height_bits);
    if !reduced && b.bit() {
        b.skip(7);
    }
    b.skip(3);
    if !reduced {
        b.skip(4);
        let order_hint = b.bit();
        if order_hint {
            b.skip(2);
        }
        let screen_content = b.bit() || b.bit();
        if screen_content && !b.bit() {
            b.bit();
        }
        if order_hint {
            b.skip(3);
        }
    }
    b.skip(3);
    let high = b.bit();
    let twelve = profile == 2 && high && b.bit();
    let mono = profile != 1 && b.bit();
    let colors = if b.bit() { b.read(24) } else { 0x020202 };
    let (mut sub_x, mut sub_y, mut position) = (true, true, 0);
    if mono {
        b.bit();
    } else if colors == 0x010d00 {
        (sub_x, sub_y) = (false, false);
    } else {
        b.bit();
        (sub_x, sub_y) = match profile {
            0 => (true, true),
            1 => (false, false),
            _ if twelve => {
                let x = b.bit();
                (x, x && b.bit())
            }
            _ => (true, false),
        };
        if sub_x && sub_y {
            position = b.read(2);
        }
    }
    if b.overrun() {
        return None;
    }
    let flags = [tier, high, twelve, mono, sub_x, sub_y];
    let flags = flags.iter().fold(0, |all, &f| all << 1 | f as u8);
    out.nest(b"av1C", |b| {
        b.bytes(&[
            0x81,
            (profile << 5 | level) as u8,
            flags << 2 | position as u8,
            0,
        ]);
        b.bytes(unit);
    });
    Some(())
}

/// `esds` for AAC.
pub fn aac(specific: &[u8], bitrate: u32, out: &mut Boxes) {
    let specific = &specific[..specific.len().min(64)];
    let len = specific.len() as u8;
    out.full(b"esds", 0, 0, |b| {
        b.bytes(&[3, 23 + len, 0, 0, 0]);
        b.bytes(&[4, 15 + len, 0x40, 0x15, 0, 0, 0]);
        b.u32(bitrate);
        b.u32(bitrate);
        b.bytes(&[5, len]);
        b.bytes(specific);
        b.bytes(&[6, 1, 2]);
    });
}

/// `dOps` for Opus. The numbers in OpusHead are little endian, here they are big endian.
pub fn opus(head: &[u8], channels: u16, rate: u32, out: &mut Boxes) {
    let head = head.strip_prefix(b"OpusHead").unwrap_or(head);
    out.nest(b"dOps", |b| {
        b.u8(0);
        if let [_, count, skip0, skip1, r0, r1, r2, r3, gain0, gain1, mapping @ ..] = head {
            b.u8(*count);
            b.bytes(&[*skip1, *skip0, *r3, *r2, *r1, *r0, *gain1, *gain0]);
            match mapping {
                [] | [0, ..] => b.u8(0),
                table => b.bytes(&table[..table.len().min(2 + *count as usize + 1)]),
            }
        } else {
            b.u8(channels as u8);
            b.u16(0);
            b.u32(rate);
            b.u16(0);
            b.u8(0);
        }
    });
}
