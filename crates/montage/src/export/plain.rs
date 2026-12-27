//! Finds projects that change nothing about a stretch of one file. FFmpeg can do those alone, much faster.

use crate::{Blend, Content, PictureClip, Place, Project};
use snapclutch_media::{Cut, Info, Mix};
use std::collections::HashMap;

const CLOSE: f64 = 1e-3;

/// The cut that gives the same as this stretch of the project, if there is one.
pub(super) fn as_cut(
    project: &Project,
    from: f64,
    to: f64,
    infos: &HashMap<String, Info>,
) -> Option<Cut> {
    let tracks = project.pictures.iter().filter(|track| !track.hidden);
    let mut seen = tracks.filter(|track| {
        track
            .clips
            .iter()
            .any(|clip| touches(clip.start, clip.end(), from, to))
    });
    let (track, None) = (seen.next()?, seen.next()) else {
        return None;
    };
    // Clips that were split but not moved are still one piece.
    let mut piece: Option<(&str, f64)> = None;
    let mut reached = from;
    for clip in track
        .clips
        .iter()
        .filter(|clip| touches(clip.start, clip.end(), from, to))
    {
        let Content::Media { media } = &clip.content else {
            return None;
        };
        let shift = clip.from - clip.start;
        let goes_on =
            piece.is_none_or(|(id, before)| id == media && (before - shift).abs() < CLOSE);
        if !goes_on || clip.start > reached + CLOSE || !is_untouched(clip) {
            return None;
        }
        piece = Some((media, shift));
        reached = clip.end();
    }
    let (id, shift) = piece?;
    let info = infos.get(id)?;
    let video = info.video.as_ref().filter(|_| !info.still)?;
    let canvas = &project.canvas;
    // The end of a recording and the end of its clip differ by the rounding of a frame.
    let is_covered = reached + CLOSE + 1.0 / video.fps >= to && from + shift >= 0.0;
    let is_same = (canvas.width, canvas.height) == (video.width / 2 * 2, video.height / 2 * 2)
        && (canvas.fps as f64 - video.fps).abs() < 0.01 * video.fps
        && !video.variable
        && !video.hdr;
    if !is_covered || !is_same {
        return None;
    }
    let to = to.min(info.duration - shift);
    Some(Cut {
        path: project.media(id)?.path.clone(),
        from: from + shift,
        to: to + shift,
        sounds: sounds(project, from, to, id, shift)?,
        separate: false,
        exact: false,
    })
}

fn touches(start: f64, end: f64, from: f64, to: f64) -> bool {
    start < to - CLOSE && end > from + CLOSE
}

/// The source is seen exactly as it is.
pub(super) fn is_untouched(clip: &PictureClip) -> bool {
    clip.speed == 1.0
        && !clip.reverse
        && !clip.freeze
        && clip.enter.is_none()
        && clip.leave.is_none()
        && is_plain(clip)
}

/// At every moment the picture of the clip is the whole picture that is seen, if its shape is the canvas's.
pub(super) fn is_plain(clip: &PictureClip) -> bool {
    let whole = Place::WHOLE;
    let rests_at =
        |animated: &crate::Animated, value: f32| animated.is_still() && animated.at(0.0) == value;
    clip.crop == [0.0; 4]
        && !clip.flip_x
        && !clip.flip_y
        && clip.corners == 0.0
        && clip.blend == Blend::Normal
        && clip
            .effects
            .iter()
            .all(|effect| effect.values(0.0).is_none())
        && rests_at(&clip.x, whole.x)
        && rests_at(&clip.y, whole.y)
        && rests_at(&clip.scale, 1.0)
        && rests_at(&clip.rotation, 0.0)
        && rests_at(&clip.opacity, 1.0)
}

/// What is heard, if it is only the sounds of the same stretch at some volume.
fn sounds(project: &Project, from: f64, to: f64, id: &str, shift: f64) -> Option<Vec<Mix>> {
    let sound = project.sound_project();
    if sound.effects.iter().any(|effect| effect.enabled) {
        return None;
    }
    let mut mixes: Vec<Mix> = Vec::new();
    for track in sound.tracks.iter().filter(|track| sound.is_heard(track)) {
        let clips: Vec<_> = track
            .clips
            .iter()
            .filter(|clip| touches(clip.start, clip.end(), from, to))
            .collect();
        let Some(first) = clips.first() else {
            continue;
        };
        if track.pan != 0.0 || track.effects.iter().any(|effect| effect.enabled) {
            return None;
        }
        let mut reached = from;
        for clip in &clips {
            let is_same = clip.media == first.media
                && clip.gain == first.gain
                && (clip.from - clip.start - shift).abs() < CLOSE
                && clip.start <= reached + CLOSE
                && (clip.speed, clip.pitch, clip.reverse) == (1.0, 0.0, false)
                && (clip.fade_in, clip.fade_out) == (0.0, 0.0)
                && clip.points.is_empty()
                && clip.effects.iter().all(|effect| !effect.enabled);
            if !is_same {
                return None;
            }
            reached = clip.end();
        }
        let (media, stream) = first.media.rsplit_once('.')?;
        if media != id || reached + 0.05 < to {
            return None;
        }
        let stream = stream.parse().ok()?;
        if mixes.iter().any(|mix| mix.stream == stream) {
            return None;
        }
        mixes.push(Mix {
            stream,
            volume: first.gain * track.volume * sound.volume,
        });
    }
    mixes.retain(|mix| mix.volume > 0.0);
    Some(mixes)
}

/// The clip whose picture is all there is to see at this moment, without anything that has to be drawn.
pub(super) fn only_clip(project: &Project, at: f64) -> Option<&PictureClip> {
    let shown = project.shown(at);
    let top = shown.last()?;
    // What lies below cannot be seen, because it fills the canvas.
    let is_alone = top.transition.is_none() && is_plain(top.layer.clip);
    (is_alone && matches!(top.layer.clip.content, Content::Media { .. })).then_some(top.layer.clip)
}
