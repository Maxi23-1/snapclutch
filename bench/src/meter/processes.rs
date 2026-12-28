//! All processes at one moment. The system tells everything about them in one answer, also about those of other
//! users, and none of them has to be opened.

use std::collections::HashMap;
use windows::{
    core::PWSTR,
    Win32::System::{
        Services::{
            CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW,
            ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_MANAGER_ENUMERATE_SERVICE,
            SERVICE_ACTIVE, SERVICE_WIN32,
        },
        SystemInformation::GetSystemTimePreciseAsFileTime,
    },
};

windows::core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: u32, into: *mut u8, size: u32, needed: *mut u32) -> i32);

const PROCESSES: u32 = 5;
const TOO_SMALL: i32 = 0xc000_0004_u32 as i32;

/// `SYSTEM_PROCESS_INFORMATION`, with the fields that Microsoft calls reserved.
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    next: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    most_threads: u32,
    cycles: u64,
    created: i64,
    user_time: i64,
    kernel_time: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    id: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    peak_virtual: usize,
    virtual_size: usize,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    pools: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
    reads: i64,
    writes: i64,
    others: i64,
    read: i64,
    written: i64,
    other: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Process {
    pub id: u32,
    pub parent: u32,
    /// Lower case.
    pub name: String,
    pub created: i64,
    pub cycles: u64,
    /// In units of 100 ns.
    pub time: i64,
    pub private: u64,
    pub resident: u64,
    pub working_set: u64,
    pub written: u64,
}

pub struct Snapshot {
    /// The counter that cycles are counted with.
    pub counter: u64,
    /// In units of 100 ns.
    pub moment: i64,
    pub processes: HashMap<u32, Process>,
}

fn counter() -> u64 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::x86_64::_rdtsc()
    }
    // There, the times of the system have to do.
    #[cfg(not(target_arch = "x86_64"))]
    0
}

impl Snapshot {
    pub fn take() -> Self {
        // As numbers of eight bytes, because the entries need that alignment.
        let mut room = vec![0u64; 1 << 17];
        let mut needed = 0;
        loop {
            let size = (room.len() * 8) as u32;
            let into = room.as_mut_ptr().cast();
            match unsafe { NtQuerySystemInformation(PROCESSES, into, size, &mut needed) } {
                TOO_SMALL => room.resize(needed as usize / 8 + (1 << 13), 0),
                result => {
                    assert!(result >= 0, "Windows does not list processes: {result:#x}");
                    break;
                }
            }
        }
        let (counter, time) = (counter(), unsafe { GetSystemTimePreciseAsFileTime() });
        let moment = (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime);
        let mut processes = HashMap::new();
        let mut at = 0;
        loop {
            // The system wrote a chain of entries into `room`, and `next` never leads out of it.
            let entry: Entry =
                unsafe { room.as_ptr().byte_add(at).cast::<Entry>().read_unaligned() };
            let name = if entry.name.is_null() {
                "idle".to_owned()
            } else {
                let length = usize::from(entry.name_bytes) / 2;
                let name = unsafe { std::slice::from_raw_parts(entry.name, length) };
                String::from_utf16_lossy(name).to_lowercase()
            };
            let process = Process {
                id: entry.id as u32,
                parent: entry.parent as u32,
                name,
                created: entry.created,
                cycles: entry.cycles,
                time: entry.user_time + entry.kernel_time,
                private: entry.private as u64,
                resident: entry.private_working_set.max(0) as u64,
                working_set: entry.working_set as u64,
                written: entry.written.max(0) as u64,
            };
            processes.insert(process.id, process);
            if entry.next == 0 {
                break;
            }
            at += entry.next as usize;
        }
        Self {
            counter,
            moment,
            processes,
        }
    }

    /// This process and everything it started.
    pub fn family(&self, root: u32) -> Vec<u32> {
        let mut found = vec![root];
        let mut at = 0;
        while at < found.len() {
            let parent = found[at];
            let born = self.processes.get(&parent).map_or(0, |one| one.created);
            let children = self.processes.values().filter(|one| {
                // Numbers are used again, so a child cannot be older than its parent.
                one.parent == parent && one.id != parent && one.created >= born
            });
            let children: Vec<u32> = children.map(|one| one.id).collect();
            found.extend(children.into_iter().filter(|id| *id != 0));
            at += 1;
        }
        found
    }
}

/// Percent of one core that a process used between two moments.
pub fn cpu(before: Option<&Process>, after: &Process, from: &Snapshot, to: &Snapshot) -> f64 {
    // A process that was started in between used all of its time in between.
    let before = before.filter(|before| before.created == after.created);
    if to.counter > from.counter {
        let used = after.cycles - before.map_or(0, |one| one.cycles).min(after.cycles);
        used as f64 / (to.counter - from.counter) as f64 * 100.0
    } else {
        let used = after.time - before.map_or(0, |one| one.time);
        used as f64 / (to.moment - from.moment).max(1) as f64 * 100.0
    }
}

/// Names of the running services and the process each one lives in.
pub fn services() -> Vec<(String, u32)> {
    let mut found = Vec::new();
    unsafe {
        let Ok(manager) = OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE) else {
            return found;
        };
        let (mut needed, mut count, mut resume) = (0, 0, 0);
        let mut room = vec![0u64; 1 << 15];
        let bytes = std::slice::from_raw_parts_mut(room.as_mut_ptr().cast::<u8>(), room.len() * 8);
        let listed = EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            Some(bytes),
            &mut needed,
            &mut count,
            Some(&mut resume),
            None,
        );
        if listed.is_ok() {
            let entries = room.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
            for entry in std::slice::from_raw_parts(entries, count as usize) {
                let name = PWSTR(entry.lpServiceName.0).to_string().unwrap_or_default();
                found.push((name, entry.ServiceStatusProcess.dwProcessId));
            }
        }
        let _ = CloseServiceHandle(manager);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_process_is_measured() {
        let before = Snapshot::take();
        let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let kept = vec![1u8; 32 << 20];
        while std::time::Instant::now() < until {
            std::hint::black_box(&kept);
        }
        let after = Snapshot::take();
        let id = std::process::id();
        let own = &after.processes[&id];
        assert!(own.name.contains("snapclutch"));
        assert!(own.private > 32 << 20 && own.resident > 32 << 20, "{own:?}");
        // One thread was busy. The others of the tests may have been too.
        let used = cpu(before.processes.get(&id), own, &before, &after);
        assert!(used > 40.0, "{used}");
        assert!(after.family(own.parent).contains(&id));
    }

    #[test]
    fn services_have_a_process() {
        let services = services();
        assert!(services
            .iter()
            .any(|(name, process)| name == "EventLog" && *process != 0));
    }
}
