use crate::{
    app::{self, App},
    notice::length,
    util::{aside, lock},
    window,
};
use serde_json::Value;
use snapclutch_core::Action;
use std::sync::{Mutex, OnceLock};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Wry,
};

/// Language code and JSON text of every file in `app/tray`.
static LANGUAGES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/tray_languages.rs"));
const NAME: &str = "Snapclutch";

/// Colors of the dot on the icon.
const RECORDING: [u8; 3] = [0xE5, 0x3E, 0x3E];
const PAUSED: [u8; 3] = [0xF2, 0xF2, 0xF2];

#[derive(Default)]
pub struct Tray {
    items: OnceLock<Items>,
    /// The dot that is on the icon right now.
    dot: Mutex<Option<[u8; 3]>>,
}

/// Puts a dot into the lower right corner of an icon.
fn with_dot(icon: &Image, color: [u8; 3]) -> Image<'static> {
    let (width, height) = (icon.width(), icon.height());
    let mut pixels = icon.rgba().to_vec();
    let radius = width as f32 * 0.26;
    let middle = width as f32 - radius;
    for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (at as u32 % width, at as u32 / width);
        let away = (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - (height as f32 - radius));
        // A clear ring keeps it apart from the icon.
        let ring = (radius + width as f32 * 0.07 - away + 0.5).clamp(0.0, 1.0);
        let dot = (radius - away + 0.5).clamp(0.0, 1.0);
        let alpha = f32::from(pixel[3]) * (1.0 - ring);
        let whole = (alpha + 255.0 * dot).min(255.0);
        for (part, color) in pixel.iter_mut().zip(color) {
            let mixed = f32::from(*part) * alpha + f32::from(color) * 255.0 * dot;
            *part = (mixed / whole.max(1.0)).min(255.0) as u8;
        }
        pixel[3] = whole as u8;
    }
    Image::new_owned(pixels, width, height)
}

impl Tray {
    fn show_state(&self, handle: &AppHandle, icon: &TrayIcon<Wry>, dot: Option<[u8; 3]>) {
        let mut shown = lock(&self.dot);
        if *shown == dot {
            return;
        }
        let Some(plain) = handle.default_window_icon() else {
            return;
        };
        let image = dot.map_or_else(|| plain.clone().to_owned(), |dot| with_dot(plain, dot));
        if icon.set_icon(Some(image)).is_ok() {
            *shown = dot;
        }
    }
}

struct Items {
    icon: TrayIcon<Wry>,
    open: MenuItem<Wry>,
    clip: MenuItem<Wry>,
    record: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    snip: MenuItem<Wry>,
    snip_video: MenuItem<Wry>,
    replay: CheckMenuItem<Wry>,
    folder: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// Words in one language, with English for whatever is missing.
struct Words {
    language: Value,
    english: Value,
}

impl Words {
    fn new(language: Option<&str>) -> Self {
        let language = language
            .map(str::to_owned)
            .or_else(sys_locale::get_locale)
            .unwrap_or_default();
        Self {
            language: find(&language).unwrap_or_default(),
            english: find("en").unwrap_or_default(),
        }
    }

    fn get(&self, name: &str) -> &str {
        self.language[name]
            .as_str()
            .or(self.english[name].as_str())
            .unwrap_or_default()
    }
}

/// Whether the window in this language, or else in that of the system, has everything on the other side.
#[cfg(windows)]
pub fn reads_from_the_right(language: Option<&str>) -> bool {
    let language = language
        .map(str::to_owned)
        .or_else(sys_locale::get_locale)
        .unwrap_or_default();
    let general = language.split(['-', '_']).next().unwrap_or_default();
    // Those of `i18n.svelte.ts` that there are.
    ["ar", "fa"]
        .iter()
        .any(|code| code.eq_ignore_ascii_case(general))
}

/// `pt-BR` finds `pt-BR.json`, or else `pt.json`.
fn find(language: &str) -> Option<Value> {
    let language = language.replace('_', "-");
    let general = language.split('-').next().unwrap_or_default();
    let exact = |wanted: &str| {
        LANGUAGES
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(wanted))
    };
    // Chinese is written in two ways, which regions stand for.
    let is_traditional = ["hant", "-tw", "-hk", "-mo"]
        .iter()
        .any(|mark| language.to_lowercase().contains(mark));
    let chinese = if is_traditional { "zh-Hant" } else { "zh-Hans" };
    let general = if general.eq_ignore_ascii_case("zh") {
        chinese
    } else {
        general
    };
    let (_, text) = exact(&language).or_else(|| exact(general))?;
    serde_json::from_str(text).ok()
}

