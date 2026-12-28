//! Keeps gpu-screen-recorder running and hands what it encodes to the sink.

use super::{
    info::Info,
    matroska::{Found, Kind, Reader, Track},
    order::{self, Inputs, Next, Sound, Source},
    program::{self, Program},
    screens::{monitors, place_of, X11},
};
use crate::{
    sink::Sink,
    size::{output, Rect},
    units::start_codes,
    CaptureError,
};
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, EncoderKind, Target};
use snapclutch_replay::{AudioCodec, Packet, StreamInfo, Time};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, ChildStderr, ChildStdout, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::SyncSender,
        Condvar, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const SECOND: Time = 1_000_000_000;
/// Between two looks at the window, the sounds and whether anything still comes.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// It sends pictures even if nothing moves, so this is a driver that hangs.
const SILENCE: Time = 10 * SECOND;
/// How often it may fail in a row.
const ATTEMPTS: u32 = 5;
/// A game that replaces its window has this long.
const WINDOW_PATIENCE: Duration = Duration::from_secs(10);
/// One block of silence for AAC with two channels, as FFmpeg's encoder makes it.
const SILENT: [u8; 6] = [0x21, 0x10, 0x04, 0x60, 0x8C, 0x1C];

pub type Ready = SyncSender<Result<(), CaptureError>>;

pub struct Session {
    pub config: CaptureConfig,
    pub sink: Sink,
    pub program: Program,
    info: Info,
    encoder: EncoderKind,
    muted: [AtomicBool; 4],
    control: Mutex<Control>,
    changed: Condvar,
    current: Mutex<Option<Aim>>,
    /// Time of the latest packet.
    newest: Mutex<Time>,
    news: Condvar,
    epoch: Instant,
    /// What the user was told already.
    told: Mutex<HashSet<String>>,
}

#[derive(Default)]
struct Control {
    stop: bool,
    /// It was asked to end so that it can start with something else.
    again: bool,
    child: Option<Child>,
}

/// What one run of the program records.
#[derive(Clone)]
struct Aim {
    source: Source,
    size: Option<(u32, u32)>,
    sounds: Vec<Sound>,
    /// Names under which the game and the chosen programs were asked for.
    names: Vec<String>,
}

fn index(role: AudioRole) -> usize {
    match role {
        AudioRole::Game => 0,
        AudioRole::Mic => 1,
        AudioRole::System => 2,
        AudioRole::App => 3,
    }
}

impl Session {
    pub fn new(
        config: CaptureConfig,
        sink: Sink,
        program: Program,
        info: Info,
    ) -> Result<Self, CaptureError> {
        let encoder = order::encoder(&config, &info).map_err(CaptureError::NoEncoder)?;
        Ok(Self {
            config,
            sink,
            program,
            info,
            encoder,
            muted: Default::default(),
            control: Mutex::default(),
            changed: Condvar::new(),
            current: Mutex::default(),
            newest: Mutex::new(0),
            news: Condvar::new(),
            epoch: Instant::now(),
            told: Mutex::default(),
        })
    }

    /// Never zero, because that means nothing yet.
    fn now(&self) -> Time {
        SECOND + self.epoch.elapsed().as_nanos() as Time
    }

    pub fn mute(&self, role: AudioRole, muted: bool) {
        self.muted[index(role)].store(muted, Relaxed);
    }

    pub fn source(&self) -> Option<Source> {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .map(|aim| aim.source.clone())
    }

    /// Waits until everything that was seen and heard up to now is in the replay.
    pub fn catch_up(&self) {
        if self.control.lock().unwrap().stop {
            return;
        }
        let time = self.now();
        let newest = self.newest.lock().unwrap();
        // An older muxer collects a second.
        let patience = Duration::from_millis(1300);
        let _ = self
            .news
            .wait_timeout_while(newest, patience, |newest| *newest < time);
    }

    fn tell(&self, text: String) {
        if self.told.lock().unwrap().insert(text.clone()) {
            self.sink.warn(text);
        }
    }

    fn game(&self) -> Option<u32> {
        self.config.game_process.or(match self.config.target {
            Target::Window { process, .. } if process != 0 => Some(process),
            _ => None,
        })
    }

