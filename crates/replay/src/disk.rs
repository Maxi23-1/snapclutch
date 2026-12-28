//! How much room there is.

use std::path::Path;

/// Free bytes on the drive of a folder that exists. `None` if the system does not tell.
#[cfg(windows)]
pub fn free(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            folder: *const u16,
            free: *mut u64,
            total: *mut u64,
            all_free: *mut u64,
        ) -> i32;
    }
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, none) = (0, std::ptr::null_mut());
    // SAFETY: the name ends with a zero, and the system writes one number and accepts null for the others.
    let found = unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, none, none) };
    (found != 0).then_some(free)
}

#[cfg(unix)]
#[allow(
    clippy::unnecessary_cast,
    reason = "the numbers have another size on each system"
)]
pub fn free(folder: &Path) -> Option<u64> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let folder = CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: a struct of numbers, for which zeros are fine.
    let mut found: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the name ends with a zero, and the struct is ours.
    let done = unsafe { libc::statvfs(folder.as_ptr(), &mut found) };
    (done == 0).then(|| found.f_bavail as u64 * found.f_frsize as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_drive_of_a_folder() {
        assert!(free(&std::env::temp_dir()).is_some_and(|free| free > 0));
        assert_eq!(free(Path::new("/this/is/not/there")), None);
    }
}
