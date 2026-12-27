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
    /// What each key that is in the middle of a gesture was bound to when it went down.
    pressed: Mutex<HashMap<Key, Vec<Binding>>>,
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

    fn key_down(&self, key: Key, held: Mods) {
        let bound: Vec<Binding> = lock(&self.hotkeys.matcher)
            .matching(key, held)
            .into_iter()
            .flat_map(|(_, bindings)| bindings.iter().copied())
            .collect();
        if bound.is_empty() {
            return;
        }
        let mut uses = Uses::default();
        bound.iter().for_each(|(gesture, ..)| uses.add(*gesture));
        lock(&self.hotkeys.pressed).insert(key, bound);
        let next = lock(&self.hotkeys.gestures).down(key, uses, Instant::now());
        self.follow_gesture(key, next);
    }

    fn key_up(&self, key: Key) {
        let next = lock(&self.hotkeys.gestures).up(key, Instant::now());
        self.follow_gesture(key, next);
    }

    fn follow_gesture(&self, key: Key, (happened, due): (Option<Gesture>, Option<Instant>)) {
        if let Some(gesture) = happened {
            self.gesture(key, gesture);
        }
        if let Some(due) = due {
            let handle = self.handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep_until(due.into()).await;
                app::with(&handle, |app| {
                    let happened = lock(&app.hotkeys.gestures).expire(key, Instant::now());
                    if let Some(gesture) = happened {
                        app.gesture(key, gesture);
                    }
                })
            });
        }
    }

    fn gesture(&self, key: Key, gesture: Gesture) {
        let bound = lock(&self.hotkeys.pressed).get(&key).cloned();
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
            let found = matcher.matching(combo.key, combo.mods);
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
