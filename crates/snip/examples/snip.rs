//! Tries the tool without the app, and measures it.
//!
//! `cargo run --release -p snapclutch-snip --example snip`           opens it, copies what was chosen and shows the preview
//! `... --example snip -- --measure 5`                               opens and closes it by itself, and says how long it took
//! `... --example snip -- --shoot`                                   from asking for a screenshot to the clipboard
//! `... --example snip -- --video`                                  opens it for videos, and shows the bar without recording
//! `... --example snip -- --drive <folder>`                          uses it by itself, with messages to its own windows

use snapclutch_snip::{
    cancel, copy, panel, preview, shoot, snip, Card, Look, Mode, Outcome, Part, Press, Shot,
    Status, Words,
};
use std::{
    cell::Cell,
    thread,
    time::{Duration, Instant},
};

fn look() -> Look {
    let words = Words {
        hint: "Drag an area  ·  Click a window  ·  Enter: whole screen  ·  Esc: leave".into(),
        color_copied: "Copied".into(),
        edit: "Edit".into(),
        save_as: "Save as".into(),
        delete: "Delete".into(),
        close: "Close".into(),
        photo: "Photo".into(),
        video: "Video".into(),
        open: "Open".into(),
        pause: "Pause".into(),
        resume: "Resume".into(),
        stop: "Stop".into(),
        microphone: "Microphone".into(),
        sound: "Computer sound".into(),
        cancel: "Cancel".into(),
    };
    Look {
        accent: [0xE8, 0xA4, 0x01],
        magnifier: true,
        hidden: false,
        words,
    }
}

const PRETEND: Duration = Duration::from_secs(20);

/// The bar and the frame for a recording that does not exist.
fn pretend(part: &Part, countdown: Duration) -> std::io::Result<()> {
    let begun = Instant::now();
    let status = Cell::new(Some(Status {
        time: 0.0,
        paused: false,
        microphone: true,
        sound: true,
    }));
    // Nobody forgets it on the screen.
    let is_over = || begun.elapsed() > countdown + PRETEND;
    let now = || {
        let time = begun.elapsed().as_secs_f64();
        status
            .get()
            .filter(|_| !is_over())
            .map(|now| Status { time, ..now })
    };
    panel(&look(), part, countdown, &now, &|press| {
        println!("{press:?}");
        let Some(mut next) = status.get() else {
            return;
        };
        match press {
            Press::Start(_) => {}
            Press::Pause => next.paused = !next.paused,
            Press::Microphone => next.microphone = !next.microphone,
            Press::Sound => next.sound = !next.sound,
            Press::Stop | Press::Cancel => return status.set(None),
        }
        status.set(Some(next));
    })
}

/// Messages for our own windows, as the mouse and the keyboard would send them. The real ones are left alone.
#[cfg(windows)]
mod drive {
    use super::*;
    use std::{path::Path, sync::Arc};
    use windows_sys::{
        core::PCWSTR,
        w,
        Win32::UI::WindowsAndMessaging::{
            FindWindowW, PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
        },
    };

    fn send(class: PCWSTR, message: u32, (x, y): (i32, i32)) {
        let place = (y << 16 | x & 0xFFFF) as isize;
        unsafe { PostMessageW(FindWindowW(class, std::ptr::null()), message, 0, place) };
    }

    /// How much of the screen around the region has the color of the frame, as somebody sees it who records it.
    fn accent_around(area: snapclutch_snip::Rect) -> usize {
        // What was sent has to be on the screen first.
        thread::sleep(Duration::from_millis(60));
        let taken = shoot(Shot::Screen).expect("a picture").picture;
        let [red, green, blue] = look().accent;
        let line = (area.top - 1) as usize * taken.width as usize;
        let line = &taken.pixels[(line + area.left as usize) * 4..][..area.width() as usize * 4];
        let pixels = line.as_chunks::<4>().0.iter();
        pixels
            .filter(|pixel| pixel[..3] == [blue, green, red])
            .count()
    }

    /// Opens the tool, does something in it, and answers with what came out.
    fn open(mode: Mode, steps: impl Fn() + Send + Sync + 'static) -> Outcome {
        let steps = Arc::new(steps);
        snip(&look(), mode, &|_| {
            let steps = steps.clone();
            thread::spawn(move || steps());
        })
        .expect("it opens")
    }

    fn size(outcome: &Outcome) -> Option<(i32, i32, i32, i32)> {
        match outcome {
            Outcome::Taken(taken) => {
                let (picture, area) = (&taken.picture, taken.area);
                assert_eq!(
                    (picture.width as i32, picture.height as i32),
                    (area.width(), area.height())
                );
                Some((area.left, area.top, area.width(), area.height()))
            }
            _ => None,
        }
    }

