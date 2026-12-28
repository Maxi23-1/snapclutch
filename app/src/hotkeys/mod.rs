//! Global hotkeys: what is bound, and what happens when a key goes down or up.

mod gesture;
mod key;
mod matcher;
#[cfg(not(windows))]
#[path = "portable.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

pub use key::{Combo, Key};
#[cfg(not(windows))]
pub use system::plugin;

use crate::{
    app::{self, App},
    util::{aside, lock},
};
use gesture::{Gestures, Uses};
use key::Mods;
use matcher::Matcher;
use snapclutch_core::{Action, Gesture, Hotkey};
use std::{collections::HashMap, sync::Mutex, time::Instant};
use system::Listener;

/// What a combination does, for each gesture.
type Binding = (Gesture, Action, Option<u32>);

#[derive(Default)]
pub struct Hotkeys {
    matcher: Mutex<Matcher<Binding>>,
    gestures: Mutex<Gestures>,
    /// What each combination that is in the middle of a gesture was bound to when it went down.
    pressed: Mutex<HashMap<Combo, Vec<Binding>>>,
    suspended: Mutex<bool>,
    listener: Listener,
}

fn bindings(hotkeys: &[Hotkey]) -> Matcher<Binding> {
    let mut matcher = Matcher::default();
    for hotkey in hotkeys {
        if let Some(combo) = Combo::parse(&hotkey.keys) {
            matcher.bind(combo, (hotkey.gesture, hotkey.action, hotkey.seconds));
        }
    }
    matcher
}

impl App {
    /// Call after anything that can change a binding.
    pub fn refresh_hotkeys(&self) {
        let matcher = if *lock(&self.hotkeys.suspended) {
            Matcher::default()
        } else {
            bindings(&self.settings().hotkeys)
        };
        let combos: Vec<Combo> = matcher.combos().collect();
        *lock(&self.hotkeys.matcher) = matcher;
        self.hotkeys.listener.listen(self, combos);
    }

    /// Lets the window record a new hotkey without setting off the existing ones.
    pub fn suspend_hotkeys(&self, on: bool) {
        let changed = std::mem::replace(&mut *lock(&self.hotkeys.suspended), on) != on;
        if changed {
            self.refresh_hotkeys();
        }
    }

    /// `held` are all keys that are down now, with `key`.
    fn key_down(&self, key: Key, held: &[Key], mods: Mods) {
        let bound: Vec<(Combo, Uses, Vec<Binding>)> = {
            let matcher = lock(&self.hotkeys.matcher);
            let matching = matcher.matching(key, held, mods).into_iter();
            matching
                .map(|(combo, bindings)| {
                    let mut uses = Uses {
                        may_grow: matcher.may_grow(combo),
                        ..Uses::default()
                    };
                    bindings.iter().for_each(|(gesture, ..)| uses.add(*gesture));
                    (combo, uses, bindings.to_vec())
                })
                .collect()
        };
        for (combo, uses, bindings) in bound {
            lock(&self.hotkeys.pressed).insert(combo, bindings);
            let next = lock(&self.hotkeys.gestures).down(combo, uses, Instant::now());
            self.follow_gesture(combo, next);
        }
    }

    fn key_up(&self, key: Key) {
        let combos = lock(&self.hotkeys.gestures).with_key(key);
        for combo in combos {
            let next = lock(&self.hotkeys.gestures).up(combo, Instant::now());
            self.follow_gesture(combo, next);
        }
    }

    /// The time of a combination is over.
    fn gesture_is_due(&self, combo: Combo) {
        if !self.hotkeys.listener.is_held(combo) {
            // Its release never arrived, so nobody has held it all the time.
            let next = lock(&self.hotkeys.gestures).up(combo, Instant::now());
            self.follow_gesture(combo, next);
        }
        let happened = lock(&self.hotkeys.gestures).expire(combo, Instant::now());
        self.follow_gesture(combo, (happened, None));
    }

    fn follow_gesture(&self, combo: Combo, (happened, due): (Option<Gesture>, Option<Instant>)) {
        if let Some(gesture) = happened {
            self.gesture(combo, gesture);
        }
        if let Some(due) = due {
            let handle = self.handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep_until(due.into()).await;
                app::with(&handle, |app| app.gesture_is_due(combo))
            });
        }
    }

    fn gesture(&self, combo: Combo, gesture: Gesture) {
        let bound = lock(&self.hotkeys.pressed).get(&combo).cloned();
        for (_, action, seconds) in bound
            .into_iter()
            .flatten()
            .filter(|(of, ..)| *of == gesture)
        {
            let handle = self.handle.clone();
            // Saving takes a moment, and other keys must not wait for it.
            aside("hotkey", move || {
                app::with(&handle, |app| app.act(action, seconds))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_action_can_have_several_keys() {
        let key = |keys: &str, seconds| Hotkey {
            keys: keys.into(),
            seconds,
            ..Hotkey::default()
        };
        let matcher = bindings(&[key("F8", Some(15)), key("Alt+F8", None), key("", Some(1))]);
        let of = |keys: &str| {
            let combo = Combo::parse(keys).unwrap();
            let held: Vec<Key> = combo.keys.iter().collect();
            let found = matcher.matching(held[0], &held, combo.mods);
            found
                .iter()
                .flat_map(|(_, all)| all.iter().map(|b| b.2))
                .collect::<Vec<_>>()
        };
        assert_eq!(of("F8"), [Some(15)]);
        assert_eq!(of("Shift+F8"), [Some(15)]);
        assert_eq!(of("Alt+F8"), [None]);
    }
}
