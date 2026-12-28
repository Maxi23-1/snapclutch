//! Windows: raw keyboard input on a hidden window. The key still reaches the game, presses and
//! releases both arrive, and nothing runs while no key is touched.
//!
//! Raw mouse input would also report every movement, so mouse buttons are polled instead, and only
//! while one of them is bound.

use super::{
    key::{Key, Mods},
    Combo,
};
use crate::{app::App, util::lock};
use std::{
    collections::HashMap,
    mem::size_of,
    ptr::null_mut,
    sync::{mpsc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use windows_sys::{
    w,
    Win32::{
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::{
                GetRawInputData,
                KeyboardAndMouse::{
                    GetAsyncKeyState, MapVirtualKeyW, MAPVK_VK_TO_VSC_EX, VK_CLEAR, VK_CONTROL,
                    VK_DECIMAL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN,
                    VK_MBUTTON, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_NUMPAD9, VK_PRIOR, VK_RIGHT,
                    VK_RWIN, VK_SHIFT, VK_UP, VK_XBUTTON1, VK_XBUTTON2,
                },
                RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
                RAWKEYBOARD, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, GetMessageW, KillTimer, PostThreadMessageW,
                SetTimer, HWND_MESSAGE, MSG, RI_KEY_BREAK, RI_KEY_E0, RI_KEY_E1, WM_APP, WM_INPUT,
                WM_TIMER,
            },
        },
    },
};

/// Tells the thread that [`Listener::wanted`] changed.
const WM_WANTED: u32 = WM_APP;
const MOUSE_TIMER: usize = 1;
const MOUSE_POLL_MS: u32 = 10;
/// Auto-repeat comes much faster than this. A press after a longer pause is a new one, even if the
/// release got lost, as it does when the screen is locked with the key down.
const REPEAT: Duration = Duration::from_millis(1200);

#[derive(Default)]
pub struct Listener {
    wanted: Mutex<Wanted>,
    keyboard: Mutex<Keyboard>,
    thread: OnceLock<u32>,
}

/// What has to be watched for the bindings there are.
#[derive(Clone, Debug, Default, PartialEq)]
struct Wanted {
    keyboard: bool,
    buttons: Vec<Key>,
}

impl Wanted {
    fn of(combos: &[Combo]) -> Self {
        let mut wanted = Self::default();
        for combo in combos {
            let several = combo.keys.count() > 1;
            // With several buttons a modifier may also be the last to go down.
            wanted.keyboard |= several && combo.mods != Mods::default();
            for key in combo.keys.iter() {
                if !key.is_mouse() {
                    wanted.keyboard = true;
                } else if !wanted.buttons.contains(&key) {
                    wanted.buttons.push(key);
                }
            }
        }
        wanted
    }
}

impl Listener {
    /// The thread starts with the first binding.
    pub fn listen(&self, app: &App, combos: Vec<Combo>) {
        if combos.is_empty() && self.thread.get().is_none() {
            return;
        }
        *lock(&self.wanted) = Wanted::of(&combos);
        let thread = *self.thread.get_or_init(|| {
            let handle = app.handle.clone();
            let (ready, started) = mpsc::channel();
            std::thread::spawn(move || run(handle, ready));
            started.recv().unwrap_or(0)
        });
        // Safe with any id: a thread that is gone only makes the call fail.
        let sent = unsafe { PostThreadMessageW(thread, WM_WANTED, 0, 0) } != 0;
        if !sent {
            eprintln!("hotkeys: {}", std::io::Error::last_os_error());
        }
    }

    /// Asks the hardware, because a release can get lost.
    pub fn is_held(&self, combo: Combo) -> bool {
        let keyboard = lock(&self.keyboard);
        combo.keys.iter().all(|key| {
            if key.is_mouse() {
                is_down(mouse_code(key))
            } else {
                keyboard.has(key, is_key_down)
            }
        })
    }
}

fn run(handle: AppHandle, ready: mpsc::Sender<u32>) {
    unsafe {
        // Any window will do: messages are handled in the loop below, not by the window.
        let window = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Snapclutch hotkeys"),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        // Creating the window also created the message queue, so nothing sent from now on is lost.
        let _ = ready.send(GetCurrentThreadId());
        drop(ready);
        let app = handle.state::<App>();
        let keyboard = &app.hotkeys.listener.keyboard;
        let mut mouse: Vec<(Key, bool)> = Vec::new();
        let mut listening = false;

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            match message.message {
                WM_INPUT => {
                    let Some(stroke) = read(message.lParam as HRAWINPUT) else {
                        continue;
                    };
                    let change = lock(keyboard).update(stroke, Instant::now());
                    match change {
                        Some(Change::Down(key)) => {
                            let lost = lock(keyboard).forget_lost(key, is_key_down);
                            lost.into_iter().for_each(|key| app.key_up(key));
                            let (mut held, mods) = {
                                let keyboard = lock(keyboard);
                                (keyboard.keys(), keyboard.modifiers(key, system_modifiers()))
                            };
                            held.extend(
                                mouse.iter().filter(|(_, down)| *down).map(|(key, _)| *key),
                            );
                            // The system may not have noticed this one yet.
                            app.key_down(key, &held, mods.with(key.modifier()));
                        }
                        Some(Change::Up(key)) => app.key_up(key),
                        None => {}
                    }
                }
                WM_TIMER if message.wParam == MOUSE_TIMER => {
                    for at in 0..mouse.len() {
                        let (key, was_down) = mouse[at];
                        let down = is_down(mouse_code(key));
                        if down == was_down {
                            continue;
                        }
                        mouse[at].1 = down;
                        if !down {
                            app.key_up(key);
                            continue;
                        }
                        let lost = lock(keyboard).forget_lost(key, is_key_down);
                        lost.into_iter().for_each(|key| app.key_up(key));
                        let mut held = lock(keyboard).keys();
                        held.extend(mouse.iter().filter(|(_, down)| *down).map(|(key, _)| *key));
                        app.key_down(key, &held, system_modifiers());
                    }
                }
                WM_WANTED => {
                    let wanted = lock(&app.hotkeys.listener.wanted).clone();
                    mouse = wanted
                        .buttons
                        .into_iter()
                        .map(|key| (key, is_down(mouse_code(key))))
                        .collect();
                    if mouse.is_empty() {
                        KillTimer(window, MOUSE_TIMER);
                    } else {
                        SetTimer(window, MOUSE_TIMER, MOUSE_POLL_MS, None);
                    }
                    if listening != wanted.keyboard {
                        listening = wanted.keyboard;
                        *lock(keyboard) = Keyboard::default();
                        if !watch_keyboard(window, listening) {
                            eprintln!("hotkeys: {}", std::io::Error::last_os_error());
                        }
                    }
                }
                _ => {
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

unsafe fn watch_keyboard(window: windows_sys::Win32::Foundation::HWND, on: bool) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { window } else { null_mut() },
    };
    RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0
}

/// Something that a key did, as the system told it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    key: Key,
    down: bool,
    /// The system's own name for the key, which depends on the layout.
    code: u16,
}

/// Keys that programs press count too, because macro keyboards and
/// Stream Decks work that way.
unsafe fn read(handle: HRAWINPUT) -> Option<Stroke> {
    let mut input: RAWINPUT = std::mem::zeroed();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = GetRawInputData(
        handle,
        RID_INPUT,
        &mut input as *mut _ as *mut _,
        &mut size,
        size_of::<RAWINPUTHEADER>() as u32,
    );
    if read == u32::MAX || input.header.dwType != RIM_TYPEKEYBOARD {
        return None;
    }
    decode(&input.data.keyboard)
}

fn decode(keyboard: &RAWKEYBOARD) -> Option<Stroke> {
    // Part of a longer sequence, such as the second half of Pause.
    const FAKE: u16 = 0xFF;
    if keyboard.VKey == FAKE {
        return None;
    }
    let flags = keyboard.Flags as u32;
    let prefix = match flags {
        f if f & RI_KEY_E0 != 0 => 0xE000,
        f if f & RI_KEY_E1 != 0 => 0xE100,
        _ => 0,
    };
    let scan = match keyboard.MakeCode {
        // Programs may press a key by its meaning only.
        0 => unsafe { MapVirtualKeyW(keyboard.VKey as u32, MAPVK_VK_TO_VSC_EX) as u16 },
        code => prefix | code & 0x7F,
    };
    Some(Stroke {
        key: Key::from_scan(scan)?,
        down: flags & RI_KEY_BREAK == 0,
        code: keyboard.VKey,
    })
}

fn is_down(virtual_key: u16) -> bool {
    unsafe { GetAsyncKeyState(virtual_key as i32) < 0 }
}

/// Whether a key is down that said so before, under `code`.
fn is_key_down(key: Key, code: u16) -> bool {
    // On the number pad the code changes with Num Lock and Shift while the key is held.
    const OTHER_NAMES: [(&str, u16); 11] = [
        ("Numpad0", VK_INSERT),
        ("Numpad1", VK_END),
        ("Numpad2", VK_DOWN),
        ("Numpad3", VK_NEXT),
        ("Numpad4", VK_LEFT),
        ("Numpad5", VK_CLEAR),
        ("Numpad6", VK_RIGHT),
        ("Numpad7", VK_HOME),
        ("Numpad8", VK_UP),
        ("Numpad9", VK_PRIOR),
        ("NumpadDecimal", VK_DELETE),
    ];
    let numbers = (VK_NUMPAD0..=VK_NUMPAD9).chain([VK_DECIMAL]);
    let mut names = OTHER_NAMES.iter().zip(numbers);
    match names.find(|((name, _), _)| *name == key.name()) {
        Some(((_, other), number)) => is_down(*other) || is_down(number),
        None => is_down(code),
    }
}

fn mouse_code(key: Key) -> u16 {
    match key.name() {
        "MouseMiddle" => VK_MBUTTON,
        "Mouse4" => VK_XBUTTON1,
        _ => VK_XBUTTON2,
    }
}

fn system_modifiers() -> Mods {
    [
        (VK_CONTROL, Mods::CTRL),
        (VK_MENU, Mods::ALT),
        (VK_SHIFT, Mods::SHIFT),
        (VK_LWIN, Mods::META),
        (VK_RWIN, Mods::META),
    ]
    .into_iter()
    .filter(|(code, _)| is_down(*code))
    .fold(Mods::default(), |all, (_, mods)| all.with(mods))
}

#[derive(Debug, PartialEq)]
enum Change {
    Down(Key),
    Up(Key),
}

/// Which keys are down, according to the hardware.
#[derive(Default)]
struct Keyboard {
    /// Since when, and under which code.
    down: HashMap<Key, (Instant, u16)>,
}

impl Keyboard {
    /// `None` for auto-repeat.
    fn update(&mut self, Stroke { key, down, code }: Stroke, now: Instant) -> Option<Change> {
        if !down {
            self.down.remove(&key);
            return Some(Change::Up(key));
        }
        let before = self.down.insert(key, (now, code));
        let repeated = before.is_some_and(|(before, _)| now.duration_since(before) < REPEAT);
        (!repeated).then_some(Change::Down(key))
    }

    /// Forgets the keys that were let go while nobody told us: with the screen locked, or while a window was in front
    /// that belongs to an administrator. `key` was pressed just now.
    fn forget_lost(&mut self, key: Key, is_down: impl Fn(Key, u16) -> bool) -> Vec<Key> {
        let mut lost = Vec::new();
        self.down.retain(|held, (_, code)| {
            let keep = *held == key || is_down(*held, *code);
            if !keep {
                lost.push(*held);
            }
            keep
        });
        lost
    }

    fn has(&self, key: Key, is_down: impl Fn(Key, u16) -> bool) -> bool {
        self.down
            .get(&key)
            .is_some_and(|(_, code)| is_down(key, *code))
    }

    fn keys(&self) -> Vec<Key> {
        self.down.keys().copied().collect()
    }

    /// Modifiers held together with `key`. The system must agree, because a release can get lost.
    fn modifiers(&self, key: Key, system: Mods) -> Mods {
        // With Num Lock on, Windows pretends Shift is released around the keys of the number pad.
        let unreliable = if key.name().starts_with("Numpad") {
            Mods::SHIFT
        } else {
            Mods::default()
        };
        self.down
            .keys()
            .fold(Mods::default(), |all, key| all.with(key.modifier()))
            .both(system.with(unreliable))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(make: u16, flags: u32, vkey: u16) -> RAWKEYBOARD {
        RAWKEYBOARD {
            MakeCode: make,
            Flags: flags as u16,
            Reserved: 0,
            VKey: vkey,
            Message: 0,
            ExtraInformation: 0,
        }
    }

    fn key(name: &str) -> Key {
        Key::named(name).unwrap()
    }

    fn stroke(key: Key, down: bool) -> Stroke {
        Stroke { key, down, code: 0 }
    }

    #[test]
    fn decodes_scan_codes() {
        let decode = |raw| super::decode(&raw).map(|stroke| (stroke.key, stroke.down));
        assert_eq!(decode(raw(0x1E, 0, 0x41)), Some((key("KeyA"), true)));
        let released = raw(0x1C, RI_KEY_E0 | RI_KEY_BREAK, 0x0D);
        assert_eq!(decode(released), Some((key("NumpadEnter"), false)));
        assert_eq!(
            decode(raw(0x1D, RI_KEY_E1, 0x13)),
            Some((key("Pause"), true))
        );
        assert_eq!(decode(raw(0x45, 0, 0xFF)), None);
        assert_eq!(decode(raw(0x45, 0, 0x90)), Some((key("NumLock"), true)));
    }

    #[test]
    fn repeats_are_ignored_but_lost_releases_forgiven() {
        let mut keyboard = Keyboard::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let a = key("KeyA");
        assert_eq!(
            keyboard.update(stroke(a, true), at(0)),
            Some(Change::Down(a))
        );
        assert_eq!(keyboard.update(stroke(a, true), at(500)), None);
        assert_eq!(keyboard.update(stroke(a, true), at(530)), None);
        assert_eq!(
            keyboard.update(stroke(a, true), at(5000)),
            Some(Change::Down(a))
        );
        assert_eq!(
            keyboard.update(stroke(a, false), at(5010)),
            Some(Change::Up(a))
        );
        assert_eq!(
            keyboard.update(stroke(a, true), at(5020)),
            Some(Change::Down(a))
        );
    }

    #[test]
    fn modifiers_need_hardware_and_system_to_agree() {
        let mut keyboard = Keyboard::default();
        let now = Instant::now();
        keyboard.update(stroke(key("ShiftLeft"), true), now);
        let (a, one) = (key("KeyA"), key("Numpad1"));
        assert_eq!(keyboard.modifiers(a, Mods::SHIFT), Mods::SHIFT);
        assert_eq!(keyboard.modifiers(a, Mods::default()), Mods::default());
        assert_eq!(keyboard.modifiers(one, Mods::default()), Mods::SHIFT);
        assert_eq!(
            keyboard.modifiers(a, Mods::SHIFT.with(Mods::CTRL)),
            Mods::SHIFT
        );
    }

    #[test]
    fn keys_whose_release_got_lost_are_forgotten() {
        let mut keyboard = Keyboard::default();
        let now = Instant::now();
        let [q, w, e] = ["KeyQ", "KeyW", "KeyE"].map(key);
        for key in [q, w, e] {
            keyboard.update(stroke(key, true), now);
        }
        // Q was let go in front of another window. E is so new that the system does not know it yet.
        let really = |key: Key, _| key == w;
        assert_eq!(keyboard.forget_lost(e, really), [q]);
        let mut held = keyboard.keys();
        held.sort();
        assert_eq!(held, [w, e]);
        assert!(
            keyboard.has(w, really) && !keyboard.has(e, really) && !keyboard.has(q, |_, _| true)
        );
        // Pressed again right away, it counts as a new press and not as a repeated one.
        assert_eq!(keyboard.update(stroke(q, true), now), Some(Change::Down(q)));
    }

    #[test]
    fn only_what_is_bound_is_watched() {
        let of = |names: &[&str]| {
            let combos: Vec<Combo> = names.iter().filter_map(|name| Combo::parse(name)).collect();
            let wanted = Wanted::of(&combos);
            (wanted.keyboard, wanted.buttons.len())
        };
        assert_eq!(of(&[]), (false, 0));
        assert_eq!(of(&["F8", "KeyQ+KeyE"]), (true, 0));
        assert_eq!(of(&["Mouse4", "Ctrl+Mouse4", "Mouse4+Mouse5"]), (false, 2));
        assert_eq!(of(&["Ctrl+Mouse4+Mouse5"]), (true, 2));
        assert_eq!(of(&["KeyQ+MouseMiddle"]), (true, 1));
    }
}
