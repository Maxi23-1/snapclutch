//! Runs the game again and again, alone and next to each recorder, and writes down what happened.

use crate::{
    args::Args,
    clip, computer,
    game::{Played, Ready},
    meter::{running, Meter, Program},
    recorders::{self, programs, Automatic, Manual, Setting, AUTOMATIC},
    report,
    results::{Plan, Recorder, Results, Scene, Slot, Usage, GAME, OTHERS},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{channel, Receiver},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::GetCurrentProcess,
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

/// How long the game goes on after the measurement, while a clip is saved.
const SAVING: f64 = 3.0;
/// Starting and ending the game, looking at the processes. Measured, only for the estimate.
const AROUND: f64 = 2.6;
/// The same for a recorder.
const AROUND_RECORDER: f64 = 3.5;
/// Percent of one core that everybody else together may use.
const NOISY_CPU: f64 = 40.0;
/// Percent of the graphics card that everybody else together may use.
const NOISY_CARD: f64 = 1.5;

type Outcome<T> = Result<T, String>;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn pause(seconds: f64) {
    sleep(Duration::from_secs_f64(seconds));
}

/// The test game, as another process that is told what to do.
struct Game {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    ready: Ready,
}

impl Game {
    fn start(options: &[String]) -> Outcome<Self> {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut child = Command::new(program)
            .arg("game")
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        unsafe {
            // Only whoever is in front may decide who is next.
            let _ = AllowSetForegroundWindow(child.id());
        }
        let input = child.stdin.take().expect("it is piped");
        let output = child.stdout.take().expect("it is piped");
        let (tell, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = tell.send(line);
            }
        });
        let first = lines.recv_timeout(Duration::from_secs(20));
        let ready = first.ok().and_then(|line| serde_json::from_str(&line).ok());
        let Some(ready) = ready else {
            let _ = child.kill();
            return Err("the game did not start".into());
        };
        Ok(Self {
            child,
            input,
            lines,
            ready,
        })
    }

    fn tell(&mut self, what: &str) {
        // If it is gone, its last line says why.
        let _ = writeln!(self.input, "{what}");
    }

    fn finish(mut self) -> Outcome<Played> {
        self.tell("quit");
        let line = self.lines.recv_timeout(Duration::from_secs(15));
        if line.is_err() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        let line = line.map_err(|_| "the game ended without a result")?;
        serde_json::from_str(&line).map_err(|error| error.to_string())
    }
}

/// How the game is started for a scene.
fn options(scene: &Scene, plan: &Plan) -> Vec<String> {
    let mut options = vec![
        "--load".into(),
        scene.load.to_string(),
        "--cap".into(),
        scene.cap.to_string(),
        "--work".into(),
        plan.work.to_string(),
    ];
    if plan.behind {
        options.push("--behind".into());
    }
    options
}

/// The steps for each pixel that give the wanted time on the graphics card.
fn find_load(milliseconds: f64, plan: &Plan) -> Outcome<u32> {
    let scene = Scene {
        load: 100,
        ..Scene::default()
    };
    let mut options = options(&scene, plan);
    options.extend(["--find".into(), milliseconds.to_string()]);
    let game = Game::start(&options)?;
    pause(8.0);
    let played = game.finish()?;
    if played.closed {
        return Err("the game was closed".into());
    }
    Ok(played.load)
}

/// The three situations. Milliseconds are the share of a frame that the graphics card has to work.
const SCENES: [(&str, &str, f64, f64); 3] = [
    ("full", "Graphics card at its limit, no cap", 0.0, 8.0),
    (
        "busy",
        "About 90% busy, capped at 120 FPS",
        120.0,
        0.9 * 1000.0 / 120.0,
    ),
    (
        "light",
        "About 50% busy, capped at 120 FPS",
        120.0,
        0.5 * 1000.0 / 120.0,
    ),
];

/// The loads are kept, so that a second run on the same computer is comparable.
fn scenes(wanted: &[String], file: &Path, again: bool, plan: &Plan) -> Outcome<Vec<Scene>> {
    let known = fs::read(file).ok().filter(|_| !again);
    let mut known: Vec<Scene> = known
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut scenes = Vec::new();
    for key in wanted {
        let Some((key, name, cap, milliseconds)) = SCENES.iter().find(|scene| scene.0 == key)
        else {
            return Err(format!(
                "there is no scene {key}, only full, busy and light"
            ));
        };
        if !known.iter().any(|scene| scene.key == *key) {
            println!("Looking for the load of the scene {key} (8 s)");
            known.push(Scene {
                key: (*key).into(),
                name: (*name).into(),
                cap: *cap,
                load: find_load(*milliseconds, plan)?,
            });
        }
        scenes.extend(known.iter().find(|scene| scene.key == *key).cloned());
    }
    let text = serde_json::to_string(&known).expect("plain data");
    fs::write(file, text).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(scenes)
}

