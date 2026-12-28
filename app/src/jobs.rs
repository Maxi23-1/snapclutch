//! Work that takes a while: exports, downloads, imports. One queue, as many at once as the computer
//! takes, and fewer while a game runs.

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    util::{lock, new_id, Id},
};
use serde::Serialize;
use snapclutch_media::Cancel;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::AppHandle;

/// Finished jobs that are still listed.
const MOST_FINISHED: usize = 30;
/// How often the window hears about progress.
const NEWS_EVERY: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Export,
    Fit,
    Download,
    Tools,
    /// A long replay that is being written. It is never in the queue.
    Save,
}

impl JobKind {
    /// Waits for the network instead of keeping the computer busy.
    fn is_light(self) -> bool {
        matches!(self, Self::Download | Self::Tools)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    fn is_over(self) -> bool {
        !matches!(self, Self::Waiting | Self::Running)
    }
}

/// `Job` of the window.
#[derive(Clone, Debug, Serialize)]
pub struct Job {
    id: Id,
    kind: JobKind,
    title: String,
    state: JobState,
    progress: f32,
    left: Option<f32>,
    files: Vec<PathBuf>,
    clips: Vec<Id>,
    quality: Option<f32>,
    error: Option<AppError>,
}

impl Job {
    fn new(kind: JobKind, title: String) -> Self {
        Self {
            id: new_id(),
            kind,
            title,
            state: JobState::Waiting,
            progress: 0.0,
            left: None,
            files: Vec::new(),
            clips: Vec::new(),
            quality: None,
            error: None,
        }
    }

    fn end(&mut self, result: Result<Finished>) {
        self.left = None;
        match result {
            Ok(finished) => {
                self.state = JobState::Done;
                self.progress = 1.0;
                self.files = finished.files;
                self.clips = finished.clips;
                self.quality = finished.quality;
            }
            Err(error) if error.kind == Kind::Cancelled => self.state = JobState::Cancelled,
            Err(error) => {
                self.state = JobState::Failed;
                self.error = Some(error);
            }
        }
    }
}

/// What came out of a job.
#[derive(Clone, Debug, Default)]
pub struct Finished {
    pub files: Vec<PathBuf>,
    pub clips: Vec<Id>,
    /// 0 to 100, if it was measured.
    pub quality: Option<f32>,
}

/// What a job gets to work with.
pub struct Tracker {
    id: Id,
    handle: AppHandle,
    pub cancel: Cancel,
    pace: Mutex<Pace>,
}

impl Tracker {
    fn new(id: Id, handle: AppHandle, cancel: Cancel) -> Self {
        Self {
            id,
            handle,
            cancel,
            pace: Mutex::new(Pace::new(Instant::now())),
        }
    }

    /// From 0 to 1. Cheap enough to call all the time.
    pub fn progress(&self, progress: f32) {
        let mut pace = lock(&self.pace);
        if !pace.is_due(Instant::now()) {
            return;
        }
        let left = pace.left(progress, Instant::now());
        drop(pace);
        app::with(&self.handle, |app| {
            app.change_job(&self.id, |job| {
                job.progress = progress.clamp(0.0, 1.0).max(job.progress);
                job.left = left;
            })
        });
    }
}

/// Guesses the time that is left.
struct Pace {
    start: Instant,
    told: Option<Instant>,
}

impl Pace {
    fn new(start: Instant) -> Self {
        Self { start, told: None }
    }

    fn is_due(&mut self, now: Instant) -> bool {
        let is_due = self.told.is_none_or(|told| now - told >= NEWS_EVERY);
        if is_due {
            self.told = Some(now);
        }
        is_due
    }

    /// Seconds. `None` while a guess would jump around.
    fn left(&self, progress: f32, now: Instant) -> Option<f32> {
        let elapsed = (now - self.start).as_secs_f32();
        (elapsed > 1.0 && progress > 0.02).then(|| elapsed * (1.0 - progress.min(1.0)) / progress)
    }
}

type Work = Box<dyn FnOnce(&App, &Tracker) -> Result<Finished> + Send>;

#[derive(Default)]
struct State {
    list: Vec<Job>,
    waiting: VecDeque<(Id, bool, Work)>,
    cancels: HashMap<Id, Cancel>,
    /// How many of the heavy and of the light ones run.
    heavy: usize,
    light: usize,
    game: bool,
}

#[derive(Default)]
pub struct Jobs(Mutex<State>);

/// How many may run at once.
fn most(is_light: bool, threads: usize, game: bool) -> usize {
    match (is_light, game) {
        (true, false) => 3,
        // Encoding takes everything it can get, so two only pay off with many cores.
        (false, false) if threads >= 16 => 2,
        _ => 1,
    }
}

impl State {
    /// Takes the next job that may start.
    fn next(&mut self, threads: usize) -> Option<(Id, bool, Work)> {
        let at = self.waiting.iter().position(|(_, is_light, _)| {
            let running = if *is_light { self.light } else { self.heavy };
            running < most(*is_light, threads, self.game)
        })?;
        let next = self.waiting.remove(at)?;
        *self.running(next.1) += 1;
        Some(next)
    }

