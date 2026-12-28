//! Reads the table of an MP4 or MOV file, which knows the time and size of every picture. FFmpeg could say the same,
//! but it reads all pictures for that. This takes a few milliseconds, and it gives up on everything unusual.

use super::packets::Packet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Tables of recordings that last hours are smaller than this.
const LARGEST: u64 = 64 << 20;

/// The pictures of the track that is number `stream` in the file, in the order in which they are stored.
pub fn read(path: &Path, stream: u32) -> Option<Vec<Packet>> {
    let movie = find_movie(&mut File::open(path).ok()?)?;
    let track = children(&movie, b"trak").nth(stream as usize)?;
    let media = child(track, b"mdia")?;
    if child(media, b"hdlr")?.get(8..12)? != b"vide" {
        return None;
    }
    let tick = 1.0 / f64::from(scale(child(media, b"mdhd")?)?);
    let shift = match child(track, b"edts").and_then(|edits| child(edits, b"elst")) {
        Some(edits) => shift(edits, tick, scale(child(&movie, b"mvhd")?)?)?,
        None => 0.0,
    };
    let table = child(child(media, b"minf")?, b"stbl")?;

    let sizes = child(table, b"stsz")?;
    let (same, count) = (number(sizes, 4)?, number(sizes, 8)? as usize);
    if count == 0 || count > sizes.len() && same == 0 {
        return None;
    }
    let mut packets: Vec<Packet> = (0..count)
        .map(|index| {
            let bytes = match same {
                0 => number(sizes, 12 + 4 * index)?,
                same => same,
            };
            Some(Packet {
                at: 0.0,
                bytes: f64::from(bytes),
                key: false,
            })
        })
        .collect::<Option<_>>()?;

    let mut now = 0u64;
    let mut lengths = runs(child(table, b"stts")?)?;
    for packet in &mut packets {
        packet.at = now as f64;
        now += u64::from(lengths.next()?);
    }
    if let Some(offsets) = child(table, b"ctts") {
        for (packet, offset) in packets.iter_mut().zip(runs(offsets)?) {
            // Version 0 has no sign, but nobody means two billion.
            packet.at += f64::from(offset as i32);
        }
    }
    for packet in &mut packets {
        packet.at = packet.at * tick + shift;
    }
    match child(table, b"stss") {
        Some(keys) => {
            for index in 0..number(keys, 4)? as usize {
                let place = number(keys, 8 + 4 * index)? as usize;
                packets.get_mut(place.checked_sub(1)?)?.key = true;
            }
        }
        None => packets.iter_mut().for_each(|packet| packet.key = true),
    }
    Some(packets)
}

fn find_movie(file: &mut File) -> Option<Vec<u8>> {
    let end = file.metadata().ok()?.len();
    let mut at = 0;
    let mut movie = None;
    while at + 8 <= end {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8]).ok()?;
        let (size, start) = match number(&head, 0)? {
            0 => (end - at, 8),
            1 => {
                file.read_exact(&mut head[8..]).ok()?;
                (u64::from_be_bytes(head[8..].try_into().ok()?), 16)
            }
            size => (u64::from(size), 8),
        };
        match &head[4..8] {
            // The table does not know what is in the fragments behind it.
            b"moof" => return None,
            b"moov" if size < LARGEST => {
                let mut data = vec![0; size.checked_sub(start)? as usize];
                file.read_exact(&mut data).ok()?;
                movie = Some(data);
            }
            _ => {}
        }
        at = at.checked_add(size.max(8))?;
    }
    movie
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// What is inside of all boxes with this name.
fn children<'a>(data: &'a [u8], name: &'a [u8; 4]) -> impl Iterator<Item = &'a [u8]> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let size = number(data, at)? as usize;
        let inside = data.get(at + 4..at.checked_add(size)?)?;
        at += size.max(8);
        Some((inside.get(..4)?, inside.get(4..)?))
    })
    .filter(move |(kind, _)| kind == name)
    .map(|(_, inside)| inside)
}

fn child<'a>(data: &'a [u8], name: &'a [u8; 4]) -> Option<&'a [u8]> {
    children(data, name).next()
}

/// Ticks per second, out of `mvhd` or `mdhd`.
fn scale(data: &[u8]) -> Option<u32> {
    let place = if *data.first()? == 1 { 20 } else { 12 };
    number(data, place).filter(|scale| *scale > 0)
}

