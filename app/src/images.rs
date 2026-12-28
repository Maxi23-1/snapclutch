//! What the image editor asks for. The window draws and knows what its layers mean. Here are only files: the picture as
//! everybody sees it, its original, and the layers as text.

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    util::{aside, lock, new_id, Id},
};
use base64::{prelude::BASE64_STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use snapclutch_core::Clip;
use snapclutch_snip::{Pasted, Picture};
use std::{
    collections::VecDeque,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};

/// Largest file that is taken in, in bytes. The same as for pictures from the internet.
const LARGEST: u64 = 50 << 20;
/// Pictures that were fetched for the editor and can still be asked for.
const MOST_FETCHED: usize = 200;
/// How good a picture looks that is saved over a smaller kind of file.
const QUALITY: u8 = 92;
/// A page that has asked for everything is listening by then.
const LISTENING_AFTER: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Images {
    fetched: Mutex<VecDeque<(Id, PathBuf)>>,
    waiting: Mutex<Waiting>,
}

/// What the user wants to see while there is no window yet that could show it.
#[derive(Default)]
struct Waiting {
    page_is_ready: bool,
    /// An event for the page, and what it is about.
    wish: Option<(&'static str, Value)>,
}

/// Where a picture for the editor comes from.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum From {
    Clipboard,
    File { path: PathBuf },
    Url { url: String },
}

/// What a file is by its first bytes, as an extension. Only kinds that every web view can show.
fn kind_of(start: &[u8]) -> Option<&'static str> {
    let is_brand =
        |brand: &[u8]| start.get(4..8) == Some(b"ftyp") && start.get(8..12) == Some(brand);
    Some(match start {
        _ if start.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        _ if start.starts_with(b"GIF8") => "gif",
        _ if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") => "webp",
        _ if start.starts_with(b"BM") => "bmp",
        _ if is_brand(b"avif") || is_brand(b"avis") => "avif",
        _ => return None,
    })
}

fn kind_of_file(path: &Path) -> Result<&'static str> {
    let mut start = Vec::new();
    fs::File::open(path)?.take(16).read_to_end(&mut start)?;
    kind_of(&start).ok_or_else(|| AppError::unsupported("no picture"))
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

/// From the window. Checked, because it becomes a file of the user.
fn decode(png: &str) -> Result<(Vec<u8>, Picture)> {
    let png = BASE64_STANDARD.decode(png).map_err(AppError::unsupported)?;
    let picture = Picture::from_png(&png).map_err(AppError::unsupported)?;
    Ok((png, picture))
}

/// Never leaves half a file behind, and keeps the old one if something goes wrong.
fn replace(path: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let mut fresh = path.as_os_str().to_owned();
    fresh.push(".new");
    // The kind of a file is taken from its end.
    let fresh = PathBuf::from(fresh).with_extension(format!("new.{}", extension(path)));
    let written = write(&fresh).and_then(|()| Ok(fs::rename(&fresh, path)?));
    if written.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    written
}

/// Transparency becomes white, for files that have none.
fn flattened(picture: &Picture) -> Picture {
    let over = |[blue, green, red, alpha]: [u8; 4]| {
        let over = |part: u8| {
            ((u32::from(part) * u32::from(alpha) + 255 * (255 - u32::from(alpha))) / 255) as u8
        };
        [over(blue), over(green), over(red), 255]
    };
    let pixels = picture.pixels.as_chunks::<4>().0.iter();
    Picture {
        pixels: pixels.flat_map(|pixel| over(*pixel)).collect(),
        has_alpha: false,
        ..*picture
    }
}

/// How the encoders of FFmpeg call a quality from 0 to 100.
fn quality_options(kind: &str, quality: u8) -> Vec<String> {
    let quality = u32::from(quality.min(100));
    match kind {
        // From 31 to 1, where 1 is the best.
        "jpg" => vec![
            "-q:v".into(),
            (31 - quality * 30 / 100).to_string(),
            "-pix_fmt".into(),
            "yuvj444p".into(),
        ],
        _ if quality == 100 => vec!["-lossless".into(), "1".into()],
        _ => vec!["-quality".into(), quality.to_string()],
    }
}

impl App {
    fn document_file(&self, id: &str) -> PathBuf {
        self.paths.images().join(format!("{id}.json"))
    }

    /// The original, if the picture was ever changed.
    fn original(&self, id: &str) -> Option<PathBuf> {
        ["png", "jpg", "webp", "jpeg", "gif", "bmp"]
            .iter()
            .map(|kind| self.paths.images().join(format!("{id}.original.{kind}")))
            .find(|file| file.is_file())
    }