/// A text for before there is a window, in the system's language.
pub fn system_word(name: &str) -> String {
    Words::new(None).get(name).to_owned()
}

impl App {
    /// A text in the user's language, for everything that is not in the window.
    pub fn word(&self, name: &str) -> String {
        Words::new(self.settings().language.as_deref())
            .get(name)
            .to_owned()
    }

    pub fn create_tray(&self) -> tauri::Result<()> {
        let handle = &self.handle;
        let words = Words::new(self.settings().language.as_deref());
        let item = |id: &str, word: &str| {
            MenuItem::with_id(handle, id, words.get(word), true, None::<&str>)
        };
        let open = item("open", "open")?;
        let clip = item("clip", "saveClip")?;
        let record = item("record", "startRecording")?;
        let pause = item("pause", "pauseRecording")?;
        let snip = item("snip", "snip")?;
        let snip_video = item("snipVideo", "snipVideo")?;
        // Other systems have no overlay to choose a part in.
        snip_video.set_enabled(cfg!(windows))?;
        let replay = CheckMenuItem::with_id(
            handle,
            "replay",
            words.get("replay"),
            true,
            false,
            None::<&str>,
        )?;
        let folder = item("folder", "openFolder")?;
        let quit = item("quit", "quit")?;
        let line = || PredefinedMenuItem::separator(handle);
        let menu = Menu::with_items(
            handle,
            &[
                &open,
                &line()?,
                &clip,
                &record,
                &pause,
                &replay,
                &line()?,
                &snip,
                &snip_video,
                &folder,
                &line()?,
                &quit,
            ],
        )?;
        let mut icon = TrayIconBuilder::with_id("main")
            .tooltip(NAME)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|handle, event| {
                app::with(handle, |app| app.use_tray(event.id().as_ref()))
            })
            .on_tray_icon_event(|icon, event| match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => window::show(icon.app_handle()),
                // The time is only read when somebody looks, so nothing has to count along.
                TrayIconEvent::Enter { .. } => {
                    app::with(icon.app_handle(), |app| {
                        if app.is_full_recording() {
                            app.refresh_tray();
                        }
                    });
                }
                _ => {}
            });
        if let Some(image) = handle.default_window_icon() {
            icon = icon.icon(image.clone());
        }
        let icon = icon.build(handle)?;
        let _ = self.tray.items.set(Items {
            icon,
            open,
            clip,
            record,
            pause,
            snip,
            snip_video,
            replay,
            folder,
            quit,
        });
        self.refresh_tray();
        Ok(())
    }

    fn use_tray(&self, item: &str) {
        let action = match item {
            "open" => return self.show_window(),
            "folder" => return self.open_clips_folder(),
            "quit" => return self.leave(),
            "clip" => Action::Clip,
            "record" => Action::ToggleRecording,
            "pause" => Action::PauseRecording,
            "snip" => Action::Snip,
            "snipVideo" => Action::SnipVideo,
            "replay" => {
                // The system has already flipped the check mark, whatever comes of it.
                self.refresh_tray();
                Action::ToggleReplay
            }
            _ => return,
        };
        // The menu lives on the main thread, and saving takes a moment.
        let handle = self.handle.clone();
        aside("tray", move || {
            app::with(&handle, |app| app.act(action, None))
        });
    }

    fn open_clips_folder(&self) {
        let folder = self.clips_folder();
        let opened = std::fs::create_dir_all(&folder)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
            });
        if let Err(error) = opened {
            eprintln!("could not open the folder: {error}");
        }
    }

    /// Menus belong to the main thread, so this happens a moment later.
    pub fn refresh_tray(&self) {
        let update = |handle: &AppHandle| {
            app::with(handle, |app| {
                let Some(items) = app.tray.items.get() else {
                    return;
                };
                let words = Words::new(app.settings().language.as_deref());
                let is_recording = app.is_full_recording();
                let full = app.full_recording();
                let is_paused = full.is_some_and(|(_, paused)| paused);
                // These fail only if the menu is gone, and then nobody sees it.
                let _ = items.open.set_text(words.get("open"));
                let _ = items.clip.set_text(words.get("saveClip"));
                let _ = items.clip.set_enabled(app.recorder.has_replay());
                let _ = items.record.set_text(words.get(if is_recording {
                    "stopRecording"
                } else {
                    "startRecording"
                }));
                let _ = items.pause.set_text(words.get(if is_paused {
                    "resumeRecording"
                } else {
                    "pauseRecording"
                }));
                let _ = items.pause.set_enabled(is_recording);
                let _ = items.snip.set_text(words.get("snip"));
                let _ = items.snip_video.set_text(words.get("snipVideo"));
                let _ = items.snip_video.set_enabled(cfg!(windows) && !is_recording);
                let _ = items.replay.set_text(words.get("replay"));
                let _ = items.replay.set_checked(app.is_replay_on());
                let _ = items.folder.set_text(words.get("openFolder"));
                let _ = items.quit.set_text(words.get("quit"));
                let what = app.recorded_name();
                let mut tip = what.map_or(NAME.to_owned(), |what| format!("{NAME} · {what}"));
                if let Some((seconds, _)) = full {
                    let state = words.get(if is_paused { "paused" } else { "recording" });
                    tip = format!("{tip}\n{state} · {}", length(seconds));
                }
                let _ = items.icon.set_tooltip(Some(tip));
                let state = is_recording.then_some(if is_paused { PAUSED } else { RECORDING });
                app.tray.show_state(handle, &items.icon, state);
            })
        };
        let handle = self.handle.clone();
        let _ = self.handle.run_on_main_thread(move || update(&handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn some_languages_are_read_from_the_right() {
        for language in ["ar", "ar-EG", "fa_IR"] {
            assert!(reads_from_the_right(Some(language)), "{language}");
        }
        assert!(!reads_from_the_right(Some("en-US")) && !reads_from_the_right(Some("fr")));
    }

    #[test]
    fn every_language_has_all_words() {
        let english = find("en").unwrap();
        let known = english.as_object().unwrap();
        for (code, text) in LANGUAGES {
            let words: Value = serde_json::from_str(text).unwrap();
            let words = words.as_object().unwrap();
            assert!(words.keys().eq(known.keys()), "{code}");
            assert!(words
                .values()
                .all(|word| word.as_str().is_some_and(|word| !word.is_empty())));
        }
    }

    #[test]
    fn a_dot_goes_into_the_corner_of_the_icon() {
        let icon = Image::new_owned([10, 20, 30, 255].repeat(32 * 32), 32, 32);
        let marked = with_dot(&icon, RECORDING);
        let at = |x: usize, y: usize| &marked.rgba()[(y * 32 + x) * 4..][..4];
        assert_eq!(at(2, 2), [10, 20, 30, 255]);
        assert_eq!(at(24, 24), [RECORDING[0], RECORDING[1], RECORDING[2], 255]);
        // The ring around it.
        assert_eq!(at(14, 24)[3], 0);
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        assert_eq!(Words::new(Some("xx-YY")).get("quit"), "Quit");
        assert_eq!(Words::new(Some("en_GB")).get("saveClip"), "Save clip");
        assert_eq!(Words::new(Some("en")).get("nothing"), "");
        assert_ne!(find("zh-TW"), find("zh-CN"));
        assert_eq!(find("zh-TW"), find("zh-Hant"));
    }
}
