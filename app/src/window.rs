//! The window exists only while it is needed: closing it to the tray, or leaving it minimised for
//! a while, destroys it together with the whole browser engine behind it.
//!
//! Closing hides it first and destroys it a minute later, because people often want something else right after. A
//! game gets the memory at once.

#[cfg(windows)]
mod cover;
#[cfg(windows)]
mod idle;
#[cfg(windows)]
mod placeholder;
#[cfg(windows)]
mod webview;

use crate::{
    app::{self, App},
    error::Result,
    store, timing,
    util::{aside, lock},
};
use serde::{Deserialize, Serialize};
use snapclutch_core::Theme;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    async_runtime::JoinHandle, webview::PageLoadEvent, window::Color, AppHandle, Manager,
    PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

#[cfg(windows)]
pub use webview::trim_memory;

pub const MAIN: &str = "main";
const SIZE: (f64, f64) = (1280.0, 820.0);
const SMALLEST: (f64, f64) = (860.0, 560.0);
/// `--chrome` of `ui/src/app.css`.
const DARK: Color = Color(0x12, 0x13, 0x14, 0xff);
const LIGHT: Color = Color(0xe8, 0xeb, 0xec, 0xff);
/// How long a closed window can come back at once.
const GRACE: Duration = Duration::from_secs(60);
/// How long the window stays minimised before it is put to sleep.
const NAP_AFTER: Duration = Duration::from_secs(20);
/// A page that never finishes loading must not leave the user without a window.
const SHOW_ANYWAY: Duration = Duration::from_secs(4);
/// By then the browser engine has finished closing.
const SETTLED_AFTER: Duration = Duration::from_secs(3);
const LOOK_EVERY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct WindowState {
    /// Held while the window is being made, so that two requests do not make two.
    opening: Mutex<()>,
    placement: Mutex<Placement>,
    /// Waits to put a minimised window to sleep.
    nap: Mutex<Option<JoinHandle<()>>>,
    /// Notices what the system does not report by itself.
    lookout: Mutex<Option<JoinHandle<()>>>,
    /// Counts how often the window was hidden or shown, so that an old wait does not destroy a new window.
    turn: AtomicU64,
    /// It was closed, and waits hidden in case somebody wants it back.
    is_away: AtomicBool,
    #[cfg(windows)]
    cover: cover::Cover,
    #[cfg(windows)]
    placeholder: placeholder::Placeholder,
    #[cfg(windows)]
    idle: Mutex<idle::Idle>,
}

/// Where the window was, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

pub fn is_open(handle: &AppHandle) -> bool {
    handle.get_webview_window(MAIN).is_some()
}

/// Brings the window to the front, making it first if necessary.
pub fn show(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(MAIN) {
        bring_forward(&window);
        return;
    }
    let handle = handle.clone();
    // Making a window waits for the main thread, which may be the one we are on.
    std::thread::spawn(move || {
        app::with(&handle, |app| {
            let _opening = lock(&app.window.opening);
            if let Some(window) = handle.get_webview_window(MAIN) {
                bring_forward(&window);
            } else if let Err(error) = open(app) {
                eprintln!("could not open the window: {error:?}");
                #[cfg(windows)]
                app.window.cover.remove();
            }
        })
    });
}

fn bring_forward(window: &WebviewWindow) {
    app::with(window.app_handle(), |app| {
        app.window.turn.fetch_add(1, SeqCst);
        if app.window.is_away.swap(false, SeqCst) {
            #[cfg(windows)]
            {
                webview::set_visible(window, true);
                webview::save_memory(window, false);
            }
        }
    });
    // A window that is closing right now refuses, which is fine.
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Closes the window for the user, and keeps it for a while if nothing needs the memory. False if it has to go now.
fn put_away(window: &WebviewWindow) -> bool {
    let handle = window.app_handle();
    let keeps = app::with(handle, |app| {
        // Elsewhere a hidden page goes on playing.
        cfg!(windows) && app.games.playing().is_none()
    });
    if !keeps || window.hide().is_err() {
        return false;
    }
    #[cfg(windows)]
    {
        webview::set_visible(window, false);
        webview::save_memory(window, true);
    }
    app::with(handle, |app| {
        remember(app);
        app.stop_playing();
        app.watch_levels(false);
        app.suspend_hotkeys(false);
        app.window.is_away.store(true, SeqCst);
        let turn = app.window.turn.fetch_add(1, SeqCst) + 1;
        if app.settings().keep_window_ready {
            return;
        }
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(GRACE).await;
            app::with(&handle, |app| {
                if app.window.turn.load(SeqCst) == turn {
                    app.let_window_go();
                }
            });
        });
    });
    true
}

