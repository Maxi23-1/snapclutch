//! Still pictures: thumbnails, the strip under the player, screenshots.

use crate::probe::pictures_of;
use crate::run::{self, Args, Process, Unfinished};
use crate::{Cancel, Ffmpeg, MediaError, Result};
use std::io::Write;
use std::path::Path;
use std::process::Stdio;

/// Below this, every picture is read. Key frames alone would repeat too often.
const READ_ALL: f64 = 15.0;
/// Up to this, one pass over the key frames is the fastest. Longer files are opened once for every picture.
const ONE_PASS: f64 = 150.0;

const JPEG: &str = "-frames:v 1 -c:v mjpeg -q:v 4 -f image2pipe pipe:1";

/// A JPEG of the moment `at`, `width` wide, or smaller if the video is.
pub fn thumbnail(ffmpeg: &Ffmpeg, path: &Path, at: f64, width: u32) -> Result<Vec<u8>> {
    let take = |at: f64, exact: bool| {
        let mut args = Args::new();
        args.add("-an -sn -dn -threads 2");
        if !exact {
            args.add("-noaccurate_seek -skip_frame nokey");
        }
        args.input(path, at, None);
        args.pair(
            "-vf",
            format!("scale='min({width},iw)':-2:out_range=pc,setsar=1,format=yuvj420p"),
        );
        args.add(JPEG);
        run::output(ffmpeg, &args, &Cancel::default())
    };
    // The key frame before that moment is good enough and much faster. Not every file has one.
    for (at, exact) in [(at, false), (at, true), (0.0, true)] {
        let picture = take(at, exact)?;
        if !picture.is_empty() {
            return Ok(picture);
        }
    }
    Err(MediaError::Unsupported("it has no pictures".into()))
}

/// `count` pictures from the start to the end, next to each other in one JPEG. All have the same size.
pub fn strip(
    ffmpeg: &Ffmpeg,
    path: &Path,
    duration: f64,
    count: u32,
    height: u32,
    cancel: &Cancel,
) -> Result<Vec<u8>> {
    let count = count.clamp(1, 60);
    let size = format!("scale=-2:{height}:out_range=pc,setsar=1,format=yuvj420p");
    let mut args = Args::new();
    if duration <= ONE_PASS {
        args.add("-an -sn -dn");
        if duration > READ_ALL {
            args.add("-discard nokey -skip_frame nokey");
        }
        args.input(path, 0.0, None);
        let rate = f64::from(count) / duration.max(0.04);
        args.pair(
            "-vf",
            format!("fps={rate:.6}:start_time=0,{size},tpad=stop_mode=clone:stop={count},tile={count}x1"),
        );
    } else {
        // A cover can come before the video.
        let stream = pictures_of(ffmpeg, path).unwrap_or_default().stream;
        let mut graph = String::new();
        for index in 0..count {
            let at = duration * (f64::from(index) + 0.5) / f64::from(count);
            args.add("-an -sn -dn -threads 1 -skip_frame nokey -noaccurate_seek");
            args.input(path, at, None);
            graph += &format!("[{index}:{stream}]trim=end_frame=1,setpts=0,{size}[p{index}];");
        }
        for index in 0..count {
            graph += &format!("[p{index}]");
        }
        graph += &format!("hstack=inputs={count}");
        args.pair("-filter_complex", graph);
    }
    args.add(JPEG);
    let picture = run::output(ffmpeg, &args, cancel)?;
    if picture.is_empty() {
        return Err(MediaError::Unsupported("it has no pictures".into()));
    }
    Ok(picture)
}

/// How a picture is written, by the extension of its file.
fn picture_format(path: &Path) -> &'static str {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "-c:v mjpeg -q:v 2 -pix_fmt yuvj444p -f image2 -update 1",
        "webp" => "-c:v libwebp -quality 92 -f webp",
        _ => "-c:v png -compression_level 6 -f image2 -update 1",
    }
}

/// Changes the format of a picture, by the extension of `to`, and makes it smaller if it is higher than
/// `height`. 0 keeps the size.
pub fn convert_picture(ffmpeg: &Ffmpeg, from: &Path, to: &Path, height: u32) -> Result<()> {
    let file = Unfinished::next_to(to)?;
    let mut args = Args::new();
    args.input(from, 0.0, None);
    if height > 0 {
        args.pair("-vf", format!("scale=-2:'min({height},ih)':flags=lanczos"));
    }
    args.add("-frames:v 1")
        .add(picture_format(to))
        .path(&file.path);
    run::output(ffmpeg, &args, &Cancel::default())?;
    file.finish()?;
    Ok(())
}

/// Writes a picture from memory: blue, green, red and one unused byte for each pixel, without gaps.
pub fn save_picture(
    ffmpeg: &Ffmpeg,
    pixels: &[u8],
    width: u32,
    height: u32,
    to: &Path,
) -> Result<()> {
    if pixels.len() != width as usize * height as usize * 4 {
        return Err(MediaError::Other("the picture has the wrong size".into()));
    }
    let file = Unfinished::next_to(to)?;
    let mut args = Args::new();
    args.add("-f rawvideo -pixel_format bgr0");
    args.pair("-video_size", format!("{width}x{height}"));
    args.add("-i pipe:0 -frames:v 1")
        .add(picture_format(to))
        .path(&file.path);
    let mut command = run::command(ffmpeg, &args);
    let mut process = Process::start(ffmpeg, command.stdin(Stdio::piped()))?;
    let mut stdin = process.child.stdin.take().expect("stdin is piped");
    // If this fails, FFmpeg has ended and its log says why.
    let _ = stdin.write_all(pixels);
    drop(stdin);
    process.finish()?;
    file.finish()?;
    Ok(())
}