    /// Looks at what is there now.
    fn aim(&self) -> Result<Aim, CaptureError> {
        let (source, shape) = self.find_source()?;
        let size = shape.map(|(width, height)| {
            output(
                width,
                height,
                self.config.height,
                order::limit(self.config.codec),
            )
        });
        let mut inputs = Inputs {
            programs: self.info.program_sound,
            ..Inputs::default()
        };
        if self.config.audio.iter().any(|track| track.enabled) {
            let command = self.program.command(&["--list-audio-devices".into()]);
            let answer = program::ask(command, Duration::from_secs(5));
            inputs.devices =
                answer.map_or_else(|_| Vec::new(), |answer| super::info::devices(&answer.text));
        }
        if self.wants_programs() {
            inputs.players = program::who_plays();
        }
        inputs.game = self.game_names(&inputs);
        let names = self.names(&inputs);
        let (sounds, warnings) = order::sounds(&self.config.audio, &inputs);
        warnings.into_iter().for_each(|text| self.tell(text));
        // Without a track of its own, the game is heard with everything else.
        let own = |track: &&AudioTrackConfig| track.enabled && track.role != AudioRole::Game;
        for track in self.config.audio.iter().filter(own) {
            let program = track.program.as_deref().unwrap_or_default();
            let is_there = sounds.iter().any(|sound| sound.role == track.role);
            let problem = (!is_there).then(|| "there is nothing to record it from".to_owned());
            self.sink.sound(track.role, program, problem);
        }
        Ok(Aim {
            source,
            size,
            sounds,
            names,
        })
    }

    fn wants_programs(&self) -> bool {
        let of_program = |role| matches!(role, AudioRole::Game | AudioRole::App);
        let mut wanted = self.config.audio.iter().filter(|track| track.enabled);
        self.info.program_sound
            && (self.game().is_some() || wanted.any(|track| of_program(track.role)))
    }

    fn game_names(&self, inputs: &Inputs) -> Vec<String> {
        let Some(game) = self.game() else {
            return Vec::new();
        };
        order::names_of_game(
            &program::family(game),
            &program::names_of_process(game),
            &inputs.players,
        )
    }

    /// Of all programs that are recorded or left out.
    fn names(&self, inputs: &Inputs) -> Vec<String> {
        let mut names = inputs.game.clone();
        for track in self
            .config
            .audio
            .iter()
            .filter(|track| track.role == AudioRole::App)
        {
            names.extend(order::names_of(
                track.program.as_deref().unwrap_or_default(),
                &inputs.players,
            ));
        }
        names
    }

    fn find_source(&self) -> Result<(Source, Option<(u32, u32)>), CaptureError> {
        let known = |name: &str| self.info.monitors.iter().any(|(known, _)| known == name);
        let all = monitors();
        let main = || match all.iter().find(|monitor| monitor.primary).or(all.first()) {
            Some(main) if known(&main.id) => (
                Source::Monitor(main.id.clone()),
                Some((main.width, main.height)),
            ),
            _ => (
                Source::AnyMonitor,
                self.info.monitors.first().map(|(_, size)| *size),
            ),
        };
        match &self.config.target {
            Target::PrimaryMonitor => Ok(main()),
            Target::Monitor { id } => {
                let found = all.iter().find(|monitor| monitor.id == *id);
                let found = found.map(|monitor| (monitor.width, monitor.height));
                let found = found.or_else(|| {
                    let mut known = self.info.monitors.iter().filter(|_| all.is_empty());
                    known.find(|(name, _)| name == id).map(|(_, size)| *size)
                });
                let size = found.ok_or(CaptureError::TargetGone)?;
                Ok((Source::Monitor(id.clone()), Some(size)))
            }
            Target::Region {
                monitor,
                x,
                y,
                width,
                height,
            } => {
                if self.info.version < order::REGIONS {
                    let text = "a part of the screen needs gpu-screen-recorder 5.3 or newer";
                    return Err(CaptureError::Other(text.into()));
                }
                let found = all.iter().find(|found| found.id == *monitor);
                let found = found.ok_or(CaptureError::TargetGone)?;
                let monitor_size = (found.width, found.height);
                let part = Rect::part(*x, *y, *width, *height, monitor_size)
                    .ok_or(CaptureError::TargetGone)?;
                let place = place_of(monitor).ok_or(CaptureError::TargetGone)?;
                Ok((
                    order::region(part, monitor_size, place),
                    Some((part.width(), part.height())),
                ))
            }
            Target::Window { window, process } if !self.info.wayland => {
                let x11 = X11::connect().ok_or(CaptureError::TargetGone)?;
                let window = *window as u32;
                let found = x11
                    .size(window)
                    .filter(|_| window != 0)
                    .map(|size| (window, size));
                let found = found.or_else(|| x11.window_of(&program::family(*process)));
                let (window, size) = found.ok_or(CaptureError::TargetGone)?;
                Ok((Source::Window(window), Some(size)))
            }
            Target::Window { process, .. } if self.info.portal => {
                Ok((Source::Portal(self.memory_of(*process)), None))
            }
            Target::Window { .. } => {
                self.tell(
                    "This desktop cannot record a single window, so the whole screen is recorded"
                        .into(),
                );
                Ok(main())
            }
        }
    }

