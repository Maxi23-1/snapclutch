//! Screenshots and snips: from the key to the clipboard, the library and whatever comes after.
//!
//! The clipboard comes first, because somebody wants to paste it right away. Everything else follows.

use crate::{
    app::{self, App},
    clock::Clock,
    error::{AppError, Kind, Result},
    games::Playing,
    notice::{color, length, Notice},
    record::Video,
    share, timing,
    util::{aside, new_id, now_ms, Id},
};
use snapclutch_core::{AfterScreenshot, Clip, ClipKind, PictureFormat};
use snapclutch_media::Output;
use snapclutch_snip::{Card, Choice, Look, Mode, Outcome, Part, Picture, Rect, Shot, Snip, Words};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

/// How good a smaller file looks, 0 to 100. Good enough that nobody sees a difference.
const QUALITY: u8 = 92;

/// How long a picture that nobody wants to keep can still be dragged somewhere or edited.
const LONGEST_WAIT: Duration = Duration::from_secs(60 * 60);

/// A picture of the screen and what is known about it.
struct Taken {
    snip: Snip,
    png: Vec<u8>,
    game: Option<(Id, String)>,
}

/// A picture that is a file now. It only is a clip of the library if the settings say so.
struct Kept {
    clip: Clip,
    is_in_library: bool,
}

pub fn extension(format: PictureFormat) -> &'static str {
    match format {
        PictureFormat::Png => "png",
        PictureFormat::Jpg => "jpg",
        PictureFormat::Webp => "webp",
    }
}

impl App {
    /// The whole game or screen, without asking anything.
    pub fn take_screenshot(&self) -> Result<Clip> {
        let asked = Instant::now();
        let result = self.screenshot().and_then(|taken| {
            let look = self.snip_look();
            self.hand_over(taken, asked, look)
        });
        if result.is_err() {
            self.give_notice(Notice::Failed);
        }
        result
    }

    fn screenshot(&self) -> Result<Taken> {
        let game = self.games.playing();
        let name = game
            .as_ref()
            .map(|game| (game.id.clone(), game.name.clone()));
        let from_recorder = |game: Option<(Id, String)>| {
            let (picture, png) = self.recorded_picture()?;
            let area = Rect::new(0, 0, picture.width as i32, picture.height as i32);
            let snip = Snip { picture, area };
            Ok::<_, AppError>(Taken { snip, png, game })
        };
        let records = self.recorder.is_running();
        if records && (snapclutch_snip::is_special_screen() || self.is_hidden_game(game.as_ref())) {
            // The recorder already sees what the screen hides from everybody else.
            match from_recorder(name.clone()) {
                Ok(taken) => return Ok(taken),
                Err(error) => eprintln!("the recorder has no picture: {error:?}"),
            }
        }
        let shot = match game {
            Some(game) if !self.settings().prefer_screen => Shot::Window(game.front.window),
            _ => Shot::Screen,
        };
        // A window can be gone or minimised.
        let snip = snapclutch_snip::shoot(shot).or_else(|_| snapclutch_snip::shoot(Shot::Screen));
        let snip = match snip {
            Err(_) if records => return from_recorder(name),
            snip => snip?,
        };
        let png = snip.picture.png()?;
        Ok(Taken {
            snip,
            png,
            game: name,
        })
    }

    /// Whether the recorder sees the game and the screen does not show it, or cannot be asked.
    #[cfg(windows)]
    fn is_hidden_game(&self, game: Option<&Playing>) -> bool {
        let game = game.filter(|_| !self.settings().prefer_screen);
        game.is_some_and(|game| snapclutch_snip::is_covered(game.front.window))
    }

    #[cfg(not(windows))]
    fn is_hidden_game(&self, _: Option<&Playing>) -> bool {
        true
    }

    fn snip_look(&self) -> Look {
        let settings = self.settings();
        Look {
            accent: color(&settings.accent),
            magnifier: settings.screenshots.magnifier,
            // A recording goes on below it, and nobody wants a frozen screen in a clip.
            hidden: self.recorder.is_running() || self.is_full_recording(),
            words: Words {
                hint: self.word("snipHint"),
                color_copied: self.word("colorCopied"),
                edit: self.word("edit"),
                save_as: self.word("saveAs"),
                delete: self.word("delete"),
                close: self.word("close"),
                photo: self.word("photo"),
                video: self.word("video"),
                open: self.word("show"),
                pause: self.word("pause"),
                resume: self.word("resume"),
                stop: self.word("stop"),
                microphone: self.word("microphone"),
                sound: self.word("computerSound"),
                cancel: self.word("cancel"),
            },
        }
    }

