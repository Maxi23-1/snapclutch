use crate::{
    cli::{Request, AUTOSTART},
    commands,
    detectors::Detectors,
    downloads::Downloads,
    editor::Editor,
    exports::Planning,
    forecast::Forecasts,
    games::Games,
    hardware::Machine,
    hotkeys::Hotkeys,
    images::Images,
    jobs::Jobs,
    leave::Leaving,
    levels::Levels,
    library::Library,
    paths::{instance_name, is_portable, Paths},
    record::Control,
    settings, snap,
    store::{self, Document, Saver},
    timing,
    tools::Tools,
    tray::Tray,
    trouble,
    updates::{self, Updates},
    util::lock,
    voice::Voice,
    window::{self, WindowState},
};
use snapclutch_core::Settings;
use snapclutch_sources::Sources;
use std::{sync::Mutex, time::Duration};
use tauri::{plugin::TauriPlugin, AppHandle, Manager, RunEvent, Wry};

/// How long the end waits for cancelled work to clean up behind itself.
const PATIENCE: Duration = Duration::from_secs(3);

/// Everything that outlives the window.
///
/// Locks are held briefly, and never while another part of the app is called.
pub struct App {
    pub handle: AppHandle,
    pub paths: Paths,
    pub saver: Saver,
    pub settings: Mutex<Settings>,
    pub machine: Machine,
    pub games: Games,
    pub recorder: Control,
    pub library: Library,
    pub jobs: Jobs,
    pub leaving: Leaving,
    pub planning: Planning,
    pub forecasts: Forecasts,
    pub editor: Editor,
    pub downloads: Downloads,
    pub images: Images,
    pub hotkeys: Hotkeys,
    pub voice: Voice,
    pub detectors: Detectors,
    pub levels: Levels,
    pub tools: Tools,
    pub tray: Tray,
    pub window: WindowState,
    pub updates: Updates,
    sources: Mutex<Option<Sources>>,
}

/// Runs `action` with the app's state.
pub fn with<T>(handle: &AppHandle, action: impl FnOnce(&App) -> T) -> T {
    action(&handle.state::<App>())
}

impl App {
    fn new(handle: AppHandle) -> crate::error::Result<Self> {
        let paths = Paths::new(&handle)?;
        let writes = handle.clone();
        Ok(Self {
            saver: Saver::new(move |document| with(&writes, |app| app.write(document))),
            settings: Mutex::new(settings::load(&paths.settings())),
            machine: Machine::default(),
            games: Games::new(store::load(&paths.games())),
            recorder: Control::default(),
            library: Library::new(paths.library()),
            jobs: Jobs::default(),
            leaving: Leaving::default(),
            planning: Planning::default(),
            forecasts: Forecasts::default(),
            editor: Editor::default(),
            downloads: Downloads::default(),
            images: Images::default(),
            hotkeys: Hotkeys::default(),
            voice: Voice::default(),
            detectors: Detectors::default(),
            levels: Levels::default(),
            tools: Tools::default(),
            tray: Tray::default(),
            window: WindowState::default(),
            updates: Updates::default(),
            sources: Mutex::default(),
            handle,
            paths,
        })
    }

    /// Whether it is saved now.
    fn write(&self, document: Document) -> bool {
        let result = match document {
            Document::Settings => store::save(&self.paths.settings(), &self.settings()),
            Document::Games => {
                let games = lock(&self.games.file).clone();
                store::save(&self.paths.games(), &games)
            }
            Document::Project => {
                let saved = self.save_project();
                self.tell_about_saving(&saved);
                saved
            }
        };
        if let Err(error) = result {
            eprintln!("could not save {document:?}: {error}");
            return false;
        }
        true
    }

    /// Set up on first use: its secure connections take memory that most sessions do not need.
    pub fn sources(&self) -> Sources {
        let mut sources = lock(&self.sources);
        let sources = sources.get_or_insert_with(|| Sources::new(self.paths.root.clone()));
        sources.clone()
    }

    /// Gives that memory back, unless somebody needs it right now.
    pub fn rest_sources(&self) {
        if !window::is_open(&self.handle) {
            lock(&self.sources).take();
        }
    }

