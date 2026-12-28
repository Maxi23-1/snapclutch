//! macOS has a good tool of its own, `screencapture`, which every Mac has. It looks as people know it, and freezes
//! nothing.

pub use crate::unix::{cancel, copy, is_special_screen, panel, paste, preview, refresh_panel};
use crate::{
    unix::{no_video, outcome, read},
    Look, Mode, Outcome, Shot, Snip,
};
use std::{fs, io, path::PathBuf, process::Command, time::Duration};

/// Gone with its picture as soon as that is read.
struct File(PathBuf);

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn capture(options: &[&str]) -> io::Result<File> {
    let name = format!("snapclutch-{}.png", std::process::id());
    let file = File(std::env::temp_dir().join(name));
    // `-x` is without its sound, because the app has its own.
    let status = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-t", "png"])
        .args(options)
        .arg(&file.0)
        .status()?;
    if !status.success() && !file.0.exists() && !options.contains(&"-i") {
        return Err(io::Error::other(
            "the system did not allow a picture of the screen",
        ));
    }
    Ok(file)
}

pub fn snip(_: &Look, mode: Mode, _: &dyn Fn(Duration)) -> io::Result<Outcome> {
    if mode == Mode::Video {
        return no_video();
    }
    let file = capture(&["-i"])?;
    outcome(Some(file.0.as_path()).filter(|file| file.exists()))
}

pub fn shoot(_: Shot) -> io::Result<Snip> {
    // The recorder takes those of windows. Here only the main screen is left.
    read(&capture(&["-m"])?.0)
}
