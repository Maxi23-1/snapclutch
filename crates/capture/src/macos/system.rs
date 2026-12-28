//! Small helpers for Apple's interfaces.

use super::plan::capture_error;
use crate::CaptureError;
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_media::{CMClock, CMTime, CMTimeFlags};
use objc2_foundation::NSError;
use snapclutch_replay::Time;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// For objects that Apple documents as safe to use from any thread, but whose bindings do not say so.
pub struct Anywhere<T>(pub T);
unsafe impl<T> Send for Anywhere<T> {}
unsafe impl<T> Sync for Anywhere<T> {}

/// Nanoseconds of the host clock.
pub fn now() -> Time {
    time(unsafe { CMClock::host_time_clock().time() }).unwrap_or(0)
}

pub fn time(time: CMTime) -> Option<Time> {
    // Copied, because the structure is packed.
    let (value, scale, flags) = (time.value, time.timescale, time.flags);
    let is_number = flags.contains(CMTimeFlags::Valid)
        && !flags.intersects(CMTimeFlags::ImpliedValueFlagsMask)
        && scale > 0;
    is_number.then(|| (value as i128 * 1_000_000_000 / scale as i128) as Time)
}

pub fn moment(time: Time) -> CMTime {
    unsafe { CMTime::new(time, 1_000_000_000) }
}

/// Turns a status of the C interfaces into a result.
pub fn check(status: i32, what: &str) -> Result<(), CaptureError> {
    if status == 0 {
        return Ok(());
    }
    Err(CaptureError::Other(format!("{what} failed with {status}")))
}

/// What ScreenCaptureKit says when something fails.
pub fn describe(error: &NSError) -> CaptureError {
    capture_error(error.code(), error.localizedDescription().to_string())
}

pub fn dictionary(entries: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let (keys, values): (Vec<_>, Vec<_>) = entries.iter().copied().unzip();
    CFDictionary::from_slices(&keys, &values)
}

pub fn runs(process: u32) -> bool {
    // It also fails for a program that is not ours to touch, and that one runs.
    unsafe { libc::kill(process as i32, 0) == 0 || *libc::__error() == libc::EPERM }
}

/// Lets a thread sleep until it should look at something or end.
#[derive(Default)]
pub struct Bell {
    state: Mutex<(bool, bool)>,
    rings: Condvar,
}

impl Bell {
    pub fn ring(&self) {
        self.state.lock().unwrap().0 = true;
        self.rings.notify_all();
    }

    pub fn end(&self) {
        self.state.lock().unwrap().1 = true;
        self.rings.notify_all();
    }

    pub fn is_over(&self) -> bool {
        self.state.lock().unwrap().1
    }

    /// `false` when it is over.
    pub fn wait(&self, patience: Duration) -> bool {
        let state = self.state.lock().unwrap();
        let waited = self
            .rings
            .wait_timeout_while(state, patience, |(rang, over)| !*rang && !*over);
        let mut state = waited.unwrap().0;
        state.0 = false;
        !state.1
    }
}