    /// Lets the user choose a part of the frozen screen. Blocks until that is done.
    /// For a part that is recorded, until the recording is over.
    pub fn snip(&self, mode: Mode) -> Result<()> {
        // The same key ends it.
        if mode == Mode::Video && self.end_part() {
            return Ok(());
        }
        if mode == Mode::Video && self.is_full_recording() {
            self.give_notice(Notice::Failed);
            return Err(Kind::Unsupported.into());
        }
        let look = self.snip_look();
        let opened = |after: Duration| {
            timing::note(|| {
                format!(
                    "screen frozen {:.1} ms after it was asked for",
                    after.as_secs_f64() * 1000.0
                )
            });
        };
        let snip = match snapclutch_snip::snip(&look, mode, &opened) {
            Ok(Outcome::Taken(snip)) => snip,
            Ok(Outcome::Video(part)) => return self.snip_video(part, &look),
            Ok(Outcome::Left | Outcome::Busy) => return Ok(()),
            // Better all of the game than to throw it out of its full screen.
            Ok(Outcome::Exclusive) if mode == Mode::Video => {
                return self.toggle_full_recording().inspect_err(|_| {
                    self.give_notice(Notice::Failed);
                });
            }
            Ok(Outcome::Exclusive) => return self.take_screenshot().map(drop),
            Err(error) => {
                self.give_notice(Notice::Failed);
                return Err(error.into());
            }
        };
        let chosen = Instant::now();
        let game = self.games.playing().map(|game| (game.id, game.name));
        let result = snip.picture.png().map_err(AppError::from).and_then(|png| {
            let taken = Taken { snip, png, game };
            self.hand_over(taken, chosen, look)
        });
        if result.is_err() {
            self.give_notice(Notice::Failed);
        }
        result.map(drop)
    }

    /// The clipboard, a file, and what comes after. The clip is not in the library if the settings say so.
    fn hand_over(&self, taken: Taken, since: Instant, look: Look) -> Result<Clip> {
        let settings = self.settings().screenshots;
        if settings.copy {
            snapclutch_snip::copy(&taken.snip.picture, &taken.png)?;
            timing::note(|| format!("picture copied after {} ms", since.elapsed().as_millis()));
        }
        let kept = self.keep_picture(&taken, settings.save, settings.format)?;
        timing::note(|| format!("picture saved after {} ms", since.elapsed().as_millis()));
        let clip = kept.clip.clone();
        let done = if settings.save {
            Notice::ScreenshotSaved
        } else {
            Notice::PictureCopied
        };
        // The preview only exists on Windows.
        let has_preview = cfg!(windows) && settings.after == AfterScreenshot::Preview;
        match settings.after {
            AfterScreenshot::Editor => {
                self.sound_notice(done);
                self.edit_picture(kept)?;
            }
            AfterScreenshot::Preview if has_preview => {
                self.sound_notice(done);
                let card = Card {
                    length: None,
                    picture: taken.snip.picture,
                    near: taken.snip.area,
                    file: kept.clip.path.clone(),
                };
                let handle = self.handle.clone();
                aside("preview", move || {
                    let choice = snapclutch_snip::preview(&look, &card);
                    app::with(&handle, |app| app.after_preview(kept, choice));
                });
            }
            _ => self.give_notice(done),
        }
        Ok(clip)
    }

    fn snip_video(&self, part: Part, look: &Look) -> Result<()> {
        let result = self.record_part(&part, look).and_then(|video| {
            let Some(video) = video else {
                return Ok(());
            };
            self.hand_over_video(&video, part, look)
        });
        if result.is_err() {
            self.give_notice(Notice::Failed);
        }
        result
    }