    pub fn run(folder: &Path) {
        const TOOL: PCWSTR = w!("SnapclutchSnip");
        const PREVIEW: PCWSTR = w!("SnapclutchPreview");
        let dragged = open(Mode::Photo, move || {
            send(TOOL, WM_MOUSEMOVE, (900, 500));
            send(TOOL, WM_LBUTTONDOWN, (300, 200));
            send(TOOL, WM_MOUSEMOVE, (700, 450));
            send(TOOL, WM_LBUTTONUP, (701, 451));
        });
        println!("dragged: {:?}", size(&dragged));
        assert_eq!(size(&dragged), Some((300, 200, 402, 252)));

        let clicked = open(Mode::Photo, || {
            send(TOOL, WM_LBUTTONDOWN, (900, 500));
            send(TOOL, WM_LBUTTONUP, (900, 500));
        });
        println!("clicked: {:?}", size(&clicked));
        let twice = open(Mode::Photo, || {
            for _ in 0..2 {
                send(TOOL, WM_LBUTTONDOWN, (900, 500));
                send(TOOL, WM_LBUTTONUP, (900, 500));
            }
        });
        println!("clicked twice: {:?}", size(&twice));
        let left = open(Mode::Photo, || send(TOOL, WM_RBUTTONUP, (5, 5)));
        assert!(matches!(left, Outcome::Left));

        let Outcome::Taken(taken) = dragged else {
            return;
        };
        let file = folder.join("dragged.png");
        std::fs::write(&file, taken.picture.png().expect("a PNG")).expect("a file");
        let card = Card {
            near: taken.area,
            picture: taken.picture,
            file,
            length: None,
        };
        let watcher = thread::spawn(|| {
            thread::sleep(Duration::from_millis(400));
            send(PREVIEW, WM_MOUSEMOVE, (40, 40));
        });
        let begun = Instant::now();
        println!(
            "preview: {:?} after {:.1?}",
            preview(&look(), &card),
            begun.elapsed()
        );
        let _ = watcher.join();
        video(folder);
    }

    fn video(folder: &Path) {
        const TOOL: PCWSTR = w!("SnapclutchSnip");
        const PANEL: PCWSTR = w!("SnapclutchPanel");
        const PREVIEW: PCWSTR = w!("SnapclutchPreview");
        let chosen = open(Mode::Video, move || {
            send(TOOL, WM_MOUSEMOVE, (900, 500));
            send(TOOL, WM_LBUTTONDOWN, (300, 200));
            send(TOOL, WM_MOUSEMOVE, (701, 451));
            send(TOOL, WM_LBUTTONUP, (701, 451));
        });
        let Outcome::Video(part) = chosen else {
            panic!("{chosen:?}");
        };
        println!("video: {:?} on {}", part.area, part.monitor);
        assert_eq!((part.area.width() % 2, part.area.height() % 2), (0, 0));

        let area = part.area;
        let hands = thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            // The first button, and what it says about itself.
            send(PANEL, WM_MOUSEMOVE, (110, 20));
            thread::sleep(Duration::from_millis(300));
            send(PANEL, WM_LBUTTONDOWN, (110, 20));
            send(PANEL, WM_LBUTTONUP, (110, 20));
            assert_eq!(accent_around(area), 0, "the frame would be in the video");
            thread::sleep(Duration::from_millis(400));
            // Where the second one is.
            send(PANEL, WM_LBUTTONDOWN, (150, 20));
            send(PANEL, WM_LBUTTONUP, (150, 20));
        });
        pretend(&part, Duration::ZERO).expect("a bar");
        hands.join().expect("nothing went wrong");

        let card = Card {
            near: part.area,
            picture: part.picture,
            file: folder.join("nothing.mp4"),
            length: Some("0:07".into()),
        };
        let hands = thread::spawn(|| {
            thread::sleep(Duration::from_millis(400));
            send(PREVIEW, WM_LBUTTONUP, (110, 185));
        });
        println!("preview: {:?}", preview(&look(), &card));
        hands.join().expect("nothing went wrong");
    }
}

fn main() -> std::io::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    if has("--measure") {
        let times = arguments
            .iter()
            .find_map(|argument| argument.parse().ok())
            .unwrap_or(1);
        for _ in 0..times {
            let outcome = snip(&look(), Mode::Photo, &|took| {
                println!("frozen after {:.1} ms", took.as_secs_f64() * 1000.0);
                thread::spawn(|| {
                    thread::sleep(Duration::from_millis(30));
                    cancel();
                });
            })?;
            if !matches!(outcome, Outcome::Left) {
                println!("{outcome:?}");
            }
            thread::sleep(Duration::from_millis(400));
        }
        return Ok(());
    }
    #[cfg(windows)]
    if has("--drive") {
        let folder = arguments
            .last()
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        std::fs::create_dir_all(&folder)?;
        drive::run(&folder);
        return Ok(());
    }
    if has("--shoot") {
        let asked = Instant::now();
        let taken = shoot(Shot::Screen)?;
        let taken_after = asked.elapsed();
        let png = taken.picture.png()?;
        let packed_after = asked.elapsed();
        copy(&taken.picture, &png)?;
        println!(
            "{} x {}: taken {taken_after:.1?}, PNG of {} KB {packed_after:.1?}, copied {:.1?}",
            taken.picture.width,
            taken.picture.height,
            png.len() / 1024,
            asked.elapsed()
        );
        return Ok(());
    }
    let mode = match has("--video") {
        true => Mode::Video,
        false => Mode::Photo,
    };
    match snip(&look(), mode, &|took| println!("frozen after {took:.1?}"))? {
        Outcome::Taken(taken) => {
            let png = taken.picture.png()?;
            copy(&taken.picture, &png)?;
            let file = std::env::temp_dir().join("snapclutch-snip.png");
            std::fs::write(&file, png)?;
            let card = Card {
                near: taken.area,
                picture: taken.picture,
                file,
                length: None,
            };
            println!("{:?}", preview(&look(), &card)?);
        }
        Outcome::Video(part) => pretend(&part, Duration::from_secs(3))?,
        other => println!("{other:?}"),
    }
    Ok(())
}
