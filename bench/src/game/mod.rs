//! A small game with a load that is the same in every frame and every run.
//!
//! It is told what to do line by line on its input, so that whoever measures decides when:
//! `measure`, `end`, `save` (a bar in the picture asks for a clip) and `quit`. Without anybody on the other side it
//! can be started by hand, see `help.txt`.

mod draw;
mod sound;
mod work;

use crate::{
    args::Args,
    frames::{self, Frames},
    stamp,
};
use draw::{Moment, Scene};
use serde::{Deserialize, Serialize};
use std::{
    io::BufRead,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
};
use windows::{
    core::{Result, PCWSTR},
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Media::timeBeginPeriod,
        System::{
            LibraryLoader::{GetModuleFileNameW, GetModuleHandleW},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED},
            ProcessStatus::EnumProcessModules,
            Threading::{
                CreateWaitableTimerExW, GetCurrentProcess, SetWaitableTimer, WaitForSingleObject,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
            },
        },
        UI::{
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::VK_ESCAPE,
            WindowsAndMessaging::*,
        },
    },
};

/// The title and the class of the window. OBS finds the game by them.
pub const TITLE: &str = "Snapclutch test game";
pub const CLASS: &str = "SnapclutchBenchGame";
const SIZE: (u32, u32) = (1920, 1080);

/// The first line that the game prints.
#[derive(Debug, Serialize, Deserialize)]
pub struct Ready {
    pub window: u64,
    pub process: u32,
}

/// The last line that the game prints.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Played {
    pub frames: Frames,
    /// While a clip was being saved.
    pub saving: Option<Frames>,
    /// How long the graphics card worked on a frame, in milliseconds. Includes the time it had to work for others in
    /// between.
    pub card: f64,
    /// Whether the system showed the pictures without copying them first.
    pub direct: Option<bool>,
    /// It was the window in front all the time.
    pub in_front: bool,
    /// Libraries that are not from Windows or the graphics driver: what others put into the game.
    pub guests: Vec<String>,
    /// Somebody closed it before its time.
    pub closed: bool,
    /// The load it ran with. Interesting after `--find`.
    pub load: u32,
}

fn seconds() -> f64 {
    let (mut ticks, mut frequency) = (0, 1);
    unsafe {
        let _ = QueryPerformanceCounter(&mut ticks);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    ticks as f64 / frequency as f64
}

extern "system" fn procedure(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    let escape = message == WM_KEYDOWN && first.0 == VK_ESCAPE.0 as usize;
    unsafe {
        if escape || message == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        if message == WM_SETCURSOR {
            SetCursor(None);
            return LRESULT(1);
        }
        DefWindowProcW(window, message, first, second)
    }
}

/// Lets frames begin at an even pace.
struct Pace {
    timer: HANDLE,
    step: f64,
    next: f64,
}

impl Pace {
    fn new(fps: f64) -> Result<Self> {
        let flags = CREATE_WAITABLE_TIMER_HIGH_RESOLUTION;
        let timer =
            unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), flags, TIMER_ALL_ACCESS.0)? };
        Ok(Self {
            timer,
            step: 1.0 / fps,
            next: seconds(),
        })
    }

    fn wait(&mut self) {
        // The timer is good for about half a millisecond, the rest is waited for by looking at the clock.
        const CLOSE: f64 = 0.0007;
        self.next += self.step;
        let left = self.next - seconds();
        if left < -self.step {
            // Too slow anyway. Do not try to catch up.
            self.next = seconds();
            return;
        }
        if left > CLOSE {
            let due = -((left - CLOSE) * 1e7) as i64;
            unsafe {
                if SetWaitableTimer(self.timer, &due, 0, None, None, false).is_ok() {
                    WaitForSingleObject(self.timer, INFINITE);
                }
            }
        }
        while seconds() < self.next {
            std::hint::spin_loop();
        }
    }
}

/// Finds the load at which the graphics card needs `wanted` milliseconds for a frame.
struct Search {
    wanted: f64,
    since: f64,
    times: Vec<f64>,
}

impl Search {
    /// The better load, about once per second.
    fn look(&mut self, load: u32, taken: Option<f64>) -> u32 {
        self.times.extend(taken);
        if seconds() - self.since < 0.8 || self.times.len() < 20 {
            return load;
        }
        // The first ones were still drawn with the load before.
        let mut settled = self.times.split_off(self.times.len() / 3);
        settled.sort_by(f64::total_cmp);
        let now = settled[settled.len() / 2];
        self.since = seconds();
        self.times.clear();
        // Not everything follows the load, so several steps are needed.
        ((f64::from(load) * (self.wanted / now).clamp(0.3, 3.0)).round() as u32).clamp(1, 20_000)
    }
}

fn make_window(behind: bool, framed: bool) -> Result<HWND> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(None)?;
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (class, title) = (wide(CLASS), wide(TITLE));
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let style = if framed {
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
        } else {
            WS_POPUP
        };
        let mut area = RECT {
            left: 0,
            top: 0,
            right: SIZE.0 as i32,
            bottom: SIZE.1 as i32,
        };
        AdjustWindowRect(&mut area, style, false)?;
        let extra = if behind {
            WS_EX_NOACTIVATE
        } else {
            WINDOW_EX_STYLE(0)
        };
        let window = CreateWindowExW(
            extra,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            0,
            0,
            area.right - area.left,
            area.bottom - area.top,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
        if behind {
            // So that a short test disturbs nobody.
            SetWindowPos(window, Some(HWND_BOTTOM), 0, 0, 0, 0, keep | SWP_NOACTIVATE)?;
        } else {
            SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, keep)?;
            let _ = SetForegroundWindow(window);
        }
        Ok(window)
    }
}