    /// What the layers of a picture lie on: the file as it was before the first change.
    pub fn original_file(&self, id: &str) -> Result<PathBuf> {
        let clip = self.clip(id)?;
        Ok(self.original(id).unwrap_or(clip.path))
    }

    pub fn image_document(&self, id: &str) -> Result<Option<String>> {
        // Also makes sure that this is an id and no path.
        self.clip(id)?;
        match fs::read_to_string(self.document_file(id)) {
            Ok(document) => Ok(Some(document)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// For when the clip is gone for good.
    pub fn forget_image(&self, id: &str) {
        let _ = fs::remove_file(self.document_file(id));
        if let Some(original) = self.original(id) {
            let _ = fs::remove_file(original);
        }
    }

    pub fn image_save(
        &self,
        id: Option<Id>,
        png: &str,
        document: &str,
        as_new: bool,
        title: Option<String>,
    ) -> Result<Clip> {
        let (png, picture) = decode(png)?;
        fs::create_dir_all(self.paths.images())?;
        let before = id.map(|id| self.clip(&id)).transpose()?;
        let title = title.map(|title| title.trim().chars().take(200).collect::<String>());
        let title = title.filter(|title| !title.is_empty());
        match before {
            Some(clip) if !as_new => self.save_over(clip, &png, &picture, document, title),
            before => self.save_as_new(before, &png, &picture, document, title),
        }
    }

    fn save_over(
        &self,
        clip: Clip,
        png: &[u8],
        picture: &Picture,
        document: &str,
        title: Option<String>,
    ) -> Result<Clip> {
        if kind_of_file(&clip.path).is_err() {
            return Err(AppError::unsupported("only pictures can be changed"));
        }
        if self.original(&clip.id).is_none() {
            let name = format!("{}.original.{}", clip.id, extension(&clip.path));
            replace(&self.paths.images().join(name), |fresh| {
                Ok(fs::copy(&clip.path, fresh).map(drop)?)
            })?;
        }
        replace(&clip.path, |fresh| {
            self.write_picture(picture, png, fresh, QUALITY)
        })?;
        replace(&self.document_file(&clip.id), |fresh| {
            Ok(fs::write(fresh, document)?)
        })?;
        let bytes = fs::metadata(&clip.path)?.len();
        self.renew_clip(&clip.id, |clip| {
            (clip.width, clip.height, clip.bytes) = (picture.width, picture.height, bytes);
            if let Some(title) = title {
                clip.title = title;
            }
        })
    }

    fn save_as_new(
        &self,
        source: Option<Clip>,
        png: &[u8],
        picture: &Picture,
        document: &str,
        title: Option<String>,
    ) -> Result<Clip> {
        let game = source.as_ref().and_then(|source| {
            let id = source.game.clone()?;
            let name = self.games.name_of(&id)?;
            Some((id, name))
        });
        let title = title.or_else(|| source.as_ref().map(|source| source.title.clone()));
        let path = self.new_clip_path(game.as_ref(), "png")?;
        let made = (|| {
            fs::write(&path, png)?;
            let mut clip = self.picture_clip(path.clone(), picture, game.as_ref())?;
            clip.title = title.unwrap_or(clip.title);
            fs::write(self.document_file(&clip.id), document)?;
            if let Some(source) = source {
                // Its layers lie on the same original.
                let original = self.original(&source.id).unwrap_or(source.path);
                let name = format!("{}.original.{}", clip.id, extension(&original));
                snapclutch_studio::link_or_copy(&original, &self.paths.images().join(name))?;
            }
            self.add_clip(clip.clone())?;
            Ok(clip)
        })();
        if made.is_err() {
            let _ = fs::remove_file(&path);
        }
        self.path_is_finished(&path);
        self.keep_storage_limit_aside();
        made
    }

    pub fn image_copy(&self, png: &str) -> Result<()> {
        let (png, picture) = decode(png)?;
        Ok(snapclutch_snip::copy(&picture, &png)?)
    }

    pub fn image_export(&self, png: &str, path: &Path, quality: f32) -> Result<()> {
        if !path.is_absolute() {
            return Err(AppError::unsupported("this path"));
        }
        let (png, picture) = decode(png)?;
        let quality = if quality.is_finite() {
            quality.clamp(0.0, 100.0) as u8
        } else {
            QUALITY
        };
        replace(path, |fresh| {
            self.write_picture(&picture, &png, fresh, quality)
        })
    }

    /// Writes a picture as what the end of `path` says. `png` is the same picture.
    pub fn write_picture(
        &self,
        picture: &Picture,
        png: &[u8],
        path: &Path,
        quality: u8,
    ) -> Result<()> {
        match extension(path).as_str() {
            "png" => Ok(fs::write(path, png)?),
            "jpg" | "jpeg" if picture.has_alpha => {
                self.convert(&flattened(picture).png()?, "jpg", path, quality)
            }
            "jpg" | "jpeg" => self.convert(png, "jpg", path, quality),
            "webp" => self.convert(png, "webp", path, quality),
            _ => Err(AppError::unsupported("this kind of picture")),
        }
    }

    /// A copy of a file of ours as another kind.
    pub fn convert_picture(&self, from: &Path, to: &Path, quality: u8) -> Result<()> {
        if extension(from) == extension(to) {
            return Ok(fs::copy(from, to).map(drop)?);
        }
        if kind_of_file(from)? != "png" {
            let ffmpeg = self.ffmpeg()?;
            let mut command = Command::new(ffmpeg.path);
            command.arg("-i").arg(from);
            return replace(to, |fresh| {
                finish(command, &extension(to), quality, None, fresh)
            });
        }
        let png = fs::read(from)?;
        let picture = Picture::from_png(&png)?;
        replace(to, |fresh| {
            self.write_picture(&picture, &png, fresh, quality)
        })
    }

    fn convert(&self, png: &[u8], kind: &str, to: &Path, quality: u8) -> Result<()> {
        let mut command = Command::new(self.ffmpeg()?.path);
        command.args(["-f", "png_pipe", "-i", "pipe:0"]);
        finish(command, kind, quality, Some(png), to)
    }

    /// An address for the picture, or `None` if the clipboard has none.
    pub fn image_fetch(&self, from: From) -> Result<Option<String>> {
        let path = match from {
            From::File { path } => path,
            From::Clipboard => match snapclutch_snip::paste()? {
                Some(Pasted::File(path)) if kind_of_file(&path).is_err() => return Ok(None),
                Some(Pasted::File(path)) => path,
                Some(Pasted::Png(png)) => self.put_aside(&png, "png")?,
                None => return Ok(None),
            },
            From::Url { url } => {
                let sources = self.sources();
                let picture = tauri::async_runtime::block_on(sources.fetch_image(&url))?;
                let kind =
                    kind_of(&picture.bytes).ok_or_else(|| AppError::unsupported("no picture"))?;
                self.put_aside(&picture.bytes, kind)?
            }
        };
        let about = fs::metadata(&path)?;
        if !about.is_file() || about.len() > LARGEST {
            return Err(AppError::unsupported(format!(
                "larger than {} MB",
                LARGEST >> 20
            )));
        }
        kind_of_file(&path)?;
        let id = new_id();
        let mut fetched = lock(&self.images.fetched);
        fetched.push_back((id.clone(), path));
        while fetched.len() > MOST_FETCHED {
            if let Some((_, old)) = fetched.pop_front() {
                // Those of the user are only looked at.
                if old.starts_with(self.paths.temporary()) {
                    let _ = fs::remove_file(old);
                }
            }
        }
        Ok(Some(format!("picture/{id}")))
    }

    fn put_aside(&self, bytes: &[u8], kind: &str) -> Result<PathBuf> {
        let folder = self.paths.temporary().join("pictures");
        fs::create_dir_all(&folder)?;
        let path = folder.join(format!("{}.{kind}", new_id()));
        fs::write(&path, bytes)?;
        Ok(path)
    }

    pub fn fetched_picture(&self, id: &str) -> Result<PathBuf> {
        let fetched = lock(&self.images.fetched);
        let known = fetched.iter().find(|(known, _)| known == id);
        known
            .map(|(_, path)| path.clone())
            .ok_or_else(AppError::not_found)
    }

    /// Opens the editor with this picture, and the window before if there is none.
    pub fn show_picture_editor(&self, id: &str) {
        self.show_in_window("editImage", json!({ "id": id }));
    }

    /// Opens a video, or the editor with it.
    pub fn show_clip(&self, id: &str, edit: bool) {
        self.show_in_window("openClip", json!({ "id": id, "edit": edit }));
    }

    fn show_in_window(&self, event: &'static str, about: Value) {
        lock(&self.images.waiting).wish = Some((event, about));
        self.show_window();
        self.tell_wish();
    }

    fn tell_wish(&self) {
        let wish = {
            let mut waiting = lock(&self.images.waiting);
            if waiting.page_is_ready {
                waiting.wish.take()
            } else {
                None
            }
        };
        if let Some((event, about)) = wish {
            self.tell_window(event, || about);
        }
    }

    /// A page has asked for what it starts with. It hears the news from now on.
    pub fn page_is_ready(&self) {
        let handle = self.handle.clone();
        aside("page", move || {
            std::thread::sleep(LISTENING_AFTER);
            crate::app::with(&handle, |app| {
                lock(&app.images.waiting).page_is_ready = true;
                app.tell_wish();
            });
        });
    }

    pub fn page_is_gone(&self) {
        lock(&self.images.waiting).page_is_ready = false;
    }
}

/// Runs FFmpeg for one picture. `command` says what to read.
fn finish(
    mut command: Command,
    kind: &str,
    quality: u8,
    input: Option<&[u8]>,
    to: &Path,
) -> Result<()> {
    let kind = if kind == "jpeg" { "jpg" } else { kind };
    command.args(["-hide_banner", "-loglevel", "error", "-y", "-frames:v", "1"]);
    command.args(["-c:v", if kind == "jpg" { "mjpeg" } else { "libwebp" }]);
    command.args(quality_options(kind, quality));
    command.args(["-f", "image2", "-update", "1"]);
    command.arg(to);
    command.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    command.stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut program = command.spawn()?;
    if let (Some(mut pipe), Some(input)) = (program.stdin.take(), input) {
        // If it ends early, what it says about that is worth more than the broken pipe.
        let _ = io::Write::write_all(&mut pipe, input);
    }
    let output = program.wait_with_output()?;
    if output.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&output.stderr);
    if why.contains("No space left") {
        return Err(Kind::DiskFull.into());
    }
    Err(AppError::other(why.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn only_pictures_are_taken_in() {
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\n0000"), Some("png"));
        assert_eq!(kind_of(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(kind_of(b"\0\0\0\x20ftypavif"), Some("avif"));
        assert_eq!(kind_of(b"\0\0\0\x20ftypisom"), None);
        // It can carry programs.
        assert_eq!(kind_of(b"<svg xmlns='x'>"), None);
        assert_eq!(kind_of(b""), None);
    }

    #[test]
    fn where_pictures_come_from_is_read_from_the_window() {
        let read = |text| serde_json::from_str::<From>(text);
        assert!(matches!(
            read(r#"{"type":"clipboard"}"#),
            Ok(From::Clipboard)
        ));
        assert!(matches!(
            read(r#"{"type":"url","url":"https://a.b"}"#),
            Ok(From::Url { .. })
        ));
        assert!(matches!(
            read(r#"{"type":"file","path":"C:/a.png"}"#),
            Ok(From::File { .. })
        ));
        assert!(read(r#"{"type":"ftp"}"#).is_err());
    }

    #[test]
    fn a_failed_change_keeps_the_old_file() {
        let folder = TestFolder::new();
        let path = folder.0.join("a.b.jpg");
        fs::write(&path, "old").unwrap();
        let failed = replace(&path, |fresh| {
            assert_eq!(extension(fresh), "jpg");
            fs::write(fresh, "half")?;
            Err(Kind::DiskFull.into())
        });
        assert_eq!(failed.unwrap_err().kind, Kind::DiskFull);
        assert_eq!(fs::read(&path).unwrap(), b"old");
        replace(&path, |fresh| Ok(fs::write(fresh, "new")?)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn quality_means_the_same_for_every_kind() {
        assert_eq!(quality_options("jpg", 100)[1], "1");
        assert_eq!(quality_options("jpg", 0)[1], "31");
        assert_eq!(quality_options("webp", 80), ["-quality", "80"]);
        assert_eq!(quality_options("webp", 100), ["-lossless", "1"]);
    }

    #[test]
    fn what_is_transparent_becomes_white() {
        let picture = Picture {
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 0, 1, 2, 3, 255],
            has_alpha: true,
        };
        let flat = flattened(&picture);
        assert_eq!(flat.pixels, [255, 255, 255, 255, 1, 2, 3, 255]);
        assert!(!flat.has_alpha && flat.width == 2);
    }

    #[test]
    fn pictures_from_the_window_are_checked() {
        assert_eq!(decode("%%%").unwrap_err().kind, Kind::Unsupported);
        assert_eq!(decode("aGVsbG8=").unwrap_err().kind, Kind::Unsupported);
    }
}
