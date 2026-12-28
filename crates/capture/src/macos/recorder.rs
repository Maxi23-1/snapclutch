//! The recorder and its two threads.

use super::{
    content::{self, Content},
    microphone,
    pictures::Pictures,
    plan, screen, screenshot,
    sound::{self, Sounds},
    system::Bell,
};
use crate::{sink::Sink, CaptureError, OnEvent, Recorder, Saved};
use snapclutch_core::{AudioRole, CaptureConfig, CaptureStats};
use snapclutch_replay::StreamInfo;
use std::{
    path::Path,
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc,
    },
    thread::JoinHandle,
};

pub struct MacRecorder {
    pub sink: Arc<Sink>,
    pub pictures: Arc<Pictures>,
    pub bell: Arc<Bell>,
    sounds: Arc<Sounds>,
    threads: Vec<JoinHandle<()>>,
}

pub type Ready<T> = SyncSender<Result<T, CaptureError>>;

pub fn start(config: CaptureConfig, on_event: OnEvent) -> Result<Box<dyn Recorder>, CaptureError> {
    content::ask_for_permission()?;
    if config
        .audio
        .iter()
        .any(|track| track.enabled && track.role == AudioRole::Mic)
    {
        microphone::ask_for_permission()?;
    }
    let found = Content::now()?.find(&config.target)?;
    let mut recorder = MacRecorder::new(&config, found.size, sound::open, on_event)?;
    let (sink, pictures) = (recorder.sink.clone(), recorder.pictures.clone());
    let bell = recorder.bell.clone();
    recorder.run("capture video", move |ready| {
        screen::run(&config, &sink, &pictures, &bell, found, ready)
    })?;
    Ok(Box::new(recorder))
}

impl MacRecorder {
    /// Everything but the thread that brings the pictures.
    pub fn new(
        config: &CaptureConfig,
        source: (u32, u32),
        open: sound::Open,
        on_event: OnEvent,
    ) -> Result<Self, CaptureError> {
        let sink = Arc::new(Sink::new(config, on_event));
        let pictures = Pictures::new(config, sink.clone(), plan::recorded_size(config, source))?;
        let mut recorder = Self {
            sink: sink.clone(),
            pictures: Arc::new(pictures),
            bell: Arc::default(),
            sounds: Arc::default(),
            threads: Vec::new(),
        };
        let (config, own_sink, sounds) = (config.clone(), sink.clone(), recorder.sounds.clone());
        let sound = recorder.run("capture sound", move |ready| {
            sounds.run(&config, &own_sink, open, ready)
        })?;
        let streams: Vec<StreamInfo> = std::iter::once(recorder.pictures.stream())
            .chain(sound)
            .collect();
        sink.begin(recorder.pictures.kind(), streams);
        Ok(recorder)
    }

    /// Starts a thread and waits until it says that it works.
    pub fn run<T: Send + 'static>(
        &mut self,
        name: &str,
        work: impl FnOnce(Ready<T>) + Send + 'static,
    ) -> Result<T, CaptureError> {
        let (ready, answer) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || work(ready));
        self.threads
            .push(thread.map_err(|error| CaptureError::Other(error.to_string()))?);
        answer
            .recv()
            .unwrap_or_else(|_| Err(CaptureError::Other(format!("{name} ended at once"))))
    }
}

impl Recorder for MacRecorder {
    fn save_replay(&self, seconds: Option<f32>, path: &Path) -> Result<Saved, CaptureError> {
        self.sounds.catch_up();
        self.sink.save_replay(seconds, path)
    }

    fn start_recording(&self, path: &Path) -> Result<(), CaptureError> {
        self.sink.start_recording(path)
    }

    fn pause_recording(&self, paused: bool) -> Result<(), CaptureError> {
        if paused {
            self.sounds.catch_up();
        }
        self.sink.pause_recording(paused)
    }

    fn stop_recording(&self) -> Result<Saved, CaptureError> {
        self.sounds.catch_up();
        self.sink.stop_recording()
    }

    fn screenshot(&self, path: &Path) -> Result<(), CaptureError> {
        let picture = self.pictures.last();
        let picture =
            picture.ok_or_else(|| CaptureError::Other("there is no picture right now".into()))?;
        screenshot::write(&picture.0, path)
    }

    fn mute(&self, role: AudioRole, muted: bool) {
        self.sounds.mute(role, muted);
    }

    fn stats(&self) -> CaptureStats {
        self.sink.stats()
    }
}

impl Drop for MacRecorder {
    fn drop(&mut self) {
        self.bell.end();
        self.sounds.stop();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        self.pictures.end();
    }
}
