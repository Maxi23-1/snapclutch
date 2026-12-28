//! Reads what a video or picture is from its first or last bytes. This covers everything that
//! Snapclutch writes and most other files, and takes well under a millisecond. The rest is left to
//! FFmpeg.

use snapclutch_core::Codec;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

/// Larger than the index of any clip: one of an hour has about 5 MB.
const LARGEST_INDEX: u64 = 128 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Seconds. 0 for a picture.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    /// `None` for one that Snapclutch does not write itself.
    pub codec: Option<Codec>,
    /// Name of each sound.
    pub sounds: Vec<String>,
}

pub fn read(path: &Path) -> io::Result<Found> {
    let mut file = File::open(path)?;
    let mut start = [0; 32];
    let length = file.read(&mut start)?;
    let start = &start[..length];
    let found = if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(start)
    } else if start.starts_with(&[0xFF, 0xD8]) {
        file.seek(SeekFrom::Start(2))?;
        jpeg(&mut file)?
    } else if start.get(4..8) == Some(b"ftyp") {
        movie(&index(&mut file)?)
    } else {
        None
    };
    found.ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "an unknown kind of file"))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?).into())
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + 8)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

fn png(start: &[u8]) -> Option<Found> {
    Some(Found {
        width: u32_at(start, 16)?,
        height: u32_at(start, 20)?,
        ..Found::default()
    })
}

fn jpeg(file: &mut File) -> io::Result<Option<Found>> {
    let mut file = io::BufReader::new(file);
    loop {
        let mut head = [0; 4];
        file.read_exact(&mut head)?;
        let length = u16_at(&head, 2).unwrap_or(0) as i64;
        if head[0] != 0xFF || length < 2 {
            return Ok(None);
        }
        // Every kind of frame, but not the tables that have numbers in between.
        if matches!(head[1], 0xC0..=0xCF) && !matches!(head[1], 0xC4 | 0xC8 | 0xCC) {
            let mut frame = [0; 5];
            file.read_exact(&mut frame)?;
            return Ok((|| {
                Some(Found {
                    height: u16_at(&frame, 1)?,
                    width: u16_at(&frame, 3)?,
                    ..Found::default()
                })
            })());
        }
        file.seek_relative(length - 2)?;
    }
}

/// The contents of the `moov` box, wherever it is.
fn index(file: &mut File) -> io::Result<Vec<u8>> {
    let end = file.metadata()?.len();
    let mut at = 0;
    while at + 8 <= end {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8])?;
        let (mut size, mut header) = (u64::from(u32_at(&head, 0).unwrap_or(0)), 8);
        if size == 1 {
            file.read_exact(&mut head[8..])?;
            (size, header) = (u64_at(&head, 8).unwrap_or(0), 16);
        } else if size == 0 {
            size = end - at;
        }
        if size < header || at + size > end {
            break;
        }
        if &head[4..8] == b"moov" {
            if size > LARGEST_INDEX {
                break;
            }
            let mut index = vec![0; (size - header) as usize];
            file.read_exact(&mut index)?;
            return Ok(index);
        }
        at += size;
    }
    let what = "the video was never finished";
    Err(io::Error::new(io::ErrorKind::InvalidData, what))
}

/// The boxes in a box: name and contents.
fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = match u32_at(bytes, 0)? as usize {
            0 => bytes.len(),
            size => size,
        };
        if size < 8 || size > bytes.len() {
            return None;
        }
        let (this, rest) = bytes.split_at(size);
        bytes = rest;
        Some((&this[4..8], &this[8..]))
    })
}

fn child<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(bytes, |bytes, name| {
        boxes(bytes)
            .find(|(found, _)| found == name)
            .map(|(_, contents)| contents)
    })
}

/// Seconds, from an `mvhd` or `mdhd` box.
fn duration(header: &[u8]) -> Option<f64> {
    let (scale, length) = clock(header)?;
    (scale > 0).then(|| length as f64 / f64::from(scale))
}

/// Units a second, and the length in these units.
fn clock(header: &[u8]) -> Option<(u32, u64)> {
    Some(if *header.first()? == 1 {
        (u32_at(header, 20)?, u64_at(header, 24)?)
    } else {
        (u32_at(header, 12)?, u32_at(header, 16)?.into())
    })
}

fn movie(index: &[u8]) -> Option<Found> {
    let mut found = Found {
        duration: duration(child(index, &[b"mvhd"])?)?,
        ..Found::default()
    };
    // Parts that follow later are not in here, so the length would be wrong.
    if child(index, &[b"mvex"]).is_some() || found.duration <= 0.0 {
        return None;
    }
    for (_, track) in boxes(index).filter(|(name, _)| *name == b"trak") {
        let Some(handler) = child(track, &[b"mdia", b"hdlr"]) else {
            continue;
        };
        match handler.get(8..12) {
            // One that cannot be read leaves the file without a size, which is noticed below.
            Some(b"vide") if found.width == 0 => {
                video(track, &mut found);
            }
            Some(b"soun") => {
                let own = child(track, &[b"udta", b"name"]).or_else(|| handler.get(24..));
                found.sounds.push(text(own.unwrap_or_default()));
            }
            _ => {}
        }
    }
    (found.width > 0).then_some(found)
}

