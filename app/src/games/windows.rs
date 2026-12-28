//! Windows: a thread that sleeps until another window comes to the front or the game ends. Both are
//! told by the system.

use super::judge::{Clues, Cover, Front, Verdict};
use crate::app;
use std::{
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{
            CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT, WAIT_OBJECT_0,
            WAIT_TIMEOUT,
        },
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITORINFOEXW,
                MONITOR_DEFAULTTONEAREST,
            },
        },
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
                TH32CS_SNAPMODULE,
            },
            Threading::{
                GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
                OpenProcessToken, QueryFullProcessImageNameW, WaitForSingleObject, INFINITE,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            },
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowRect,
                GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
                MsgWaitForMultipleObjects, PeekMessageW, PostThreadMessageW,
                EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, MSG, PM_REMOVE, QS_ALLINPUT,
                WINEVENT_OUTOFCONTEXT, WM_APP, WM_QUIT, WS_CAPTION, WS_EX_TOOLWINDOW,
            },
        },
    },
};

const WM_FOREGROUND: u32 = WM_APP;
/// The user changed what counts as a game.
const WM_JUDGE_AGAIN: u32 = WM_APP + 1;
/// When a program that is not a game yet is looked at again. Games start small and grow.
const AGAIN: [Duration; 4] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(12),
    Duration::from_secs(30),
];
/// How often a game is looked for whose end the system does not tell us.
const STILL_THERE: Duration = Duration::from_secs(5);
/// Who looks at another game for less than this comes back to the first.
const VISIT: Duration = Duration::from_secs(10);
/// Smallest window that anybody would play in, in pixels.
const PLAYABLE: (i32, i32) = (800, 500);

pub struct Watcher {
    thread: u32,
}

impl Watcher {
    pub fn start(handle: AppHandle) -> Option<Self> {
        let (ready, started) = mpsc::channel();
        crate::util::aside("games", move || unsafe {
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(pass_on),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let thread = GetCurrentThreadId();
            let mut message: MSG = std::mem::zeroed();
            // The first look at the queue creates it, so nothing sent from now on is lost.
            PeekMessageW(&mut message, null_mut(), 0, 0, 0);
            PostThreadMessageW(thread, WM_FOREGROUND, 0, 0);
            let _ = ready.send(thread);
            watch(&handle);
            UnhookWinEvent(hook);
        });
        started.recv().ok().map(|thread| Self { thread })
    }

    pub fn judge_again(&self) {
        unsafe { PostThreadMessageW(self.thread, WM_JUDGE_AGAIN, 0, 0) };
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
    }
}

/// Called on the watching thread, while it takes its messages.
unsafe extern "system" fn pass_on(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    PostThreadMessageW(GetCurrentThreadId(), WM_FOREGROUND, 0, 0);
}

/// The game that runs, and how we learn about its end.
struct Running {
    front: Front,
    process: Option<Handle>,
}

impl Running {
    /// Whether another window of the same game is the one to record now. Launchers give way to the game at once, but
    /// the game does not give way to its own windows for settings and mods.
    unsafe fn gives_way_to(&self, front: &Front) -> bool {
        let own = self.front.window as HWND;
        let is_there = IsWindow(own) != 0 && IsWindowVisible(own) != 0 && IsIconic(own) == 0;
        !is_there
            || shows_more(
                (front.cover, area(front.window as HWND)),
                (place(own).1, area(own)),
            )
    }

    /// Whether its program still runs, as far as we know.
    unsafe fn goes_on(&self) -> bool {
        match &self.process {
            Some(process) => WaitForSingleObject(process.0, 0) == WAIT_TIMEOUT,
            None => IsWindow(self.front.window as HWND) != 0,
        }
    }
}

/// Compares what two windows cover, and their pixels.
fn shows_more(new: (Cover, i64), old: (Cover, i64)) -> bool {
    let rank = |cover| match cover {
        Cover::Small => 0,
        Cover::Large => 1,
        Cover::Full => 2,
    };
    (rank(new.0), new.1) > (rank(old.0), old.1)
}

