//! What this computer has.

use super::{
    d3d::{adapters, Adapter, Device, AMD, INTEL, NVIDIA},
    encode::{self, listed_transforms, Settings},
    monitors,
    system::{now, wait, Com},
};
use snapclutch_core::{Codec, EncoderInfo, Gpu, Hardware};
use snapclutch_replay::Time;
use std::{collections::HashSet, ffi::c_void, path::Path};
use windows::{
    core::{s, w, Interface, GUID, HSTRING},
    Win32::{
        Graphics::Dxgi::IDXGIDevice,
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
            SystemInformation::{
                GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, RelationProcessorCore,
                MEMORYSTATUSEX, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
            },
        },
    },
};

const MEGABYTE: u64 = 1024 * 1024;

pub fn hardware(clips_folder: &Path) -> Hardware {
    let _com = Com::new();
    super::system::see_real_pixels();
    let all = adapters().unwrap_or_default();
    // Virtual monitors make a card appear twice.
    let mut names = HashSet::new();
    let mut adapters = all.clone();
    adapters.retain(|adapter| names.insert(adapter.name.clone()));
    let mut encoders = Vec::new();
    for adapter in &adapters {
        for (kind, codec) in listed_transforms(adapter) {
            encoders.push(EncoderInfo {
                kind,
                codec,
                gpu: adapter.name.clone(),
                tested: false,
                speed: None,
            });
        }
    }
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    Hardware {
        cpu: processor_name(),
        cores: cores(),
        threads: std::thread::available_parallelism().map_or(1, |count| count.get() as u32),
        memory: (memory.ullTotalPhys / MEGABYTE) as u32,
        gpus: adapters.iter().map(describe).collect(),
        monitors: monitors::all(&all)
            .into_iter()
            .map(|found| found.monitor)
            .collect(),
        encoders,
        free_disk: free_disk(clips_folder),
        on_battery: on_battery(),
    }
}

fn processor_name() -> String {
    let mut wide = [0u16; 128];
    let mut size = size_of_val(&wide) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(wide.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if read.is_err() {
        return String::new();
    }
    super::d3d::text(&wide).trim().into()
}

fn cores() -> u32 {
    let mut size = 0;
    let mut count = 0;
    unsafe {
        // Only asks for the size.
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut size);
        let mut room = vec![0u64; size as usize / 8 + 1];
        let start = room.as_mut_ptr() as *mut u8;
        let info = start as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(info), &mut size).is_ok() {
            let mut at = 0;
            while at < size {
                let entry =
                    start.add(at as usize) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
                at += (*entry).Size.max(8);
                count += 1;
            }
        }
    }
    count
}

fn free_disk(folder: &Path) -> u32 {
    let mut free = 0;
    // The folder may not exist yet, but the drive does.
    for folder in folder
        .ancestors()
        .filter(|part| !part.as_os_str().is_empty())
    {
        let folder = HSTRING::from(folder);
        if unsafe { GetDiskFreeSpaceExW(&folder, Some(&mut free), None, None) }.is_ok() {
            break;
        }
    }
    (free / MEGABYTE / 1024) as u32
}

fn on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 0
}

fn describe(adapter: &Adapter) -> Gpu {
    let memory = unsafe { adapter.adapter.GetDesc1() }.map_or(0, |desc| {
        (desc.DedicatedVideoMemory as u64 / MEGABYTE) as u32
    });
    let vendor = match adapter.vendor {
        NVIDIA => "NVIDIA",
        AMD => "AMD",
        INTEL => "Intel",
        _ => "",
    };
    // This old question is still the only way to the version without the registry.
    let version = unsafe { adapter.adapter.CheckInterfaceSupport(&IDXGIDevice::IID) };
    Gpu {
        name: adapter.name.clone(),
        vendor: vendor.into(),
        memory,
        integrated: is_integrated(adapter.luid).unwrap_or(memory < 1024),
        driver: version.map_or(String::new(), |version| {
            driver_version(version as u64, adapter.vendor)
        }),
    }
}

/// Four numbers of 16 bits. NVIDIA hides the version that everybody knows in the last five digits.
fn driver_version(version: u64, vendor: u32) -> String {
    let part = |index: u32| (version >> (48 - index * 16)) & 0xffff;
    if vendor == NVIDIA {
        let known = part(2) % 10 * 10_000 + part(3);
        return format!("{}.{:02}", known / 100, known % 100);
    }
    format!("{}.{}.{}.{}", part(0), part(1), part(2), part(3))
}

