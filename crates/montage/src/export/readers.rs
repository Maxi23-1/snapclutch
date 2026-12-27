//! Reads the sources of a project ahead of the renderer. Every clip that is seen has a thread of its own that
//! starts a moment before it is needed and ends right after.

use crate::{Content, PictureClip, Project};
use snapclutch_media::{
    Cancel, Ffmpeg, Frames, FramesSettings, Info, MediaError, Pixels, Result,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        mpsc::{channel, sync_channel, Receiver, Sender, SyncSender},
        Arc,
    },
    thread,
};

/// Pictures that wait for the renderer. A few, so that a slow moment of the disk is not felt.
const AHEAD: usize = 6;
/// Frames before its first one that a source is opened. FFmpeg takes a moment to start.
const EARLY: u64 = 90;
/// Memory for the pictures of a stretch that is played backwards.
const BACKWARDS_BYTES: usize = 64 << 20;
/// Stretches that are read at the same time when they are played backwards.
const BACKWARDS_AT_ONCE: usize = 3;
/// Larger still pictures are made smaller before they go to the graphics card.
const LARGEST_STILL: u32 = 4096;

/// What a clip needs from its source during the export.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Need {
    /// Frames of the export, first and last.
    pub first: u64,
    pub last: u64,
    path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
    /// Pictures per second that are read, and the picture that is read first, counted in that rate.
    fps: f64,
    start: u64,
    way: Way,
    /// Seconds of the source for each frame of the export.
    step: f64,
    /// Seconds in the source at the first frame.
    from: f64,
    duration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Forwards,
    Backwards,
    /// One picture is enough.
    Still,
}

/// Rounding never turns a moment into the picture before it.
const CLOSE: f64 = 1e-3;

impl Need {
    /// The number of the picture, counted from the first one that is read, for a frame of the export.
    pub fn picture(&self, frame: u64) -> u64 {
        let frame = frame.clamp(self.first, self.last);
        let time = self.from + (frame - self.first) as f64 * self.step;
        let last = ((self.duration * self.fps).round() as u64).saturating_sub(1);
        match self.way {
            Way::Still => 0,
            Way::Forwards => {
                let picture = (time * self.fps + CLOSE).floor().max(0.0) as u64;
                picture.min(last).saturating_sub(self.start)
            }
            Way::Backwards => {
                let picture = ((time * self.fps - CLOSE).ceil() - 1.0).max(0.0) as u64;
                self.start.saturating_sub(picture.min(last))
            }
        }
    }

    pub fn is_video(&self) -> bool {
        self.pixels == Pixels::Nv12
    }
}

/// Finds the frames in which each clip with a source is seen, by its id.
pub(super) fn needs(
    project: &Project,
    from: f64,
    fps: f64,
    frames: u64,
    height: u32,
    infos: &HashMap<String, Info>,
) -> HashMap<String, Need> {
    let mut seen: HashMap<&str, (&PictureClip, u64, u64)> = HashMap::new();
    for frame in 0..frames {
        for shown in project.shown(from + frame as f64 / fps) {
            let before = match shown.transition.map(|change| change.side) {
                Some(crate::Side::Enters(before)) => before,
                _ => None,
            };
            for clip in [Some(shown.layer.clip), before.map(|seen| seen.clip)].into_iter().flatten() {
                let entry = seen.entry(&clip.id).or_insert((clip, frame, frame));
                entry.2 = frame;
            }
        }
    }
    let mut needs = HashMap::new();
    for (id, (clip, first, last)) in seen {
        let Content::Media { media } = &clip.content else {
            continue;
        };
        let (Some(info), Some(media)) = (infos.get(media), project.media(media)) else {
            continue;
        };
        let Some(video) = &info.video else {
            continue;
        };
        let at = from + first as f64 / fps - clip.start;
        let is_still = info.still || clip.freeze || info.duration <= 0.0;
        let rate = video.fps.min(fps / clip.speed);
        let time = clip.source_time(at, info.duration);
        let pictures = ((info.duration * rate).round() as u64).saturating_sub(1);
        let (way, start) = if is_still {
            (Way::Still, 0)
        } else if clip.reverse {
            (Way::Backwards, (((time * rate - CLOSE).ceil() - 1.0).max(0.0) as u64).min(pictures))
        } else {
            (Way::Forwards, ((time * rate + CLOSE).floor() as u64).min(pictures))
        };
        let (width, height) = read_size(project, clip, (video.width, video.height), info.still, height);
        needs.insert(
            id.to_owned(),
            Need {
                first,
                last,
                path: media.path.clone(),
                width,
                height,
                pixels: if info.still || has_alpha(&video.pixel_format) {
                    Pixels::Rgba
                } else {
                    Pixels::Nv12
                },
                fps: if is_still { video.fps } else { rate },
                start,
                way,
                step: clip.speed / fps * if clip.reverse { -1.0 } else { 1.0 },
                from: if is_still && !info.still { clip.source_time(0.0, info.duration) } else { time },
                duration: info.duration,
            },
        );
    }
    needs
}

