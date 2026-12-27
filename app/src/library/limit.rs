//! Which clips have to go when the user set a limit, and what in the trash is too old to keep.

use super::index::Index;
use crate::util::Id;
use snapclutch_core::Clip;

/// How long deleted clips wait, in milliseconds: 30 days.
const KEPT: u64 = 30 * 24 * 60 * 60 * 1000;
/// With a limit, the trash may take one part of this many of it.
const TRASH_SHARE: u64 = 4;

/// The oldest clips that have to go to the trash, so that the rest takes at most `limit` bytes.
/// Favourites count, but never go.
pub fn too_much(index: &Index, limit: u64) -> Vec<Id> {
    if limit == 0 {
        return Vec::new();
    }
    let here = index.clips().filter(|clip| clip.trashed.is_none());
    let mut clips: Vec<&Clip> = here.collect();
    let mut bytes: u64 = clips.iter().map(|clip| clip.bytes).sum();
    clips.retain(|clip| !clip.favorite);
    clips.sort_by_key(|clip| clip.created);
    clips
        .into_iter()
        .take_while(|clip| {
            let is_over = bytes > limit;
            bytes -= clip.bytes.min(bytes);
            is_over
        })
        .map(|clip| clip.id.clone())
        .collect()
}

/// What to delete from the trash for good, oldest first.
pub fn outdated(index: &Index, limit: u64, now: u64) -> Vec<Id> {
    let mut trash: Vec<(u64, &Clip)> = index
        .clips()
        .filter(|clip| !clip.favorite)
        .filter_map(|clip| Some((clip.trashed?, clip)))
        .collect();
    trash.sort_by_key(|(since, _)| *since);
    let mut bytes: u64 = trash.iter().map(|(_, clip)| clip.bytes).sum();
    trash
        .into_iter()
        .take_while(|(since, clip)| {
            let is_full = limit > 0 && bytes > limit / TRASH_SHARE;
            bytes -= clip.bytes.min(bytes);
            is_full || now.saturating_sub(*since) > KEPT
        })
        .map(|(_, clip)| clip.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::index::Line;

    fn index(clips: &[(&str, u64, bool, Option<u64>)]) -> Index {
        let mut index = Index::default();
        for (at, (id, bytes, favorite, trashed)) in clips.iter().enumerate() {
            let clip = Clip {
                id: (*id).into(),
                created: at as u64,
                bytes: *bytes,
                favorite: *favorite,
                trashed: *trashed,
                ..Clip::default()
            };
            index.apply(Line::put(&clip.into()));
        }
        index
    }

    #[test]
    fn the_oldest_go_first_and_favourites_never() {
        let index = index(&[
            ("trashed", 100, false, Some(1)),
            ("favourite", 50, true, None),
            ("old", 30, false, None),
            ("newer", 30, false, None),
            ("newest", 30, false, None),
        ]);
        assert!(too_much(&index, 0).is_empty());
        assert!(too_much(&index, 140).is_empty());
        assert_eq!(too_much(&index, 139), ["old"]);
        assert_eq!(too_much(&index, 100), ["old", "newer"]);
        // Even if that is not enough.
        assert_eq!(too_much(&index, 10), ["old", "newer", "newest"]);
    }

    #[test]
    fn the_trash_empties_itself() {
        let day = 24 * 60 * 60 * 1000;
        let index = index(&[
            ("month", 10, false, Some(day)),
            ("week", 10, false, Some(33 * day)),
            ("favourite", 10, true, Some(0)),
            ("here", 10, false, None),
        ]);
        let now = 40 * day;
        assert_eq!(outdated(&index, 0, now), ["month"]);
        assert_eq!(outdated(&index, 40, now), ["month"]);
        assert_eq!(outdated(&index, 36, now), ["month", "week"]);
        assert!(outdated(&index, 0, 2 * day).is_empty());
    }
}
