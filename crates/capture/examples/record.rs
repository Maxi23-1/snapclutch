//! Records something for a while and prints how that went.
//!
//! `cargo run --example record -- [options] [output.mp4]`
//!
//! What: `--window <HWND>`, `--monitor` (the main one, and the default), `--game <process>`, `--app <program>`,
//! `--region <x,y,width,height>` on the main monitor, `--no-sound`, `--no-mic`.
//! How: `--seconds 10`, `--codec h264|hevc|av1`, `--fps 60`, `--height 1080`, `--bitrate 20000`, `--no-cursor`.
//! Also: `--no-replay`, `--full <file>` for a full recording, `--pause 3-6` to leave these seconds out of it,
//! `--measure` (own processor time, memory and graphics card), `--shot <file.png>`, `--list` for the hardware,
//! `--test` for the encoders, `--beside <x,y,width,height>` for a second recorder that writes this region to
//! `beside.mp4` at the same time.

use snapclutch_capture::{hardware, start, test_encoders, CaptureEvent};
use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Codec, Target};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn argument(name: &str) -> Option<String> {
    let mut arguments = std::env::args().skip_while(|argument| argument != name);
    arguments.next()?;
    arguments.next()
}

fn has(name: &str) -> bool {
    std::env::args().any(|argument| argument == name)
}

fn number<T: std::str::FromStr>(name: &str) -> Option<T> {
    argument(name)?.parse().ok()
}

