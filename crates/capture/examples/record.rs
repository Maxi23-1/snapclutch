//! Records something for a while and prints how that went.
//!
//! `cargo run --example record -- [options] [output.mp4]`
//!
//! What: `--window <HWND>`, `--monitor` (the main one, and the default), `--game <process>`, `--app <program>`,
//! `--no-sound`, `--no-mic`.
//! How: `--seconds 10`, `--codec h264|hevc|av1`, `--fps 60`, `--height 1080`, `--bitrate 20000`, `--no-cursor`.
//! Also: `--measure` (own processor time, memory and graphics card), `--full <file>` for a full recording next to the
//! replay, `--shot <file.png>`, `--list` for the hardware, `--test` for the encoders.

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
        target: match number("--window") {
            Some(window) => Target::Window { window, process: 0 },
            None => Target::PrimaryMonitor,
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
        ..base
    };
    let seconds: f64 = number("--seconds").unwrap_or(10.0);

    let since = Instant::now();
    let recorder = start(
        config,
        Box::new(|event| match event {
            CaptureEvent::Stopped(error) => println!("stopped: {error}"),
            CaptureEvent::Warning(text) => println!("warning: {text}"),
        }),
    )?;
    println!("started after {:?}", since.elapsed());
    if let Some(path) = argument("--full") {
        recorder.start_recording(Path::new(&path))?;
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

    if let Some(path) = argument("--shot") {
        let since = Instant::now();
        recorder.screenshot(Path::new(&path))?;
        println!("screenshot after {:?}", since.elapsed());
    }
    let output = std::env::args().skip(1).last().map(PathBuf::from);
    if let Some(output) = output.filter(|path| path.extension().is_some_and(|end| end == "mp4")) {
        if argument("--full").is_none_or(|full| Path::new(&full) != output) {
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
    use std::{
        collections::BTreeMap,
        time::{Duration, Instant},
    };
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, LocalFree, FILETIME, HLOCAL},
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
        since: Instant,
        processor: f64,
        threads: Vec<(u32, f64)>,
    }

    fn seconds(time: &FILETIME) -> f64 {
        ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64 / 1e7
    }

    /// Seconds of processor time of this process.
    fn processor() -> f64 {
        let mut times = [FILETIME::default(); 4];
        let [created, ended, kernel, user] = &mut times;
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), created, ended, kernel, user) };
        seconds(kernel) + seconds(user)
    }

    /// Id, name and seconds of processor time of every thread of this process.
    fn threads() -> Vec<(u32, String, f64)> {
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
                    let mut times = [FILETIME::default(); 4];
                    let [created, ended, kernel, user] = &mut times;
                    let _ = GetThreadTimes(thread, created, ended, kernel, user);
                    let name = GetThreadDescription(thread).map(|name| {
                        let text = name.to_string().unwrap_or_default();
                        LocalFree(Some(HLOCAL(name.0.cast())));
                        text
                    });
                    let name = name.unwrap_or_default();
                    found.push((id, name, seconds(kernel) + seconds(user)));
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
                since: Instant::now(),
                processor: processor(),
                threads: threads()
                    .into_iter()
                    .map(|(id, _, now)| (id, now))
                    .collect(),
            }
        }

        pub fn print(self, stats: &CaptureStats) {
            let busy = processor() - self.processor;
            let share = busy / self.since.elapsed().as_secs_f64() * 100.0;
            println!("processor: {share:.2}% of one core");
            for (id, name, now) in threads() {
                let before = self.threads.iter().find(|(known, _)| *known == id);
                let before = before.map_or(0.0, |(_, before)| *before);
                let share = (now - before) / self.since.elapsed().as_secs_f64() * 100.0;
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