unsafe fn area(window: HWND) -> i64 {
    let mut bounds: RECT = std::mem::zeroed();
    GetWindowRect(window, &mut bounds);
    i64::from(bounds.right - bounds.left) * i64::from(bounds.bottom - bounds.top)
}

/// Another window in front of a game that still runs, by its number. A look at it must not cost the replay of the first.
#[derive(Default)]
struct Visitor(Option<(u64, Instant)>);

impl Visitor {
    /// How long until `window` is the one that is played in. `None` if it is already.
    fn wait(&mut self, window: u64, now: Instant) -> Option<Duration> {
        let since = match self.0 {
            Some((known, since)) if known == window => since,
            _ => self.0.insert((window, now)).1,
        };
        let left = VISIT.saturating_sub(now.saturating_duration_since(since));
        (!left.is_zero()).then_some(left)
    }
}

struct Handle(HANDLE);

impl Handle {
    unsafe fn open(process: u32, rights: u32) -> Option<Self> {
        let handle = OpenProcess(rights, 0, process);
        (!handle.is_null()).then_some(Self(handle))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

unsafe fn watch(handle: &AppHandle) {
    let mut running: Option<Running> = None;
    // Which look at an undecided program comes next.
    let mut looks: Option<usize> = None;
    let mut visitor = Visitor::default();
    let mut visit: Option<Duration> = None;
    loop {
        let process = running.as_ref().and_then(|game| game.process.as_ref());
        let handles: Vec<HANDLE> = process.map(|process| process.0).into_iter().collect();
        let is_blind = running.is_some() && process.is_none();
        let wait = match looks {
            Some(look) => AGAIN[look].as_millis() as u32,
            None if is_blind => STILL_THERE.as_millis() as u32,
            None => INFINITE,
        };
        let wait = visit.map_or(wait, |left| wait.min(left.as_millis() as u32 + 1));
        let count = handles.len() as u32;
        let woken = MsgWaitForMultipleObjects(count, handles.as_ptr(), 0, wait, QS_ALLINPUT);
        let mut look = false;
        let mut again = false;
        if count == 1 && woken == WAIT_OBJECT_0 {
            running = None;
            app::with(handle, |app| app.game_ended());
            look = true;
        } else if woken == WAIT_OBJECT_0 + count {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                match message.message {
                    WM_QUIT => return,
                    WM_FOREGROUND => {
                        look = true;
                        looks = None;
                    }
                    WM_JUDGE_AGAIN => again = true,
                    _ => {}
                }
            }
        } else {
            let gone = |game: &Running| IsWindow(game.front.window as HWND) == 0;
            if is_blind && running.as_ref().is_some_and(gone) {
                running = None;
                app::with(handle, |app| app.game_ended());
            }
            look = looks.is_some() || visit.is_some();
        }
        if again {
            look = true;
            let still = |game: &Running| {
                app::with(handle, |app| {
                    matches!(app.judge(&game.front, &System), Verdict::Game { .. })
                })
            };
            if !running.as_ref().is_none_or(still) {
                running = None;
                app::with(handle, |app| app.game_ended());
            }
        }
        if !look {
            continue;
        }
        let next = looks.map_or(0, |look| look + 1);
        (looks, visit) = (None, None);
        let front = front(GetForegroundWindow());
        let Some(front) = front.filter(|front| front.process != GetCurrentProcessId()) else {
            visitor = Visitor::default();
            continue;
        };
        let (verdict, is_new) = app::with(handle, |app| {
            let verdict = app.judge(&front, &System);
            let is_new = running.as_ref().is_none_or(|game| {
                game.front.process != front.process || game.front.window != front.window
            });
            (verdict, is_new)
        });
        match verdict {
            Verdict::Game { id, name } => {
                let other = running.as_ref().filter(|_| is_new);
                let stays = other.is_some_and(|game| {
                    let is_same = game.front.process == front.process;
                    if is_same && front.cover == Cover::Small {
                        return true;
                    }
                    let gives_way = if is_same {
                        game.gives_way_to(&front)
                    } else {
                        !game.goes_on()
                    };
                    if !gives_way {
                        visit = visitor.wait(front.window, Instant::now());
                    }
                    visit.is_some()
                });
                if is_new && !stays {
                    let process = Handle::open(front.process, PROCESS_SYNCHRONIZE);
                    app::with(handle, |app| app.game_in_front(id, name, &front));
                    running = Some(Running { front, process });
                }
            }
            Verdict::NotYet => looks = (next < AGAIN.len()).then_some(next),
            Verdict::Never => {}
        }
        if visit.is_none() {
            visitor = Visitor::default();
        }
    }
}

/// Up to the first zero. Behind it can be anything.
fn text(letters: &[u16]) -> String {
    let end = letters.iter().position(|letter| *letter == 0);
    String::from_utf16_lossy(&letters[..end.unwrap_or(letters.len())])
}

/// Whether a program runs as administrator while we do not. False if the system does not say.
unsafe fn has_more_rights(process: u32) -> bool {
    let is_elevated = |process: HANDLE| {
        let mut token = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = Handle(token);
        let mut found = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let into = &mut found as *mut _ as *mut _;
        let known = GetTokenInformation(token.0, TokenElevation, into, size, &mut 0) != 0;
        known.then_some(found.TokenIsElevated != 0)
    };
    let theirs = Handle::open(process, PROCESS_QUERY_LIMITED_INFORMATION)
        .and_then(|process| is_elevated(process.0));
    theirs == Some(true) && is_elevated(GetCurrentProcess()) == Some(false)
}

unsafe fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    GetWindowThreadProcessId(window, &mut process);
    process
}