/// `x,y,width,height` on the main monitor.
fn part(text: &str) -> Result<Target, Box<dyn std::error::Error>> {
    let numbers: Vec<i32> = text.split(',').filter_map(|one| one.parse().ok()).collect();
    let [x, y, width, height] = numbers[..] else {
        return Err("a region is x,y,width,height".into());
    };
    let monitors = hardware(Path::new(".")).monitors;
    let main = monitors.into_iter().find(|monitor| monitor.primary);
    Ok(Target::Region {
        monitor: main.ok_or("no monitor")?.id,
        x,
        y,
        width: width as u32,
        height: height as u32,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if has("--list") {
        let since = Instant::now();
        println!("{:#?}", hardware(Path::new(".")));
        println!("took {:?}", since.elapsed());
        return Ok(());
    }
    if has("--test") {
        for encoder in test_encoders() {
            println!("{encoder:?}");
        }
        return Ok(());
    }

    let track = |role| AudioTrackConfig {
        role,
        ..Default::default()
    };
    let mut audio = Vec::new();
    if !has("--no-sound") {
        audio.extend([track(AudioRole::Game), track(AudioRole::System)]);
        if !has("--no-mic") {
            audio.push(track(AudioRole::Mic));
        }
        if let Some(program) = argument("--app") {
            audio.push(AudioTrackConfig {
                program: Some(program),
                ..track(AudioRole::App)
            });
        }
    }
    let base = CaptureConfig::default();
    let config = CaptureConfig {
        target: match (number("--window"), argument("--region")) {
            (Some(window), _) => Target::Window { window, process: 0 },
            (_, Some(region)) => part(&region)?,
            _ => Target::PrimaryMonitor,
        },
        codec: match argument("--codec").as_deref() {
            Some("hevc") => Codec::Hevc,
            Some("av1") => Codec::Av1,
            _ => Codec::H264,
        },
        height: number("--height").unwrap_or(base.height),
        fps: number("--fps").unwrap_or(base.fps),
        bitrate: number("--bitrate").unwrap_or(base.bitrate),
        cursor: !has("--no-cursor"),
        game_process: number("--game"),
        audio,
        replay_seconds: if has("--no-replay") {
            0
        } else {
            base.replay_seconds
        },
        ..base
    };
    let seconds: f64 = number("--seconds").unwrap_or(10.0);
    let beside = argument("--beside")
        .map(|region| {
            Ok::<_, Box<dyn std::error::Error>>(CaptureConfig {
                target: part(&region)?,
                replay_seconds: 0,
                ..config.clone()
            })
        })
        .transpose()?;

    let since = Instant::now();
    let recorder = start(
        config,
        Box::new(|event| match event {
            CaptureEvent::Stopped(error) => println!("stopped: {error}"),
            CaptureEvent::Warning(text) => println!("warning: {text}"),
            CaptureEvent::Sound { name, problem, .. } => println!("sound of {name}: {problem:?}"),
            CaptureEvent::RecordingEnded(why) => println!("the recording ended: {why}"),
        }),
    )?;
    println!("started after {:?}", since.elapsed());
    let beside = beside
        .map(|config| {
            let since = Instant::now();
            let recorder = start(config, Box::new(|event| println!("beside: {event:?}")))?;
            recorder.start_recording(Path::new("beside.mp4"))?;
            println!("the one beside started after {:?}", since.elapsed());
            Ok::<_, snapclutch_capture::CaptureError>(recorder)
        })
        .transpose()?;
    if let Some(path) = argument("--full") {
        let asked = Instant::now();
        recorder.start_recording(Path::new(&path))?;
        while recorder
            .stats()
            .recording
            .is_none_or(|length| length == 0.0)
            && asked.elapsed() < Duration::from_secs(3)
        {
            std::thread::sleep(Duration::from_micros(500));
        }
        println!(
            "first picture in the file {:?} after asking, {:?} after the start",
            asked.elapsed(),
            since.elapsed()
        );
    }
    let recorder = std::sync::Arc::new(recorder);
    if let Some((from, to)) = argument("--pause")
        .as_deref()
        .and_then(|text| text.split_once('-'))
    {
        let (from, to): (f64, f64) = (from.parse()?, to.parse()?);
        let recorder = recorder.clone();
        std::thread::spawn(move || {
            for (wait, paused) in [(from, true), (to - from, false)] {
                std::thread::sleep(Duration::from_secs_f64(wait));
                let result = recorder.pause_recording(paused);
                println!("paused {paused}: {result:?}, {:?}", recorder.stats());
            }
        });
    }

    // The start itself is not part of the measurement.
    let warm_up = (seconds / 4.0).min(2.0);
    std::thread::sleep(Duration::from_secs_f64(warm_up));
    #[cfg(windows)]
    let meter = has("--measure").then(measure::Meter::new);
    std::thread::sleep(Duration::from_secs_f64(seconds - warm_up));
    #[cfg(windows)]
    if let Some(meter) = meter {
        meter.print(&recorder.stats());
    }
    println!("{:?}", recorder.stats());

    if let Some(beside) = beside {
        println!("beside: {:?}", beside.stats());
        println!("beside: {:?}", beside.stop_recording()?);
    }

    if let Some(path) = argument("--shot") {
        let since = Instant::now();
        recorder.screenshot(Path::new(&path))?;
        println!("screenshot after {:?}", since.elapsed());
    }
    let output = std::env::args().skip(1).last().map(PathBuf::from);
    if let Some(output) = output.filter(|path| path.extension().is_some_and(|end| end == "mp4")) {
        if argument("--full").is_none_or(|full| Path::new(&full) != output) && !has("--no-replay") {
            let since = Instant::now();
            println!("{:?}", recorder.save_replay(None, &output)?);
            println!("saved after {:?}", since.elapsed());
        }
    }
    if has("--full") {
        println!("{:?}", recorder.stop_recording()?);
    }
    let since = Instant::now();
    drop(recorder);
    println!("stopped after {:?}", since.elapsed());
    Ok(())
}

#[cfg(windows)]
mod measure {
    use snapclutch_core::CaptureStats;
    use std::{collections::BTreeMap, time::Duration};
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL},
            System::{
                Diagnostics::ToolHelp::*,
                Performance::*,
                ProcessStatus::{
                    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
                },
                Threading::*,
            },
        },
    };

    pub struct Meter {
        since: u64,
        processor: u64,
        threads: Vec<(u32, u64)>,
    }

    // The usual times are guessed from who runs when the clock ticks, which is far off for threads that wake up
    // often and work shortly. Cycles are counted.
    windows::core::link!("kernel32.dll" "system" fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32);
    windows::core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32);

    /// Processor cycles of this process.
    fn processor() -> u64 {
        let mut cycles = 0;
        unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
        cycles
    }

    /// The counter that cycles are measured with. It runs at the same speed all the time.
    fn counter() -> u64 {
        unsafe { std::arch::x86_64::_rdtsc() }
    }

    /// Id, name and processor cycles of every thread of this process.
    fn threads() -> Vec<(u32, String, u64)> {
        let mut found = Vec::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
                return found;
            };
            let mut entry = THREADENTRY32 {
                dwSize: size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut more = Thread32First(snapshot, &mut entry);
            while more.is_ok() {
                let own = entry.th32OwnerProcessID == std::process::id();
                let id = entry.th32ThreadID;
                if let (true, Ok(thread)) =
                    (own, OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id))
                {
                    let mut cycles = 0;
                    QueryThreadCycleTime(thread, &mut cycles);
                    let name = GetThreadDescription(thread).map(|name| {
                        let text = name.to_string().unwrap_or_default();
                        LocalFree(Some(HLOCAL(name.0.cast())));
                        text
                    });
                    let name = name.unwrap_or_default();
                    found.push((id, name, cycles));
                    let _ = CloseHandle(thread);
                }
                more = Thread32Next(snapshot, &mut entry);
            }
            let _ = CloseHandle(snapshot);
        }
        found
    }

    impl Meter {
        pub fn new() -> Self {
            Self {
                since: counter(),
                processor: processor(),
                threads: threads()
                    .into_iter()
                    .map(|(id, _, now)| (id, now))
                    .collect(),
            }
        }

        pub fn print(self, stats: &CaptureStats) {
            let all = (counter() - self.since) as f64;
            let share = (processor() - self.processor) as f64 / all * 100.0;
            println!("processor: {share:.2}% of one core");
            for (id, name, now) in threads() {
                let before = self.threads.iter().find(|(known, _)| *known == id);
                let before = before.map_or(0, |(_, before)| *before);
                let share = (now - before) as f64 / all * 100.0;
                if share >= 0.05 {
                    println!("  {share:.2}% {name}");
                }
            }
            let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
            unsafe {
                let _ = GetProcessMemoryInfo(
                    GetCurrentProcess(),
                    (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(),
                    size_of_val(&memory) as u32,
                );
            }
            let megabytes = |bytes: usize| bytes as f64 / 1024.0 / 1024.0;
            println!(
                "memory: {:.1} MB private, {:.1} MB of it in the working set, replay {:.1} MB",
                megabytes(memory.PrivateUsage),
                megabytes(memory.PrivateWorkingSetSize),
                megabytes(stats.memory_bytes as usize),
            );
            // Last, because asking costs far more time and memory than recording.
            let engines = engines();
            let own = format!("pid_{}_", std::process::id());
            let sum = |own: Option<&str>| {
                let mut sums = BTreeMap::<String, f64>::new();
                for (name, value) in &engines {
                    if own.is_none_or(|own| name.starts_with(own)) && *value > 0.0 {
                        let kind = name.split("engtype_").nth(1).unwrap_or(name);
                        *sums.entry(kind.into()).or_default() += value;
                    }
                }
                sums
            };
            println!("graphics card, this process: {:.2?}", sum(Some(&own)));
            println!("graphics card, everybody: {:.2?}", sum(None));
        }
    }

    /// Name and share of every engine and process over a few seconds.
    fn engines() -> Vec<(String, f64)> {
        let (mut query, mut counter) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        let path = w!(r"\GPU Engine(*)\Utilization Percentage");
        unsafe {
            PdhOpenQueryW(None, 0, &mut query);
            PdhAddEnglishCounterW(query, path, 0, &mut counter);
            PdhCollectQueryData(query);
            std::thread::sleep(Duration::from_secs(4));
            PdhCollectQueryData(query);
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            // The names are stored behind the items.
            let mut room = vec![0u64; size as usize / 8 + 1];
            let items = room.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items),
            );
            let items = std::slice::from_raw_parts(items, count as usize);
            let read = |item: &PDH_FMT_COUNTERVALUE_ITEM_W| {
                let name = PCWSTR(item.szName.0).to_string().unwrap_or_default();
                (name, item.FmtValue.Anonymous.doubleValue)
            };
            let engines = items.iter().map(read).collect();
            PdhCloseQuery(query);
            engines
        }
    }
}
