//! The Windows backend. `video` moves pictures, `sound` moves sound, and both hand packets to the sink.

mod convert;
mod d3d;
mod encode;
mod hardware;
mod monitors;
mod png;
mod sound;
mod source;
mod system;
mod target;
mod video;

pub use hardware::{hardware, test_encoders};

use crate::{sink::Sink, CaptureError, OnEvent, Recorder, Saved};
use snapclutch_core::{AudioRole, CaptureConfig, CaptureStats};
use std::{
    path::Path,
    sync::{
        atomic::Ordering::Relaxed,
        mpsc::{channel, sync_channel},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};
use system::{other, Com, Event};

struct WindowsRecorder {
    sink: Arc<Sink>,
    video: Arc<video::Orders>,
    sound: Arc<sound::Orders>,
    threads: Vec<JoinHandle<()>>,
}

fn failed(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Other(error.to_string())
}

pub fn start(config: CaptureConfig, on_event: OnEvent) -> Result<Box<dyn Recorder>, CaptureError> {
    let sink = Arc::new(Sink::new(&config, on_event));
    let video = Arc::new(video::Orders {
        stop: false.into(),
        wake: Event::new().map_err(other)?,
        shot: Mutex::default(),
    });
    let sound = Arc::new(sound::Orders::new().map_err(other)?);
    // From here on every way out stops the threads.
    let mut recorder = WindowsRecorder {
        sink: sink.clone(),
        video: video.clone(),
        sound: sound.clone(),
        threads: Vec::new(),
    };

    let (ready, video_started) = sync_channel(1);
    let (own_config, own_sink) = (config.clone(), sink.clone());
    recorder.spawn("capture video", move || {
        video::run(own_config, own_sink, video, ready)
    })?;
    let (ready, sound_started) = sync_channel(1);
    recorder.spawn("capture sound", move || {
        sound::run(config, sink, sound, ready)
    })?;

    let (encoder, picture) = video_started.recv().map_err(failed)??;
    let sounds = sound_started.recv().map_err(failed)??;
    recorder
        .sink
        .begin(encoder, std::iter::once(picture).chain(sounds).collect());
    Ok(Box::new(recorder))
}

impl WindowsRecorder {
    fn spawn(
        &mut self,
        name: &str,
        work: impl FnOnce() + Send + 'static,
    ) -> Result<(), CaptureError> {
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(work)
            .map_err(failed)?;
        self.threads.push(thread);
        Ok(())
    }
}

impl Recorder for WindowsRecorder {
    fn save_replay(&self, seconds: Option<f32>, path: &Path) -> Result<Saved, CaptureError> {
        self.sound.catch_up();
        self.sink.save_replay(seconds, path)
    }

    fn start_recording(&self, path: &Path) -> Result<(), CaptureError> {
        self.sink.start_recording(path)
    }

    fn stop_recording(&self) -> Result<Saved, CaptureError> {
        self.sound.catch_up();
        self.sink.stop_recording()
    }

    fn screenshot(&self, path: &Path) -> Result<(), CaptureError> {
        const PATIENCE: Duration = Duration::from_secs(3);
        let (send, shot) = channel();
        *self.video.shot.lock().unwrap() = Some(send);
        self.video.wake.set();
        let shot = shot
            .recv_timeout(PATIENCE)
            .map_err(|_| failed("there is no picture right now"))?;
        let _com = Com::new();
        png::write(&shot, path).map_err(other)
    }

    fn mute(&self, role: AudioRole, muted: bool) {
        self.sound.mute(role, muted);
    }

    fn stats(&self) -> CaptureStats {
        self.sink.stats()
    }
}

impl Drop for WindowsRecorder {
    fn drop(&mut self) {
        self.video.stop.store(true, Relaxed);
        self.sound.stop.store(true, Relaxed);
        self.video.wake.set();
        self.sound.wake.set();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
