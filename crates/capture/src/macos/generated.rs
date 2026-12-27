//! Pictures and sounds that nobody has to record: for testing the encoders, and everything behind the capture
//! on computers without a screen.

use super::{
    pictures::Picture,
    plan::{What, RATE},
    recorder::{MacRecorder, Ready},
    sound::Source,
    system::{check, dictionary, now, Anywhere},
};
use crate::{CaptureError, OnEvent, Recorder};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_video::*;
use snapclutch_core::CaptureConfig;
use snapclutch_replay::Time;
use std::{
    ptr::{null_mut, NonNull},
    time::Duration,
};

/// How many pictures there are before the first one comes again.
const PICTURES: usize = 8;

/// A bright block that moves over a gradient.
pub struct Drawings(Vec<Picture>);

impl Drawings {
    pub fn new(width: u32, height: u32) -> Result<Self, CaptureError> {
        let all = (0..PICTURES).map(|index| draw(width as usize, height as usize, index));
        Ok(Self(all.collect::<Result<_, _>>()?))
    }

    pub fn get(&self, index: usize) -> &CFRetained<CVPixelBuffer> {
        &self.0[index % self.0.len()].0
    }
}

fn draw(width: usize, height: usize, index: usize) -> Result<Picture, CaptureError> {
    let mut picture = null_mut();
    // With a surface, as pictures of the screen have one.
    let surface = CFDictionary::<CFString, CFType>::empty();
    let about = dictionary(&[(unsafe { kCVPixelBufferIOSurfacePropertiesKey }, &surface)]);
    let format = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
    let picture = unsafe {
        let into = NonNull::from(&mut picture);
        let status =
            CVPixelBufferCreate(None, width, height, format, Some(about.as_opaque()), into);
        check(status, "making a picture")?;
        let picture = NonNull::new(picture);
        CFRetained::from_raw(
            picture.ok_or_else(|| CaptureError::Other("no memory for a picture".into()))?,
        )
    };
    let flags = CVPixelBufferLockFlags(0);
    check(
        unsafe { CVPixelBufferLockBaseAddress(&picture, flags) },
        "drawing a picture",
    )?;
    let block = width / PICTURES * index..width / PICTURES * (index + 1);
    for plane in 0..2 {
        let start = CVPixelBufferGetBaseAddressOfPlane(&picture, plane).cast::<u8>();
        let step = CVPixelBufferGetBytesPerRowOfPlane(&picture, plane);
        for y in 0..CVPixelBufferGetHeightOfPlane(&picture, plane) {
            // Both planes have as many bytes in a line as the picture is wide.
            let line = unsafe { std::slice::from_raw_parts_mut(start.add(y * step), width) };
            if plane == 1 {
                line.fill(128);
                continue;
            }
            for (x, light) in line.iter_mut().enumerate() {
                let is_block = block.contains(&x) && (height / 3..height * 2 / 3).contains(&y);
                *light = if is_block {
                    235
                } else {
                    16 + (x * 128 / width) as u8
                };
            }
        }
    }
    check(
        unsafe { CVPixelBufferUnlockBaseAddress(&picture, flags) },
        "drawing a picture",
    )?;
    for (key, value) in unsafe {
        [
            (
                kCVImageBufferYCbCrMatrixKey,
                kCVImageBufferYCbCrMatrix_ITU_R_709_2,
            ),
            (
                kCVImageBufferColorPrimariesKey,
                kCVImageBufferColorPrimaries_ITU_R_709_2,
            ),
            (
                kCVImageBufferTransferFunctionKey,
                kCVImageBufferTransferFunction_ITU_R_709_2,
            ),
        ]
    } {
        unsafe { picture.set_attachment(key, value, CVAttachmentMode::ShouldPropagate) };
    }
    Ok(Anywhere(picture))
}

/// A quiet tone, in a different pitch for each kind of source.
struct Tone {
    pitch: f64,
    start: Time,
    samples: u64,
}

impl Source for Tone {
    fn read(&mut self, take: &mut dyn FnMut(Time, &[f32])) -> bool {
        const LENGTH: u64 = 480;
        let time = |samples: u64| self.start + (samples * 1_000_000_000 / RATE as u64) as Time;
        while time(self.samples + LENGTH) <= now() {
            let sample = |index: u64| {
                let seconds = index as f64 / RATE as f64;
                ((seconds * self.pitch * std::f64::consts::TAU).sin() * 0.1) as f32
            };
            let block: Vec<f32> = (self.samples..self.samples + LENGTH)
                .flat_map(|index| [sample(index); 2])
                .collect();
            take(time(self.samples), &block);
            self.samples += LENGTH;
        }
        true
    }
}

fn open(what: &What) -> Result<Option<Box<dyn Source>>, CaptureError> {
    let pitch = match what {
        What::Program(_) => 440.0,
        What::Microphone(_) => 660.0,
        What::AllBut(_) => 880.0,
        What::App(_) => return Ok(None),
    };
    Ok(Some(Box::new(Tone {
        pitch,
        start: now(),
        samples: 0,
    })))
}

/// The recorder as it is, with drawings of 1920x1080 instead of a screen and tones instead of sounds.
pub fn start_generated(
    config: CaptureConfig,
    on_event: OnEvent,
) -> Result<Box<dyn Recorder>, CaptureError> {
    let mut recorder = MacRecorder::new(&config, (1920, 1080), open, on_event)?;
    let (pictures, bell) = (recorder.pictures.clone(), recorder.bell.clone());
    let (width, height) = pictures.size();
    let drawings = Drawings::new(width, height)?;
    recorder.run("drawings", move |ready: Ready<()>| {
        let _ = ready.send(Ok(()));
        let interval = 1_000_000_000 / config.fps.max(1) as Time;
        let start = now();
        for index in 0.. {
            let time = start + index as Time * interval;
            let early = (time - now()).max(0) as u64;
            if !bell.wait(Duration::from_nanos(early)) {
                return;
            }
            pictures.take(drawings.get(index).clone(), time);
        }
    })?;
    Ok(Box::new(recorder))
}