/// Whoever records next to the game in a slot.
enum Next<'a> {
    Nobody,
    Automatic(&'a mut dyn Automatic),
    Manual(&'static Manual),
}

struct Run {
    results: Results,
    folder: PathBuf,
    meter: Meter,
    programs: Vec<Program>,
    /// Where the owner's recorders put their clips.
    clips: Vec<(String, PathBuf)>,
    /// Clips to look at when nothing is measured any more, by the number of their slot.
    pending: Vec<(usize, PathBuf)>,
    /// How often something is measured until it counts.
    tries: usize,
}

impl Run {
    fn key(&self, next: &Next) -> Option<String> {
        match next {
            Next::Nobody => None,
            Next::Automatic(recorder) => Some(recorder.about().key),
            Next::Manual(recorder) => Some(recorder.program.key.into()),
        }
    }

    fn frames_file(&self, number: usize) -> PathBuf {
        self.folder.join(format!("frames-{number}.bin"))
    }

    fn save(&self) -> Outcome<()> {
        let file = self.folder.join("results.json");
        let text = serde_json::to_string_pretty(&self.results).expect("plain data");
        fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))
    }

    /// Measures until it counts, but not forever.
    fn measure(&mut self, scene: &Scene, round: usize, mut next: Next) -> Outcome<()> {
        for attempt in 1..=self.tries {
            let slot = self.once(scene, round, &mut next)?;
            let who = slot.recorder.clone().unwrap_or_else(|| "game alone".into());
            println!(
                "{:3}  {:6} {who:16} {:7.1} FPS  1% low {:6.1}  stutter {:5.2} ms  {:5.1} W  {}",
                slot.number,
                scene.key,
                slot.frames.fps,
                slot.frames.low_1,
                slot.frames.stutter,
                slot.card.watts,
                [slot.problems.as_slice(), &slot.notes].concat().join(", "),
            );
            let counts = slot.counts();
            self.results.slots.push(slot);
            self.save()?;
            if counts || attempt == self.tries {
                break;
            }
        }
        Ok(())
    }

    fn once(&mut self, scene: &Scene, round: usize, next: &mut Next) -> Outcome<Slot> {
        let plan = self.results.plan.clone();
        let number = self.results.slots.len() + 1;
        let mut slot = Slot {
            number,
            scene: scene.key.clone(),
            round,
            recorder: self.key(next),
            began: now(),
            ..Slot::default()
        };
        let mut options = options(scene, &plan);
        let frames = self.frames_file(number);
        options.extend(["--frames".into(), frames.to_string_lossy().into_owned()]);
        let mut game = Game::start(&options)?;
        pause(1.0);
        let mut recorder = None;
        if let Next::Automatic(program) = next {
            match program.start(&game.ready) {
                Ok(process) => recorder = Some(process),
                Err(error) => slot.problems.push(error),
            }
        }
        pause(plan.warm_up);
        self.meter.begin();
        game.tell("measure");
        pause(plan.seconds);
        game.tell("end");
        let key = slot.recorder.clone().unwrap_or_default();
        let started = recorder.map(|process| (key.as_str(), process));
        let reading = self.meter.end(game.ready.process, started, &self.programs);

        let folder = self.clips.iter().find(|(name, _)| *name == key);
        let folder = folder.map(|(_, folder)| folder.clone());
        let before = folder.as_deref().map(recorders::videos).unwrap_or_default();
        game.tell("save");
        let since = Instant::now();
        if let (Next::Automatic(program), Some(_)) = (&mut *next, recorder) {
            match program.save() {
                Ok(file) => {
                    slot.save_seconds = Some(since.elapsed().as_secs_f64());
                    self.pending.push((number, file));
                }
                Err(error) => slot.problems.push(error),
            }
        }
        pause((SAVING - since.elapsed().as_secs_f64()).max(0.0));
        let played = game.finish();
        if let Next::Automatic(program) = next {
            program.stop();
        }
        if let (Next::Manual(_), Some(folder)) = (&*next, folder) {
            // Whoever sat there pressed the key or did not. Both are fine.
            pause(1.0);
            let mut new = recorders::videos(&folder);
            new.retain(|file| !before.contains(file));
            self.pending
                .extend(new.into_iter().next().map(|file| (number, file)));
        }
        let played = played?;
        if played.closed {
            return Err("the game was closed, so the run ends here".into());
        }
        slot.frames = played.frames;
        slot.saving = played.saving.unwrap_or_default();
        slot.card_ms = played.card;
        slot.direct = played.direct;
        slot.guests = played.guests;
        slot.usage = reading.usage;
        slot.card = reading.card;
        let nothing = Usage::default();
        let of = |name: &str| slot.usage.get(name).unwrap_or(&nothing);

        let others = of(OTHERS);
        if others.cpu > NOISY_CPU {
            let names: Vec<String> = reading
                .busiest
                .iter()
                .filter(|(_, cpu)| *cpu > 3.0)
                .map(|(name, cpu)| format!("{name} {cpu:.0}%"))
                .collect();
            // The names are only for whoever runs this. They do not go into a report.
            slot.notes.push(format!("busiest: {}", names.join(", ")));
            slot.problems
                .push(format!("others used {:.0}% of a core", others.cpu));
        }
        let most = others.card.values().copied().fold(0.0, f64::max);
        if most > NOISY_CARD {
            slot.problems
                .push(format!("others used {most:.1}% of the graphics card"));
        }
        if reading.touched {
            slot.problems
                .push("somebody used the keyboard or the mouse".into());
        }
        if slot.card.throttled {
            slot.problems
                .push("the graphics card slowed itself down".into());
        }
        if !plan.behind && !played.in_front {
            slot.problems.push("the game was not in front".into());
        }
        let encoder = of(&key).engine("VideoEncode") + of(GAME).engine("VideoEncode");
        if slot.recorder.is_some() && encoder < 0.5 {
            slot.problems
                .push("the recorder did not use the video encoder".into());
        }
        Ok(slot)
    }

    /// Compares the clips with what the game showed, and deletes those that the bench made.
    fn look_at_clips(&mut self, ffmpeg: &Path, keep: bool) {
        for (number, file) in std::mem::take(&mut self.pending) {
            let shown = fs::read(self.frames_file(number)).unwrap_or_default();
            let shown = clip::moments(&shown);
            let fps = f64::from(self.results.plan.fps);
            let Some(slot) = self
                .results
                .slots
                .iter_mut()
                .find(|slot| slot.number == number)
            else {
                continue;
            };
            match clip::read(ffmpeg, &file, &shown, fps) {
                Ok(clip) => {
                    if clip.is_of_something_else() {
                        slot.problems
                            .push("the recording does not show the game".into());
                    }
                    slot.clip = Some(clip);
                }
                Err(error) => slot.notes.push(error),
            }
            // Clips of the owner's programs belong to the owner.
            if !keep && file.starts_with(self.folder.parent().unwrap_or(&self.folder)) {
                let _ = fs::remove_file(&file);
            }
        }
        if !keep {
            for number in 1..=self.results.slots.len() {
                let _ = fs::remove_file(self.frames_file(number));
            }
        }
    }
}

