//! What macOS and Linux have in common.

use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

/// Free gigabytes where a folder is.
#[allow(
    clippy::unnecessary_cast,
    reason = "the numbers have another size on each system"
)]
pub fn free_disk(folder: &Path) -> u32 {
    // The folder may not exist yet, but the drive does.
    for folder in folder.ancestors() {
        let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
            break;
        };
        let mut found: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut found) } == 0 {
            return (found.f_bavail as u64 * found.f_frsize as u64 / (1 << 30)) as u32;
        }
    }
    0
}