fn open(app: &App) -> Result<()> {
    timing::mark("window requested");
    let handle = &app.handle;
    let settings = app.settings();
    let theme = settings.theme;
    #[cfg(windows)]
    let is_light = theme == Theme::Light || (theme == Theme::System && cover::system_is_light());
    // Elsewhere the window itself tells after it was made.
    #[cfg(not(windows))]
    let is_light = theme == Theme::Light;
    let placement: Placement = store::load(&app.paths.window());
    #[cfg(windows)]
    app.window.cover.show(
        cover::Look {
            light: is_light,
            accent: crate::notice::color(&settings.accent),
            scale: settings.scale,
            roundness: settings.roundness,
            mirrored: crate::tray::reads_from_the_right(settings.language.as_deref()),
        },
        cover::Place {
            x: placement.x,
            y: placement.y,
            width: placement.width as i32,
            height: placement.height as i32,
            maximized: placement.maximized,
            usual: SIZE,
        },
    );
    let mut builder = WebviewWindowBuilder::new(handle, MAIN, WebviewUrl::default())
        .title("Snapclutch")
        .decorations(false)
        .shadow(true)
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(SMALLEST.0, SMALLEST.1)
        .center()
        .visible(false)
        .background_color(if is_light { LIGHT } else { DARK })
        .general_autofill_enabled(false)
        .browser_extensions_enabled(false)
        .zoom_hotkeys_enabled(false)
        .on_page_load(|window, page| match page.event() {
            PageLoadEvent::Started => {
                timing::mark("page requested");
                app::with(window.app_handle(), App::forget_page);
            }
            PageLoadEvent::Finished => {
                timing::mark("page loaded");
                reveal(&window);
                #[cfg(windows)]
                app::with(window.app_handle(), |app| {
                    lock(&app.window.idle).page_loaded()
                });
            }
        });
    if !cfg!(debug_assertions) {
        builder = builder.browser_accelerator_keys(false);
    }
    if let Some(folder) = &app.paths.browser {
        builder = builder.data_directory(folder.clone());
    }
    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(webview::ARGUMENTS);
    }
    let window = builder.build()?;
    timing::mark("window made");
    // Seen until the page has read the settings and paints itself.
    #[cfg(not(windows))]
    if theme == Theme::System
        && window
            .theme()
            .is_ok_and(|theme| theme == tauri::Theme::Light)
    {
        let _ = window.set_background_color(Some(LIGHT));
    }
    #[cfg(windows)]
    webview::configure(&window);
    restore(app, &window, placement);

    let events = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            let handle = events.app_handle();
            if !app::with(handle, |app| app.settings().close_to_tray) {
                // It may have a question first.
                api.prevent_close();
                app::with(handle, App::leave);
            } else if put_away(&events) {
                api.prevent_close();
            }
        }
        WindowEvent::Moved(_) => note_placement(&events),
        WindowEvent::Resized(_) => {
            note_placement(&events);
            minimised_or_not(&events);
        }
        #[cfg(windows)]
        WindowEvent::Focused(on) => idle::focus(&events, *on),
        WindowEvent::Destroyed => app::with(events.app_handle(), App::window_closed),
        _ => {}
    });
    *lock(&app.window.lookout) = Some(look_out(handle.clone()));

    let waiting = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SHOW_ANYWAY).await;
        reveal(&waiting);
        #[cfg(windows)]
        uncover(&waiting);
    });
    Ok(())
}

/// Shows a new window once, when its page is ready.
fn reveal(window: &WebviewWindow) {
    let is_away = app::with(window.app_handle(), |app| app.window.is_away.load(SeqCst));
    if is_away || window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false) {
        return;
    }
    #[cfg(windows)]
    if let Ok(real) = window.hwnd() {
        cover::without_fading(real.0, true);
        app::with(window.app_handle(), |app| app.window.cover.lie_on(real.0));
    }
    bring_forward(window);
    #[cfg(windows)]
    app::with(window.app_handle(), |app| app.window.placeholder.remove());
}

/// The page has drawn itself.
#[cfg(windows)]
fn uncover(window: &WebviewWindow) {
    app::with(window.app_handle(), |app| app.window.cover.remove());
    if let Ok(real) = window.hwnd() {
        cover::without_fading(real.0, false);
    }
}

fn restore(app: &App, window: &WebviewWindow, placement: Placement) {
    let on_a_screen = window.available_monitors().is_ok_and(|monitors| {
        monitors.iter().any(|monitor| {
            let (at, size) = (monitor.position(), monitor.size());
            // The middle of the title bar, so that it can be dragged back.
            let x = placement.x + placement.width as i32 / 2;
            let y = placement.y + 10;
            (at.x..at.x + size.width as i32).contains(&x)
                && (at.y..at.y + size.height as i32).contains(&y)
        })
    });
    if placement.width == 0 || !on_a_screen {
        return;
    }
    *lock(&app.window.placement) = placement;
    let _ = window.set_position(PhysicalPosition::new(placement.x, placement.y));
    let _ = window.set_size(PhysicalSize::new(placement.width, placement.height));
    if placement.maximized {
        let _ = window.maximize();
    }
}

