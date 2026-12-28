//! Compares a recording of the test game with what the game showed.

use crate::stamp;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub seconds: f64,
    pub frames: usize,
    /// Kilobits per second of the whole file, sound included.
    pub bitrate: f64,
    pub megabytes: f64,
    /// Frames per second that the recorder was told to make.
    pub wanted_fps: f64,
    /// Times at which there should be a picture in the file, but is none.
    pub missing: usize,
    /// Pictures that show the same frame as the one before, although the game had a new one by then.
    pub doubled: usize,
    /// Seconds at the beginning in which the game is not to be seen yet. They are left out of the rest.
    pub late: f64,
    /// Pictures whose number could not be read.
    pub unreadable: usize,
    /// How far the steps between recorded pictures are off from the steps between the same frames in the game, as a
    /// standard deviation in milliseconds. High values look like stutter in the recording.
    pub judder: f64,
}

impl Clip {
    /// Something was recorded, but it is not the game. Then its cost says nothing either.
    pub fn is_of_something_else(&self) -> bool {
        self.unreadable * 10 > self.frames
    }
}

/// `shown` holds the time of every frame of the game. `pictures` are time and number of what was recorded.
fn compare(pictures: &[(f64, Option<u32>)], shown: &[f64], fps: f64) -> Clip {
    let step = 1.0 / fps;
    let begin = pictures.iter().position(|picture| picture.1.is_some());
    // If the game is never to be seen, nothing is left out.
    let begin = begin.unwrap_or(0);
    let late = pictures
        .get(begin)
        .map_or(0.0, |picture| picture.0 - pictures[0].0);
    let pictures = &pictures[begin..];
    let mut clip = Clip {
        frames: pictures.len(),
        wanted_fps: fps,
        late,
        unreadable: pictures.iter().filter(|one| one.1.is_none()).count(),
        ..Clip::default()
    };
    let (Some(first), Some(last)) = (pictures.first(), pictures.last()) else {
        return clip;
    };
    clip.seconds = last.0 - first.0 + step;
    // Counted over the whole clip. Some recorders write down when each picture was really taken, so a single step
    // may be longer or shorter although nothing was lost.
    clip.missing = ((clip.seconds / step).round() as usize).saturating_sub(pictures.len());
    let mut errors = Vec::new();
    for pair in pictures.windows(2) {
        let ((from, before), (to, after)) = (pair[0], pair[1]);
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        let at = |number: u32| shown.get(number as usize).copied();
        if before == after {
            // If the game itself was slow, repeating its frame is right.
            let next = at(before + 1).zip(at(before));
            clip.doubled += usize::from(next.is_some_and(|(next, now)| next - now < step));
        }
        if let (Some(before), Some(after)) = (at(before), at(after)) {
            errors.push(((after - before) - (to - from)) * 1000.0);
        }
    }
    let squares: f64 = errors.iter().map(|error| error * error).sum();
    clip.judder = (squares / errors.len().max(1) as f64).sqrt();
    clip
}

/// The times of all frames, as the game wrote them down.
pub fn moments(bytes: &[u8]) -> Vec<f64> {
    let times = bytes.as_chunks::<8>().0.iter();
    times.map(|time| f64::from_le_bytes(*time)).collect()
}

/// The time in a line of FFmpeg's `showinfo`.
fn time_of(line: &str) -> Option<f64> {
    let rest = line.split_once("pts_time:")?.1;
    rest.split_whitespace().next()?.parse().ok()
}