fn ask(text: &str) -> Outcome<()> {
    println!("\n>>> {text}\n>>> Then come back to this window, press Enter and touch nothing until the next message.");
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => Err("nobody is there to press Enter".into()),
        Ok(_) => Ok(()),
    }
}

/// Minutes that a run takes, without what is done by hand.
fn minutes(plan: &Plan, scenes: usize, automatic: usize, manual: usize) -> f64 {
    let alone = plan.warm_up + plan.seconds + SAVING + AROUND;
    let together =
        scenes as f64 * plan.rounds as f64 * automatic as f64 * (alone * 2.0 + AROUND_RECORDER);
    let by_hand = scenes as f64 * manual as f64 * alone * (plan.rounds as f64 + 2.0);
    let trials = automatic as f64 * (4.0 + SAVING + AROUND + AROUND_RECORDER);
    let last = if automatic > 0 {
        scenes as f64 * alone
    } else {
        0.0
    };
    (trials + together + by_hand + last) / 60.0
}

/// What would spoil a run from its beginning.
fn obstacles(wanted: &[&'static Manual]) -> Vec<String> {
    let running = running();
    let mut found = Vec::new();
    for one in recorders::programs() {
        let recorder = Manual::find(one.key).expect("it is from the same list");
        let runs = recorder
            .gives_away
            .iter()
            .any(|name| running.contains(*name));
        if runs {
            let when = if wanted.iter().any(|other| other.program.key == one.key) {
                " (you will be told when to start it)"
            } else {
                ""
            };
            found.push(format!(
                "{} runs and may be recording. Quit it{when}.",
                recorder.name
            ));
        }
    }
    for (program, name) in [("obs64.exe", "OBS"), ("snapclutch.exe", "Snapclutch")] {
        if running.contains(program) {
            found.push(format!("{name} runs. Quit it."));
        }
    }
    for program in ["cargo.exe", "rustc.exe", "cl.exe", "link.exe"] {
        if running.contains(program) {
            found.push(format!("{program} is building something."));
        }
    }
    found
}

fn setting(arguments: &Args, plan: Plan, folder: &Path) -> Setting {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let release = local.join("snapclutch-target/release");
    let path = |name: &str, usual: PathBuf| arguments.get(name).map_or(usual, PathBuf::from);
    Setting {
        plan,
        folder: folder.to_owned(),
        obs: path("--obs", r"C:\Program Files\obs-studio".into()),
        app: path("--app", release.join("snapclutch.exe")),
        core: path("--core", release.join("examples/record.exe")),
    }
}

/// Makes sure that nothing goes on if this program is ended in the middle of a run.
fn end_together() -> windows::core::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe {
        // The handle is never closed by us. Windows does it when this program is gone.
        let job = CreateJobObjectW(None, None)?;
        let size = size_of_val(&limits) as u32;
        let kind = JobObjectExtendedLimitInformation;
        SetInformationJobObject(job, kind, (&raw const limits).cast(), size)?;
        AssignProcessToJobObject(job, GetCurrentProcess())
    }
}

