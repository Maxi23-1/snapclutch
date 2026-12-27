use std::io;
use std::path::{Path, PathBuf};

use crate::SourceError;

/// Left free for everybody else. A full system disk troubles every program, a recording one most.
const RESERVE: u64 = 300 * 1024 * 1024;
/// Bytes between two looks.
const STEP: u64 = 32 * 1024 * 1024;

/// Watches the free space of the disk that a download goes to.
pub(crate) struct Room {
    folder: PathBuf,
    next: u64,
}

impl Room {
    /// Fails if `needed` bytes do not fit.
    pub fn new(file: &Path, needed: u64) -> Result<Self, SourceError> {
        let folder = file.parent().unwrap_or(file).to_owned();
        check(&folder, needed)?;
        Ok(Self { folder, next: STEP })
    }

    /// To be told now and then how much was written so far.
    pub fn written(&mut self, bytes: u64) -> Result<(), SourceError> {
        if bytes < self.next {
            return Ok(());
        }
        self.next = bytes + STEP;
        check(&self.folder, 0)
    }
}

fn check(folder: &Path, needed: u64) -> Result<(), SourceError> {
    match free(folder) {
        Ok(free) if free < needed.saturating_add(RESERVE) => Err(SourceError::DiskFull),
        // Network drives do not always tell. Writing will fail by itself then.
        _ => Ok(()),
    }
}

#[cfg(windows)]
fn free(folder: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: the name ends with a zero, and the other results may be null.
    let fine = unsafe {
        GetDiskFreeSpaceExW(
            name.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if fine == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

#[cfg(unix)]
fn free(folder: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(folder.as_os_str().as_bytes())?;
    // SAFETY: plain numbers, for which zero is fine.
    let mut about: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the name ends with a zero, and `about` lives long enough.
    if unsafe { libc::statvfs(name.as_ptr(), &mut about) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // Their size differs between systems.
    #[allow(clippy::unnecessary_cast)]
    Ok(about.f_bavail as u64 * about.f_frsize as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn refuses_what_cannot_fit() {
        let dir = TempDir::new("room");
        let file = dir.path().join("video");
        assert!(free(dir.path()).unwrap() > 0);
        assert_eq!(
            Room::new(&file, u64::MAX).err(),
            Some(SourceError::DiskFull)
        );
        // Nobody knows about a folder that is not there.
        assert!(free(&dir.path().join("none")).is_err());
    }
}