    /// Each game has a file of its own, so that the desktop asks once per game and not once per start.
    fn memory_of(&self, process: u32) -> Option<PathBuf> {
        if self.program.is_flatpak() {
            // It cannot see our folder and remembers the last answer in its own.
            return None;
        }
        let names = program::names_of_process(process);
        let name = names.first()?.rsplit(['/', '\\']).next()?;
        let name: String = name
            .chars()
            .filter(|c| c.is_alphanumeric() || "-_. ".contains(*c))
            .collect();
        Some(super::hardware::state_folder()?.join("windows").join(name))
    }

    /// Runs until somebody stops it or it cannot go on.
    pub fn run(&self, ready: Ready) {
        let mut ready = Some(ready);
        let mut failures = 0;
        let mut lost_since: Option<Instant> = None;
        let mut words = String::new();
        let error = loop {
            let started = Instant::now();
            let next = match self.aim() {
                Ok(aim) => {
                    let result = self.record(aim, &mut ready, &mut words);
                    if self.control.lock().unwrap().stop {
                        return;
                    }
                    result.unwrap_or_else(Next::GiveUp)
                }
                Err(CaptureError::TargetGone) if ready.is_none() => Next::LookForWindow,
                Err(error) => Next::GiveUp(error),
            };
            let pause = match next {
                Next::GiveUp(error) => break error,
                Next::LookForWindow => {
                    let is_there = match self.config.target {
                        Target::Window { process, .. } => program::runs(process),
                        _ => false,
                    };
                    if started.elapsed() > WINDOW_PATIENCE {
                        // There was a window in between, so this is another one that closed.
                        lost_since = None;
                    }
                    let since = *lost_since.get_or_insert_with(Instant::now);
                    if !is_there || since.elapsed() > WINDOW_PATIENCE {
                        break CaptureError::TargetGone;
                    }
                    Duration::from_millis(500)
                }
                Next::Again => {
                    if started.elapsed() > Duration::from_secs(60) {
                        failures = 0;
                    }
                    failures += 1;
                    if ready.is_some() || failures > ATTEMPTS {
                        break CaptureError::Other(format!("gpu-screen-recorder: {words}"));
                    }
                    Duration::from_secs(1)
                }
            };
            if self.pause(pause) {
                return;
            }
        };
        match ready {
            Some(ready) => _ = ready.send(Err(error)),
            None => self.sink.stopped(error),
        }
    }

    /// `true` when everything has to end.
    fn pause(&self, length: Duration) -> bool {
        let control = self.control.lock().unwrap();
        self.changed
            .wait_timeout_while(control, length, |control| !control.stop)
            .unwrap()
            .0
            .stop
    }

    /// One run of the program, from its start to its end.
    fn record(
        &self,
        aim: Aim,
        ready: &mut Option<Ready>,
        words: &mut String,
    ) -> Result<Next, CaptureError> {
        let order = order::recording(
            &self.config,
            self.info.version,
            &aim.source,
            aim.size,
            self.encoder,
            &aim.sounds,
        );
        let mut command = self.program.command(&order);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let (pipe, errors) = {
            let mut control = self.control.lock().unwrap();
            if control.stop {
                return Ok(Next::Again);
            }
            let start = command.spawn();
            let mut child = start.map_err(|error| CaptureError::Other(error.to_string()))?;
            let pipes = (child.stdout.take(), child.stderr.take());
            control.again = false;
            control.child = Some(child);
            pipes
        };
        let errors = errors.map(listen);
        let is_window = matches!(aim.source, Source::Window(_));
        let result = pipe.map(|pipe| self.read(pipe, aim, ready));

        *self.current.lock().unwrap() = None;
        let mut control = self.control.lock().unwrap();
        // It stays there until now, so that others can still end it.
        let child = control.child.take();
        let again = std::mem::take(&mut control.again) || control.stop;
        drop(control);
        let code = child.and_then(|mut child| {
            // The stream can also end because it made no sense.
            program::interrupt(&child);
            program::end(&mut child, Duration::from_secs(3))
        });
        let errors = errors
            .and_then(|errors| errors.join().ok())
            .unwrap_or_default();
        *words = program::last_words(&errors);
        let began = ready.is_none();
        if again {
            return Ok(Next::Again);
        }
        if let Some(Err(error)) = result {
            return Err(error);
        }
        let next = order::next(code, words.clone(), is_window, began);
        if next == Next::Again && began {
            self.tell(format!("gpu-screen-recorder started again: {words}"));
        }
        Ok(next)
    }

