use super::key::{Combo, Key, Mods};

/// Which bindings a key press sets off. There are only ever a few, so they are simply looked through.
pub struct Matcher<A> {
    bindings: Vec<(Combo, Vec<A>)>,
}

impl<A> Default for Matcher<A> {
    fn default() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }
}

impl<A> Matcher<A> {
    pub fn bind(&mut self, combo: Combo, action: A) {
        match self.bindings.iter_mut().find(|(known, _)| *known == combo) {
            Some((_, actions)) => actions.push(action),
            None => self.bindings.push((combo, vec![action])),
        }
    }

    pub fn combos(&self) -> impl Iterator<Item = Combo> + '_ {
        self.bindings.iter().map(|(combo, _)| *combo)
    }

    /// Every binding that is complete now that `key` went down. `held` are all keys that are down, this one
    /// too. Players hold Shift, Ctrl or W all the time, so extra ones do not matter, unless they make up a more
    /// specific binding.
    pub fn matching(&self, key: Key, held: &[Key], mods: Mods) -> Vec<(Combo, &[A])> {
        let fits = |combo: &Combo| {
            let has_all = combo.keys.iter().all(|key| held.contains(&key));
            // A modifier can also be the last one, but not for a single key: whoever holds F8 a little longer and
            // then presses Alt does not mean Alt+F8.
            let is_last = combo.keys.contains(key)
                || combo.keys.count() > 1 && combo.mods.both(key.modifier()) != Mods::default();
            has_all && is_last && mods.contains(combo.mods)
        };
        let fitting = || self.bindings.iter().filter(|(combo, _)| fits(combo));
        fitting()
            .filter(|(combo, _)| !fitting().any(|(other, _)| other.outdoes(combo)))
            .map(|(combo, actions)| (*combo, actions.as_slice()))
            .collect()
    }

    /// Whether pressing one more key could still make this into another binding. Then it has to wait for a moment.
    pub fn may_grow(&self, combo: Combo) -> bool {
        self.combos()
            .any(|other| other.keys.count() > 1 && other.outdoes(&combo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(bindings: &[(&str, u32)]) -> Matcher<u32> {
        let mut matcher = Matcher::default();
        for (combo, action) in bindings {
            matcher.bind(Combo::parse(combo).unwrap(), *action);
        }
        matcher
    }

    /// Presses the last of the names while the others are held.
    fn press(matcher: &Matcher<u32>, names: &str) -> Vec<u32> {
        let mut held = Vec::new();
        let mut mods = Mods::default();
        for name in names.split('+') {
            let key = Key::named(match name {
                "Ctrl" => "ControlLeft",
                "Alt" => "AltLeft",
                "Shift" => "ShiftRight",
                name => name,
            })
            .unwrap();
            mods = mods.with(key.modifier());
            held.push(key);
        }
        let mut fired: Vec<u32> = matcher
            .matching(*held.last().unwrap(), &held, mods)
            .iter()
            .flat_map(|(_, actions)| actions.iter().copied())
            .collect();
        fired.sort();
        fired
    }

    #[test]
    fn all_modifiers_are_needed_and_extra_ones_ignored() {
        let matcher = matcher(&[("KeyA", 1), ("Ctrl+KeyB", 2)]);
        assert_eq!(press(&matcher, "KeyA"), [1]);
        assert_eq!(press(&matcher, "Shift+KeyA"), [1]);
        assert!(press(&matcher, "KeyB").is_empty());
        assert_eq!(press(&matcher, "Ctrl+Shift+KeyB"), [2]);
        assert!(press(&matcher, "KeyC").is_empty());
    }

    #[test]
    fn the_most_specific_binding_wins() {
        let matcher = matcher(&[("KeyA", 1), ("Ctrl+KeyA", 2), ("Ctrl+Shift+KeyA", 3)]);
        assert_eq!(press(&matcher, "Alt+KeyA"), [1]);
        assert_eq!(press(&matcher, "Ctrl+Alt+KeyA"), [2]);
        assert_eq!(press(&matcher, "Ctrl+Shift+KeyA"), [3]);
    }

    #[test]
    fn equally_specific_bindings_all_fire() {
        let matcher = matcher(&[("Ctrl+KeyA", 1), ("Shift+KeyA", 2)]);
        assert_eq!(press(&matcher, "Ctrl+Shift+KeyA"), [1, 2]);
    }

    #[test]
    fn one_key_can_hold_several_actions() {
        let matcher = matcher(&[("Mouse4", 1), ("Mouse4", 2)]);
        assert_eq!(press(&matcher, "Mouse4"), [1, 2]);
        assert_eq!(matcher.combos().count(), 1);
    }

    #[test]
    fn several_keys_fire_with_the_last_one_in_any_order() {
        let matcher = matcher(&[("KeyQ+KeyE", 1), ("Ctrl+KeyA+KeyS", 2)]);
        for order in ["KeyQ+KeyE", "KeyE+KeyQ", "KeyW+KeyE+Shift+KeyQ"] {
            assert_eq!(press(&matcher, order), [1], "{order}");
        }
        for order in ["Ctrl+KeyA+KeyS", "KeyS+Ctrl+KeyA", "KeyA+KeyS+Ctrl"] {
            assert_eq!(press(&matcher, order), [2], "{order}");
        }
        for order in ["KeyQ", "KeyE", "KeyA+KeyS", "Ctrl+KeyA"] {
            assert!(press(&matcher, order).is_empty(), "{order}");
        }
        // Both are held, and something else goes down.
        assert!(press(&matcher, "KeyQ+KeyE+KeyR").is_empty());
        assert!(press(&matcher, "KeyQ+KeyE+Shift").is_empty());
    }

    #[test]
    fn keys_and_mouse_buttons_go_together() {
        let matcher = matcher(&[("KeyQ+Mouse4", 1), ("Mouse4+Mouse5", 2)]);
        assert_eq!(press(&matcher, "KeyQ+Mouse4"), [1]);
        assert_eq!(press(&matcher, "Mouse4+KeyQ"), [1]);
        assert_eq!(press(&matcher, "Mouse5+Mouse4"), [2]);
        // Two that share a button, and neither is part of the other.
        assert_eq!(press(&matcher, "Mouse5+KeyQ+Mouse4"), [1, 2]);
    }

    #[test]
    fn more_keys_win_over_fewer() {
        let matcher = matcher(&[
            ("KeyE", 1),
            ("KeyQ+KeyE", 2),
            ("Ctrl+KeyQ+KeyE", 3),
            ("KeyW+KeyQ+KeyE", 4),
        ]);
        assert_eq!(press(&matcher, "KeyE"), [1]);
        assert_eq!(press(&matcher, "KeyR+KeyE"), [1]);
        assert_eq!(press(&matcher, "KeyQ+KeyE"), [2]);
        assert_eq!(press(&matcher, "Ctrl+KeyQ+KeyE"), [3]);
        assert_eq!(press(&matcher, "KeyQ+KeyE+Ctrl"), [3]);
        assert_eq!(press(&matcher, "KeyE+KeyW+KeyQ"), [4]);
        assert_eq!(press(&matcher, "Ctrl+KeyE+KeyW+KeyQ"), [3, 4]);
    }

    #[test]
    fn a_modifier_after_a_single_key_means_nothing() {
        let matcher = matcher(&[("F8", 1), ("Alt+F8", 2)]);
        assert_eq!(press(&matcher, "Alt+F8"), [2]);
        assert!(press(&matcher, "F8+Alt").is_empty());
    }

    #[test]
    fn only_what_can_still_grow_has_to_wait() {
        let matcher = matcher(&[
            ("KeyE", 1),
            ("KeyQ+KeyE", 2),
            ("F8", 3),
            ("Alt+F8", 4),
            ("KeyA+KeyS", 5),
            ("Ctrl+KeyA+KeyS", 6),
        ]);
        let may_grow = |text| matcher.may_grow(Combo::parse(text).unwrap());
        assert!(may_grow("KeyE") && may_grow("KeyA+KeyS"));
        assert!(!may_grow("F8") && !may_grow("KeyQ+KeyE") && !may_grow("Ctrl+KeyA+KeyS"));
    }
}
