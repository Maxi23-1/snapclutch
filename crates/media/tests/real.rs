//! What only a real FFmpeg can tell. Run with
//! `SNAPCLUTCH_FFMPEG=<path> cargo test -p snapclutch-media -- --ignored`.
//! The FFmpeg that Snapclutch ships cannot make all of the test clips. To test it, name a full one in
//! `SNAPCLUTCH_FULL_FFMPEG` too, which then makes them.

use snapclutch_core::{Codec, Effort, ExportSettings};
use snapclutch_media::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const REASON: &str = "SNAPCLUTCH_FFMPEG has to name an FFmpeg";

fn ffmpeg() -> Ffmpeg {
    Ffmpeg {
        path: std::env::var_os("SNAPCLUTCH_FFMPEG").expect(REASON).into(),
    }
}

/// A folder for this run, with a video of 12 seconds that has two sounds.
fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let folder = std::env::temp_dir().join(format!("snapclutch-media-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        make(
            "-f lavfi -i testsrc2=s=1280x720:r=60:d=12 -f lavfi -i sine=440:r=48000:d=12 \
             -f lavfi -i sine=880:r=48000:d=12 -map 0:v -map 1:a -map 2:a -c:v libx264 -preset veryfast \
             -pix_fmt yuv420p -g 120 -b:v 8M -c:a aac -metadata:s:a:0 handler_name=Game \
             -metadata:s:a:1 handler_name=Mic",
            &folder.join("source.mp4"),
        );
        folder
    })
}

fn make(arguments: &str, to: &Path) {
    let full = std::env::var_os("SNAPCLUTCH_FULL_FFMPEG").map(PathBuf::from);
    let done = Command::new(full.unwrap_or(ffmpeg().path))
        .args("-v error -nostdin -y".split(' '))
        .args(arguments.split_ascii_whitespace())
        .arg(to)
        .status()
        .unwrap();
    assert!(done.success());
}

fn source() -> PathBuf {
    folder().join("source.mp4")
}