/// Asks DXCore, which knows it but is missing before Windows 10 2004. So it is only loaded by hand.
fn is_integrated(luid: i64) -> Option<bool> {
    use windows::Win32::{
        Foundation::LUID,
        Graphics::DXCore::{IDXCoreAdapter, IDXCoreAdapterFactory, IsIntegrated},
    };
    type Create =
        unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> windows::core::HRESULT;
    unsafe {
        let library = LoadLibraryExW(w!("dxcore.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let create = GetProcAddress(library, s!("DXCoreCreateAdapterFactory"))?;
        let create: Create = std::mem::transmute(create);
        let mut factory = std::ptr::null_mut();
        create(&IDXCoreAdapterFactory::IID, &mut factory)
            .ok()
            .ok()?;
        let factory = IDXCoreAdapterFactory::from_raw(factory);
        let luid = LUID {
            LowPart: luid as u32,
            HighPart: (luid >> 32) as i32,
        };
        let adapter: IDXCoreAdapter = factory.GetAdapterByLuid(&luid).ok()?;
        let mut integrated = false;
        adapter
            .GetProperty(
                IsIntegrated,
                size_of_val(&integrated),
                (&raw mut integrated).cast(),
            )
            .ok()?;
        Some(integrated)
    }
}

/// Encodes a short test with everything that is listed.
pub fn test_encoders() -> Vec<EncoderInfo> {
    let _com = Com::new();
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for adapter in adapters().unwrap_or_default() {
        // Virtual monitors make a card appear twice, and two equal cards give the same answer.
        if !seen.insert(adapter.name.clone()) {
            continue;
        }
        let Ok(device) = Device::new(&adapter) else {
            continue;
        };
        let Some(kind) = encode::kind_of(adapter.vendor) else {
            continue;
        };
        let listed = listed_transforms(&adapter);
        for codec in [Codec::H264, Codec::Hevc, Codec::Av1] {
            let speed = speed(&device, codec);
            if speed.is_some() || listed.contains(&(kind, codec)) {
                found.push(EncoderInfo {
                    kind,
                    codec,
                    gpu: adapter.name.clone(),
                    tested: speed.is_some(),
                    speed,
                });
            }
        }
    }
    found
}

/// Pictures per second at 1080p, or `None` if it does not work.
fn speed(device: &Device, codec: Codec) -> Option<f32> {
    const PICTURES: usize = 240;
    const PATIENCE: Time = 3_000_000_000;
    let settings = Settings {
        codec,
        width: 1920,
        height: 1080,
        fps: 60,
        bitrate: 20_000,
    };
    let mut encoder = encode::open(device, settings).ok()?;
    let (mut sent, mut done) = (0, 0);
    let start = now();
    while done < PICTURES {
        while let Some(surface) = encoder.free().filter(|_| sent < PICTURES) {
            let time = start + sent as Time * 16_666_667;
            encoder.submit(surface, time, sent == 0).ok()?;
            sent += 1;
        }
        if let Some(pending) = encoder.pending() {
            wait(&[pending], 100);
        }
        encoder.collect(&mut |_| done += 1).ok()?;
        if now() - start > PATIENCE {
            return None;
        }
    }
    Some(PICTURES as f32 / ((now() - start) as f32 / 1e9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_look_as_the_makers_write_them() {
        let version = |parts: [u64; 4]| parts.iter().fold(0, |all, part| all << 16 | part);
        let nvidia = version([32, 0, 16, 1088]);
        assert_eq!(driver_version(nvidia, NVIDIA), "610.88");
        assert_eq!(driver_version(version([32, 0, 15, 6094]), NVIDIA), "560.94");
        let intel = version([32, 0, 101, 6314]);
        assert_eq!(driver_version(intel, INTEL), "32.0.101.6314");
    }

    #[test]
    fn knows_processor_and_disk() {
        assert!(!processor_name().is_empty());
        assert!(cores() > 0);
        let missing = std::env::temp_dir().join("not/there/yet");
        assert_eq!(free_disk(&missing), free_disk(&std::env::temp_dir()));
    }
}
