//! Small wrappers around what every part of the backend asks Windows for.

use crate::CaptureError;
use snapclutch_replay::Time;
use std::{ffi::c_void, sync::OnceLock};
use windows::{
    core::{s, w, Error, Result, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
                CreateWaitableTimerExW, GetCurrentProcess, ResetEvent, SetEvent, SetWaitableTimer,
                WaitForMultipleObjects, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
            },
        },
        UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
    },
};

pub fn other(error: Error) -> CaptureError {
    CaptureError::Other(error.message() + &format!(" ({:#010x})", error.code().0))
}

/// Ticks of the performance counter as nanoseconds. All times of a recorder are on this clock.
pub fn from_ticks(ticks: i64) -> Time {
    static FREQUENCY: OnceLock<i64> = OnceLock::new();
    let frequency = *FREQUENCY.get_or_init(|| {
        let mut frequency = 0;
        let _ = unsafe { QueryPerformanceFrequency(&mut frequency) };
        frequency.max(1)
    });
    (ticks as i128 * 1_000_000_000 / frequency as i128) as Time
}

pub fn now() -> Time {
    let mut ticks = 0;
    let _ = unsafe { QueryPerformanceCounter(&mut ticks) };
    from_ticks(ticks)
}

pub struct Event(HANDLE);

unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    /// Wakes one waiting thread and then resets itself.
    pub fn new() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }

    /// Stays set until somebody resets it.
    pub fn lasting() -> Result<Self> {
        unsafe { CreateEventW(None, true, false, None) }.map(Self)
    }

    pub fn reset(&self) {
        let _ = unsafe { ResetEvent(self.0) };
    }

    pub fn is_set(&self) -> bool {
        wait(&[self.0], 0).is_some()
    }

    pub fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Exact to about half a millisecond, without making the clock of the whole computer tick faster.
pub struct Timer(HANDLE);

impl Timer {
    pub fn new() -> Result<Self> {
        let exact = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        };
        // Windows before 1803 has no exact ones.
        exact
            .or_else(|_| unsafe {
                CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0)
            })
            .map(Self)
    }

    pub fn start(&self, nanoseconds: Time) -> HANDLE {
        let due = -(nanoseconds / 100).max(1);
        let _ = unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) };
        self.0
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The index of the first handle that is set, or `None` after `milliseconds`.
pub fn wait(handles: &[HANDLE], milliseconds: u32) -> Option<usize> {
    let woken = unsafe { WaitForMultipleObjects(handles, false, milliseconds) };
    let index = woken.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
    (index < handles.len()).then_some(index)
}

/// COM for the current thread, given back when it is dropped.
pub struct Com;

impl Com {
    pub fn new() -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// Tells the scheduler that this thread must run on time, for as long as the value lives.
pub struct OnTime(HANDLE);

impl OnTime {
    pub fn sound() -> Self {
        Self::named(w!("Audio"))
    }

    /// For the thread that hands pictures on. It works for a fraction of a millisecond per picture.
    pub fn video() -> Self {
        Self::named(w!("Capture"))
    }

    fn named(task: PCWSTR) -> Self {
        let mut index = 0;
        Self(unsafe { AvSetMmThreadCharacteristicsW(task, &mut index) }.unwrap_or_default())
    }
}

impl Drop for OnTime {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
        }
    }
}

/// Real pixels instead of scaled ones for everything this thread asks about windows.
pub fn see_real_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// How the graphics card's scheduler treats the work of this whole process.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GpuPriority {
    Normal = 2,
    AboveNormal = 3,
    High = 4,
}

pub fn set_gpu_priority(priority: GpuPriority) -> bool {
    type SetClass = unsafe extern "system" fn(HANDLE, i32) -> i32;
    unsafe {
        // Has no import library, and is missing nowhere since Windows 7.
        let Some(set) = GetModuleHandleW(w!("gdi32.dll"))
            .ok()
            .and_then(|gdi| GetProcAddress(gdi, s!("D3DKMTSetProcessSchedulingPriorityClass")))
        else {
            return false;
        };
        let set: SetClass = std::mem::transmute::<*const c_void, SetClass>(set as *const c_void);
        set(GetCurrentProcess(), priority as i32) == 0
    }
}
