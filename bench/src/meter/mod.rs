//! What the processes of the recorders, the game and everybody else use between two moments.
//!
//! The meter looks only before and after, never in between, so it costs the game nothing while it is measured.

mod card;
mod processes;

use crate::results::{Card, Usage, BENCH, GAME, OTHERS, WINDOWS};
use card::{Counters, Nvidia};
use processes::{services, Snapshot};
use std::collections::{BTreeMap, HashMap, HashSet};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// Which processes belong to a program that somebody else started.
#[derive(Clone, Copy, Debug)]
pub struct Program {
    pub key: &'static str,
    /// Names of its processes, lower case. A `*` at the end stands for anything.
    pub processes: &'static [&'static str],
    /// Beginnings of the names of its services.
    pub services: &'static [&'static str],
}

impl Program {
    pub fn has(&self, process: &str) -> bool {
        self.processes
            .iter()
            .any(|name| match name.strip_suffix('*') {
                Some(beginning) => process.starts_with(beginning),
                None => process == *name,
            })
    }
}

/// Processes of Windows that do work for recorders.
const SYSTEM: Program = Program {
    key: WINDOWS,
    processes: &[
        "system",
        "dwm.exe",
        "audiodg.exe",
        "csrss.exe",
        "memory compression",
    ],
    services: &["CaptureService", "Audiosrv", "AudioEndpointBuilder"],
};

pub struct Meter {
    counters: Counters,
    nvidia: Option<Nvidia>,
    before: Option<(Snapshot, Option<u64>, u32)>,
}

pub struct Reading {
    /// By the key of the group. Every group that has a process is in it.
    pub usage: BTreeMap<String, Usage>,
    pub card: Card,
    /// Somebody used the keyboard or the mouse.
    pub touched: bool,
    /// The processes of nobody in particular that used most of the processor.
    pub busiest: Vec<(String, f64)>,
}

/// When a key or the mouse was used last, in milliseconds since the start of Windows.
fn last_input() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}

/// Names of the processes that run right now, lower case.
pub fn running() -> HashSet<String> {
    let snapshot = Snapshot::take();
    snapshot
        .processes
        .into_values()
        .map(|one| one.name)
        .collect()
}

impl Meter {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            counters: Counters::new().map_err(|error| format!("no graphics counters: {error}"))?,
            nvidia: Nvidia::new(),
            before: None,
        })
    }

    pub fn begin(&mut self) {
        // The slowest first, so that it lies outside of what is measured.
        if let Err(error) = self.counters.collect() {
            eprintln!("no graphics counters: {error}");
        }
        let energy = self.nvidia.as_ref().and_then(Nvidia::energy);
        self.before = Some((Snapshot::take(), energy, last_input()));
    }

    /// `game` and `recorder` are processes that were started for this, and count together with their children.
    pub fn end(
        &mut self,
        game: u32,
        recorder: Option<(&str, u32)>,
        programs: &[Program],
    ) -> Reading {
        let after = Snapshot::take();
        let energy = self.nvidia.as_ref().and_then(Nvidia::energy);
        let input = last_input();
        let _ = self.counters.collect();
        let (before, energy_before, input_before) = self.before.take().expect("it was begun");
        let seconds = (after.moment - before.moment).max(1) as f64 / 1e7;

        let mut groups: HashMap<u32, &str> = HashMap::new();
        let services = services();
        for program in programs.iter().chain([&SYSTEM]) {
            for process in after.processes.values() {
                if program.has(&process.name) {
                    groups.insert(process.id, program.key);
                }
            }
            for (name, process) in &services {
                if program
                    .services
                    .iter()
                    .any(|service| name.starts_with(service))
                {
                    groups.insert(*process, program.key);
                }
            }
        }
        // The bench started the other two, so they go over it.
        let own = after.family(std::process::id());
        groups.extend(own.into_iter().map(|id| (id, BENCH)));
        groups.extend(after.family(game).into_iter().map(|id| (id, GAME)));
        if let Some((key, root)) = recorder {
            groups.extend(after.family(root).into_iter().map(|id| (id, key)));
        }

        const MB: f64 = 1024.0 * 1024.0;
        let mut usage: BTreeMap<String, Usage> = BTreeMap::new();
        let mut names: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
        let mut busiest = Vec::new();
        for process in after.processes.values().filter(|process| process.id != 0) {
            let group = groups.get(&process.id).copied().unwrap_or(OTHERS);
            let earlier = before.processes.get(&process.id);
            let cpu = processes::cpu(earlier, process, &before, &after);
            let written =
                process.written - earlier.map_or(0, |one| one.written).min(process.written);
            let sum = usage.entry(group.to_owned()).or_default();
            sum.cpu += cpu;
            sum.private_mb += process.private as f64 / MB;
            sum.resident_mb += process.resident as f64 / MB;
            sum.working_set_mb += process.working_set as f64 / MB;
            sum.written_mb += written as f64 / MB / seconds;
            if group == OTHERS {
                busiest.push((process.name.clone(), cpu));
            } else {
                let count = names.entry(group).or_default().entry(&process.name);
                *count.or_default() += 1;
            }
        }
        for (process, part, share) in self.counters.shares() {
            let group = groups.get(&process).copied().unwrap_or(OTHERS);
            let sum = usage.entry(group.to_owned()).or_default();
            *sum.card.entry(part).or_default() += share;
        }
        for (process, bytes) in self.counters.memory() {
            let group = groups.get(&process).copied().unwrap_or(OTHERS);
            usage.entry(group.to_owned()).or_default().card_memory_mb += bytes / MB;
        }
        for (group, names) in names {
            let show = |(name, count): (&str, u32)| match count {
                1 => name.to_owned(),
                count => format!("{name} x{count}"),
            };
            if let Some(sum) = usage.get_mut(group) {
                sum.processes = names.into_iter().map(show).collect();
            }
        }
        busiest.sort_by(|one, other| other.1.total_cmp(&one.1));
        busiest.truncate(4);
        let joules = energy_before.zip(energy);
        let joules = joules.map(|(before, after)| (after - before.min(after)) as f64 / 1000.0);
        let nvidia = self.nvidia.as_ref();
        Reading {
            usage,
            card: nvidia.map_or_else(Card::default, |nvidia| nvidia.look(joules, seconds)),
            touched: input != input_before,
            busiest,
        }
    }
}
