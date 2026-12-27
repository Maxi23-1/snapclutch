//! Finds a program by its file name.

use windows::{
    core::Owned,
    Win32::{
        Foundation::{HANDLE, WAIT_TIMEOUT},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        },
    },
};

/// A program that is running, or was.
pub struct Program {
    pub id: u32,
    handle: Owned<HANDLE>,
}

impl Program {
    /// The first process of this program that is not a helper of another one.
    pub fn find(name: &str) -> Option<Self> {
        let id = head(&processes(name))?;
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.ok()?;
        Some(Self {
            id,
            handle: unsafe { Owned::new(handle) },
        })
    }

    pub fn runs(&self) -> bool {
        unsafe { WaitForSingleObject(*self.handle, 0) == WAIT_TIMEOUT }
    }
}

/// Process and parent of everything with this file name.
fn processes(name: &str) -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let snapshot = Owned::new(snapshot);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(*snapshot, &mut entry);
        while more.is_ok() {
            if crate::windows::d3d::text(&entry.szExeFile).eq_ignore_ascii_case(name) {
                found.push((entry.th32ProcessID, entry.th32ParentProcessID));
            }
            more = Process32NextW(*snapshot, &mut entry);
        }
    }
    found
}

/// Programs like browsers play sound in one of many helpers. Recording their common parent has all of them.
fn head(family: &[(u32, u32)]) -> Option<u32> {
    let is_helper = |parent: u32| family.iter().any(|(id, _)| *id == parent);
    family
        .iter()
        .find(|(_, parent)| !is_helper(*parent))
        .or(family.first())
        .map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_parent_of_all_helpers() {
        assert_eq!(head(&[(30, 20), (20, 10), (40, 20)]), Some(20));
        assert_eq!(head(&[]), None);
        // Ids are used again, so parents can go round in circles.
        assert_eq!(head(&[(1, 2), (2, 1)]), Some(1));
    }

    #[test]
    fn a_running_program_is_found_and_runs() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_string_lossy().into_owned();
        assert!(Program::find(&name.to_uppercase()).unwrap().runs());
        assert!(Program::find("no-such-program.exe").is_none());
    }
}