pub fn main(arguments: &Args) -> Outcome<()> {
    let quick = arguments.has("--quick");
    let plan = Plan {
        rounds: arguments.number("--rounds", if quick { 1 } else { 3 }),
        seconds: arguments.number("--seconds", if quick { 5.0 } else { 15.0 }),
        warm_up: arguments.number("--warm-up", if quick { 3.0 } else { 6.0 }),
        replay_seconds: arguments.number("--replay", 30),
        fps: arguments.number("--fps", 60),
        bitrate: arguments.number("--bitrate", 20_000),
        work: arguments.number("--work", 6),
        behind: arguments.has("--behind"),
    };
    if plan.rounds == 0 || plan.seconds < 1.0 {
        return Err("a run needs a round and a second".into());
    }
    let work = arguments
        .get("--folder")
        .map_or_else(|| PathBuf::from("scratch/bench"), PathBuf::from);
    let work = std::path::absolute(&work).map_err(|error| error.to_string())?;
    let setting = setting(arguments, plan.clone(), &work);
    let wanted = arguments.list("--recorders");
    let wanted = wanted.unwrap_or_else(|| vec!["snapclutch".into(), "obs".into()]);
    let mut automatic: Vec<Box<dyn Automatic>> = Vec::new();
    let mut manual = Vec::new();
    for key in &wanted {
        if let Some(recorder) = recorders::automatic(key, &setting) {
            automatic.push(recorder);
        } else if let Some(recorder) = Manual::find(key) {
            manual.push(recorder);
        } else {
            let all = programs().into_iter().map(|one| one.key);
            let all: Vec<&str> = AUTOMATIC.into_iter().chain(all).collect();
            return Err(format!(
                "there is no recorder {key}, only {}",
                all.join(", ")
            ));
        }
    }
    let scene_names = arguments.list("--scenes");
    let scene_names = scene_names.unwrap_or_else(|| SCENES.map(|scene| scene.0.to_owned()).into());

    for recorder in &manual {
        println!("\n{}: once, before the run", recorder.name);
        for (index, step) in recorder.setup.iter().enumerate() {
            println!("  {}. {step}", index + 1);
        }
    }
    let time = minutes(&plan, scene_names.len(), automatic.len(), manual.len());
    println!(
        "\nThis takes about {:.0} minutes. Esc in the game ends it.",
        time.ceil()
    );
    let obstacles = obstacles(&manual);
    for obstacle in &obstacles {
        println!("  ! {obstacle}");
    }
    if arguments.has("--plan") {
        return Ok(());
    }
    if !obstacles.is_empty() && !arguments.has("--anyway") {
        return Err("the computer is not ready (--anyway measures all the same, for tests)".into());
    }

    end_together().map_err(|error| error.to_string())?;
    let began = now();
    let folder = work.join(format!("run-{began}"));
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for recorder in &mut automatic {
        println!("Preparing {}", recorder.about().name);
        recorder.prepare()?;
    }
    let scenes = scenes(
        &scene_names,
        &work.join("loads.json"),
        arguments.has("--find-loads"),
        &plan,
    )?;
    let mut about: Vec<Recorder> = automatic.iter().map(|recorder| recorder.about()).collect();
    about.extend(manual.iter().map(|recorder| recorder.about()));
    let mut run = Run {
        results: Results {
            began,
            computer: computer::describe(),
            plan: plan.clone(),
            scenes: scenes.clone(),
            recorders: about,
            ..Results::default()
        },
        folder,
        meter: Meter::new()?,
        programs: programs(),
        clips: arguments
            .pairs("--clips")
            .into_iter()
            .map(|(key, path)| (key, path.into()))
            .collect(),
        pending: Vec::new(),
        tries: if quick { 1 } else { 2 },
    };

    let ffmpeg = arguments.get("--ffmpeg");
    let ffmpeg = ffmpeg.map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    try_out(&mut run, &scenes[0], &mut automatic, &ffmpeg)?;
    let outcome = everything(&mut run, &scenes, &mut automatic, &manual);
    for recorder in &mut automatic {
        recorder.stop();
    }
    run.results.minutes = (now() - began) as f64 / 60.0;
    println!("Looking at the clips");
    let ffmpeg = arguments
        .get("--ffmpeg")
        .map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    run.look_at_clips(&ffmpeg, arguments.has("--keep"));
    run.save()?;
    report::write(&run.results, &run.folder)?;
    println!("\n{}", run.folder.join("report.md").display());
    outcome
}