    /// Reads the stream to its end.
    fn read(
        &self,
        pipe: ChildStdout,
        aim: Aim,
        ready: &mut Option<Ready>,
    ) -> Result<(), CaptureError> {
        use std::os::fd::AsRawFd;
        // Room for a large key frame, so that the program never waits for us. It works without it.
        unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETPIPE_SZ, 1 << 20) };
        let mut reader = Reader::new(BufReader::with_capacity(256 << 10, pipe));
        let roles: Vec<usize> = aim.sounds.iter().map(|sound| index(sound.role)).collect();
        let length = SECOND / self.config.fps.max(1) as Time;
        let mut rates: Vec<(Time, Time)> = Vec::new();
        let mut offset = None;
        while let Ok(next) = reader.next() {
            match next {
                Found::Tracks(tracks) => {
                    let streams = self.streams(tracks, &aim.sounds)?;
                    rates = tracks.iter().map(|track| self.sound_times(track)).collect();
                    self.sink.begin(self.encoder, streams);
                    *self.current.lock().unwrap() = Some(aim.clone());
                    *self.newest.lock().unwrap() = self.now();
                    if let Some(ready) = ready.take() {
                        let _ = ready.send(Ok(()));
                    }
                }
                Found::Block {
                    track,
                    time,
                    key,
                    data,
                } => {
                    let mut newest = self.newest.lock().unwrap();
                    // The first thing that arrives was only just recorded. After a new start the clock must
                    // not run backwards.
                    let offset = *offset
                        .get_or_insert_with(|| (self.now() - time).max(*newest + length - time));
                    let (late, block) = rates[track];
                    let pts = time + offset - late;
                    *newest = (*newest).max(time + offset);
                    drop(newest);
                    let packet = |data| Packet {
                        stream: track,
                        pts,
                        dts: pts,
                        duration: if track == 0 { length } else { block },
                        key: key || track > 0,
                        data,
                    };
                    let is_muted = track > 0 && self.muted[roles[track - 1]].load(Relaxed);
                    if is_muted {
                        self.sink.push(packet(&SILENT));
                    } else if track > 0 || self.is_av1() || start_codes(data) {
                        self.sink.push(packet(data));
                    } else {
                        self.sink.dropped();
                    }
                    self.news.notify_all();
                }
            }
        }
        Ok(())
    }

    fn is_av1(&self) -> bool {
        self.config.codec == snapclutch_core::Codec::Av1
    }

    /// How much a sound is stamped too late, and the length of its blocks.
    fn sound_times(&self, track: &Track) -> (Time, Time) {
        match track.kind {
            Kind::Video { .. } => (0, 0),
            Kind::Aac { rate, .. } => (
                order::sound_delay(self.info.version, rate),
                1024 * SECOND / rate.max(1) as Time,
            ),
        }
    }

    fn streams(&self, tracks: &[Track], sounds: &[Sound]) -> Result<Vec<StreamInfo>, CaptureError> {
        let wrong = || {
            CaptureError::Other(
                "gpu-screen-recorder sent other tracks than it was asked for".into(),
            )
        };
        let (video, audio) = tracks.split_first().ok_or_else(wrong)?;
        if audio.len() != sounds.len() {
            return Err(wrong());
        }
        let Kind::Video {
            codec,
            width,
            height,
        } = video.kind
        else {
            return Err(wrong());
        };
        if codec != self.config.codec {
            return Err(wrong());
        }
        let mut streams = vec![StreamInfo::Video {
            codec,
            width,
            height,
            fps: self.config.fps,
            headers: video.headers.clone(),
            hdr: false,
        }];
        for (track, sound) in audio.iter().zip(sounds) {
            let Kind::Aac { rate, channels } = track.kind else {
                return Err(wrong());
            };
            streams.push(StreamInfo::Audio {
                role: sound.role,
                name: sound.title.clone(),
                rate,
                channels,
                codec: AudioCodec::Aac,
                headers: track.headers.clone(),
            });
        }
        Ok(streams)
    }

    /// Looks from time to time whether the program should record something else. It cannot be told while it
    /// runs, so it starts again, which costs the replay less than a second.
    pub fn watch(&self) {
        let x11 = (!self.info.wayland && matches!(self.config.target, Target::Window { .. }))
            .then(X11::connect)
            .flatten();
        let mut larger = 0;
        // Names are looked for less and less often, because each time costs a little.
        let (mut wait, mut left) = (2u32, 2u32);
        while !self.pause(LOOK_EVERY) {
            let Some(aim) = self.current.lock().unwrap().clone() else {
                continue;
            };
            if self.now() - *self.newest.lock().unwrap() > SILENCE {
                self.again();
                continue;
            }
            if self.sink.is_recording() {
                continue;
            }
            larger = if self.has_grown(&aim, x11.as_ref()) {
                larger + 1
            } else {
                0
            };
            if larger > 1 {
                larger = 0;
                self.again();
                continue;
            }
            left -= 1;
            if left == 0 && self.wants_programs() {
                wait = (wait * 2).min(256);
                left = wait;
                if self.has_new_names(&aim) {
                    self.again();
                }
            }
            left = left.max(1);
        }
    }

    /// Games open with a small window or a picture of their logo. A replay in that size would be useless.
    fn has_grown(&self, aim: &Aim, x11: Option<&X11>) -> bool {
        const LARGER: f64 = 1.5;
        let (Some(x11), Source::Window(window), Some(now)) = (x11, &aim.source, aim.size) else {
            return false;
        };
        let Some((width, height)) = x11.size(*window) else {
            return false;
        };
        let wanted = output(
            width,
            height,
            self.config.height,
            order::limit(self.config.codec),
        );
        let area = |(width, height): (u32, u32)| width as f64 * height as f64;
        area(wanted) >= area(now) * LARGER
    }

    fn has_new_names(&self, aim: &Aim) -> bool {
        let mut inputs = Inputs {
            players: program::who_plays(),
            ..Inputs::default()
        };
        inputs.game = self.game_names(&inputs);
        let is_known = |name: &String| {
            aim.names
                .iter()
                .any(|known| known.eq_ignore_ascii_case(name))
        };
        !self.names(&inputs).iter().all(is_known)
    }

    fn again(&self) {
        let mut control = self.control.lock().unwrap();
        let was_asked = std::mem::replace(&mut control.again, true);
        if let Some(child) = &mut control.child {
            if was_asked {
                // It did not listen.
                let _ = child.kill();
            } else {
                program::interrupt(child);
            }
        }
    }

    /// Ends the program and both threads.
    pub fn stop(&self, threads: Vec<JoinHandle<()>>) {
        {
            let mut control = self.control.lock().unwrap();
            control.stop = true;
            if let Some(child) = &control.child {
                program::interrupt(child);
            }
        }
        self.changed.notify_all();
        let until = Instant::now() + Duration::from_secs(3);
        while !threads.iter().all(JoinHandle::is_finished) {
            if Instant::now() > until {
                if let Some(child) = &mut self.control.lock().unwrap().child {
                    let _ = child.kill();
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        for thread in threads {
            let _ = thread.join();
        }
    }
}

/// Keeps the end of what the program says. Somebody has to read it, or it would wait.
fn listen(pipe: ChildStderr) -> JoinHandle<String> {
    std::thread::spawn(move || {
        const MOST: usize = 4096;
        let mut said = String::new();
        let mut pipe = BufReader::new(pipe);
        let mut line = Vec::new();
        while pipe
            .read_until(b'\n', &mut line)
            .is_ok_and(|length| length > 0)
        {
            said.push_str(&String::from_utf8_lossy(&line));
            line.clear();
            if said.len() > 2 * MOST {
                let mut cut = said.len() - MOST;
                while !said.is_char_boundary(cut) {
                    cut += 1;
                }
                said.drain(..cut);
            }
        }
        said
    })
}
