//! What is connected, with names and ids that survive a restart.

use super::d3d::{outputs, text, Adapter};
use snapclutch_core::Monitor;
use windows::{
    core::Interface,
    Win32::{
        Devices::Display::*,
        Foundation::{ERROR_SUCCESS, POINT},
        Graphics::{
            Dxgi::{Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, IDXGIOutput, IDXGIOutput6},
            Gdi::{MonitorFromPoint, HMONITOR, MONITOR_DEFAULTTOPRIMARY},
        },
    },
};

/// A connected monitor and where to find it.
pub struct Found {
    pub monitor: Monitor,
    pub handle: HMONITOR,
    /// Index of its graphics card.
    pub adapter: usize,
    /// Brightness of the white of normal programs, in nits. Only matters for HDR.
    pub white: f32,
}

/// What the display settings know and the graphics interface does not.
struct Details {
    /// Such as `\\.\DISPLAY1`, which is how both sides name it.
    source: String,
    path: String,
    name: String,
    refresh: f32,
    white: f32,
}

pub fn primary() -> HMONITOR {
    unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}

pub fn all(adapters: &[Adapter]) -> Vec<Found> {
    let details = details();
    let primary = primary();
    let mut found = Vec::new();
    for (index, adapter) in adapters.iter().enumerate() {
        for output in outputs(&adapter.adapter) {
            let Ok(desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };
            let source = text(&desc.DeviceName);
            let detail = details.iter().find(|detail| detail.source == source);
            let area = desc.DesktopCoordinates;
            found.push(Found {
                monitor: Monitor {
                    id: detail.map_or(source.clone(), |detail| detail.path.clone()),
                    name: detail
                        .map(|detail| detail.name.clone())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| source.trim_start_matches(r"\\.\").into()),
                    width: (area.right - area.left) as u32,
                    height: (area.bottom - area.top) as u32,
                    refresh: detail.map_or(0.0, |detail| detail.refresh),
                    primary: desc.Monitor == primary,
                    hdr: is_hdr(&output),
                },
                handle: desc.Monitor,
                adapter: index,
                white: detail.map_or(80.0, |detail| detail.white),
            });
        }
    }
    found
}

fn is_hdr(output: &IDXGIOutput) -> bool {
    output
        .cast::<IDXGIOutput6>()
        .and_then(|output| unsafe { output.GetDesc1() })
        .is_ok_and(|desc| desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
}

fn details() -> Vec<Details> {
    let (mut paths, mut modes) = (Vec::new(), Vec::new());
    // What is connected can change between the two calls.
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0, 0);
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
                != ERROR_SUCCESS
            {
                return Vec::new();
            }
            paths.resize(path_count as usize, DISPLAYCONFIG_PATH_INFO::default());
            modes.resize(mode_count as usize, DISPLAYCONFIG_MODE_INFO::default());
            let read = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            );
            if read == ERROR_SUCCESS {
                paths.truncate(path_count as usize);
                return paths.iter().map(|path| detail(path)).collect();
            }
        }
    }
    Vec::new()
}

unsafe fn detail(path: &DISPLAYCONFIG_PATH_INFO) -> Details {
    let header = |kind, size: usize, adapter, id| DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size as u32,
        adapterId: adapter,
        id,
    };
    let (from, to) = (&path.sourceInfo, &path.targetInfo);

    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    source.header = header(
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        size_of_val(&source),
        from.adapterId,
        from.id,
    );
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    target.header = header(
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        size_of_val(&target),
        to.adapterId,
        to.id,
    );
    let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
    white.header = header(
        DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
        size_of_val(&white),
        to.adapterId,
        to.id,
    );
    // Where one of these fails, its fields stay empty.
    DisplayConfigGetDeviceInfo(&mut source.header);
    DisplayConfigGetDeviceInfo(&mut target.header);
    DisplayConfigGetDeviceInfo(&mut white.header);
    let rate = to.refreshRate;
    Details {
        source: text(&source.viewGdiDeviceName),
        path: text(&target.monitorDevicePath),
        name: text(&target.monitorFriendlyDeviceName),
        refresh: rate.Numerator as f32 / rate.Denominator.max(1) as f32,
        // A thousand of these are 80 nits.
        white: (white.SDRWhiteLevel as f32 * 0.08).max(80.0),
    }
}