    /// Starts everything that works without a window, which does not wait for it.
    fn begin(&self, request: &Request) {
        // First, because a player may press one right away.
        self.refresh_hotkeys();
        timing::mark("hotkeys");
        self.saver.mark(Document::Settings);
        self.look_at_hardware();
        timing::mark("hardware");
        // Takes seconds, once for each graphics driver.
        self.test_encoders_once();
        self.start_recorder();
        self.watch_games();
        timing::mark("games");
        self.perform(request);
        self.apply_autostart();
        self.clear_leftovers();
        self.keep_storage_limit_aside();
        self.fetch_missing_tools();
        if let Err(error) = self.rescue_recording() {
            eprintln!("a recording waits to be rescued: {error:?}");
        }
        self.rest_sources();
        updates::watch(self.handle.clone());
        #[cfg(windows)]
        if !window::is_open(&self.handle) {
            window::trim_memory();
        }
        timing::mark("everything else");
    }

    /// Leaves nothing behind: no unfinished recording, no unsaved change, no temporary file.
    pub fn shut_down(&self) {
        self.stop_watching_games();
        self.stop_detectors();
        self.stop_listening();
        snapclutch_snip::cancel();
        self.watch_levels(false);
        self.stop_recorder();
        self.jobs.cancel_all();
        self.jobs.settle(PATIENCE);
        self.stop_forecasting();
        self.rest_editor();
        window::remember(self);
        self.saver.finish();
        self.paths.empty_temporary();
    }
}

fn autostart() -> TauriPlugin<Wry> {
    let mut builder = tauri_plugin_autostart::Builder::new().arg(AUTOSTART);
    if is_portable() {
        // An installed Snapclutch keeps its own entry.
        builder = builder.app_name("Snapclutch portable");
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder.macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent);
    }
    builder.build()
}

pub fn run(request: Request) {
    // Two threads are plenty for a few requests at a time.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the system can start threads");
    tauri::async_runtime::set(runtime.handle().clone());

    let mut context = tauri::generate_context!();
    let config = context.config_mut();
    config.identifier = instance_name(&config.identifier);

    let mut builder = tauri::Builder::default()
        // Must be the first plugin, so that a second launch ends before anything else happens.
        .plugin(tauri_plugin_single_instance::init(
            |handle, arguments, _| {
                let request = Request::parse(arguments.get(1..).unwrap_or_default());
                if handle.try_state::<App>().is_none() {
                    return;
                }
                if request.wants_window() {
                    window::show(handle);
                }
                let handle = handle.clone();
                crate::util::aside("request", move || {
                    with(&handle, |app| app.perform(&request))
                });
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(autostart())
        .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(not(windows))]
    {
        builder = builder.plugin(crate::hotkeys::plugin());
    }
    builder = commands::register(snap::register(builder));

    let app = builder
        .setup(move |tauri| {
            timing::mark("tauri");
            if request.quit {
                // Nothing was running that could be ended.
                std::process::exit(0);
            }
            let app = App::new(tauri.handle().clone()).unwrap_or_else(|error| {
                trouble::explain(&error);
                std::process::exit(1);
            });
            #[cfg(windows)]
            if !trouble::has_browser_engine() {
                std::process::exit(1);
            }
            timing::mark("settings");
            snapclutch_media::remember_encoders_in(&app.paths.root);
            tauri.manage(app);
            with(tauri.handle(), |app| {
                let stay_hidden = request.autostart && app.settings().start_hidden;
                if request.wants_window() && !stay_hidden {
                    app.show_window();
                }
                if let Err(error) = app.create_tray() {
                    // Some Linux desktops have no tray. The window and a second launch still work.
                    eprintln!("no tray: {error}");
                }
            });
            timing::mark("tray");
            let handle = tauri.handle().clone();
            crate::util::aside("start", move || with(&handle, |app| app.begin(&request)));
            Ok(())
        })
        .build(context)
        .expect("the app can start");

    app.run(|handle, event| match event {
        // Only the window closed: the app goes on in the tray.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => with(handle, App::shut_down),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => window::show(handle),
        _ => {}
    });
}
