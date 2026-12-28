//! The pictures of a window or a display, and the thread that looks after them.

use super::{
    content::{self, Content, Found},
    pictures::Pictures,
    plan::{recorded_size, Growth},
    recorder::Ready,
    stream::{smallest, Stream},
    system::{moment, now, runs, time, Bell},
};
use crate::{sink::Sink, size::fit, CaptureError};
use objc2::{
    rc::{autoreleasepool, Retained},
    sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_core_video::{
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::NSObjectProtocol;
use objc2_screen_capture_kit::{SCStreamConfiguration, SCStreamOutputType};
use snapclutch_core::{CaptureConfig, Target};
use snapclutch_replay::Time;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const LOOK_EVERY: Duration = Duration::from_millis(250);
/// How often it may fail in a row, with a second in between.
const ATTEMPTS: u32 = 10;
/// Working for so long means that the last problem is over.
const RECOVERED: Duration = Duration::from_secs(60);

type Lost = Arc<Mutex<Option<CaptureError>>>;

struct Screen<'a> {
    config: &'a CaptureConfig,
    sink: &'a Sink,
    pictures: &'a Arc<Pictures>,
    bell: &'a Arc<Bell>,
    lost: Lost,
    growth: Growth,
    window: Option<u32>,
    stream: Option<Stream>,
}

/// Runs until the bell ends it or it cannot go on.
pub fn run(
    config: &CaptureConfig,
    sink: &Sink,
    pictures: &Arc<Pictures>,
    bell: &Arc<Bell>,
    found: Found,
    ready: Ready<()>,
) {
    let mut screen = Screen {
        config,
        sink,
        pictures,
        bell,
        lost: Lost::default(),
        growth: Growth::default(),
        window: None,
        stream: None,
    };
    let result = screen.open(&found);
    let works = result.is_ok();
    if ready.send(result).is_err() || !works {
        return;
    }
    let (mut failures, mut failed) = (0, Instant::now());
    while bell.wait(LOOK_EVERY) {
        let Err(error) = autoreleasepool(|_| screen.look()) else {
            continue;
        };
        if failed.elapsed() > RECOVERED {
            failures = 0;
        }
        (failures, failed) = (failures + 1, Instant::now());
        let game_ended = matches!(config.target, Target::Window { process, .. } if process != 0 && !runs(process));
        if matches!(error, CaptureError::NotAllowed(_)) || game_ended || failures > ATTEMPTS {
            // The system must not go on showing that we record.
            screen.stream = None;
            sink.stopped(error);
            return;
        }
        // Gone for now. A game may be about to open another window.
        screen.stream = None;
        if !bell.wait(Duration::from_secs(1)) {
            return;
        }
    }
}

impl Screen<'_> {
    fn open(&mut self, found: &Found) -> Result<(), CaptureError> {
        self.stream = None;
        *self.lost.lock().unwrap() = None;
        let (pictures, lost, bell) = (self.pictures.clone(), self.lost.clone(), self.bell.clone());
        let stream = Stream::open(
            &found.filter,
            &configuration(self.config, self.pictures.size(), found),
            SCStreamOutputType::Screen,
            move |sample| {
                // There is no picture when nothing changed.
                let picture = unsafe { sample.image_buffer() };
                let time = time(unsafe { sample.presentation_time_stamp() });
                if let (Some(picture), Some(time)) = (picture, time) {
                    pictures.take(picture, time);
                }
            },
            move |error| {
                *lost.lock().unwrap() = Some(error);
                bell.ring();
            },
        )?;
        (self.stream, self.window) = (Some(stream), found.window);
        Ok(())
    }

    /// Makes sure that pictures come, in the right size.
    fn look(&mut self) -> Result<(), CaptureError> {
        if let Some(error) = self.lost.lock().unwrap().take() {
            return Err(error);
        }
        self.pictures.repair()?;
        if self.stream.is_none() {
            let found = Content::now()?.find(&self.config.target)?;
            return self.open(&found);
        }
        self.pictures.repeat(now());
        let Some(window) = self.window else {
            return Ok(());
        };
        let size = content::window_size(window).ok_or(CaptureError::TargetGone)?;
        let wanted = recorded_size(self.config, size);
        if self.growth.look(self.pictures.size(), wanted) && !self.sink.is_recording() {
            self.stream = None;
            self.pictures.resize(wanted)?;
        }
        Ok(())
    }
}

fn configuration(
    config: &CaptureConfig,
    (width, height): (u32, u32),
    found: &Found,
) -> Retained<SCStreamConfiguration> {
    let settings = smallest();
    // A little shorter than wanted. With the exact length a screen with the same speed would lose pictures to
    // its own jitter, and `Pictures` keeps the rhythm anyway.
    let interval = 1_000_000_000 / config.fps.max(1) as Time * 4 / 5;
    unsafe {
        settings.setWidth(width as usize);
        settings.setHeight(height as usize);
        settings.setMinimumFrameInterval(moment(interval));
        settings.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        settings.setColorMatrix(kCVImageBufferYCbCrMatrix_ITU_R_709_2);
        settings.setColorSpaceName(kCGColorSpaceSRGB);
        settings.setShowsCursor(config.cursor);
        settings.setScalesToFit(true);
        if let Some(part) = found.part {
            settings.setSourceRect(part);
            // A small part has a border and must not be enlarged into it.
            let place = fit(found.size, (width, height), false);
            settings.setDestinationRect(CGRect {
                origin: CGPoint {
                    x: place.left as f64,
                    y: place.top as f64,
                },
                size: CGSize {
                    width: place.width() as f64,
                    height: place.height() as f64,
                },
            });
        }
        // The encoder holds some, and one is kept in case nothing moves.
        settings.setQueueDepth(8);
        // Since macOS 14. Before, the shadow is part of a window.
        if settings.respondsToSelector(sel!(setIgnoreShadowsSingleWindow:)) {
            settings.setIgnoreShadowsSingleWindow(true);
        }
    }
    settings
}