/// Records a little with everybody and looks at it. Otherwise a wrong setting, such as a black picture, would only be
/// noticed at the end. It also warms up the graphics card.
fn try_out(
    run: &mut Run,
    scene: &Scene,
    automatic: &mut [Box<dyn Automatic>],
    ffmpeg: &Path,
) -> Outcome<()> {
    let plan = run.results.plan.clone();
    run.results.plan.seconds = 2.0;
    run.results.plan.warm_up = 2.0;
    for recorder in automatic {
        let name = recorder.about().name;
        println!("Trying {name}");
        let slot = run.once(scene, 0, &mut Next::Automatic(recorder.as_mut()));
        if slot.is_err() {
            recorder.stop();
        }
        run.results.slots.push(slot?);
        run.look_at_clips(ffmpeg, false);
        let slot = run.results.slots.pop().expect("it was put there");
        match slot.clip {
            Some(clip) if !clip.is_of_something_else() => {}
            Some(_) => return Err(format!("{name} recorded something else than the game")),
            None => {
                let why = [slot.problems, slot.notes].concat().join(", ");
                return Err(format!("{name} made no clip: {why}"));
            }
        }
    }
    run.results.plan = plan;
    Ok(())
}

/// All measurements in their order. The game alone is measured between any two recorders, because the graphics card
/// gets warmer and Windows does things of its own. The order of the recorders changes from round to round.
fn everything(
    run: &mut Run,
    scenes: &[Scene],
    automatic: &mut [Box<dyn Automatic>],
    manual: &[&'static Manual],
) -> Outcome<()> {
    let rounds = run.results.plan.rounds;
    if !automatic.is_empty() {
        for scene in scenes {
            for round in 1..=rounds {
                for index in order(automatic.len(), round) {
                    run.measure(scene, round, Next::Nobody)?;
                    run.measure(scene, round, Next::Automatic(automatic[index].as_mut()))?;
                }
            }
            run.measure(scene, rounds, Next::Nobody)?;
        }
    }
    for recorder in manual {
        for scene in scenes {
            run.measure(scene, 1, Next::Nobody)?;
        }
        ask(&format!(
            "{} When a yellow bar appears at the bottom of the game, press {} once.",
            recorder.on, recorder.save
        ))?;
        for scene in scenes {
            for round in 1..=rounds {
                run.measure(scene, round, Next::Manual(recorder))?;
            }
        }
        ask(recorder.off)?;
        for scene in scenes {
            run.measure(scene, rounds, Next::Nobody)?;
        }
    }
    Ok(())
}

/// Everybody is first, last and in between equally often.
fn order(count: usize, round: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    order.rotate_left((round - 1) / 2 % count);
    if round % 2 == 0 {
        order.reverse();
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_changes() {
        assert_eq!(order(2, 1), [0, 1]);
        assert_eq!(order(2, 2), [1, 0]);
        assert_eq!(order(3, 3), [1, 2, 0]);
        for round in 1..9 {
            let mut all = order(3, round);
            all.sort();
            assert_eq!(all, [0, 1, 2]);
        }
    }

    #[test]
    fn a_usual_run_is_short() {
        let plan = Plan {
            rounds: 3,
            seconds: 15.0,
            warm_up: 6.0,
            ..Plan::default()
        };
        assert!(minutes(&plan, 3, 2, 0) < 20.0);
    }
}