fn has_alpha(pixel_format: &str) -> bool {
    ["yuva", "rgba", "bgra", "argb", "abgr", "gbrap", "ya8", "ya16", "pal8"]
        .iter()
        .any(|name| pixel_format.starts_with(name))
}

/// The source's own size, or less if it is seen much smaller all the time.
fn read_size(
    project: &Project,
    clip: &PictureClip,
    (width, height): (u32, u32),
    is_still: bool,
    canvas_height: u32,
) -> (u32, u32) {
    let scales = clip.scale.keys.iter().map(|key| key.value).chain([clip.scale.value]);
    let mut largest = clip.clone();
    // Some easings go beyond their keys for a moment.
    largest.scale = crate::Animated::still(scales.fold(0.0, f32::max) * 1.1);
    let natural = crate::Natural::Pixels(width as f64, height as f64);
    let place = largest.place(0.0, natural, (project.canvas.width, project.canvas.height));
    let left = 1.0 - clip.crop[1] - clip.crop[3];
    let needed = place.height as f64 * canvas_height as f64 / left.max(0.01) as f64;
    let mut scale = needed / height.max(1) as f64;
    if scale > 0.66 {
        scale = 1.0;
    }
    if is_still {
        scale = scale.min(LARGEST_STILL as f64 / width.max(height).max(1) as f64);
    }
    if scale >= 1.0 {
        return (width.next_multiple_of(2), height.next_multiple_of(2));
    }
    let even = |side: u32| ((side as f64 * scale / 2.0).ceil() as u32 * 2).max(2);
    (even(width), even(height))
}

/// A source that is being read.
pub(super) struct Reader {
    pictures: Receiver<Result<Vec<u8>>>,
    /// Buffers go back to be filled again.
    used: Sender<Vec<u8>>,
    /// The number of the picture that `next` gives.
    next: u64,
}

impl Reader {
    fn open(need: &Need, ffmpeg: &Ffmpeg, cancel: &Cancel) -> Self {
        let (sender, pictures) = sync_channel(AHEAD);
        let (used, empty) = channel();
        let (need, ffmpeg, cancel) = (need.clone(), ffmpeg.clone(), cancel.clone());
        thread::spawn(move || {
            let result = match need.way {
                Way::Backwards => backwards(&need, &ffmpeg, &cancel, &sender),
                _ => forwards(&need, &ffmpeg, &cancel, &sender, &empty),
            };
            if let Err(error) = result {
                let _ = sender.send(Err(error));
            }
        });
        Self { pictures, used, next: 0 }
    }

    /// The picture with this number. `None` if the source has ended, or if it was given before.
    pub fn picture(&mut self, number: u64) -> Result<Option<Vec<u8>>> {
        let mut last = None;
        while self.next <= number {
            match self.pictures.recv() {
                Ok(picture) => {
                    if let Some(skipped) = last.replace(picture?) {
                        self.give_back(skipped);
                    }
                    self.next += 1;
                }
                // Files are often a little shorter than they say. The last picture stays.
                Err(_) => self.next = u64::MAX,
            }
        }
        Ok(last)
    }

    pub fn give_back(&self, picture: Vec<u8>) {
        let _ = self.used.send(picture);
    }
}

fn settings(need: &Need, picture: u64) -> FramesSettings {
    let from = match need.way {
        Way::Still => need.from,
        _ => picture as f64 / need.fps,
    };
    FramesSettings {
        from,
        width: need.width,
        height: need.height,
        fps: need.fps,
        pixels: need.pixels,
    }
}

fn forwards(
    need: &Need,
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
    sender: &SyncSender<Result<Vec<u8>>>,
    empty: &Receiver<Vec<u8>>,
) -> Result<()> {
    let count = need.picture(need.last) + 1;
    let mut frames = Frames::open(ffmpeg, &need.path, settings(need, need.start), cancel)?;
    for number in 0..count {
        let mut picture = empty.try_recv().unwrap_or_default();
        if !frames.next(&mut picture)? {
            return if number > 0 {
                Ok(())
            } else if need.way == Way::Forwards && need.start > 0 {
                // The place is behind the last picture, so the last one it has is wanted.
                last_picture(need, ffmpeg, cancel).map(|picture| drop(sender.send(Ok(picture))))
            } else {
                Err(MediaError::Unsupported("it has no pictures".into()))
            };
        }
        // Nobody listens any more once the clip is over.
        if sender.send(Ok(picture)).is_err() {
            break;
        }
    }
    Ok(())
}

/// The last picture there is before the first one that was asked for.
fn last_picture(need: &Need, ffmpeg: &Ffmpeg, cancel: &Cancel) -> Result<Vec<u8>> {
    let mut found = None;
    let start = need.start.saturating_sub((need.fps * 2.0).ceil() as u64);
    let mut frames = Frames::open(ffmpeg, &need.path, settings(need, start), cancel)?;
    let mut picture = Vec::new();
    while frames.next(&mut picture)? {
        found = Some(std::mem::take(&mut picture));
    }
    found.ok_or_else(|| MediaError::Unsupported("it ends before this place".into()))
}

