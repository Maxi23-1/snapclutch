use super::{reader::Movie, *};
use crate::{
    nal::{Headers, Units},
    Limits, Mp4Writer, Replay, SavedFile,
};

fn replay(streams: &[StreamInfo], packets: &[Owned]) -> Replay {
    let limits = Limits {
        seconds: 60.0,
        memory_bytes: 64 << 20,
        spill: None,
    };
    let replay = Replay::new(streams.to_vec(), limits);
    packets.iter().for_each(|p| replay.push(p.packet()));
    replay
}

fn clip(streams: &[StreamInfo], packets: &[Owned], folder: &Folder) -> (SavedFile, Vec<u8>) {
    let path = folder.0.join("clip.mp4");
    let saved = replay(streams, packets).snapshot(None).save(&path).unwrap();
    (saved, std::fs::read(path).unwrap())
}

fn record(streams: &[StreamInfo], packets: &[Owned], folder: &Folder) -> (SavedFile, Vec<u8>) {
    let path = folder.0.join("recording.mp4");
    let mut writer = Mp4Writer::create(&path, streams).unwrap();
    packets
        .iter()
        .for_each(|p| writer.write(&p.packet()).unwrap());
    let saved = writer.finish().unwrap();
    (saved, std::fs::read(path).unwrap())
}

/// What the file should hold of a packet.
fn stored(streams: &[StreamInfo], packet: &Owned) -> Vec<u8> {
    let StreamInfo::Video { codec, headers, .. } = &streams[packet.stream] else {
        return packet.data.clone();
    };
    let mut units = Units::default();
    units.split(
        &Headers::find(*codec, headers).unwrap(),
        &packet.data,
        packet.key,
    );
    units.pieces(&packet.data).flatten().copied().collect()
}

/// Every packet of the file must be one that was sent, with its data and its time, in order and without gaps.
/// Returns how many there are of each stream.
fn compare(streams: &[StreamInfo], packets: &[Owned], bytes: &[u8], movie: &Movie) -> Vec<usize> {
    let start = packets.iter().find(|p| p.stream == 0 && p.key).unwrap().pts;
    let mut counts = Vec::new();
    for (stream, track) in movie.tracks.iter().enumerate() {
        let mut sent = packets.iter().filter(|p| p.stream == stream).peekable();
        // Times are exact to half a tick, once for the packet and once for the edit.
        let near = |a: Time, b: Time| (a - b).abs() <= SECOND / track.ticks + 1;
        if let Some(first) = track.samples.first() {
            let at = track.shown_at(first, movie);
            while !near(sent.peek().expect("the first packet").pts - start, at) {
                sent.next();
            }
        }
        for (i, sample) in track.samples.iter().enumerate() {
            let packet = sent.next().expect("no more packets than were sent");
            let at = track.shown_at(sample, movie);
            assert!(
                near(packet.pts - start, at),
                "stream {stream} packet {i}: {at}"
            );
            assert!(bytes[sample.at..sample.at + sample.size] == stored(streams, packet));
            assert_eq!(sample.key, packet.key, "stream {stream} packet {i}");
        }
        counts.push(track.samples.len());
    }
    counts
}

#[test]
fn clips_hold_every_packet_of_every_codec() {
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        let folder = Folder::new(&format!("clip-{codec:?}"));
        let (streams, packets) = recording(codec, 3);
        let (saved, bytes) = clip(&streams, &packets, &folder);
        let movie = reader::read(&bytes);
        assert_eq!(movie.top, ["ftyp", "moov", "mdat"]);
        let counts = compare(&streams, &packets, &bytes, &movie);
        assert_eq!(counts[0], 90);
        assert!((saved.duration - 3.0).abs() < 1e-6, "{}", saved.duration);
        assert_eq!(movie.duration * 1_000 / movie.ticks, 3_000);
        assert_eq!(folder.files(), ["clip.mp4"]);

        // One AAC packet and 80 ms of Opus before the start are there for the decoder but not heard.
        for (track, lead) in [(1, 1..2048), (2, 3840..4800)] {
            let track = &movie.tracks[track];
            assert_eq!(track.edits.len(), 1);
            assert!(lead.contains(&track.edits[0].1), "{:?}", track.edits);
            assert!(track.shown <= movie.duration);
        }
    }
}