/// Everything in this process that did not come with Windows or the driver.
fn guests() -> Vec<String> {
    let mut modules = [Default::default(); 512];
    let mut size = 0;
    unsafe {
        let room = size_of_val(&modules) as u32;
        if EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), room, &mut size).is_err() {
            return Vec::new();
        }
    }
    let count = (size as usize / size_of_val(&modules[0])).min(modules.len());
    let own = std::env::current_exe().unwrap_or_default();
    let own = own.to_string_lossy();
    let name = |module: &_| {
        let mut name = [0; 1024];
        let length = unsafe { GetModuleFileNameW(Some(*module), &mut name) };
        String::from_utf16_lossy(&name[..length as usize])
    };
    let paths = modules[..count].iter().map(name);
    let is_guest = |path: &String| !path.to_lowercase().starts_with(r"c:\windows\") && *path != own;
    let short = |path: String| path.rsplit('\\').next().map(str::to_owned);
    let mut names: Vec<String> = paths.filter(is_guest).filter_map(short).collect();
    names.sort();
    names
}

fn listen() -> Receiver<String> {
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(|line| line.ok()) {
            if tell.send(line.trim().to_owned()).is_err() {
                break;
            }
        }
    });
    told
}

pub fn main(arguments: &Args) -> std::result::Result<(), String> {
    play(arguments).map_err(|error| format!("the game failed: {error}"))
}

fn play(arguments: &Args) -> Result<()> {
    let behind = arguments.has("--behind");
    let mut load: u32 = arguments.number("--load", 100);
    let cap: f64 = arguments.number("--cap", 0.0);
    // For a start by hand. 0 waits for commands.
    let alone: f64 = arguments.number("--seconds", 0.0);
    let window = make_window(behind, arguments.has("--framed"))?;
    let seed = work::seed();
    let mut scene = Scene::new(window, SIZE, &seed)?;
    let work = work::Work::new(arguments.number("--work", 6), seed);
    let mut pace = (cap > 0.0).then(|| Pace::new(cap)).transpose()?;
    unsafe {
        timeBeginPeriod(1);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let sound = (!arguments.has("--silent")).then(|| {
        let stop = stop.clone();
        std::thread::spawn(move || {
            if let Err(error) = sound::play(&stop) {
                eprintln!("the game has no sound: {error}");
            }
        })
    });
    let ready = Ready {
        window: window.0 as u64,
        process: std::process::id(),
    };
    println!("{}", serde_json::to_string(&ready).expect("plain data"));

    let told = listen();
    let start = seconds();
    let mut search = arguments.get("--find").map(|_| Search {
        wanted: arguments.number("--find", 0.0),
        since: start,
        times: Vec::new(),
    });
    // When each frame was shown, from the first one on. Room for it is taken now and not in the middle.
    let mut shown: Vec<f64> = Vec::with_capacity(1 << 20);
    let (mut measured, mut saving) = (0..0, None::<usize>);
    let mut measuring = false;
    let mut card = (0.0, 0u32);
    let mut played = Played {
        in_front: true,
        ..Played::default()
    };
    'game: loop {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                played.closed = true;
                break 'game;
            }
            unsafe { DispatchMessageW(&message) };
        }
        match told.try_recv().as_deref() {
            Ok("measure") => {
                measured = shown.len()..shown.len();
                measuring = true;
            }
            Ok("end") => measuring = false,
            Ok("save") => saving = Some(shown.len()),
            Ok("quit") => break,
            // Whoever started it is gone.
            Err(TryRecvError::Disconnected) if alone == 0.0 => break,
            _ => {}
        }
        let now = seconds();
        if alone > 0.0 {
            measuring = true;
            if now - start > alone {
                break;
            }
        }
        work.run();
        let moment = Moment {
            time: (now - start) as f32,
            stamp: stamp::encode(shown.len() as u32),
            load,
            waiting: saving.is_some(),
        };
        let taken = scene.draw(&moment, &work)?;
        shown.push(seconds());
        if let Some(search) = &mut search {
            load = search.look(load, taken);
        }
        if measuring {
            measured.end = shown.len();
            if let Some(taken) = taken {
                card = (card.0 + taken, card.1 + 1);
            }
            played.in_front &= unsafe { GetForegroundWindow() } == window;
        }
        if let Some(pace) = &mut pace {
            pace.wait();
        }
    }
    played.direct = scene.is_direct();
    played.guests = guests();
    played.load = load;
    played.card = card.0 / f64::from(card.1.max(1));
    played.frames = frames::judge(&shown[measured]);
    played.saving = saving.map(|from| frames::judge(&shown[from..]));
    stop.store(true, Relaxed);
    if let Some(sound) = sound {
        let _ = sound.join();
    }
    unsafe {
        let _ = DestroyWindow(window);
    }
    if let Some(file) = arguments.get("--frames") {
        let bytes: Vec<u8> = shown.iter().flat_map(|time| time.to_le_bytes()).collect();
        if let Err(error) = std::fs::write(file, bytes) {
            eprintln!("{file}: {error}");
        }
    }
    println!("{}", serde_json::to_string(&played).expect("plain data"));
    Ok(())
}
