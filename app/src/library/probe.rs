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

/// Whether a file is a playlist or something like it, whatever it is called. FFmpeg would open what it names, and
/// a name such as `\\\\server\\file` hands the login of the user to that server.
pub fn names_other_files(path: &Path) -> io::Result<bool> {
    const SIGNS: [&str; 9] = [
        "#extm3u",
        "ffconcat",
        "[playlist]",
        "[reference]",
        "<mpd",
        "<smil",
        "<asx",
        "<playlist",
        "<smoothstreamingmedia",
    ];
    let mut start = Vec::new();
    File::open(path)?.take(4096).read_to_end(&mut start)?;
    // No video, picture or sound is text from the start.
    let is_text = !start.contains(&0)
        && match std::str::from_utf8(&start) {
            Ok(text) => !text.is_empty(),
            // The last letter may be cut in two.
            Err(error) => error.error_len().is_none(),
        };
    let words = String::from_utf8_lossy(&start).to_lowercase();
    Ok(is_text || SIGNS.iter().any(|sign| words.contains(sign)))
}

/// Whether the camera was held on its side, from the `APP1` part of a JPEG. Everything that shows the picture turns
/// it, so its sides are swapped.
fn is_on_its_side(part: &[u8]) -> Option<bool> {
    let tiff = part.strip_prefix(b"Exif\0\0")?;
    let is_little = tiff.starts_with(b"II");
    let number = |at: usize, length: usize| {
        let bytes = tiff.get(at..at.checked_add(length)?)?.iter();
        let add = |all: usize, byte: &u8| all << 8 | usize::from(*byte);
        Some(if is_little {
            bytes.rev().fold(0, add)
        } else {
            bytes.fold(0, add)
        })
    };
    let list = number(4, 4)?;
    (0..number(list, 2)?)
        .map(|entry| list + 2 + entry * 12)
        .find(|at| number(*at, 2) == Some(0x0112))
        .and_then(|at| number(at + 8, 2))
        .map(|turn| (5..=8).contains(&turn))
}

fn jpeg(file: &mut File) -> io::Result<Option<Found>> {
    let mut file = io::BufReader::new(file);
    let mut is_turned = false;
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
            let (height, width) = (u16_at(&frame, 1), u16_at(&frame, 3));
            return Ok(height.zip(width).map(|(height, width)| Found {
                width: if is_turned { height } else { width },
                height: if is_turned { width } else { height },
                ..Found::default()
            }));
        }
        if head[1] == 0xE1 {
            let mut part = vec![0; length as usize - 2];
            file.read_exact(&mut part)?;
            is_turned |= is_on_its_side(&part).unwrap_or(false);
            continue;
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

    #[test]
    fn photos_are_as_tall_as_they_are_shown() {
        let photo = |exif: &[u8]| {
            let length = (exif.len() as u16 + 2).to_be_bytes();
            let start = [&[0xFF, 0xD8, 0xFF, 0xE1][..], &length, exif].concat();
            let frame = [0xFF, 0xC0, 0, 17, 8, 1, 104, 2, 128, 3];
            let found = read_bytes(&[&start[..], &frame].concat()).unwrap();
            (found.width, found.height)
        };
        let little = |turn: u8| {
            let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x02\0".to_vec();
            exif.extend([0x0F, 1, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
            exif.extend([0x12, 1, 3, 0, 1, 0, 0, 0, turn, 0, 0, 0]);
            exif
        };
        assert_eq!(photo(&little(1)), (640, 360));
        assert_eq!(photo(&little(3)), (640, 360));
        assert_eq!(photo(&little(6)), (360, 640));
        let big = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x08\0\0";
        assert_eq!(photo(big), (360, 640));
        // Damaged ones are only not turned.
        for length in 0..big.len() {
            assert_eq!(photo(&big[..length]).0 + photo(&big[..length]).1, 1000);
        }
        assert_eq!(photo(b"Exif\0\0II*\0\xFF\xFF\xFF\xFF"), (640, 360));
    }

    #[test]
    fn lists_of_files_are_no_videos() {
        let folder = TestFolder::new();
        let path = folder.0.join("video.mp4");
        let is_list = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            names_other_files(&path).unwrap()
        };
        assert!(is_list(b"#EXTM3U\n#EXTINF:10,\n\\\\server\\share\\a.ts\n"));
        assert!(is_list(
            b"ffconcat version 1.0\nfile '//server/share/a.mp4'\n"
        ));
        // Hidden behind bytes that are no text.
        assert!(is_list(b"#EXTM3U\n# \xFF\0\n//server/share/a.ts\n"));
        assert!(is_list(b"<?xml version='1.0'?>\n<!-- \0 -->\n<MPD></MPD>"));
        assert!(is_list("Zeile für Zeile".as_bytes()));
        assert!(!is_list(&small_movie(3, &["Game"])));
        assert!(!is_list(&[0xFF, 0xFB, 0x90, 0x64, 0x12, 0x34]));
        assert!(!is_list(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"));
        assert!(!is_list(b""));
    }
}