#[test]
fn recordings_hold_every_packet_of_every_codec() {
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        let folder = Folder::new(&format!("recording-{codec:?}"));
        let (streams, packets) = recording(codec, 5);
        let (saved, bytes) = record(&streams, &packets, &folder);
        assert_eq!(saved.bytes, bytes.len() as u64);
        assert!((saved.duration - 5.0).abs() < 1e-4, "{}", saved.duration);
        let movie = reader::read(&bytes);
        assert_eq!(movie.top, ["ftyp", "mdat", "moov"]);
        let counts = compare(&streams, &packets, &bytes, &movie);
        assert_eq!(counts[0], 150);
        let sounds = packets.iter().filter(|p| p.stream == 1);
        let heard = sounds.filter(|p| p.pts + p.duration > START - 1024 * SECOND / 48_000);
        assert_eq!(counts[1], heard.count());
    }
}

#[test]
fn has_exactly_these_boxes() {
    let folder = Folder::new("boxes");
    let (streams, packets) = recording(Codec::H264, 1);
    let (_, bytes) = clip(&streams, &packets, &folder);
    let movie = reader::read(&bytes);
    let common = [
        "tkhd",
        "edts",
        "edts/elst",
        "mdia",
        "mdia/mdhd",
        "mdia/hdlr",
        "mdia/minf",
    ];
    let table = "mdia/minf/stbl/";
    let video = [
        &common[..],
        &[
            "mdia/minf/vmhd",
            "mdia/minf/dinf",
            "mdia/minf/dinf/dref",
            "mdia/minf/stbl",
        ],
    ]
    .concat();
    let tables =
        ["stsd", "stts", "ctts", "stss", "stsc", "stsz", "stco"].map(|t| format!("{table}{t}"));
    let expected: Vec<_> = video.iter().map(|s| s.to_string()).chain(tables).collect();
    assert_eq!(movie.tracks[0].boxes, expected);
    let sound = [
        &common[..],
        &[
            "mdia/minf/smhd",
            "mdia/minf/dinf",
            "mdia/minf/dinf/dref",
            "mdia/minf/stbl",
        ],
    ]
    .concat();
    let tables = ["stsd", "stts", "stsc", "stsz", "stco"].map(|t| format!("{table}{t}"));
    let names = ["udta", "udta/name"].map(String::from);
    let expected: Vec<_> = sound
        .iter()
        .map(|s| s.to_string())
        .chain(tables)
        .chain(names)
        .collect();
    assert_eq!(movie.tracks[1].boxes, expected);

    let facts = movie
        .tracks
        .iter()
        .map(|t| (&t.kind[..], &t.name[..], &t.title[..], t.enabled));
    let expected = [
        ("vide", "Video", "", true),
        ("soun", "Game", "Game", true),
        ("soun", "Mikrofon ü", "Mikrofon ü", false),
    ];
    assert_eq!(facts.collect::<Vec<_>>(), expected);
}

fn contains(data: &[u8], part: &[u8]) -> bool {
    data.windows(part.len()).any(|w| w == part)
}

#[test]
fn describes_codecs_and_colours() {
    let folder = Folder::new("codecs");
    for (codec, kind, config) in [
        // High profile, level 1, 4:2:0 with 8 bits, lengths of four bytes, one set
        (
            Codec::H264,
            &b"avc1"[..],
            &b"avcC\x01\x64\x00\x0a\xff\xe1"[..],
        ),
        // Main profile
        (Codec::Hevc, b"hvc1", b"hvcC\x01\x01"),
        // Main profile, 4:2:0 with 8 bits
        (Codec::Av1, b"av01", b"av1C\x81\x00\x0c\x00\x0a"),
    ] {
        let (mut streams, packets) = recording(codec, 1);
        for hdr in [false, true] {
            if let StreamInfo::Video { hdr: h, .. } = &mut streams[0] {
                *h = hdr;
            }
            let (_, bytes) = clip(&streams, &packets, &folder);
            let description = &reader::read(&bytes).tracks[0].description;
            assert_eq!(&description[4..8], kind);
            assert!(contains(description, config), "{codec:?}: {description:x?}");
            let colours = if hdr {
                b"colrnclx\0\x09\0\x10\0\x09\0"
            } else {
                b"colrnclx\0\x01\0\x01\0\x01\0"
            };
            assert!(contains(description, colours));
        }
    }
}