/// Videos can only be read forwards. So this reads short stretches, the last one first, and turns each around.
fn backwards(
    need: &Need,
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
    sender: &SyncSender<Result<Vec<u8>>>,
) -> Result<()> {
    let bytes = need.pixels.bytes(need.width, need.height);
    let portion = (BACKWARDS_BYTES / bytes.max(1)).clamp(4, 60) as u64;
    let end = need.start + 1;
    let begin = end - (need.picture(need.last) + 1).min(end);
    let mut stretches = (0..)
        .map(|index| end.saturating_sub(index * portion))
        .take_while(|&stop| stop > begin)
        .map(|stop| (stop.saturating_sub(portion).max(begin), stop));
    let read = |(from, to): (u64, u64)| {
        let (sender, stretch) = sync_channel(1);
        let (need, ffmpeg, cancel) = (need.clone(), ffmpeg.clone(), cancel.clone());
        thread::spawn(move || {
            let _ = sender.send(stretch_of(&need, from, to, &ffmpeg, &cancel));
        });
        stretch
    };
    let mut under_way: std::collections::VecDeque<_> =
        stretches.by_ref().take(BACKWARDS_AT_ONCE).map(read).collect();
    while let Some(stretch) = under_way.pop_front() {
        let pictures = stretch.recv().map_err(|_| MediaError::Other("a reader stopped".into()))??;
        for picture in pictures.into_iter().rev() {
            if sender.send(Ok(picture)).is_err() {
                return Ok(());
            }
        }
        under_way.extend(stretches.next().map(read));
    }
    Ok(())
}

fn stretch_of(need: &Need, from: u64, to: u64, ffmpeg: &Ffmpeg, cancel: &Cancel) -> Result<Vec<Vec<u8>>> {
    let mut frames = Frames::open(ffmpeg, &need.path, settings(need, from), cancel)?;
    let mut pictures: Vec<Vec<u8>> = Vec::new();
    for _ in from..to {
        let mut picture = Vec::new();
        if !frames.next(&mut picture)? {
            break;
        }
        pictures.push(picture);
    }
    // At the very end of a file some pictures can be missing. The others must not move because of that.
    if let Some(last) = pictures.last().cloned() {
        pictures.resize((to - from) as usize, last);
        Ok(pictures)
    } else {
        Ok(vec![last_picture(need, ffmpeg, cancel)?; (to - from) as usize])
    }
}

/// All sources of an export.
pub(super) struct Readers {
    needs: HashMap<String, Need>,
    open: HashMap<String, Reader>,
    ffmpeg: Ffmpeg,
    cancel: Cancel,
}

impl Readers {
    pub fn new(needs: HashMap<String, Need>, ffmpeg: &Ffmpeg, cancel: &Cancel) -> Self {
        Self { needs, open: HashMap::new(), ffmpeg: ffmpeg.clone(), cancel: cancel.clone() }
    }

    /// Opens what is needed soon and closes what is over.
    pub fn go_to(&mut self, frame: u64) {
        let Self { needs, open, ffmpeg, cancel } = self;
        open.retain(|clip, _| needs[clip].last >= frame);
        for (clip, need) in needs.iter() {
            let is_soon = need.first <= frame + EARLY && need.last >= frame;
            if is_soon && !open.contains_key(clip) {
                open.insert(clip.clone(), Reader::open(need, ffmpeg, cancel));
            }
        }
    }

    pub fn need(&self, clip: &str) -> Option<&Need> {
        self.needs.get(clip)
    }

    /// The picture of a clip for a frame of the export, or `None` if it is the same as for the frame before.
    pub fn picture(&mut self, clip: &str, frame: u64) -> Result<Option<Vec<u8>>> {
        let (Some(need), Some(reader)) = (self.needs.get(clip), self.open.get_mut(clip)) else {
            return Ok(None);
        };
        reader.picture(need.picture(frame))
    }

    pub fn give_back(&self, clip: &str, picture: Vec<u8>) {
        if let Some(reader) = self.open.get(clip) {
            reader.give_back(picture);
        }
    }
}

/// Looks into every file that is used, all at the same time. A missing file is an error, because the export
/// would silently lack a part.
pub(super) fn probe_all(project: &Project, ffmpeg: &Ffmpeg) -> Result<HashMap<String, Info>> {
    let clips = project.pictures.iter().filter(|track| !track.hidden).flat_map(|track| &track.clips);
    let mut used: Vec<_> = clips
        .filter_map(|clip| match &clip.content {
            Content::Media { media } => project.media(media),
            _ => None,
        })
        .collect();
    used.sort_by(|a, b| a.id.cmp(&b.id));
    used.dedup_by(|a, b| a.id == b.id);
    let ffmpeg = Arc::new(ffmpeg.clone());
    thread::scope(|scope| {
        let probes: Vec<_> = used
            .iter()
            .map(|media| {
                let ffmpeg = ffmpeg.clone();
                (&media.id, scope.spawn(move || snapclutch_media::probe(&ffmpeg, &media.path)))
            })
            .collect();
        probes
            .into_iter()
            .map(|(id, probe)| Ok((id.clone(), probe.join().expect("probing never panics")?)))
            .collect()
    })
}
