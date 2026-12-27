//! A small MP4 reader, written apart from the writer. It reads finished files and those with fragments, and it
//! ignores whatever is not complete.

pub struct Sample {
    pub at: usize,
    pub size: usize,
    pub dts: i64,
    pub offset: i64,
    pub duration: i64,
    pub key: bool,
}

#[derive(Default)]
pub struct Track {
    pub ticks: i64,
    pub enabled: bool,
    pub kind: String,
    pub name: String,
    pub title: String,
    /// (length in ticks of the movie, first tick of the track or -1)
    pub edits: Vec<(i64, i64)>,
    pub description: Vec<u8>,
    pub shown: i64,
    pub media: i64,
    pub samples: Vec<Sample>,
    pub boxes: Vec<String>,
}

#[derive(Default)]
pub struct Movie {
    /// Boxes of the first level that are complete.
    pub top: Vec<String>,
    pub ticks: i64,
    pub duration: i64,
    pub tracks: Vec<Track>,
    pub fragments: usize,
}

impl Track {
    /// Time of a sample in nanoseconds, counted from the start of the movie, as a player sees it.
    pub fn shown_at(&self, sample: &Sample, movie: &Movie) -> i64 {
        let mut pause = 0;
        let mut from = 0;
        for &(length, start) in &self.edits {
            if start == -1 {
                pause += length;
            } else {
                from = start;
            }
        }
        let media =
            (sample.dts + sample.offset - from) as i128 * 1_000_000_000 / self.ticks as i128;
        (media + pause as i128 * 1_000_000_000 / movie.ticks as i128) as i64
    }
}

fn int(data: &[u8], at: usize, size: usize) -> i64 {
    let value = data[at..at + size]
        .iter()
        .fold(0u64, |v, &b| v << 8 | b as u64);
    value as i64
}

/// Boxes with the positions of their content.
fn boxes(data: &[u8], mut at: usize, end: usize) -> Vec<(String, usize, usize)> {
    let mut found = Vec::new();
    while at + 8 <= end {
        let kind = String::from_utf8_lossy(&data[at + 4..at + 8]).into_owned();
        let (header, size) = match int(data, at, 4) as usize {
            1 if at + 16 <= end => (16, int(data, at + 8, 8) as usize),
            size => (8, size),
        };
        if size < header || at + size > end {
            break;
        }
        found.push((kind, at + header, at + size));
        at += size;
    }
    found
}

fn child(data: &[u8], range: (usize, usize), path: &str) -> Option<(usize, usize)> {
    path.split('/').try_fold(range, |(start, end), kind| {
        let (_, start, end) = boxes(data, start, end).into_iter().find(|b| b.0 == kind)?;
        Some((start, end))
    })
}

/// `name(child child(...))` for everything inside.
fn tree(data: &[u8], (start, end): (usize, usize), out: &mut Vec<String>, prefix: &str) {
    for (kind, start, end) in boxes(data, start, end) {
        out.push(format!("{prefix}{kind}"));
        if ["edts", "mdia", "minf", "dinf", "stbl", "udta"].contains(&&kind[..]) {
            tree(data, (start, end), out, &format!("{prefix}{kind}/"));
        }
    }
}

fn text(data: &[u8]) -> String {
    String::from_utf8(data.to_vec()).unwrap()
}

pub fn read(data: &[u8]) -> Movie {
    let mut movie = Movie::default();
    let top = boxes(data, 0, data.len());
    let index = top.iter().find(|b| b.0 == "moov").map(|b| (b.1, b.2));
    if let Some(index) = index {
        let (at, _) = child(data, index, "mvhd").unwrap();
        let wide = data[at] as usize;
        movie.ticks = int(data, at + 12 + wide * 8, 4);
        movie.duration = int(data, at + 16 + wide * 8, 4 + wide * 4);
        for (kind, start, end) in boxes(data, index.0, index.1) {
            if kind == "trak" {
                movie.tracks.push(track(data, (start, end)));
            }
        }
    }
    for (i, (kind, start, end)) in top.iter().enumerate() {
        // A fragment counts when its data is complete too.
        if kind == "moof" && top.get(i + 1).is_some_and(|next| next.0 == "mdat") {
            fragment(data, (*start, *end), &mut movie.tracks);
            movie.fragments += 1;
        }
    }
    movie.top = top.into_iter().map(|b| b.0).collect();
    movie
}