    fn running(&mut self, is_light: bool) -> &mut usize {
        if is_light {
            &mut self.light
        } else {
            &mut self.heavy
        }
    }

    fn tidy(&mut self) {
        let over = self.list.iter().filter(|job| job.state.is_over()).count();
        let mut extra = over.saturating_sub(MOST_FINISHED);
        self.list.retain(|job| {
            let goes = job.state.is_over() && extra > 0;
            extra -= usize::from(goes);
            !goes
        });
    }
}

impl Jobs {
    pub fn list(&self) -> Vec<Job> {
        lock(&self.0).list.clone()
    }

    pub fn is_busy(&self) -> bool {
        lock(&self.0).list.iter().any(|job| !job.state.is_over())
    }

    /// Whether this one waits or runs.
    pub fn goes_on(&self, id: &str) -> bool {
        let state = lock(&self.0);
        state
            .list
            .iter()
            .any(|job| job.id == id && !job.state.is_over())
    }

    /// Videos and downloads that would be lost now.
    pub fn unfinished(&self) -> usize {
        let is_lost = |job: &&Job| job.kind != JobKind::Tools && !job.state.is_over();
        lock(&self.0).list.iter().filter(is_lost).count()
    }

    /// What runs goes on; only less is started.
    pub fn game_runs(&self, on: bool) {
        lock(&self.0).game = on;
    }

    pub fn cancel_all(&self) {
        let mut state = lock(&self.0);
        state.waiting.clear();
        state.cancels.values().for_each(Cancel::cancel);
    }

