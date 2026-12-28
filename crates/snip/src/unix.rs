//! The clipboard on macOS and Linux, and what neither of them has.

use crate::{Card, Choice, Look, Outcome, Part, Pasted, Picture, Press, Rect, Snip, Status};
use arboard::{Clipboard, Error, ImageData};
use std::{fs, io, path::Path, time::Duration};

fn failed(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

/// Red comes first on one side and blue on the other.
fn swapped(pixels: &[u8]) -> Vec<u8> {
    let pixels = pixels.as_chunks::<4>().0;
    pixels
        .iter()
        .flat_map(|[a, b, c, d]| [*c, *b, *a, *d])
        .collect()
}

pub fn copy(picture: &Picture, _png: &[u8]) -> io::Result<()> {
    let mut bytes = swapped(&picture.pixels);
    if !picture.has_alpha {
        bytes
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|pixel| pixel[3] = 255);
    }
    let image = ImageData {
        width: picture.width as usize,
        height: picture.height as usize,
        bytes: bytes.into(),
    };
    let mut clipboard = Clipboard::new().map_err(failed)?;
    let copied = clipboard.set_image(image).map_err(failed);
    // On Linux the program that copied has to stay around to hand it over.
    #[cfg(target_os = "linux")]
    std::mem::forget(clipboard);
    copied
}

pub fn paste() -> io::Result<Option<Pasted>> {
    let mut clipboard = Clipboard::new().map_err(failed)?;
    match clipboard.get_image() {
        Ok(image) => {
            let picture = Picture {
                width: image.width as u32,
                height: image.height as u32,
                pixels: swapped(&image.bytes),
                has_alpha: true,
            };
            return Ok(Some(Pasted::Png(picture.png()?)));
        }
        Err(Error::ContentNotAvailable | Error::ConversionFailure) => {}
        Err(error) => return Err(failed(error)),
    }
    let mut files = clipboard.get().file_list().unwrap_or_default();
    Ok((files.len() == 1).then(|| Pasted::File(files.remove(0))))
}

/// Reads a picture that the system has written. Where it was on the screen is not known.
pub fn read(file: &Path) -> io::Result<Snip> {
    let picture = Picture::from_png(&fs::read(file)?)?;
    let area = Rect::new(0, 0, picture.width as i32, picture.height as i32);
    Ok(Snip { picture, area })
}

/// Without a file the user has left.
pub fn outcome(file: Option<&Path>) -> io::Result<Outcome> {
    file.map_or(Ok(Outcome::Left), |file| read(file).map(Outcome::Taken))
}

/// The tools of the system close by themselves.
pub fn cancel() {}

pub fn is_special_screen() -> bool {
    false
}

/// Only our own tool can choose a part to record, and there is none here yet.
pub fn no_video() -> io::Result<Outcome> {
    let what = "recording a part of the screen";
    Err(io::Error::new(io::ErrorKind::Unsupported, what))
}

pub fn panel(
    _: &Look,
    _: &Part,
    _: Duration,
    _: &dyn Fn() -> Option<Status>,
    _: &dyn Fn(Press),
) -> io::Result<()> {
    no_video().map(drop)
}

pub fn refresh_panel() {}

/// There is no preview here. macOS shows its own for its own pictures only.
pub fn preview(_: &Look, _: &Card) -> io::Result<Option<Choice>> {
    Ok(None)
}