fn track(data: &[u8], range: (usize, usize)) -> Track {
    let mut track = Track::default();
    tree(data, range, &mut track.boxes, "");
    let (at, _) = child(data, range, "tkhd").unwrap();
    track.enabled = data[at + 3] & 1 == 1;
    let wide = data[at] as usize;
    track.shown = int(data, at + 20 + wide * 8, 4 + wide * 4);
    let (at, _) = child(data, range, "mdia/mdhd").unwrap();
    let wide = data[at] as usize;
    track.ticks = int(data, at + 12 + wide * 8, 4);
    track.media = int(data, at + 16 + wide * 8, 4 + wide * 4);
    let (at, end) = child(data, range, "mdia/hdlr").unwrap();
    track.kind = text(&data[at + 8..at + 12]);
    track.name = text(&data[at + 24..end - 1]);
    if let Some((at, end)) = child(data, range, "udta/name") {
        track.title = text(&data[at..end]);
    }
    if let Some((at, _)) = child(data, range, "edts/elst") {
        assert_eq!(data[at], 0);
        for i in 0..int(data, at + 4, 4) as usize {
            let entry = at + 8 + i * 12;
            track
                .edits
                .push((int(data, entry, 4), int(data, entry + 4, 4) as i32 as i64));
        }
    }
    let stbl = child(data, range, "mdia/minf/stbl").unwrap();
    let (at, end) = child(data, stbl, "stsd").unwrap();
    track.description = data[at + 8..end].to_vec();
    samples(data, stbl, &mut track);
    track
}

fn samples(data: &[u8], stbl: (usize, usize), track: &mut Track) {
    let table = |kind: &str, width: usize| -> Vec<Vec<i64>> {
        let Some((at, end)) = child(data, stbl, kind) else {
            return Vec::new();
        };
        let count = int(data, at + 4, 4) as usize;
        assert_eq!(at + 8 + count * width, end, "{kind}");
        let row = |i: usize| (0..width / 4).map(move |c| at + 8 + i * width + c * 4);
        (0..count)
            .map(|i| row(i).map(|at| int(data, at, 4)).collect())
            .collect()
    };
    let (at, end) = child(data, stbl, "stsz").unwrap();
    assert_eq!(int(data, at + 4, 4), 0);
    let count = int(data, at + 8, 4) as usize;
    assert_eq!(at + 12 + count * 4, end);
    let sizes = (0..count).map(|i| int(data, at + 12 + i * 4, 4) as usize);
    let spread = |rows: Vec<Vec<i64>>| -> Vec<i64> {
        rows.iter()
            .flat_map(|r| vec![r[1] as i32 as i64; r[0] as usize])
            .collect()
    };
    let durations = spread(table("stts", 8));
    let offsets = spread(table("ctts", 8));
    assert_eq!(durations.len(), count);
    let keys = child(data, stbl, "stss").map(|_| table("stss", 4));

    let (kind, width) = if child(data, stbl, "co64").is_some() {
        ("co64", 8)
    } else {
        ("stco", 4)
    };
    let (at, _) = child(data, stbl, kind).unwrap();
    let chunks: Vec<_> = (0..int(data, at + 4, 4) as usize)
        .map(|i| int(data, at + 8 + i * width, width) as usize)
        .collect();
    let runs = table("stsc", 12);
    let per_chunk = |chunk: usize| runs.iter().rev().find(|r| r[0] <= chunk as i64).unwrap()[1];
    let mut positions = Vec::new();
    for (i, &at) in chunks.iter().enumerate() {
        positions.extend((0..per_chunk(i + 1)).map(|n| (at, n == 0)));
    }
    assert_eq!(positions.len(), count);
    let (mut at, mut dts) = (0, 0);
    for (i, size) in sizes.enumerate() {
        if positions[i].1 {
            at = positions[i].0;
        }
        track.samples.push(Sample {
            at,
            size,
            dts,
            offset: offsets.get(i).copied().unwrap_or(0),
            duration: durations[i],
            key: keys
                .as_ref()
                .is_none_or(|k| k.iter().any(|k| k[0] == i as i64 + 1)),
        });
        at += size;
        dts += durations[i];
    }
}

fn fragment(data: &[u8], moof: (usize, usize), tracks: &mut [Track]) {
    for (kind, start, end) in boxes(data, moof.0, moof.1) {
        if kind != "traf" {
            continue;
        }
        let range = (start, end);
        let (at, _) = child(data, range, "tfhd").unwrap();
        assert_eq!(int(data, at, 4), 0x20000);
        let track = &mut tracks[int(data, at + 4, 4) as usize - 1];
        let (at, _) = child(data, range, "tfdt").unwrap();
        let mut dts = int(data, at + 4, 8);
        let (at, _) = child(data, range, "trun").unwrap();
        let video = int(data, at, 4) & 0x400 != 0;
        let count = int(data, at + 4, 4) as usize;
        let mut position = moof.0 - 8 + int(data, at + 8, 4) as usize;
        let width = if video { 16 } else { 8 };
        for entry in (0..count).map(|i| at + 12 + i * width) {
            let sample = Sample {
                at: position,
                duration: int(data, entry, 4),
                size: int(data, entry + 4, 4) as usize,
                dts,
                key: !video || int(data, entry + 8, 4) == 0x200_0000,
                offset: if video {
                    int(data, entry + 12, 4) as i32 as i64
                } else {
                    0
                },
            };
            position += sample.size;
            dts += sample.duration;
            track.samples.push(sample);
        }
    }
}