    /// Waits until nothing runs any more, so that cancelled work can clean up behind itself. Not for ever: a
    /// disk or a website may not answer.
    pub fn settle(&self, most: Duration) {
        let start = Instant::now();
        let is_running = || {
            let state = lock(&self.0);
            state.heavy + state.light > 0
        };
        while is_running() && start.elapsed() < most {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

impl App {
    pub fn start_job(
        &self,
        kind: JobKind,
        title: impl Into<String>,
        work: impl FnOnce(&App, &Tracker) -> Result<Finished> + Send + 'static,
    ) -> Id {
        let job = Job::new(kind, title.into());
        {
            let mut state = lock(&self.jobs.0);
            state.tidy();
            state.list.push(job.clone());
            let work: Work = Box::new(work);
            state
                .waiting
                .push_back((job.id.clone(), kind.is_light(), work));
        }
        self.tell_window("job", || job.clone());
        self.start_waiting_jobs();
        job.id
    }

    pub fn start_waiting_jobs(&self) {
        let threads = std::thread::available_parallelism().map_or(2, usize::from);
        loop {
            let (cancel, (id, is_light, work)) = {
                let mut state = lock(&self.jobs.0);
                let Some(next) = state.next(threads) else {
                    return;
                };
                let cancel = Cancel::default();
                state.cancels.insert(next.0.clone(), cancel.clone());
                (cancel, next)
            };
            let handle = self.handle.clone();
            crate::util::aside("job", move || {
                snapclutch_playback::work_quietly();
                app::with(&handle, |app| {
                    app.stop_forecasting();
                    app.work_off(id, is_light, cancel, work);
                    app.start_waiting_jobs();
                    app.go_on_forecasting();
                })
            });
        }
    }

    /// Shows work that goes on elsewhere and does not wait for its turn.
    pub fn show_job(&self, kind: JobKind, title: String) -> Tracker {
        let mut job = Job::new(kind, title);
        job.state = JobState::Running;
        {
            let mut state = lock(&self.jobs.0);
            state.tidy();
            state.list.push(job.clone());
        }
        let tracker = Tracker::new(job.id.clone(), self.handle.clone(), Cancel::default());
        self.tell_window("job", || job);
        tracker
    }

    pub fn end_shown_job(&self, job: &Tracker, result: Result<Id>) {
        let finished = result.map(|clip| Finished {
            clips: vec![clip],
            ..Finished::default()
        });
        self.change_job(&job.id, |job| job.end(finished));
    }

    fn work_off(&self, id: Id, is_light: bool, cancel: Cancel, work: Work) {
        self.change_job(&id, |job| job.state = JobState::Running);
        let tracker = Tracker::new(id.clone(), self.handle.clone(), cancel);
        let result = work(self, &tracker);
        {
            let mut state = lock(&self.jobs.0);
            state.cancels.remove(&id);
            *state.running(is_light) -= 1;
        }
        self.change_job(&id, |job| job.end(result));
    }

    fn change_job(&self, id: &str, change: impl FnOnce(&mut Job)) {
        let changed = {
            let mut state = lock(&self.jobs.0);
            let job = state.list.iter_mut().find(|job| job.id == id);
            job.map(|job| {
                change(job);
                job.clone()
            })
        };
        if let Some(job) = changed {
            self.tell_window("job", || job);
        }
    }

    pub fn cancel_job(&self, id: &str) {
        let was_waiting = {
            let mut state = lock(&self.jobs.0);
            if let Some(cancel) = state.cancels.get(id) {
                cancel.cancel();
            }
            let before = state.waiting.len();
            state.waiting.retain(|(waiting, ..)| waiting != id);
            state.waiting.len() < before
        };
        if was_waiting {
            self.change_job(id, |job| job.state = JobState::Cancelled);
        }
    }

    /// Takes a finished one off the list.
    pub fn dismiss_job(&self, id: &str) {
        let mut state = lock(&self.jobs.0);
        state
            .list
            .retain(|job| job.id != id || !job.state.is_over());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Work {
        Box::new(|_, _| Ok(Finished::default()))
    }

    #[test]
    fn the_queue_respects_its_limits() {
        let mut state = State::default();
        for (id, is_light) in [("a", false), ("b", false), ("c", true), ("d", true)] {
            state.waiting.push_back((id.into(), is_light, work()));
        }
        let next = |state: &mut State| state.next(8).map(|(id, ..)| id);
        // One export at a time on eight threads, but downloads go past it.
        assert_eq!(next(&mut state).as_deref(), Some("a"));
        assert_eq!(next(&mut state).as_deref(), Some("c"));
        state.game = true;
        assert_eq!(next(&mut state), None);
        *state.running(false) -= 1;
        assert_eq!(next(&mut state).as_deref(), Some("b"));
        state.game = false;
        assert_eq!(next(&mut state).as_deref(), Some("d"));
        assert_eq!(next(&mut state), None);
    }

    #[test]
    fn work_that_ends_is_waited_for() {
        let jobs = Jobs::default();
        let mut job = Job::new(JobKind::Export, "a".into());
        job.state = JobState::Running;
        let id = job.id.clone();
        {
            let mut state = lock(&jobs.0);
            state.list.push(job);
            state.list.push(Job::new(JobKind::Tools, String::new()));
            state.heavy = 1;
        }
        assert!(jobs.goes_on(&id) && jobs.unfinished() == 1);
        let start = Instant::now();
        jobs.settle(Duration::from_millis(60));
        assert!(start.elapsed() >= Duration::from_millis(60));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                let mut state = lock(&jobs.0);
                state.heavy = 0;
                state.list[0].state = JobState::Cancelled;
            });
            jobs.settle(Duration::from_secs(20));
        });
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(!jobs.goes_on(&id) && jobs.unfinished() == 0);
    }

    #[test]
    fn strong_computers_do_two_exports() {
        assert_eq!(most(false, 16, false), 2);
        assert_eq!(most(false, 16, true), 1);
        assert_eq!(most(false, 4, false), 1);
    }

    #[test]
    fn the_time_left_is_a_fair_guess() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
        assert_eq!(pace.left(0.5, at(0.5)), None);
        assert_eq!(pace.left(0.01, at(5.0)), None);
        assert!((pace.left(0.25, at(10.0)).unwrap() - 30.0).abs() < 0.01);
        assert_eq!(pace.left(1.0, at(10.0)), Some(0.0));
        assert!(pace.is_due(at(1.0)) && !pace.is_due(at(1.01)) && pace.is_due(at(1.2)));
    }
}