fn video(track: &[u8], found: &mut Found) -> Option<()> {
    let header = child(track, &[b"tkhd"])?;
    let shift = if *header.first()? == 1 { 12 } else { 0 };
    let shown = |at: usize| Some(u32_at(header, at + shift)? >> 16);
    (found.width, found.height) = (shown(76)?, shown(80)?);
    // The first number of the matrix is 0 if the picture is turned to its side.
    if u32_at(header, 40 + shift)? == 0 {
        (found.width, found.height) = (found.height, found.width);
    }
    let table = child(track, &[b"mdia", b"minf", b"stbl"])?;
    found.codec = match child(table, &[b"stsd"])?.get(12..16)? {
        b"avc1" | b"avc3" => Some(Codec::H264),
        b"hvc1" | b"hev1" => Some(Codec::Hevc),
        b"av01" => Some(Codec::Av1),
        _ => None,
    };
    let times = child(table, &[b"stts"])?;
    let runs = u32_at(times, 4)? as usize;
    // Not the length of the track, which may include a wait before the first picture.
    let (mut pictures, mut length) = (0, 0);
    for run in times.get(8..)?.as_chunks::<8>().0.iter().take(runs) {
        let count = u64::from(u32_at(run, 0)?);
        pictures += count;
        length += count * u64::from(u32_at(run, 4)?);
    }
    let (scale, _) = clock(child(track, &[b"mdia", b"mdhd"])?)?;
    if length > 0 {
        found.fps = (pictures as f64 * f64::from(scale) / length as f64) as f32;
    }
    Some(())
}

/// QuickTime puts the length before a name, everybody else a zero behind it.
fn text(bytes: &[u8]) -> String {
    let bytes = match bytes {
        [length, rest @ ..] if usize::from(*length) == rest.len() => rest,
        bytes => bytes,
    };
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let name = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
    let says_nothing = ["SoundHandler", "Core Media Audio", "Sound Media Handler"];
    if says_nothing.contains(&name.as_str()) {
        String::new()
    } else {
        name
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::util::TestFolder;
    use std::fs;

    fn boxed(name: &[u8; 4], contents: &[u8]) -> Vec<u8> {
        let mut bytes = (contents.len() as u32 + 8).to_be_bytes().to_vec();
        bytes.extend(name);
        bytes.extend(contents);
        bytes
    }

    fn words(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_be_bytes()).collect()
    }

    fn handler(kind: &[u8; 4], name: &str) -> Vec<u8> {
        let mut contents = words(&[0, 0]);
        contents.extend(kind);
        contents.extend([0; 12]);
        contents.extend(name.as_bytes());
        contents.push(0);
        boxed(b"hdlr", &contents)
    }

    /// A file with an index and nothing else.
    pub fn small_movie(seconds: u32, sounds: &[&str]) -> Vec<u8> {
        let header = |name| boxed(name, &words(&[0, 0, 0, 1000, seconds * 1000, 0]));
        let mut place = words(&[0; 21]);
        place[40..44].copy_from_slice(&0x10000u32.to_be_bytes());
        place[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        place[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
        let mut kinds = words(&[0, 1, 16]);
        kinds.extend(b"avc1");
        kinds.extend([0; 8]);
        let times = words(&[0, 1, seconds * 60, 100]);
        let table = [boxed(b"stsd", &kinds), boxed(b"stts", &times)].concat();
        // Two pictures longer than it is, as FFmpeg writes it.
        let clock = words(&[0, 0, 0, 6000, seconds * 6000 + 200, 0]);
        let media = [
            boxed(b"mdhd", &clock),
            handler(b"vide", "Video"),
            boxed(b"minf", &boxed(b"stbl", &table)),
        ];
        let video = [boxed(b"tkhd", &place), boxed(b"mdia", &media.concat())];
        let mut index = header(b"mvhd");
        index.extend(boxed(b"trak", &video.concat()));
        for name in sounds {
            let media = boxed(b"mdia", &handler(b"soun", name));
            index.extend(boxed(b"trak", &media));
        }
        let start = boxed(b"ftyp", b"isom\0\0\0\0isomiso2");
        [start, boxed(b"mdat", &[7; 100]), boxed(b"moov", &index)].concat()
    }

    fn read_bytes(bytes: &[u8]) -> io::Result<Found> {
        let folder = TestFolder::new();
        let path = folder.0.join("file");
        fs::write(&path, bytes).unwrap();
        read(&path)
    }

    #[test]
    fn reads_a_movie() {
        let found = read_bytes(&small_movie(30, &["Game", "SoundHandler"])).unwrap();
        assert_eq!((found.width, found.height), (1920, 1080));
        assert_eq!((found.duration, found.fps), (30.0, 60.0));
        assert_eq!(found.codec, Some(Codec::H264));
        assert_eq!(found.sounds, ["Game", ""]);
    }

    #[test]
    fn unfinished_and_foreign_files_are_refused() {
        let movie = small_movie(3, &[]);
        let cut = &movie[..movie.len() - 20];
        assert!(read_bytes(cut).is_err());
        assert!(read_bytes(b"some text that is no video at all").is_err());
        assert!(read_bytes(b"").is_err());
        // Any byte may be broken without a panic.
        for at in 0..movie.len() {
            let mut broken = movie.clone();
            broken[at] ^= 0xFF;
            let _ = read_bytes(&broken);
        }
    }

    #[test]
    fn reads_pictures() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(words(&[640, 360]));
        let found = read_bytes(&png).unwrap();
        assert_eq!((found.width, found.height, found.duration), (640, 360, 0.0));
        let jpeg = [
            &[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2][..],
            &[0xFF, 0xC0, 0, 17, 8, 1, 104, 2, 128, 3],
        ];
        let found = read_bytes(&jpeg.concat()).unwrap();
        assert_eq!((found.width, found.height), (640, 360));
    }
}