/// Reads a whole recording with FFmpeg. `shown` as in [`compare`].
pub fn read(ffmpeg: &Path, file: &Path, shown: &[f64], fps: f64) -> Result<Clip, String> {
    let row = |top| {
        format!(
            "crop={}:{}:{}:{top}",
            stamp::WIDTH,
            stamp::BLOCK,
            stamp::LEFT
        )
    };
    let [first, second] = stamp::ROWS;
    // Recorders may scale, so the picture gets its size back first.
    let filter = format!(
        "showinfo,scale=1920:1080:flags=area,format=gray,split[a][b];[a]{}[c];[b]{}[d];[c][d]vstack",
        row(first),
        row(second)
    );
    let mut child = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-vf", &filter])
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{}: {error}", ffmpeg.display()))?;
    let mut messages = child.stderr.take().expect("it is piped");
    let messages = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = messages.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let mut output = child.stdout.take().expect("it is piped");
    let one = stamp::WIDTH * stamp::BLOCK;
    let mut pixels = vec![0; one * 2];
    let mut numbers = Vec::new();
    while output.read_exact(&mut pixels).is_ok() {
        numbers.push(stamp::read(&pixels[..one]).or_else(|| stamp::read(&pixels[one..])));
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    let messages = messages.join().unwrap_or_default();
    if !status.success() || numbers.is_empty() {
        let last = messages.lines().last().unwrap_or_default();
        return Err(format!("{} cannot be read: {last}", file.display()));
    }
    let times: Vec<f64> = messages.lines().filter_map(time_of).collect();
    if times.len() != numbers.len() {
        return Err(format!(
            "{} times for {} pictures",
            times.len(),
            numbers.len()
        ));
    }
    let pictures: Vec<_> = times.into_iter().zip(numbers).collect();
    let mut clip = compare(&pictures, shown, fps);
    let bytes = file.metadata().map_or(0, |data| data.len()) as f64;
    clip.megabytes = bytes / 1e6;
    clip.bitrate = bytes * 8.0 / 1000.0 / (clip.seconds + clip.late);
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with 120 frames per second.
    fn shown() -> Vec<f64> {
        (0..1200)
            .map(|index| 100.0 + index as f64 / 120.0)
            .collect()
    }

    fn even(count: u32) -> Vec<(f64, Option<u32>)> {
        let one = |index: u32| (f64::from(index) / 60.0, Some(40 + index * 2));
        (0..count).map(one).collect()
    }

    #[test]
    fn a_perfect_recording() {
        let clip = compare(&even(300), &shown(), 60.0);
        assert_eq!((clip.missing, clip.doubled, clip.unreadable), (0, 0, 0));
        assert!((clip.seconds - 5.0).abs() < 1e-9 && clip.judder < 1e-6);
    }

    #[test]
    fn lost_and_doubled_pictures_are_counted() {
        let mut pictures = even(300);
        pictures[10].1 = pictures[9].1;
        pictures[50].1 = None;
        pictures.drain(100..103);
        let clip = compare(&pictures, &shown(), 60.0);
        assert_eq!((clip.missing, clip.doubled, clip.unreadable), (3, 1, 1));
        assert!(!clip.is_of_something_else() && clip.judder > 0.5);

        let mut pictures = even(300);
        pictures[..60]
            .iter_mut()
            .for_each(|picture| picture.1 = None);
        let clip = compare(&pictures, &shown(), 60.0);
        assert_eq!((clip.frames, clip.unreadable), (240, 0));
        assert!((clip.late - 1.0).abs() < 1e-9);
    }

    #[test]
    fn uneven_times_are_not_losses() {
        let mut pictures = even(300);
        for (index, picture) in pictures.iter_mut().enumerate() {
            picture.0 += [0.0, 0.009, -0.007][index % 3];
        }
        let clip = compare(&pictures, &shown(), 60.0);
        assert_eq!((clip.missing, clip.doubled), (0, 0));
        assert!(clip.judder > 5.0);
    }

    #[test]
    fn a_black_recording_is_noticed() {
        let black: Vec<_> = even(300)
            .into_iter()
            .map(|(time, _)| (time, None))
            .collect();
        assert!(compare(&black, &shown(), 60.0).is_of_something_else());
    }

    #[test]
    fn repeating_a_slow_game_is_right() {
        // 30 frames per second in a recording with 60.
        let slow: Vec<f64> = (0..200).map(|index| f64::from(index) / 30.0).collect();
        let one = |index: u32| (f64::from(index) / 60.0, Some(index / 2));
        let pictures: Vec<_> = (0..200).map(one).collect();
        assert_eq!(compare(&pictures, &slow, 60.0).doubled, 0);
    }

    #[test]
    fn times_are_found() {
        let line = "[Parsed_showinfo_0 @ 0x1] n:   1 pts:    256 pts_time:0.0166667 duration: 256";
        assert_eq!(time_of(line), Some(0.0166667));
        assert_eq!(time_of("Stream #0:0"), None);
    }
}
