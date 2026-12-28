//! Finds the window or monitor to record, and notices when it is gone or changes.

use super::{
    d3d::{adapters, Adapter},
    monitors,
    source::Subject,
    system::other,
};
use crate::{size::Rect, CaptureError};
use snapclutch_core::{EncoderKind, Target};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
        Gdi::{
            GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
    },
    UI::{
        Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN},
        WindowsAndMessaging::{GetClientRect, GetForegroundWindow, IsIconic, IsWindow},
    },
};

pub struct Found {
    pub subject: Subject,
    /// Only this part of the picture is wanted.
    pub part: Option<Rect>,
    /// The monitor itself, or the one the window is on.
    pub monitor: HMONITOR,
    pub hdr: bool,
    pub white: f32,
    /// Best one first: the card of the monitor, because there the picture already is.
    pub adapters: Vec<Adapter>,
    /// Tells when anything about the monitors changes.
    factory: IDXGIFactory1,
}

pub fn find(target: &Target, encoder: Option<EncoderKind>) -> Result<Found, CaptureError> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(other)?;
    let mut adapters = adapters().map_err(other)?;
    let monitors = monitors::all(&adapters);
    let mut part = None;
    let (subject, handle) = match target {
        Target::Window { window, .. } => {
            let window = HWND(*window as *mut _);
            if !unsafe { IsWindow(Some(window)) }.as_bool() {
                return Err(CaptureError::TargetGone);
            }
            let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
            (Subject::Window(window), monitor)
        }
        Target::PrimaryMonitor => {
            let monitor = monitors::primary();
            (Subject::Monitor(monitor), monitor)
        }
        Target::Monitor { id } => {
            let monitor = monitors
                .iter()
                .find(|found| found.monitor.id == *id)
                .ok_or(CaptureError::TargetGone)?;
            (Subject::Monitor(monitor.handle), monitor.handle)
        }
        Target::Region {
            monitor,
            x,
            y,
            width,
            height,
        } => {
            let found = monitors
                .iter()
                .find(|found| found.monitor.id == *monitor)
                .ok_or(CaptureError::TargetGone)?;
            let size = (found.monitor.width, found.monitor.height);
            let inside = Rect::part(*x, *y, *width, *height, size);
            part = Some(inside.ok_or(CaptureError::TargetGone)?);
            (Subject::Monitor(found.handle), found.handle)
        }
    };
    let monitor = monitors.iter().find(|found| found.handle == handle);
    if let Some(monitor) = monitor {
        adapters.swap(0, monitor.adapter);
    }
    if let Some(kind) = encoder {
        // Stable, so the card of the monitor stays first among equals.
        adapters.sort_by_key(|adapter| super::encode::kind_of(adapter.vendor) != Some(kind));
    }
    Ok(Found {
        subject,
        part,
        monitor: handle,
        hdr: monitor.is_some_and(|found| found.monitor.hdr),
        white: monitor.map_or(80.0, |found| found.white),
        adapters,
        factory,
    })
}

impl Found {
    /// Size of the picture, as far as it is known before there is one.
    pub fn size(&self) -> (u32, u32) {
        match self.part {
            Some(part) => (part.width(), part.height()),
            None => self.whole_size(),
        }
    }

    /// Size of the window or monitor.
    pub fn whole_size(&self) -> (u32, u32) {
        if let Subject::Window(window) = self.subject {
            let mut area = RECT::default();
            // A minimised window has no inside.
            if unsafe { GetClientRect(window, &mut area) }.is_ok() && area.right > 1 {
                return (area.right as u32, area.bottom.max(1) as u32);
            }
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = unsafe { GetMonitorInfoW(self.monitor, &mut info) };
        let area = info.rcMonitor;
        let size = |length: i32, usual: u32| if length > 0 { length as u32 } else { usual };
        (
            size(area.right - area.left, 1920),
            size(area.bottom - area.top, 1080),
        )
    }

    /// Something about the monitors is different now: resolution, HDR, or which ones there are.
    pub fn is_outdated(&self) -> bool {
        !unsafe { self.factory.IsCurrent() }.as_bool()
    }

    pub fn exists(&self) -> bool {
        match self.subject {
            Subject::Window(window) => unsafe { IsWindow(Some(window)) }.as_bool(),
            Subject::Monitor(monitor) => {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool()
            }
        }
    }

    /// The window owns its monitor in the old exclusive way. Then the window manager has no picture of it.
    pub fn is_exclusive(&self) -> bool {
        let Subject::Window(window) = self.subject else {
            return false;
        };
        unsafe {
            GetForegroundWindow() == window
                && !IsIconic(window).as_bool()
                && SHQueryUserNotificationState() == Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
        }
    }
}
