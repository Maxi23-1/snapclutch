//! Freezes the screen in an instant, lets the user take a part of it, and shows what was taken in a corner.
//!
//! Everything is native and exists only while it is on the screen, so that opening it costs milliseconds and having it
//! costs nothing. The app decides what happens with a picture. This crate only gets it.

mod area;
mod picture;

#[cfg(any(windows, test))]
mod drag;
#[cfg(any(windows, test))]
mod paint;
#[cfg(any(windows, test))]
mod tone;

#[cfg(not(windows))]
mod unix;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;

pub use area::{Point, Rect};
pub use picture::Picture;
use std::{io, path::PathBuf, time::Duration};

/// How everything looks, and the words on it.
#[derive(Clone, Debug)]
pub struct Look {
    /// Red, green, blue.
    pub accent: [u8; 3],
    /// Shows what is below the pointer, enlarged and with its color.
    pub magnifier: bool,
    /// No recording and no shared screen shows our windows.
    pub hidden: bool,
    pub words: Words,
}

#[derive(Clone, Debug, Default)]
pub struct Words {
    /// What to do, shown until the user does it.
    pub hint: String,
    pub color_copied: String,
    pub photo: String,
    pub video: String,
    pub open: String,
    pub pause: String,
    pub resume: String,
    pub stop: String,
    pub microphone: String,
    pub sound: String,
    pub cancel: String,
    pub edit: String,
    pub save_as: String,
    pub delete: String,
    pub close: String,
}

#[cfg(all(test, windows))]
impl Look {
    fn example() -> Self {
        Self {
            accent: [0xE8, 0xA4, 0x01],
            magnifier: true,
            hidden: false,
            words: Words {
                hint: "Drag an area · Click a window · Enter: whole screen · Esc: leave".into(),
                color_copied: "Color copied".into(),
                photo: "Photo".into(),
                video: "Video".into(),
                open: "Open".into(),
                pause: "Pause".into(),
                resume: "Continue".into(),
                stop: "Stop".into(),
                microphone: "Microphone".into(),
                sound: "Computer sound".into(),
                cancel: "Cancel".into(),
                edit: "Edit".into(),
                save_as: "Save as".into(),
                delete: "Delete".into(),
                close: "Close".into(),
            },
        }
    }
}

/// A part of the screen that the user chose.
#[derive(Clone, Debug)]
pub struct Snip {
    pub picture: Picture,
    /// Where it was.
    pub area: Rect,
}

/// What the tool is used for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Photo,
    Video,
}

/// A part of one monitor that is to be recorded.
#[derive(Clone, Debug)]
pub struct Part {
    /// What it looked like when it was chosen.
    pub picture: Picture,
    pub area: Rect,
    /// The same id that the recorder has for it.
    pub monitor: String,
    pub monitor_area: Rect,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Taken(Snip),
    Video(Part),
    /// The user left without a picture.
    Left,
    /// It is already open.
    Busy,
    /// A game has the screen for itself. Nothing can be shown over it without throwing it out, so nothing was tried.
    Exclusive,
}

/// Freezes all screens and lets the user choose. Blocks until that is done. `opened` hears how long it took until the
/// frozen screen was there.
pub fn snip(look: &Look, mode: Mode, opened: &dyn Fn(Duration)) -> io::Result<Outcome> {
    system::snip(look, mode, opened)
}

/// Closes the tool, for when the app ends.
pub fn cancel() {
    system::cancel();
}

/// What a picture of the screen should show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// The screen with the window in front.
    Screen,
    /// The inside of a window, by its handle.
    Window(u64),
}

/// A picture right away, without asking anything.
pub fn shoot(shot: Shot) -> io::Result<Snip> {
    system::shoot(shot)
}

/// A game has the screen for itself, or the screen shows HDR. A recorder that already looks at the screen can take a
/// better picture then.
pub fn is_special_screen() -> bool {
    system::is_special_screen()
}

/// Something else is in front of a window, so that a picture of the screen does not show it. A recorder of the window
/// still sees it.
#[cfg(windows)]
pub fn is_covered(window: u64) -> bool {
    system::is_covered(window)
}

/// Puts a picture on the clipboard, in the forms that programs understand: PNG and a bitmap. `png` is the same picture.
pub fn copy(picture: &Picture, png: &[u8]) -> io::Result<()> {
    system::copy(picture, png)
}

/// The picture on the clipboard, or the picture file that was copied.
pub fn paste() -> io::Result<Option<Pasted>> {
    system::paste()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pasted {
    Png(Vec<u8>),
    File(PathBuf),
}

/// How a recording goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    /// Seconds that are in the file.
    pub time: f64,
    pub paused: bool,
    pub microphone: bool,
    pub sound: bool,
}

/// What the user does with a recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// The count down is over. This is where the region is now.
    Start(Rect),
    Pause,
    Stop,
    Microphone,
    Sound,
    /// Stop, and keep nothing.
    Cancel,
}

/// Shows a frame around what is recorded and a bar to control it. Blocks until `status` has none any more. Neither takes
/// the focus or is in the recording. `press` is called on the same thread, so it must not wait for anything.
pub fn panel(
    look: &Look,
    part: &Part,
    countdown: Duration,
    status: &dyn Fn() -> Option<Status>,
    press: &dyn Fn(Press),
) -> io::Result<()> {
    system::panel(look, part, countdown, status, press)
}

/// Has the bar ask for the status right away, for when it changed.
pub fn refresh_panel() {
    system::refresh_panel();
}

/// The id by which the recorder knows a monitor that Windows calls something like `\\.\DISPLAY1`.
#[cfg(windows)]
pub fn monitor_id(name: &str) -> String {
    system::monitor_id(name)
}

/// What to show in the corner.
#[derive(Clone, Debug)]
pub struct Card {
    /// How long it is, if it is a video. `picture` is only what it looks like then.
    pub length: Option<String>,
    pub picture: Picture,
    /// What is handed to a program that the picture is dragged into.
    pub file: PathBuf,
    /// The screen it belongs on is the one with this.
    pub near: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// Only for videos.
    Open,
    Edit,
    SaveAs(PathBuf),
    Delete,
}

/// Shows a small preview in the corner that never takes the focus. Blocks until it is gone, and says what the user
/// chose, if anything. Another preview or the snipping tool ends it.
pub fn preview(look: &Look, card: &Card) -> io::Result<Option<Choice>> {
    system::preview(look, card)
}