/// Notes where the window is. While it is maximised or minimised, the place it would go back to is
/// still the one from before.
fn note_placement(window: &WebviewWindow) {
    let is = |state: tauri::Result<bool>| state.unwrap_or(false);
    if is(window.is_minimized()) || !is(window.is_visible()) {
        return;
    }
    let maximized = is(window.is_maximized());
    let bounds = (window.outer_position(), window.inner_size());
    app::with(window.app_handle(), |app| {
        let mut placement = lock(&app.window.placement);
        placement.maximized = maximized;
        if let (false, (Ok(at), Ok(size))) = (maximized, bounds) {
            (placement.x, placement.y) = (at.x, at.y);
            (placement.width, placement.height) = (size.width, size.height);
        }
    });
}

/// Saves where the window was last seen.
pub fn remember(app: &App) {
    let path = app.paths.window();
    let placement = *lock(&app.window.placement);
    if placement != Placement::default() && placement != store::load(&path) {
        // Losing this only means that the window opens somewhere else.
        let _ = store::save(&path, &placement);
    }
}

fn minimised_or_not(window: &WebviewWindow) {
    let handle = window.app_handle();
    let minimised = window.is_minimized().unwrap_or(false);
    app::with(handle, |app| {
        let mut nap = lock(&app.window.nap);
        if minimised == nap.is_some() {
            return;
        }
        #[cfg(windows)]
        webview::save_memory(window, minimised);
        if let Some(nap) = nap.take() {
            nap.abort();
        }
        if minimised {
            let handle = handle.clone();
            *nap = Some(tauri::async_runtime::spawn(async move {
                tokio::time::sleep(NAP_AFTER).await;
                let inner = handle.clone();
                let _ = handle.run_on_main_thread(move || fall_asleep(&inner));
            }));
        }
    });
}

/// Destroys a window that is still minimised. On Windows its taskbar button is taken over by an
/// empty window; elsewhere the app is reopened from the tray, the Dock or by starting it again.
fn fall_asleep(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(MAIN) else {
        return;
    };
    let allowed = app::with(handle, |app| {
        // Going back a step in the editor would be over.
        !app.editor.is_open()
    });
    if !allowed || !window.is_minimized().unwrap_or(false) {
        return;
    }
    #[cfg(windows)]
    app::with(handle, |app| app.window.placeholder.create(handle));
    let _ = window.destroy();
}

/// Tells the window, while it is open, how the recording goes.
fn look_out(handle: AppHandle) -> JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(LOOK_EVERY).await;
            app::with(&handle, |app| {
                if let Some(stats) = app.capture_stats() {
                    app.tell_window("stats", || stats);
                }
            });
            #[cfg(windows)]
            idle::look(&handle);
        }
    })
}

impl App {
    pub fn show_window(&self) {
        show(&self.handle);
    }

    /// The page can be seen and used.
    pub fn page_is_drawn(&self) {
        timing::mark("page drawn");
        #[cfg(windows)]
        if let Some(window) = self.handle.get_webview_window(MAIN) {
            uncover(&window);
        }
    }

    /// Gives back the memory of a window that was closed and still waits.
    pub fn let_window_go(&self) {
        if !self.window.is_away.load(SeqCst) {
            return;
        }
        if let Some(window) = self.handle.get_webview_window(MAIN) {
            let _ = window.destroy();
        }
    }

    /// Undoes what a page asked for, for when it is gone or loaded again.
    fn forget_page(&self) {
        self.suspend_hotkeys(false);
        self.watch_levels(false);
        self.stop_playing();
        self.page_is_gone();
    }

    /// Ends what only makes sense with a window.
    fn window_closed(&self) {
        remember(self);
        self.window.is_away.store(false, SeqCst);
        #[cfg(windows)]
        self.window.cover.remove();
        for task in [&self.window.nap, &self.window.lookout] {
            if let Some(task) = lock(task).take() {
                task.abort();
            }
        }
        self.forget_page();
        #[cfg(windows)]
        {
            *lock(&self.window.idle) = idle::Idle::default();
        }
        let handle = self.handle.clone();
        // Closing files and devices takes a moment, and this is the main thread.
        aside("closing", move || {
            app::with(&handle, |app| {
                app.rest_editor();
                app.forget_looked_at();
            });
            std::thread::sleep(SETTLED_AFTER);
            // Somebody may have opened it again.
            if !is_open(&handle) {
                app::with(&handle, |app| {
                    app.library.rest();
                    app.rest_sources();
                });
                #[cfg(windows)]
                webview::trim_memory();
            }
        });
    }
}
