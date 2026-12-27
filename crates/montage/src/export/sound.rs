//! The sound of an export: makes sure that everything is decoded, then runs the mixer of the sound editor.

use crate::Project;
use snapclutch_media::{Cancel, Ffmpeg, MediaError, Result};
use snapclutch_studio::{Live, Region, Store};
use std::{collections::BTreeSet, io, sync::Arc, thread};

/// Decodes what the project needs and what is not in the store yet, and makes it in every speed that is used.
/// The editor has usually done all of that while the project was open.
pub(super) fn prepare(
    project: &Project,
    store: &Store,
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
) -> Result<()> {
    let sound = project.sound_project();
    let clips = sound
        .tracks
        .iter()
        .filter(|track| sound.is_heard(track))
        .flat_map(|track| &track.clips);
    let mut missing = BTreeSet::new();
    let mut variants = Vec::new();
    for clip in clips {
        if store.get(&clip.media).is_none() {
            missing.insert(clip.media.as_str());
        }
        variants.push((clip.media.as_str(), clip.speed, clip.pitch));
    }
    run_all(missing, |name| {
        extract(project, name, store, ffmpeg, cancel)
    })?;
    variants
        .retain(|&(media, speed, pitch)| store.get(&Store::variant(media, speed, pitch)).is_none());
    variants.sort_by(|a, b| a.partial_cmp(b).expect("tidy projects have no odd numbers"));
    variants.dedup();
    run_all(variants, |(media, speed, pitch)| {
        match store.make_variant(media, speed, pitch) {
            // Sounds that are missing are silent, as in the editor.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => Ok(result?),
        }
    })
}

/// A few at a time: decoding is mostly waiting for the disk.
fn run_all<T: Send>(
    work: impl IntoIterator<Item = T>,
    run: impl Fn(T) -> Result<()> + Sync,
) -> Result<()> {
    let mut work: Vec<_> = work.into_iter().collect();
    while !work.is_empty() {
        let some = work.split_off(work.len().saturating_sub(4));
        thread::scope(|scope| {
            let run = &run;
            let threads: Vec<_> = some
                .into_iter()
                .map(|item| scope.spawn(move || run(item)))
                .collect();
            threads
                .into_iter()
                .try_for_each(|it| it.join().expect("no decoder panics"))
        })?;
    }
    Ok(())
}

fn extract(
    project: &Project,
    name: &str,
    store: &Store,
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
) -> Result<()> {
    let Some((media, stream)) = name.rsplit_once('.') else {
        return Ok(());
    };
    let (Some(media), Ok(stream)) = (project.media(media), stream.parse()) else {
        return Ok(());
    };
    let mut problem = None;
    let written = store.write(name, |writer| {
        let result = snapclutch_media::extract_sound(
            ffmpeg,
            &media.path,
            stream,
            0.0,
            None,
            cancel,
            &mut |samples| Ok(writer.push(samples.as_chunks::<2>().0)?),
        );
        result.map_err(|error| {
            problem = Some(error);
            io::Error::other("the sound cannot be read")
        })
    });
    match (written, problem) {
        (Ok(_), _) => Ok(()),
        // A stream that is not there is silent.
        (Err(_), Some(MediaError::Unsupported(_))) if media.path.exists() => Ok(()),
        (Err(_), Some(error)) => Err(error),
        (Err(error), None) => Err(error.into()),
    }
}

/// Whether there is anything to hear between two moments.
pub(super) fn is_heard(project: &Project, from: f64, to: f64) -> bool {
    let sound = project.sound_project();
    let mut tracks = sound.tracks.iter().filter(|track| sound.is_heard(track));
    tracks.any(|track| {
        track
            .clips
            .iter()
            .any(|clip| clip.start < to && clip.end() > from)
    })
}

/// Mixes a stretch and hands it over piece by piece, about a second each. It stops when `each` returns false.
pub(super) fn mix(
    project: &Project,
    store: &Arc<Store>,
    from: f64,
    to: f64,
    mut each: impl FnMut(Vec<f32>) -> bool,
) -> Result<()> {
    const PIECE: usize = 48_000 * 2;
    let live = Arc::new(Live::new(project.sound_project(), store.clone()));
    let region = Region {
        from,
        to,
        looped: false,
    };
    let mut piece = Vec::with_capacity(PIECE);
    let mut is_wanted = true;
    let mixed = snapclutch_studio::render(live, Some(region), |block| {
        piece.extend_from_slice(block.as_flattened());
        if piece.len() >= PIECE {
            is_wanted = each(std::mem::replace(&mut piece, Vec::with_capacity(PIECE)));
        }
        if is_wanted {
            Ok(())
        } else {
            Err(io::Error::other("not wanted any more"))
        }
    });
    if is_wanted {
        mixed?;
        each(piece);
    }
    Ok(())
}
