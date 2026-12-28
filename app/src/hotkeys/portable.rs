//! macOS and Linux: every combination is registered with the system, which swallows the key.
//! Only one normal key with modifiers can be registered, so combinations of several do not work here.
//! Wayland has no such registration; there, desktop shortcuts run `snapclutch --clip 30`.

use super::{key::Mods, Combo};
use crate::{app::App, util::lock};
use std::{collections::HashMap, sync::Mutex};
use tauri::{plugin::TauriPlugin, Manager, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
pub struct Listener {
    /// By shortcut id.
    registered: Mutex<HashMap<u32, Combo>>,
}

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|handle, shortcut, event| {
            let Some(app) = handle.try_state::<App>() else {
                return;
            };
            let combo = lock(&app.hotkeys.listener.registered)
                .get(&shortcut.id())
                .copied();
            match (combo, event.state()) {
                (Some(combo), ShortcutState::Pressed) => {
                    let keys: Vec<_> = combo.keys.iter().collect();
                    app.key_down(keys[0], &keys, combo.mods);
                }
                (Some(combo), ShortcutState::Released) => {
                    combo.keys.iter().for_each(|key| app.key_up(key));
                }
                (None, _) => {}
            }
        })
        .build()
}

impl Listener {
    /// The system reports every release of what it registered.
    pub fn is_held(&self, _: Combo) -> bool {
        true
    }

    pub fn listen(&self, app: &App, combos: Vec<Combo>) {
        let shortcuts = app.handle.global_shortcut();
        let mut registered = lock(&self.registered);
        registered.retain(|_, combo| {
            let keep = combos.contains(combo);
            if !keep {
                if let Some(shortcut) = shortcut(*combo) {
                    let _ = shortcuts.unregister(shortcut);
                }
            }
            keep
        });
        let mut refused = Vec::new();
        for combo in combos {
            if registered.values().any(|known| *known == combo) {
                continue;
            }
            match shortcut(combo).map(|s| (s.id(), shortcuts.register(s))) {
                Some((id, Ok(()))) => {
                    registered.insert(id, combo);
                }
                _ => refused.push(combo),
            }
        }
        drop(registered);
        for combo in refused {
            eprintln!("hotkeys: the system does not take {combo}, or another program has it");
        }
    }
}

/// Neither mouse buttons nor several keys can be registered.
fn shortcut(combo: Combo) -> Option<Shortcut> {
    let mut text = String::new();
    for (mods, name) in [
        (Mods::CTRL, "control+"),
        (Mods::ALT, "alt+"),
        (Mods::SHIFT, "shift+"),
        (Mods::META, "super+"),
    ] {
        if combo.mods.contains(mods) {
            text += name;
        }
    }
    let mut keys = combo.keys.iter();
    let key = keys.next().filter(|key| !key.is_mouse())?;
    text += key.name();
    keys.next().is_none().then(|| text.parse().ok()).flatten()
}