pub fn path_of(process: u32) -> Option<PathBuf> {
    unsafe {
        let process = Handle::open(process, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let found = QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) != 0;
        found.then(|| String::from_utf16_lossy(&path[..length as usize]).into())
    }
}

unsafe fn title_of(window: HWND) -> String {
    let mut title = [0u16; 256];
    let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

unsafe fn front(window: HWND) -> Option<Front> {
    if window.is_null() {
        return None;
    }
    let mut process = process_of(window);
    let mut path = path_of(process)?;
    // Apps from the Microsoft Store sit in a frame of another process.
    let is_frame = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
    };
    if is_frame(&path) {
        process = inner_process(window, process)?;
        path = path_of(process)?;
    }
    let (monitor, cover) = place(window);
    Some(Front {
        is_elevated: has_more_rights(process),
        process,
        window: window as u64,
        path,
        title: title_of(window),
        monitor,
        cover,
    })
}

unsafe fn inner_process(frame: HWND, own: u32) -> Option<u32> {
    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
        let found = &mut *(found as *mut (u32, Option<u32>));
        let process = process_of(window);
        if process != 0 && process != found.0 {
            found.1 = Some(process);
            return 0;
        }
        1
    }
    let mut found = (own, None);
    EnumChildWindows(frame, Some(collect), &mut found as *mut _ as LPARAM);
    found.1
}

/// The monitor that a window is on, and how much of it the window takes.
unsafe fn place(window: HWND) -> (String, Cover) {
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
    GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO);
    // The recorder knows it by another name.
    let name = snapclutch_snip::monitor_id(&text(&info.szDevice));
    let mut bounds: RECT = std::mem::zeroed();
    if IsIconic(window) != 0 || GetWindowRect(window, &mut bounds) == 0 {
        return (name, Cover::Small);
    }
    let has_title = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
    (name, cover(&bounds, &info.monitorInfo.rcMonitor, has_title))
}

fn cover(window: &RECT, monitor: &RECT, has_title: bool) -> Cover {
    // Some games leave out a line of pixels, so that Windows does not treat them as full screen.
    const SLACK: i32 = 2;
    let is_full = window.left <= monitor.left + SLACK
        && window.top <= monitor.top + SLACK
        && window.right >= monitor.right - SLACK
        && window.bottom >= monitor.bottom - SLACK;
    let (width, height) = (window.right - window.left, window.bottom - window.top);
    if is_full && !has_title {
        Cover::Full
    } else if width >= PLAYABLE.0 && height >= PLAYABLE.1 {
        Cover::Large
    } else {
        Cover::Small
    }
}

