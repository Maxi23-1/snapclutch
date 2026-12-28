//! Windows: a thread that sleeps until another window comes to the front or the game ends. Both are
//! told by the system.

use super::judge::{Clues, Cover, Front, Verdict};
use crate::app;
use std::{
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc,
    time::Duration,
};
use tauri::AppHandle;
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{
            CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT, WAIT_OBJECT_0,
        },
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITORINFOEXW,
                MONITOR_DEFAULTTONEAREST,
            },
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
                TH32CS_SNAPMODULE,
            },
            Threading::{
                GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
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
    loop {
        let process = running.as_ref().and_then(|game| game.process.as_ref());
        let handles: Vec<HANDLE> = process.map(|process| process.0).into_iter().collect();
        let is_blind = running.is_some() && process.is_none();
        let wait = match looks {
            Some(look) => AGAIN[look].as_millis() as u32,
            None if is_blind => STILL_THERE.as_millis() as u32,
            None => INFINITE,
        };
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
            look = looks.is_some();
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
        looks = None;
        let Some(front) = front(GetForegroundWindow()) else {
            continue;
        };
        if front.process == GetCurrentProcessId() {
            continue;
        }
        let (verdict, is_new) = app::with(handle, |app| {
            let verdict = app.judge(&front, &System);
            let is_new = running.as_ref().is_none_or(|game| {
                game.front.process != front.process || game.front.window != front.window
            });
            (verdict, is_new)
        });
        match verdict {
            Verdict::Game { id, name } => {
                // The small windows of a game that runs are messages and settings.
                let is_same = running
                    .as_ref()
                    .is_some_and(|game| game.front.process == front.process);
                if is_new && !(is_same && front.cover == Cover::Small) {
                    let process = Handle::open(front.process, PROCESS_SYNCHRONIZE);
                    app::with(handle, |app| app.game_in_front(id, name, &front));
                    running = Some(Running { front, process });
                }
            }
            Verdict::NotYet => looks = (next < AGAIN.len()).then_some(next),
            Verdict::Never => {}
        }
    }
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
    let name = info.szDevice;
    let length = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    // The recorder knows it by another name.
    let name = snapclutch_snip::monitor_id(&String::from_utf16_lossy(&name[..length]));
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
                let name = String::from_utf16_lossy(&entry.szModule).to_lowercase();
                if LIBRARIES.contains(&name.trim_end_matches('\0')) {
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
    fn finds_out_about_itself() {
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
