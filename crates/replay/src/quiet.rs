//! Low priority for the thread that writes the ring file.

#[cfg(windows)]
mod system {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const BACKGROUND_BEGIN: i32 = 0x10000;
    const BACKGROUND_END: i32 = 0x20000;

    pub fn begin() {
        // SAFETY: the pseudo handle of the current thread is always valid.
        unsafe { SetThreadPriority(GetCurrentThread(), BACKGROUND_BEGIN) };
    }
    pub fn end() {
        // SAFETY: as above.
        unsafe { SetThreadPriority(GetCurrentThread(), BACKGROUND_END) };
    }
}

#[cfg(target_os = "macos")]
mod system {
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    const DEFAULT: u32 = 0x15;
    const BACKGROUND: u32 = 0x09;

    pub fn begin() {
        // SAFETY: changes only the calling thread, and the classes are documented constants.
        unsafe { pthread_set_qos_class_self_np(BACKGROUND, 0) };
    }
    pub fn end() {
        // SAFETY: as above.
        unsafe { pthread_set_qos_class_self_np(DEFAULT, 0) };
    }
}

/// Linux does not let a normal program raise its priority again, so there the thread stays as it is.
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    pub fn begin() {}
    pub fn end() {}
}

/// Runs `work` with low priority for the processor and the disk. Never take a lock inside that a capture thread
/// also takes: a busy game could keep this thread from giving it back.
pub fn quietly<T>(work: impl FnOnce() -> T) -> T {
    system::begin();
    let result = work();
    system::end();
    result
}