pub struct System;

impl Clues for System {
    fn draws(&self, front: &Front) -> bool {
        const LIBRARIES: [&str; 5] = [
            "d3d9.dll",
            "d3d10.dll",
            "d3d11.dll",
            "d3d12.dll",
            "vulkan-1.dll",
        ];
        unsafe {
            let modules = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, front.process);
            if modules == INVALID_HANDLE_VALUE {
                return false;
            }
            let modules = Handle(modules);
            let mut entry: MODULEENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
            let mut more = Module32FirstW(modules.0, &mut entry) != 0;
            while more {
                if LIBRARIES.contains(&text(&entry.szModule).to_lowercase().as_str()) {
                    return true;
                }
                more = Module32NextW(modules.0, &mut entry) != 0;
            }
        }
        false
    }

    fn product(&self, front: &Front) -> Option<String> {
        super::program::description(&front.path)
    }
}

/// Programs with a window the user can see, one entry each.
pub fn open_programs() -> Vec<PathBuf> {
    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
        let found = &mut *(found as *mut Vec<PathBuf>);
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        );
        let is_tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
        if IsWindowVisible(window) == 0
            || cloaked != 0
            || is_tool
            || title_of(window).is_empty()
            || process_of(window) == GetCurrentProcessId()
        {
            return 1;
        }
        found.extend(path_of(process_of(window)).filter(|path| !found.contains(path)));
        1
    }
    let mut found = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut found as *mut _ as LPARAM) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_can_fill_its_monitor() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let monitor = rect(1920, 0, 3840, 1080);
        assert_eq!(cover(&monitor, &monitor, false), Cover::Full);
        let almost = rect(1920, 0, 3840, 1079);
        assert_eq!(cover(&almost, &monitor, false), Cover::Full);
        // Maximised windows reach over the edges, but have a title.
        let maximised = rect(1912, -8, 3848, 1088);
        assert_eq!(cover(&maximised, &monitor, true), Cover::Large);
        assert_eq!(
            cover(&rect(2000, 0, 2400, 300), &monitor, false),
            Cover::Small
        );
    }

    #[test]
    fn a_game_does_not_give_way_to_its_smaller_windows() {
        let (full, large) = (Cover::Full, Cover::Large);
        // From the launcher to the game, in a window or not.
        assert!(shows_more((large, 1600 * 900), (large, 1280 * 720)));
        assert!(shows_more((full, 1280 * 720), (large, 1600 * 900)));
        assert!(shows_more((large, 1280 * 720), (Cover::Small, 700 * 400)));
        // Settings of a mod, and messages.
        assert!(!shows_more((large, 1280 * 720), (full, 1920 * 1080)));
        assert!(!shows_more((large, 900 * 600), (large, 1280 * 720)));
    }

    #[test]
    fn a_short_look_at_another_game_changes_nothing() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut visitor = Visitor::default();
        assert_eq!(visitor.wait(7, start), Some(VISIT));
        assert_eq!(visitor.wait(7, after(4)), Some(Duration::from_secs(6)));
        // A third one starts from the beginning.
        assert_eq!(visitor.wait(8, after(9)), Some(VISIT));
        assert_eq!(visitor.wait(8, after(19)), None);
    }

    #[test]
    fn text_ends_at_the_first_zero() {
        let letters: Vec<u16> = "d3d11.dll\0rest.dll\0".encode_utf16().collect();
        assert_eq!(text(&letters), "d3d11.dll");
        assert_eq!(text(&letters[..9]), "d3d11.dll");
    }

    #[test]
    fn finds_out_about_itself() {
        // Nobody has more rights than they have.
        assert!(!unsafe { has_more_rights(std::process::id()) });
        let own = std::process::id();
        assert_eq!(path_of(own), std::env::current_exe().ok());
        let front = Front {
            process: own,
            ..Front::default()
        };
        // Only that it does not fail: test programs may or may not load Direct3D.
        System.draws(&front);
    }
}