#[test]
fn takes_headers_from_the_first_key_frame() {
    for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
        let folder = Folder::new(&format!("headers-{codec:?}"));
        let (mut streams, packets) = recording(codec, 2);
        let with = [
            clip(&streams, &packets, &folder).1,
            record(&streams, &packets, &folder).1,
        ];
        if let StreamInfo::Video { headers, .. } = &mut streams[0] {
            headers.clear();
        }
        let without = [
            clip(&streams, &packets, &folder).1,
            record(&streams, &packets, &folder).1,
        ];
        for (with, without) in with.iter().zip(&without) {
            assert_eq!(with.len(), without.len());
            let (a, b) = (reader::read(with), reader::read(without));
            assert_eq!(a.tracks[0].description, b.tracks[0].description);
        }
    }
}

#[test]
fn keeps_uneven_times() {
    let folder = Folder::new("uneven");
    let (streams, mut packets) = recording(Codec::Av1, 3);
    // Pictures come between 1 and 120 ms after each other, and one sound pauses.
    let mut at = START;
    for (i, packet) in packets.iter_mut().filter(|p| p.stream == 0).enumerate() {
        (packet.pts, packet.dts) = (at, at);
        packet.duration = 16 * MS;
        at += MS + (i as Time * 7919 % 120) * MS + i as Time;
    }
    packets.retain(|p| p.stream != 1 || !(START + SECOND..START + 2 * SECOND).contains(&p.pts));
    packets.sort_by_key(|p| p.dts);
    for (_, bytes) in [
        clip(&streams, &packets, &folder),
        record(&streams, &packets, &folder),
    ] {
        let movie = reader::read(&bytes);
        assert_eq!(compare(&streams, &packets, &bytes, &movie)[0], 90);
    }
}

#[test]
fn a_late_sound_starts_late() {
    let folder = Folder::new("late");
    let (streams, mut packets) = recording(Codec::H264, 3);
    packets.retain(|p| p.stream != 1 || p.pts > START + 1500 * MS);
    packets.retain(|p| p.stream != 2);
    for (_, bytes) in [
        clip(&streams, &packets, &folder),
        record(&streams, &packets, &folder),
    ] {
        let movie = reader::read(&bytes);
        // The silent track is left out.
        assert_eq!(movie.tracks.len(), 2);
        assert_eq!(movie.tracks[1].edits[0].1, -1);
        assert_eq!(movie.tracks[1].edits[1].1, 0);
        compare(&streams, &packets, &bytes, &movie);
    }
}

/// A recording as it is on the disk before it is finished.
fn unfinished(folder: &Folder) -> (Vec<StreamInfo>, Vec<Owned>, Vec<u8>) {
    let (streams, packets) = recording(Codec::H264, 20);
    let path = folder.0.join("recording.mp4");
    let mut writer = Mp4Writer::create(&path, &streams).unwrap();
    packets
        .iter()
        .for_each(|p| writer.write(&p.packet()).unwrap());
    writer.settle(false);
    let bytes = std::fs::read(&path).unwrap();
    (streams, packets, bytes)
}

#[test]
fn a_crash_costs_only_the_end() {
    let folder = Folder::new("crash");
    let (streams, packets, bytes) = unfinished(&folder);
    let whole = reader::read(&bytes);
    assert_eq!(whole.top[..3], ["ftyp", "free", "moov"]);
    assert!(whole.fragments >= 15, "{}", whole.fragments);
    assert!(compare(&streams, &packets, &bytes, &whole)[0] >= 540);

    let front = bytes.windows(4).position(|w| w == b"moof").unwrap() - 4;
    let mut x = 12345u64;
    for _ in 0..300 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let cut = front + (x >> 33) as usize % (bytes.len() - front);
        let movie = reader::read(&bytes[..cut]);
        let count = compare(&streams, &packets, &bytes[..cut], &movie)[0];
        // Fragments are about a second long, and only the one that was cut is missing.
        let next = whole.tracks[0]
            .samples
            .iter()
            .take_while(|s| s.at + s.size <= cut)
            .count();
        assert!(next - count <= 60, "{next} {count}");
        // The same with zeros behind it, which a power cut can leave. They may fill up the last fragment.
        let zeros = [&bytes[..cut], &[0; 5000]].concat();
        let mut movie = reader::read(&zeros);
        for track in &mut movie.tracks {
            track.samples.retain(|s| s.at + s.size <= cut);
        }
        assert!(compare(&streams, &packets, &zeros, &movie)[0] >= count);
    }
}

