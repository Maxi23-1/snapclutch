//! Reads finished MP4 files back, apart from the code that writes them.

use std::{path::Path, process::Command};

#[derive(Debug, Default)]
pub struct Track {
    /// `vide` or `soun`
    pub kind: String,
    pub name: String,
    pub samples: usize,
    pub keys: usize,
    pub seconds: f64,
}

fn number(data: &[u8]) -> u64 {
    data.iter().fold(0, |all, byte| all << 8 | *byte as u64)
}

/// The boxes in a piece of a file.
fn boxes(mut data: &[u8]) -> Vec<(String, &[u8])> {
    let mut found = Vec::new();
    while data.len() >= 8 {
        let kind = String::from_utf8_lossy(&data[4..8]).into_owned();
        let (start, size) = match number(&data[..4]) {
            1 => (16, number(&data[8..16]) as usize),
            size => (8, size as usize),
        };
        found.push((kind, &data[start..size]));
        data = &data[size..];
    }
    assert!(data.is_empty(), "something is left after the last box");
    found
}

fn child<'a>(data: &'a [u8], path: &[&str]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, name| {
        boxes(data)
            .into_iter()
            .find(|(kind, _)| kind == name)
            .map(|(_, data)| data)
    })
}

pub fn tracks(path: &Path) -> Vec<Track> {
    let file = std::fs::read(path).unwrap();
    let movie = child(&file, &["moov"]).expect("an index");
    let tracks = boxes(movie).into_iter().filter(|(kind, _)| kind == "trak");
    tracks
        .map(|(_, track)| {
            let header = child(track, &["mdia", "mdhd"]).unwrap();
            let (ticks, length) = match header[0] {
                1 => (number(&header[20..24]), number(&header[24..32])),
                _ => (number(&header[12..16]), number(&header[16..20])),
            };
            let handler = child(track, &["mdia", "hdlr"]).unwrap();
            let table = |name| child(track, &["mdia", "minf", "stbl", name]);
            let name = String::from_utf8_lossy(&handler[24..])
                .trim_end_matches('\0')
                .to_owned();
            Track {
                kind: String::from_utf8_lossy(&handler[8..12]).into_owned(),
                name,
                samples: number(&table("stsz").unwrap()[8..12]) as usize,
                keys: table("stss").map_or(0, |keys| number(&keys[4..8]) as usize),
                seconds: length as f64 / ticks as f64,
            }
        })
        .collect()
}

/// Decodes everything, if there is an FFmpeg to do it.
pub fn decode(path: &Path) {
    let file = path.to_string_lossy();
    let mut arguments = vec!["-v", "error", "-xerror", "-i", &file, "-map", "0"];
    // Otherwise FFmpeg rounds times to a steady rate, and complains when that puts two pictures into one place.
    arguments.extend([
        "-fps_mode",
        "passthrough",
        "-enc_time_base:v",
        "1:90000",
        "-f",
        "null",
        "-",
    ]);
    match Command::new("ffmpeg").args(arguments).output() {
        Ok(result) => {
            let errors = String::from_utf8_lossy(&result.stderr);
            assert!(
                result.status.success() && errors.is_empty(),
                "{file}: {errors}"
            );
        }
        Err(_) => eprintln!("skipped decoding {file}: there is no ffmpeg"),
    }
}
