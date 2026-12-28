//! Which clips have to go when the user set a limit, and what in the trash is too old to keep.

use super::index::Index;
use crate::util::Id;
use serde::{Deserialize, Serialize};
use snapclutch_core::Clip;

const DAY: u64 = 24 * 60 * 60 * 1000;
/// How long deleted clips wait, in milliseconds.
const KEPT: u64 = 30 * DAY;
/// With a limit, the trash may take one part of this many of it.
const TRASH_SHARE: u64 = 4;
/// Snapclutch is younger than this. A clock that shows less has lost its battery.
const FIRST_DAY: u64 = 1_767_225_600_000;

/// What the clock of the computer said, to notice when it jumps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    last: u64,
    /// Since when it goes on without a jump.
    since: u64,
}

impl Watch {
    /// Whether the clock has made sense for a day. Until then nothing may be called old.
    pub fn trusts(&mut self, now: u64) -> bool {
        let is_steady = (self.last.saturating_sub(DAY)..=self.last + KEPT).contains(&now);
        if !is_steady || self.last == 0 {
            self.since = now;
        }
        self.last = now;
        now >= FIRST_DAY && now >= self.since + DAY
    }
}

/// The oldest clips that have to go to the trash, so that the rest takes at most `limit` bytes. What
/// `stays` counts, but never goes, and neither do favourites and clips of the last day.
pub fn too_much(index: &Index, limit: u64, now: u64, stays: impl Fn(&Clip) -> bool) -> Vec<Id> {
    if limit == 0 {
        return Vec::new();
    }
    let here = index.clips().filter(|clip| clip.trashed.is_none());
    let mut clips: Vec<&Clip> = here.collect();
    let mut bytes: u64 = clips.iter().map(|clip| clip.bytes).sum();
    if bytes <= limit {
        return Vec::new();
    }
    clips.retain(|clip| !clip.favorite && now.abs_diff(clip.created) > DAY && !stays(clip));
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

/// What to delete from the trash for good, oldest first. A clip has at least a day to be missed, and what
/// `stays` has the whole time.
pub fn outdated(index: &Index, limit: u64, now: u64, stays: impl Fn(&Clip) -> bool) -> Vec<Id> {
    let mut trash: Vec<(u64, &Clip)> = index
        .clips()
        .filter_map(|clip| Some((clip.trashed?, clip)))
        .collect();
    trash.sort_by_key(|(since, _)| *since);
    let mut bytes: u64 = trash.iter().map(|(_, clip)| clip.bytes).sum();
    let mut old = Vec::new();
    for (since, clip) in trash {
        let age = now.saturating_sub(since);
        let is_full = limit > 0 && bytes > limit / TRASH_SHARE && age > DAY && !stays(clip);
        if !clip.favorite && since >= FIRST_DAY && (is_full || age > KEPT) {
            bytes -= clip.bytes.min(bytes);
            old.push(clip.id.clone());
        }
    }
    old
}

/// Clips that went to the trash while the clock was wrong. Nobody knows how long they have been there.
pub fn undated(index: &Index) -> Vec<Id> {
    index
        .clips()
        .filter(|clip| clip.trashed.is_some_and(|since| since < FIRST_DAY))
        .map(|clip| clip.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::index::Line;

    /// Today, in these tests.
    const NOW: u64 = FIRST_DAY + 100 * DAY;
    const NONE: fn(&Clip) -> bool = |_| false;

    /// Ids, sizes, whether they are favourites, and how many days ago they were made and deleted.
    fn index(clips: &[(&str, u64, bool, u64, Option<u64>)]) -> Index {
        let mut index = Index::default();
        for (id, bytes, favorite, created, trashed) in clips {
            let clip = Clip {
                id: (*id).into(),
                created: NOW - created * DAY,
                bytes: *bytes,
                favorite: *favorite,
                trashed: trashed.map(|days| NOW - days * DAY),
                ..Clip::default()
            };
            index.apply(Line::put(&clip.into()));
        }
        index
    }

    #[test]
    fn the_oldest_go_first() {
        let index = index(&[
            ("trashed", 100, false, 9, Some(1)),
            ("favourite", 50, true, 8, None),
            ("old", 30, false, 7, None),
            ("newer", 30, false, 6, None),
            ("newest", 30, false, 0, None),
        ]);
        let too_much = |limit| too_much(&index, limit, NOW, NONE);
        assert!(too_much(0).is_empty());
        assert!(too_much(140).is_empty());
        assert_eq!(too_much(139), ["old"]);
        assert_eq!(too_much(100), ["old", "newer"]);
    }

    #[test]
    fn what_was_just_made_or_is_needed_stays_even_if_it_is_too_much() {
        let index = index(&[
            ("favourite", 500, true, 8, None),
            ("used", 30, false, 7, None),
            ("old", 30, false, 6, None),
            ("huge", 900, false, 0, None),
        ]);
        let needed = |clip: &Clip| clip.id == "used";
        assert_eq!(too_much(&index, 100, NOW, needed), ["old"]);
        // The clock was wrong when it was made, so it seems to be the oldest.
        let mut wrong = index;
        let mut clip = wrong.entries["huge"].clone();
        clip.clip.created = 5;
        wrong.apply(Line::put(&clip));
        let fresh = |clip: &Clip| clip.id == "huge" || needed(clip);
        assert_eq!(too_much(&wrong, 100, NOW, fresh), ["old"]);
    }

    #[test]
    fn the_trash_empties_itself() {
        let index = index(&[
            ("month", 10, false, 50, Some(31)),
            ("week", 10, false, 50, Some(7)),
            ("favourite", 10, true, 50, Some(40)),
            ("today", 900, false, 50, Some(0)),
            ("here", 10, false, 50, None),
        ]);
        assert_eq!(outdated(&index, 0, NOW, NONE), ["month"]);
        assert_eq!(outdated(&index, 4 * 920, NOW, NONE), ["month"]);
        // However full it is, there is a day to change one's mind.
        assert_eq!(outdated(&index, 4, NOW, NONE), ["month", "week"]);
        assert_eq!(
            outdated(&index, 4, NOW, |clip| clip.id == "week"),
            ["month"]
        );
        assert!(outdated(&index, 0, NOW - 10 * DAY, NONE).is_empty());
    }

    #[test]
    fn a_clock_that_jumps_deletes_nothing() {
        let mut watch = Watch::default();
        assert!(!watch.trusts(NOW));
        assert!(!watch.trusts(NOW + DAY / 2));
        assert!(watch.trusts(NOW + DAY));
        assert!(watch.trusts(NOW + 20 * DAY));
        // Ten years ahead, for an evening.
        assert!(!watch.trusts(NOW + 3650 * DAY));
        assert!(!watch.trusts(NOW + 3650 * DAY + 5000));
        assert!(!watch.trusts(NOW + 21 * DAY));
        assert!(watch.trusts(NOW + 22 * DAY));
        // Without a battery.
        assert!(!watch.trusts(1000) && !watch.trusts(3 * DAY));
    }

    #[test]
    fn clips_deleted_under_a_wrong_clock_get_a_date() {
        let mut index = index(&[("a", 10, false, 50, Some(1))]);
        assert!(undated(&index).is_empty());
        let mut entry = index.entries["a"].clone();
        entry.clip.trashed = Some(DAY);
        index.apply(Line::put(&entry));
        assert!(outdated(&index, 4, NOW, NONE).is_empty());
        assert_eq!(undated(&index), ["a"]);
    }
}