#[test]
fn half_a_fragment_is_hidden() {
    let folder = Folder::new("half");
    let (streams, packets) = recording(Codec::H264, 6);
    let path = folder.0.join("recording.mp4");
    let mut writer = Mp4Writer::create(&path, &streams).unwrap();
    packets
        .iter()
        .for_each(|p| writer.write(&p.packet()).unwrap());
    writer.settle(false);
    let states = writer.states();
    assert!(states.len() >= 8);
    for (i, state) in states.iter().enumerate() {
        let movie = reader::read(state);
        assert_eq!(movie.fragments, i / 2);
        assert_eq!(movie.top.iter().filter(|b| *b == "moof").count(), i / 2);
        assert_eq!(movie.top[3 + i / 2 * 2], "free");
        compare(&streams, &packets, state, &movie);
    }
}

#[test]
fn a_crash_while_finishing_costs_nothing() {
    let folder = Folder::new("finishing");
    let (streams, packets) = recording(Codec::H264, 5);
    let (_, done) = record(&streams, &packets, &folder);
    let free = done.windows(4).position(|w| w == b"mdat").unwrap() - 4;
    let size = u64::from_be_bytes(done[free + 8..free + 16].try_into().unwrap()) as usize;
    // Before the last write, the 16 bytes were an empty box.
    let mut before = done.clone();
    before[free..free + 16].copy_from_slice(b"\0\0\0\x10free\0\0\0\0\0\0\0\0");
    for cut in [free + size, free + size + 100, done.len() - 1, done.len()] {
        let movie = reader::read(&before[..cut]);
        assert_eq!(compare(&streams, &packets, &before[..cut], &movie)[0], 150);
    }
}

#[test]
fn a_full_disk_ends_the_recording_but_not_the_file() {
    let folder = Folder::new("ends");
    let (streams, packets) = recording(Codec::H264, 10);
    let path = folder.0.join("recording.mp4");
    for full_at_the_end in [false, true] {
        let mut writer = Mp4Writer::create(&path, &streams).unwrap();
        let half = packets.len() / 2;
        packets[..half]
            .iter()
            .for_each(|p| writer.write(&p.packet()).unwrap());
        writer.settle(true);
        let failed = packets[half..].iter().find_map(|p| {
            let result = writer.write(&p.packet());
            writer.settle(true);
            result.err()
        });
        assert_eq!(failed.unwrap().kind(), std::io::ErrorKind::StorageFull);
        writer.settle(full_at_the_end);
        let saved = writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(saved.bytes, bytes.len() as u64);
        let movie = reader::read(&bytes);
        assert_eq!(movie.top[1], if full_at_the_end { "free" } else { "mdat" });
        let count = compare(&streams, &packets, &bytes, &movie)[0];
        assert!((100..=150).contains(&count), "{count}");
        assert!((saved.duration - count as f64 / 30.0).abs() < 0.01);
    }
}

#[test]
fn an_empty_recording_leaves_no_file() {
    let folder = Folder::new("empty");
    let (streams, packets) = recording(Codec::H264, 1);
    let path = folder.0.join("recording.mp4");
    let mut writer = Mp4Writer::create(&path, &streams).unwrap();
    for packet in packets.iter().filter(|p| !(p.stream == 0 && p.key)) {
        writer.write(&packet.packet()).unwrap();
    }
    assert!(writer.finish().is_err());
    assert!(folder.files().is_empty());
    assert!(Mp4Writer::create(&path, &streams[1..]).is_err());
}

#[test]
fn a_disk_that_was_full_from_the_start_keeps_no_file() {
    let folder = Folder::new("full");
    let (streams, packets) = recording(Codec::H264, 3);
    let path = folder.0.join("recording.mp4");
    let mut writer = Mp4Writer::create(&path, &streams).unwrap();
    writer.settle(true);
    for packet in &packets {
        let _ = writer.write(&packet.packet());
    }
    assert!(writer.finish().is_err());
    assert!(folder.files().is_empty());
}