    fn hand_over_video(&self, video: &Video, part: Part, look: &Look) -> Result<()> {
        let settings = self.settings();
        let clip = &video.clip;
        // With all sounds in one, because that is what other programs play.
        let file = match self.files_to_share(std::slice::from_ref(&clip.id), false) {
            Ok(files) => files.into_iter().next(),
            Err(error) => {
                eprintln!("could not get the video ready to be shared: {error:?}");
                None
            }
        };
        let file = file.unwrap_or_else(|| clip.path.clone());
        if settings.screenshots.copy {
            share::copy(std::slice::from_ref(&file))?;
            let target = settings.export.target_mb;
            if clip.bytes as f64 > f64::from(target) * 1e6 {
                // It takes the place of the large one as soon as it is ready.
                let output = Output {
                    target_mb: Some(target),
                    copy: true,
                    ..Output::default()
                };
                if let Err(error) = self.quick_export(&clip.id, 0.0, clip.duration, output, None) {
                    eprintln!("could not make the video smaller: {error:?}");
                }
            }
        }
        let done = if video.was_cut {
            Notice::RecordingCut
        } else {
            Notice::RecordingSaved(clip.duration)
        };
        if settings.screenshots.after == AfterScreenshot::Nothing {
            self.give_notice(done);
            return Ok(());
        }
        if video.was_cut {
            // The preview does not say that.
            self.give_notice(done);
        } else {
            self.sound_notice(done);
        }
        let card = Card {
            length: Some(length(clip.duration)),
            picture: part.picture,
            file,
            near: part.area,
        };
        match snapclutch_snip::preview(look, &card)? {
            None => Ok(()),
            Some(Choice::Open) => {
                self.show_clip(&clip.id, false);
                Ok(())
            }
            Some(Choice::Edit) => {
                self.show_clip(&clip.id, true);
                Ok(())
            }
            Some(Choice::SaveAs(to)) => Ok(fs::copy(&card.file, to).map(drop)?),
            Some(Choice::Delete) => self.trash_clips(std::slice::from_ref(&clip.id)),
        }
    }

    fn keep_picture(&self, taken: &Taken, save: bool, format: PictureFormat) -> Result<Kept> {
        let mut path = if save {
            self.new_clip_path(taken.game.as_ref(), extension(format))?
        } else {
            // It only has to live as long as somebody may want it. The name shows when it is dropped somewhere.
            let snips = self.paths.temporary().join("snips");
            crate::paths::remove_older(&snips, LONGEST_WAIT);
            let folder = snips.join(new_id());
            fs::create_dir_all(&folder)?;
            let name = crate::names::fill(
                "{title} {date} {time}",
                &crate::names::Parts {
                    game: "",
                    title: "Snapclutch",
                    clock: Clock::now(),
                },
            );
            folder.join(name).with_extension("png")
        };
        let reserved = path.clone();
        let made = self
            .write_picture(&taken.snip.picture, &taken.png, &path, QUALITY)
            .or_else(|error| {
                if format == PictureFormat::Png || error.kind != Kind::NeedsTools {
                    return Err(error);
                }
                // The program that makes the other kinds has not arrived yet.
                path.set_extension("png");
                Ok(fs::write(&path, &taken.png)?)
            });
        let kept = made.and_then(|()| {
            let clip = self.picture_clip(path, &taken.snip.picture, taken.game.as_ref())?;
            if save {
                self.add_clip(clip.clone())?;
                self.keep_storage_limit_aside();
            }
            Ok(Kept {
                clip,
                is_in_library: save,
            })
        });
        self.path_is_finished(&reserved);
        kept
    }

    pub fn picture_clip(
        &self,
        path: PathBuf,
        picture: &Picture,
        game: Option<&(Id, String)>,
    ) -> Result<Clip> {
        Ok(Clip {
            id: new_id(),
            title: self.title_for(game),
            kind: ClipKind::Screenshot,
            game: game.map(|(id, _)| id.clone()),
            created: now_ms(),
            width: picture.width,
            height: picture.height,
            bytes: fs::metadata(&path)?.len(),
            path,
            ..Clip::default()
        })
    }

    fn after_preview(&self, kept: Kept, choice: std::io::Result<Option<Choice>>) {
        let path = kept.clip.path.clone();
        let is_in_library = kept.is_in_library;
        let result = match choice {
            // Pictures have nothing to open.
            Ok(None | Some(Choice::Open)) => Ok(()),
            Ok(Some(Choice::Edit)) => self.edit_picture(kept),
            Ok(Some(Choice::Delete)) if is_in_library => self.trash_clips(&[kept.clip.id]),
            Ok(Some(Choice::Delete)) => fs::remove_file(&path).map_err(AppError::from),
            Ok(Some(Choice::SaveAs(to))) => self.convert_picture(&path, &to, QUALITY),
            Err(error) => Err(error.into()),
        };
        if let Err(error) = result {
            eprintln!("after a screenshot: {error:?}");
            self.give_notice(Notice::Failed);
        }
    }

    /// Opens the image editor. What it works on has to be in the library.
    fn edit_picture(&self, mut kept: Kept) -> Result<()> {
        if !kept.is_in_library {
            let name = self.games.playing().map(|game| (game.id, game.name));
            let path = self.new_clip_path(name.as_ref(), "png")?;
            let moved = fs::copy(&kept.clip.path, &path).map_err(AppError::from);
            let added = moved.and_then(|_| {
                kept.clip.path = path.clone();
                self.add_clip(kept.clip.clone())
            });
            self.path_is_finished(&path);
            added?;
        }
        self.show_picture_editor(&kept.clip.id);
        Ok(())
    }
}