fn close(a: f64, b: f64, by: f64) -> bool {
    (a - b).abs() <= by
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_file_is_read() {
    let info = probe(&ffmpeg(), &source()).unwrap();
    let video = info.video.unwrap();
    assert_eq!(
        (video.width, video.height, video.rate),
        (1280, 720, (60, 1))
    );
    assert!(close(info.duration, 12.0, 0.1));
    let names: Vec<_> = info
        .sounds
        .iter()
        .map(|sound| sound.name.as_deref())
        .collect();
    assert_eq!(names, [Some("Game"), Some("Mic")]);

    let text = folder().join("text.mp4");
    std::fs::write(&text, "this is no video").unwrap();
    assert!(matches!(
        probe(&ffmpeg(), &text),
        Err(MediaError::Unsupported(_))
    ));
}

#[test]
#[ignore = "needs FFmpeg"]
fn pictures_come_out() {
    let ffmpeg = ffmpeg();
    let size = |jpeg: &[u8], name: &str| {
        let path = folder().join(name);
        std::fs::write(&path, jpeg).unwrap();
        let video = probe(&ffmpeg, &path).unwrap().video.unwrap();
        (video.width, video.height)
    };
    let picture = thumbnail(&ffmpeg, &source(), 5.0, 480).unwrap();
    assert_eq!(size(&picture, "thumb.jpg"), (480, 270));
    let none = Cancel::default();
    let short = strip(&ffmpeg, &source(), 12.0, 10, 72, &none).unwrap();
    assert_eq!(size(&short, "short.jpg"), (1280, 72));
    // The way for long files has to give the same shape.
    let hour = folder().join("long.mp4");
    make(
        "-f lavfi -i testsrc2=s=64x36:r=5:d=160 -g 20 -pix_fmt yuv420p",
        &hour,
    );
    // Whatever lies between the moments and the key frames before them.
    for duration in [160.0, 156.0] {
        let long = strip(&ffmpeg, &hour, duration, 6, 72, &none).unwrap();
        assert_eq!(size(&long, "long.jpg"), (768, 72), "{duration}");
    }

    let png = folder().join("shot.png");
    save_picture(&ffmpeg, &[90; 64 * 32 * 4], 64, 32, &png).unwrap();
    for name in ["shot.jpg", "shot.webp"] {
        let to = folder().join(name);
        convert_picture(&ffmpeg, &png, &to, 16).unwrap();
        let info = probe(&ffmpeg, &to).unwrap();
        assert!(info.still, "{name} {info:?}");
        assert_eq!(info.video.unwrap().height, 16);
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn sound_comes_out() {
    let mut samples = 0;
    let mut loudest: f32 = 0.0;
    extract_sound(
        &ffmpeg(),
        &source(),
        1,
        2.0,
        Some(5.0),
        &Cancel::default(),
        &mut |part| {
            assert_eq!(part.len() % 2, 0);
            samples += part.len();
            loudest = part.iter().copied().fold(loudest, f32::max);
            Ok(())
        },
    )
    .unwrap();
    assert!(close(samples as f64 / 96_000.0, 3.0, 0.03), "{samples}");
    assert!((0.05..0.3).contains(&loudest));
    let to = folder().join("one.m4a");
    separate_sound(&ffmpeg(), &source(), 1, &to, &Cancel::default()).unwrap();
    let info = probe(&ffmpeg(), &to).unwrap();
    assert!(info.video.is_none() && close(info.duration, 12.0, 0.1));
}

fn frames(path: &Path, settings: FramesSettings) -> Vec<Vec<u8>> {
    let mut frames = Frames::open(&ffmpeg(), path, settings, &Cancel::default()).unwrap();
    let mut all = Vec::new();
    let mut picture = Vec::new();
    while frames.next(&mut picture).unwrap() {
        all.push(picture.clone());
    }
    all
}

/// Average difference of two pictures.
fn difference(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f64 / a.len() as f64
}

#[test]
#[ignore = "needs FFmpeg"]
fn frames_are_the_right_ones() {
    let settings = FramesSettings {
        from: 11.0,
        width: 320,
        height: 180,
        fps: 60.0,
        pixels: Pixels::Nv12,
    };
    let all = frames(&source(), settings);
    assert_eq!(all.len(), 60);
    // Starting later gives the same pictures, also between two of them.
    let later = frames(
        &source(),
        FramesSettings {
            from: 11.5 + 0.3 / 60.0,
            ..settings
        },
    );
    assert_eq!(later.len(), 30);
    assert!(difference(&later[0], &all[30]) < 0.01);
    let half = frames(
        &source(),
        FramesSettings {
            fps: 30.0,
            ..settings
        },
    );
    assert_eq!(half.len(), 30);
    assert!(difference(&half[5], &all[10]) < 0.01);
    let double = frames(
        &source(),
        FramesSettings {
            fps: 120.0,
            ..settings
        },
    );
    assert!(double.len().abs_diff(120) <= 1);
}

#[test]
#[ignore = "needs FFmpeg"]
fn large_videos_without_a_colour_matrix_keep_their_colours() {
    let from = folder().join("plain.mp4");
    make(
        "-f lavfi -i color=red:s=1280x720:r=30:d=1 -vf scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
         setparams=colorspace=unknown:color_primaries=unknown:color_trc=unknown -c:v libx264 -preset ultrafast",
        &from,
    );
    let settings = FramesSettings {
        from: 0.0,
        width: 64,
        height: 36,
        fps: 1.0,
        pixels: Pixels::Rgba,
    };
    let cut = Cut::whole(&from, &probe(&ffmpeg(), &from).unwrap());
    let small = folder().join("plain small.mp4");
    let output = Output {
        height: 360,
        ..Default::default()
    };
    let none = Cancel::default();
    trim(&ffmpeg(), &cut, &output, &small, &none, &mut |_| {}).unwrap();
    for path in [from, small] {
        let picture = &frames(&path, settings)[0];
        let (red, green, blue) = (picture[0], picture[1], picture[2]);
        // With the matrix of small videos the red would be 224.
        assert!(
            red > 248 && green < 8 && blue < 8,
            "{path:?}: {red} {green} {blue}"
        );
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn hdr_is_as_bright_in_the_renderer_as_in_an_export() {
    let from = folder().join("hdr.mkv");
    make(
        "-f lavfi -i color=0x808080:s=1280x720:r=30:d=1 -vf format=yuv420p10le,\
         setparams=range=tv:colorspace=bt2020nc:color_primaries=bt2020:color_trc=smpte2084 -c:v libx264 -preset ultrafast",
        &from,
    );
    let info = probe(&ffmpeg(), &from).unwrap();
    assert!(info.video.as_ref().unwrap().hdr);
    let to = folder().join("hdr.mp4");
    let cut = Cut::whole(&from, &info);
    let none = Cancel::default();
    trim(&ffmpeg(), &cut, &Output::default(), &to, &none, &mut |_| {}).unwrap();
    for pixels in [Pixels::Rgba, Pixels::Nv12] {
        let settings = FramesSettings {
            from: 0.0,
            width: 64,
            height: 36,
            fps: 1.0,
            pixels,
        };
        let (hdr, plain) = (&frames(&from, settings)[0], &frames(&to, settings)[0]);
        assert!(
            difference(hdr, plain) < 3.0,
            "{pixels:?}: {} and {}",
            hdr[0],
            plain[0]
        );
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn photos_are_turned_as_their_camera_was() {
    let plain = folder().join("photo.jpg");
    make(
        "-f lavfi -i testsrc2=s=400x300 -frames:v 1 -update 1",
        &plain,
    );
    let jpeg = std::fs::read(&plain).unwrap();
    for (orientation, size) in [(1, (400, 300)), (3, (400, 300)), (6, (300, 400))] {
        // One entry that says how the camera was held.
        let mut exif =
            b"\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
        let turned = folder().join(format!("turned {orientation}.jpg"));
        std::fs::write(&turned, [&jpeg[..2], &exif, &jpeg[2..]].concat()).unwrap();
        let video = probe(&ffmpeg(), &turned).unwrap().video.unwrap();
        assert_eq!((video.width, video.height), size, "{orientation}");
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_sound_that_was_made_louder_does_not_crackle() {
    let info = probe(&ffmpeg(), &source()).unwrap();
    let mut cut = Cut::whole(&source(), &info);
    cut.to = 2.0;
    cut.sounds.truncate(1);
    // The tone is at an eighth, so this would be twice the loudest that there is.
    cut.sounds[0].volume = 16.0;
    let to = folder().join("loud.mp4");
    let none = Cancel::default();
    trim(&ffmpeg(), &cut, &Output::default(), &to, &none, &mut |_| {}).unwrap();
    let mut loudest: f32 = 0.0;
    extract_sound(&ffmpeg(), &to, 0, 0.5, None, &none, &mut |part| {
        loudest = part.iter().map(|it| it.abs()).fold(loudest, f32::max);
        Ok(())
    })
    .unwrap();
    // The encoder may add a little.
    assert!((0.9..1.1).contains(&loudest), "{loudest}");
}

#[test]
#[ignore = "needs FFmpeg"]
fn pictures_and_sound_become_a_video() {
    let to = folder().join("encoded.mp4");
    let settings = EncodeSettings {
        width: 641,
        height: 360,
        fps: 29.97,
        pixels: Pixels::Rgba,
        codec: Codec::H264,
        effort: Effort::Fast,
        rate: Rate::Quality(80.0),
    };
    let cancel = Cancel::default();
    let encode = Encode::start(&ffmpeg(), &settings, Sound::Stream, &to, &cancel).unwrap();
    for at in 0..60u8 {
        let mut picture = vec![255; Pixels::Rgba.bytes(641, 360)];
        picture.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| {
            pixel[0] = 200;
            pixel[1] = at * 4;
            pixel[2] = 30;
        });
        encode.frame(&picture).unwrap();
        encode.sound(&[0.1; 3204]).unwrap();
    }
    let done = encode.finish().unwrap();
    assert_eq!((done.width, done.height), (640, 360));
    let info = probe(&ffmpeg(), &to).unwrap();
    assert_eq!(info.sounds.len(), 1);
    assert_eq!(info.video.unwrap().rate, (30000, 1001));
    // The colors come back.
    let settings = FramesSettings {
        from: 1.0,
        width: 640,
        height: 360,
        fps: 29.97,
        pixels: Pixels::Rgba,
    };
    let pixel = &frames(&to, settings)[0][..3];
    assert!(
        pixel[0].abs_diff(200) < 6 && pixel[1].abs_diff(120) < 8 && pixel[2].abs_diff(30) < 6,
        "{pixel:?}"
    );

    // Ending it early leaves nothing.
    let other = folder().join("given up.mp4");
    let settings = EncodeSettings {
        width: 320,
        height: 180,
        fps: 30.0,
        pixels: Pixels::Nv12,
        codec: Codec::H264,
        effort: Effort::Fast,
        rate: Rate::Intermediate,
    };
    let encode = Encode::start(&ffmpeg(), &settings, Sound::None, &other, &cancel).unwrap();
    encode
        .frame(&vec![128; Pixels::Nv12.bytes(320, 180)])
        .unwrap();
    drop(encode);
    assert!(!other.exists());
}

#[test]
#[ignore = "needs FFmpeg"]
fn trimming_copies_and_starts_at_the_right_picture() {
    let ffmpeg = ffmpeg();
    let info = probe(&ffmpeg, &source()).unwrap();
    let mut cut = Cut::whole(&source(), &info);
    (cut.from, cut.to) = (3.5, 6.5);
    let small = |from| FramesSettings {
        from,
        width: 320,
        height: 180,
        fps: 60.0,
        pixels: Pixels::Nv12,
    };
    let wanted = frames(&source(), small(3.5));
    let run = |cut: &Cut, output: &Output, name: &str| {
        let to = folder().join(name);
        let done = trim(&ffmpeg, cut, output, &to, &Cancel::default(), &mut |_| {}).unwrap();
        let first = frames(&to, small(0.0));
        assert!(difference(&first[0], &wanted[0]) < 3.0, "{name}");
        assert!(
            close(first.len() as f64, 180.0, 4.0),
            "{name}: {}",
            first.len()
        );
        (done, probe(&ffmpeg, &to).unwrap())
    };
    let copied = Output::default();
    let (done, info) = run(&cut, &copied, "copied.mp4");
    assert_eq!((done.encoder, info.sounds.len()), (None, 1));

    cut.separate = true;
    cut.sounds[1].volume = 0.5;
    let (_, info) = run(&cut, &copied, "separate.mp4");
    let names: Vec<_> = info
        .sounds
        .iter()
        .map(|sound| sound.name.as_deref())
        .collect();
    assert_eq!(names, [Some("Mix"), Some("Game"), Some("Mic")]);

    cut.exact = true;
    let (done, _) = run(&cut, &copied, "exact.mp4");
    assert!(done.encoder.is_some());
    cut.from = 4.0;
    cut.to = 7.0;
    let to = folder().join("at key.mp4");
    let done = trim(&ffmpeg, &cut, &copied, &to, &Cancel::default(), &mut |_| {}).unwrap();
    assert_eq!(done.encoder, None, "4.0 is a key frame");

    cut.from = 3.5;
    cut.to = 6.5;
    let smaller = Output {
        height: 360,
        quality: 90.0,
        ..Default::default()
    };
    let (done, _) = run(&cut, &smaller, "smaller.mp4");
    assert_eq!((done.width, done.height), (640, 360));
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_preview_can_be_shown() {
    let from = folder().join("strange.mkv");
    make(
        "-f lavfi -i testsrc2=s=1920x1080:r=30:d=3 -c:v libx264 -preset ultrafast -pix_fmt yuv444p",
        &from,
    );
    let info = probe(&ffmpeg(), &from).unwrap();
    assert!(needs_preview_copy(&info));
    let to = folder().join("preview.mp4");
    preview_copy(
        &ffmpeg(),
        &from,
        &info,
        &to,
        &Cancel::default(),
        &mut |_| {},
    )
    .unwrap();
    let info = probe(&ffmpeg(), &to).unwrap();
    assert!(!needs_preview_copy(&info), "{info:?}");
    assert_eq!(info.video.unwrap().height, 720);
}

/// Every kind of clip has to end up below the limit, and to use it if it is hard.
#[test]
#[ignore = "needs FFmpeg"]
fn clips_fit() {
    let ffmpeg = ffmpeg();
    let noise = "geq=random(1)*255:128:128";
    let clips = [
("noise", format!("-f lavfi -i nullsrc=s=640x360:r=60:d=6,{noise} -c:v libx264 -preset ultrafast -crf 12"), 1.0, false),
        ("hard", "-f lavfi -i testsrc2=s=1280x720:r=60:d=10,noise=alls=12:allf=t -c:v libx264 -preset ultrafast -crf 12".into(), 1.0, true),
        ("tall", "-f lavfi -i testsrc2=s=608x1080:r=60:d=8 -f lavfi -i sine=d=8 -c:v libx264 -preset ultrafast -crf 5".into(), 1.0, true),
        ("odd", "-f lavfi -i testsrc2=s=853x479:r=50:d=5 -c:v libx264 -pix_fmt yuv444p -preset ultrafast -crf 3".into(), 0.5, false),
        ("still", "-f lavfi -i color=red:s=1920x1080:r=30:d=20 -c:v ffv1".into(), 0.1, false),
        ("short", "-f lavfi -i testsrc2=s=1280x720:r=60:d=0.3 -c:v libx264 -preset ultrafast -crf 0".into(), 0.05, false),
    ];
    let settings = ExportSettings {
        floor: 0.0,
        ..Default::default()
    };
    for (name, arguments, target, hard) in clips {
        let from = folder().join(format!("{name}.mkv"));
        make(&arguments, &from);
        let info = probe(&ffmpeg, &from).unwrap();
        let cut = Cut::whole(&from, &info);
        for effort in [Effort::Fast, Effort::Best] {
            let output = Output {
                target_mb: Some(target),
                effort,
                ..Default::default()
            };
            let to = folder().join(format!("{name} fits.mp4"));
            let mut last = 0.0;
            let done = fit::fit(
                &ffmpeg,
                &cut,
                &output,
                &settings,
                &to,
                &Cancel::default(),
                &mut |at| {
                    assert!(at >= last - 1e-4 && at <= 1.0);
                    last = at;
                },
            )
            .unwrap_or_else(|error| panic!("{name}: {error}"));
            let used = done[0].bytes as f64 / f64::from(target) / 1e6;
            println!(
                "{name} {effort:?}: {:.3} {}x{} {}",
                used, done[0].width, done[0].height, done[0].fps
            );
            assert!(used <= 0.97, "{name}: {used}");
            assert!(!hard || used >= 0.90, "{name}: {used}");
            let result = probe(&ffmpeg, &to).unwrap();
            let (before, after) = (info.video.as_ref().unwrap(), result.video.unwrap());
            assert!(after.width <= before.width && after.height <= before.height);
            assert!(
                close(result.duration, info.duration, 0.12),
                "{name}: {}",
                result.duration
            );
        }
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn clips_that_fit_are_copied_and_impossible_ones_are_split() {
    let ffmpeg = ffmpeg();
    let info = probe(&ffmpeg, &source()).unwrap();
    let cut = Cut::whole(&source(), &info);
    let none = Cancel::default();
    let to = folder().join("fit.mp4");
    let settings = ExportSettings::default();
    let output = |target| Output {
        target_mb: Some(target),
        ..Default::default()
    };
    let done = fit::fit(
        &ffmpeg,
        &cut,
        &output(50.0),
        &settings,
        &to,
        &none,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(done[0].encoder, None);

    let strict = ExportSettings {
        floor: 60.0,
        ..settings
    };
    let mut output = output(0.2);
    let Err(MediaError::CannotFit(plan)) =
        fit::fit(&ffmpeg, &cut, &output, &strict, &to, &none, &mut |_| {})
    else {
        panic!("12 seconds of moving patterns do not fit into 0.2 MB");
    };
    assert!(
        plan.parts > 1 && plan.minimum_bytes > 200_000 && !plan.fits,
        "{plan:?}"
    );
    output.split = true;
    let to = folder().join("part.mp4");
    let parts = fit::fit(&ffmpeg, &cut, &output, &strict, &to, &none, &mut |_| {}).unwrap();
    assert!(parts.len() > 1);
    let sum: f64 = parts.iter().map(|part| part.duration).sum();
    assert!(close(sum, 12.0, 0.1));
    for part in &parts {
        assert!(part.bytes <= 194_000 && part.path.exists(), "{part:?}");
    }
    let nothing = std::fs::read_dir(folder())
        .unwrap()
        .filter(|file| {
            file.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".snapclutch")
        })
        .count();
    // Other tests run at the same time and have files of their own for a moment.
    assert!(nothing < 8);
}

/// Everything about sizes can be answered from a small file that was made before.
#[test]
#[ignore = "needs FFmpeg"]
fn a_clip_that_was_analysed_needs_no_measuring() {
    let ffmpeg = ffmpeg();
    let none = Cancel::default();
    // A file of its own, because what is known about a clip is shared by all tests.
    let from = folder().join("known.mp4");
    make(
        "-f lavfi -i testsrc2=s=1280x720:r=60:d=12,noise=alls=10:allf=t -c:v libx264 -preset ultrafast -crf 16 -g 60",
        &from,
    );
    let analysis = fit::analyse(&ffmpeg, &from, &none).unwrap();
    let file = folder().join("known.json");
    analysis.save(&file).unwrap();
    assert!(std::fs::metadata(&file).unwrap().len() < 20_000);
    // The last digit of a number can change on the way.
    let analysis = fit::Analysis::load(&file, &from).unwrap();
    assert_eq!(fit::Analysis::load(&file, &source()), None);

    let settings = ExportSettings {
        floor: 0.0,
        ..Default::default()
    };
    let mut cut = Cut::whole(&from, &probe(&ffmpeg, &from).unwrap());
    (cut.from, cut.to) = (2.5, 11.0);
    let plan = |size| fit::plan_with(&ffmpeg, &analysis, &cut, size, &settings).unwrap();
    // The first call may have to look for encoders.
    plan(1.0);
    let start = std::time::Instant::now();
    let qualities: Vec<f32> = [0.5, 1.0, 2.0, 4.0].map(|size| plan(size).quality).into();
    assert!(start.elapsed().as_millis() < 200, "{:?}", start.elapsed());
    assert!(
        qualities.windows(2).all(|pair| pair[1] > pair[0] - 1.0),
        "{qualities:?}"
    );

    fit::remember(analysis.clone());
    assert_eq!(
        fit::plan(&ffmpeg, &cut, 1.0, &settings, &none),
        Ok(plan(1.0))
    );
    let output = Output {
        target_mb: Some(1.5),
        ..Default::default()
    };
    let to = folder().join("known fits.mp4");
    let done = fit::fit(&ffmpeg, &cut, &output, &settings, &to, &none, &mut |_| {}).unwrap();
    let used = done[0].bytes as f64 / 1.5e6;
    assert!((0.88..=0.97).contains(&used), "{used}");
    let result = probe(&ffmpeg, &to).unwrap();
    assert!(close(result.duration, 8.5, 0.05), "{}", result.duration);
    let measured = fit::quality(&ffmpeg, &cut, &to, &none).unwrap();
    println!("expected {:?}, measured {measured}", done[0].quality);
}

#[test]
#[ignore = "needs FFmpeg"]
fn samples_are_only_looked_at_once() {
    let path = folder().join("samples.mp4");
    make(
        "-f lavfi -i testsrc2=s=1280x720:r=60:d=2,noise=alls=12:allf=t -c:v libx264 -preset ultrafast -crf 8",
        &path,
    );
    let samples = fit::Samples {
        path,
        duration: 60.0,
        sound: true,
    };
    let settings = ExportSettings::default();
    let mut last = 0.0;
    for (index, target) in [8.0, 10.0, 25.0, 50.0, 200.0].into_iter().enumerate() {
        let start = std::time::Instant::now();
        let none = Cancel::default();
        let plan = fit::plan_samples(&ffmpeg(), &samples, target, &settings, &none).unwrap();
        println!("{target} MB: {:?} {plan:?}", start.elapsed());
        assert!(index == 0 || start.elapsed().as_millis() < 100);
        // A little can go into a larger picture instead.
        assert!(plan.quality >= last - 3.0, "{target} MB");
        last = plan.quality;
    }
    assert!(last > 90.0);
}

#[test]
#[ignore = "needs FFmpeg"]
fn work_can_be_ended() {
    let cancel = Cancel::default();
    cancel.cancel();
    let info = probe(&ffmpeg(), &source()).unwrap();
    let cut = Cut::whole(&source(), &info);
    let to = folder().join("never.mp4");
    let result = trim(
        &ffmpeg(),
        &cut,
        &Output::default(),
        &to,
        &cancel,
        &mut |_| {},
    );
    assert_eq!(result, Err(MediaError::Cancelled));
    assert!(!to.exists());
}