/// Seconds to add to every time. A list may begin with a pause, and then with the place where the track starts.
fn shift(edits: &[u8], tick: f64, movie_scale: u32) -> Option<f64> {
    let long = *edits.first()? == 1;
    let count = number(edits, 4)? as usize;
    let mut shift = 0.0;
    for index in 0..count {
        let (length, start) = match long {
            false => {
                let at = 8 + 12 * index;
                let start = number(edits, at + 4)? as i32;
                (f64::from(number(edits, at)?), i64::from(start))
            }
            true => {
                let at = 8 + 20 * index;
                let wide = |at| {
                    Some(u64::from(number(edits, at)?) << 32 | u64::from(number(edits, at + 4)?))
                };
                (wide(at)? as f64, wide(at + 8)? as i64)
            }
        };
        match start {
            -1 => shift += length / f64::from(movie_scale),
            start if index + 1 == count => return Some(shift - start as f64 * tick),
            // A real edit.
            _ => return None,
        }
    }
    Some(shift)
}

/// Values that are stored with the number of times that they are repeated.
fn runs(data: &[u8]) -> Option<impl Iterator<Item = u32> + '_> {
    let count = number(data, 4)? as usize;
    let run =
        move |index: usize| Some((number(data, 8 + 8 * index)?, number(data, 12 + 8 * index)?));
    let runs = (0..count).map_while(run);
    Some(runs.flat_map(|(times, value)| std::iter::repeat_n(value, times as usize)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(name: &str, inside: &[u8]) -> Vec<u8> {
        let mut all = (inside.len() as u32 + 8).to_be_bytes().to_vec();
        all.extend(name.as_bytes());
        all.extend(inside);
        all
    }

    fn numbers(all: &[i32]) -> Vec<u8> {
        all.iter().flat_map(|number| number.to_be_bytes()).collect()
    }

    fn movie(edits: &[i32]) -> Vec<u8> {
        let table = [
            boxed("stts", &numbers(&[0, 1, 4, 10])),
            boxed("ctts", &numbers(&[0, 3, 1, 20, 1, 30, 2, 10])),
            boxed("stss", &numbers(&[0, 2, 1, 3])),
            boxed("stsz", &numbers(&[0, 0, 4, 900, 100, 800, 50])),
        ];
        let media = [
            boxed("mdhd", &numbers(&[0, 0, 0, 600, 40])),
            boxed("hdlr", &[&[0; 8][..], b"vide", &[0; 12]].concat()),
            boxed("minf", &boxed("stbl", &table.concat())),
        ];
        let track = [
            boxed("edts", &boxed("elst", &numbers(edits))),
            boxed("mdia", &media.concat()),
        ];
        let all = [
            boxed("mvhd", &numbers(&[0, 0, 0, 1000, 60])),
            boxed("trak", &track.concat()),
        ];
        [
            boxed("ftyp", b"isom"),
            boxed("moov", &all.concat()),
            boxed("mdat", &[0; 99]),
        ]
        .concat()
    }

    fn read_from(data: &[u8], name: &str) -> Option<Vec<Packet>> {
        let path =
            std::env::temp_dir().join(format!("snapclutch-index-{}-{name}", std::process::id()));
        std::fs::write(&path, data).unwrap();
        let found = read(&path, 0);
        std::fs::remove_file(path).unwrap();
        found
    }

    #[test]
    fn the_table_is_read() {
        let packets = read_from(&movie(&[0, 1, 60, 20, 65536]), "a").unwrap();
        let times: Vec<_> = packets.iter().map(|it| (it.at * 600.0).round()).collect();
        assert_eq!(times, [0.0, 20.0, 10.0, 20.0]);
        let keys: Vec<_> = packets.iter().map(|it| it.key).collect();
        assert_eq!(keys, [true, false, true, false]);
        assert_eq!(packets[2].bytes, 800.0);
        // It starts with a pause of half a second.
        let packets = read_from(&movie(&[0, 2, 500, -1, 65536, 60, 20, 65536]), "b").unwrap();
        assert!((packets[0].at - 0.5).abs() < 1e-9);
    }

    #[test]
    fn everything_unusual_is_left_to_ffmpeg() {
        let whole = movie(&[0, 1, 60, 20, 65536]);
        for length in 0..whole.len() - 107 {
            let _ = read_from(&whole[..length], "c").is_none_or(|_| panic!("{length}"));
        }
        let with_fragments = [whole.clone(), boxed("moof", &[])].concat();
        assert_eq!(read_from(&with_fragments, "d"), None);
        let twice = movie(&[0, 2, 60, 20, 65536, 60, 90, 65536]);
        assert_eq!(read_from(&twice, "e"), None);
    }
}
