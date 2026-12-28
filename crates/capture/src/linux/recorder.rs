use super::{
    order::{self, Source},
    program,
    session::Session,
};
use crate::{sink::Sink, CaptureError, OnEvent, Recorder, Saved, Snapshot};
use snapclutch_core::{AudioRole, CaptureConfig, CaptureStats};
use std::{
    path::Path,
    sync::{mpsc::sync_channel, Arc, Mutex},
    thread::JoinHandle,
    time::Duration,
};

/// The desktop may have to ask the user first.
const PATIENCE: Duration = Duration::from_secs(120);

struct LinuxRecorder {
    session: Arc<Session>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

pub fn start(config: CaptureConfig, on_event: OnEvent) -> Result<Box<dyn Recorder>, CaptureError> {
    let (program, info) = program::known()?;
    let sink = Sink::new(&config, on_event);
    let session = Arc::new(Session::new(config, sink, program, info)?);
    // From here on every way out stops the threads.
    let recorder = LinuxRecorder {
        session: session.clone(),
        threads: Mutex::default(),
    };
    let (ready, started) = sync_channel(1);
    let own = session.clone();
    recorder.spawn("capture", move || own.run(ready))?;
    match started.recv_timeout(PATIENCE) {
        Ok(result) => result?,
        Err(_) => return Err(CaptureError::NotAllowed("screen".into())),
    }
    recorder.spawn("capture watch", move || session.watch())?;
    Ok(Box::new(recorder))
}

impl LinuxRecorder {
    fn spawn(&self, name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), CaptureError> {
        let thread = std::thread::Builder::new().name(name.into()).spawn(work);
        self.threads
            .lock()
            .unwrap()
            .push(thread.map_err(|error| CaptureError::Other(error.to_string()))?);
        Ok(())
    }
}

impl Recorder for LinuxRecorder {
    fn snapshot(&self, seconds: Option<f32>) -> Result<Snapshot, CaptureError> {
        self.session.catch_up();
        self.session.sink.snapshot(seconds)
    }

    fn end_capture(&self) {
        let threads = std::mem::take(&mut *self.threads.lock().unwrap());
        self.session.stop(threads);
    }

    fn start_recording(&self, path: &Path) -> Result<(), CaptureError> {
        self.session.sink.start_recording(path)
    }

    fn pause_recording(&self, paused: bool) -> Result<(), CaptureError> {
        if paused {
            self.session.catch_up();
        }
        self.session.sink.pause_recording(paused)
    }

    fn stop_recording(&self) -> Result<Saved, CaptureError> {
        self.session.catch_up();
        self.session.sink.stop_recording()
    }

    /// The program takes pictures too, in the full size of the source. The recording goes on meanwhile.
    fn screenshot(&self, path: &Path) -> Result<(), CaptureError> {
        let other = CaptureError::Other;
        let source = self.session.source();
        let source = source.ok_or_else(|| other("there is no picture right now".into()))?;
        // It decides by the end of the name what to write.
        let part = path.with_extension("part.png");
        let order = order::screenshot(&self.session.config, &source, &part.to_string_lossy());
        let patience = match source {
            Source::Portal(_) => Duration::from_secs(30),
            _ => Duration::from_secs(10),
        };
        let answer = program::ask(self.session.program.command(&order), patience)
            .map_err(|error| other(error.to_string()))?;
        if answer.code != Some(0) || !part.exists() {
            let _ = std::fs::remove_file(&part);
            let words = program::last_words(&answer.errors);
            return Err(other(format!(
                "gpu-screen-recorder took no picture: {words}"
            )));
        }
        std::fs::rename(&part, path).map_err(|error| other(error.to_string()))
    }

    fn mute(&self, role: AudioRole, muted: bool) {
        self.session.mute(role, muted);
    }

    fn stats(&self) -> CaptureStats {
        self.session.sink.stats()
    }
}

impl Drop for LinuxRecorder {
    fn drop(&mut self) {
        self.end_capture();
    }
}
