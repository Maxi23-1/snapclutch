//! What this computer has.

use super::{
    content::{display_size, displays},
    encode::{codec_type, Encoder, Settings},
    generated::Drawings,
};
use crate::unix::free_disk;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_graphics::{
    CGDisplayCopyDisplayMode, CGDisplayIsBuiltin, CGDisplayMode, CGMainDisplayID,
};
use objc2_metal::{MTLCopyAllDevices, MTLDevice};
use objc2_video_toolbox::{
    kVTVideoEncoderList_CodecType, kVTVideoEncoderList_IsHardwareAccelerated,
    VTCopyVideoEncoderList,
};
use snapclutch_core::{Codec, EncoderInfo, EncoderKind, Gpu, Hardware, Monitor};
use std::{
    ffi::{c_void, CString},
    path::Path,
    ptr::{null, null_mut, NonNull},
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        Arc,
    },
    time::Instant,
};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *mut CFType;
    /// The answer belongs to what was handed in.
    fn IOPSGetProvidingPowerSourceType(info: *const CFType) -> *const CFString;
}

pub fn hardware(clips_folder: &Path) -> Hardware {
    let gpus = gpus();
    Hardware {
        cpu: text("machdep.cpu.brand_string"),
        cores: number("hw.physicalcpu") as u32,
        threads: number("hw.logicalcpu") as u32,
        memory: (number("hw.memsize") / (1 << 20)) as u32,
        monitors: monitors(),
        encoders: encoders(&gpus),
        gpus,
        free_disk: free_disk(clips_folder),
        on_battery: on_battery(),
    }
}

/// Reads a value of the kernel into `into` and says how long it is.
fn read(name: &str, into: *mut c_void, mut size: usize) -> Option<usize> {
    let name = CString::new(name).ok()?;
    let status = unsafe { libc::sysctlbyname(name.as_ptr(), into, &mut size, null_mut(), 0) };
    (status == 0).then_some(size)
}

fn number(name: &str) -> u64 {
    // Some values have only four bytes, and all these computers store the lowest one first.
    let mut value = 0u64;
    read(name, (&raw mut value).cast(), 8).map_or(0, |_| value)
}

fn text(name: &str) -> String {
    let mut value = [0u8; 256];
    let length = read(name, value.as_mut_ptr().cast(), value.len()).unwrap_or(0);
    let text = String::from_utf8_lossy(&value[..length]);
    text.trim_end_matches('\0').trim().to_owned()
}

fn gpus() -> Vec<Gpu> {
    let describe = |card: &objc2::runtime::ProtocolObject<dyn MTLDevice>| {
        let name = card.name().to_string();
        let shares = card.hasUnifiedMemory();
        let vendor = ["Apple", "AMD", "Intel", "NVIDIA"]
            .into_iter()
            .find(|vendor| name.contains(vendor));
        Gpu {
            vendor: vendor.unwrap_or_default().into(),
            memory: if shares {
                0
            } else {
                (card.recommendedMaxWorkingSetSize() / (1 << 20)) as u32
            },
            integrated: shares,
            // It is part of the system.
            driver: String::new(),
            name,
        }
    };
    MTLCopyAllDevices()
        .iter()
        .map(|card| describe(&card))
        .collect()
}

fn monitors() -> Vec<Monitor> {
    let describe = |(index, id): (usize, u32)| {
        let (width, height) = display_size(id)?;
        let refresh = CGDisplayMode::refresh_rate(CGDisplayCopyDisplayMode(id).as_deref()) as f32;
        Some(Monitor {
            id: id.to_string(),
            name: if CGDisplayIsBuiltin(id) {
                "Built-in display".into()
            } else {
                format!("Display {}", index + 1)
            },
            width,
            height,
            // Some built-in displays do not say it.
            refresh: if refresh > 0.0 { refresh } else { 60.0 },
            primary: id == CGMainDisplayID(),
            hdr: false,
        })
    };
    displays()
        .into_iter()
        .enumerate()
        .filter_map(describe)
        .collect()
}

/// Every encoder that the system lists for what we can store.
fn encoders(gpus: &[Gpu]) -> Vec<EncoderInfo> {
    let mut list = null();
    let status = unsafe { VTCopyVideoEncoderList(None, NonNull::from(&mut list)) };
    let Some(list) = NonNull::new(list.cast_mut()).filter(|_| status == 0) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray> = unsafe { CFRetained::from_raw(list) };
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    let (codec_key, hardware_key) = unsafe {
        (
            kVTVideoEncoderList_CodecType,
            kVTVideoEncoderList_IsHardwareAccelerated,
        )
    };
    let mut found: Vec<EncoderInfo> = Vec::new();
    for entry in list.iter() {
        let number = entry
            .get(codec_key)
            .and_then(|codec| codec.downcast::<CFNumber>().ok());
        let number = number
            .and_then(|number| number.as_i32())
            .map(|number| number as u32);
        let known = [Codec::H264, Codec::Hevc, Codec::Av1];
        let Some(codec) = known
            .into_iter()
            .find(|codec| Some(codec_type(*codec)) == number)
        else {
            continue;
        };
        let is_hardware = entry
            .get(hardware_key)
            .and_then(|is| is.downcast::<CFBoolean>().ok());
        let is_hardware = is_hardware.is_some_and(|is| is.as_bool());
        let kind = if is_hardware {
            EncoderKind::VideoToolbox
        } else {
            EncoderKind::Software
        };
        // One codec can have several, such as one for each graphics card.
        if !found
            .iter()
            .any(|encoder| (encoder.kind, encoder.codec) == (kind, codec))
        {
            found.push(EncoderInfo {
                kind,
                codec,
                gpu: gpus
                    .first()
                    .filter(|_| is_hardware)
                    .map_or(String::new(), |gpu| gpu.name.clone()),
                tested: false,
                speed: None,
            });
        }
    }
    found.sort_by_key(|encoder| (encoder.kind == EncoderKind::Software, encoder.codec as u8));
    found
}

pub fn test_encoders() -> Vec<EncoderInfo> {
    let mut encoders = encoders(&gpus());
    let Ok(drawings) = Drawings::new(1920, 1080) else {
        return encoders;
    };
    for encoder in &mut encoders {
        encoder.speed = measure(encoder.kind, encoder.codec, &drawings);
        encoder.tested = encoder.speed.is_some();
    }
    encoders
}

/// Pictures per second, or `None` when it does not work.
fn measure(kind: EncoderKind, codec: Codec, drawings: &Drawings) -> Option<f32> {
    const PICTURES: usize = 60;
    let settings = Settings {
        codec,
        width: 1920,
        height: 1080,
        fps: 60,
        bitrate: 20_000,
        key_interval: 1.0,
    };
    let count = Arc::new(AtomicUsize::new(0));
    let own = count.clone();
    let take = move |_, _, _: &[u8]| {
        own.fetch_add(1, SeqCst);
    };
    let encoder = Encoder::new(kind, &settings, Box::new(take)).ok()?;
    let start = Instant::now();
    for index in 0..PICTURES {
        let time = index as i64 * 1_000_000_000 / 60;
        encoder.encode(drawings.get(index), time, index == 0).ok()?;
    }
    encoder.finish();
    let seconds = start.elapsed().as_secs_f32();
    // Some may be left out to keep the bits per second, but not many.
    (count.load(SeqCst) > PICTURES / 2).then_some(PICTURES as f32 / seconds)
}

fn on_battery() -> bool {
    let Some(info) = NonNull::new(unsafe { IOPSCopyPowerSourcesInfo() }) else {
        return false;
    };
    let info: CFRetained<CFType> = unsafe { CFRetained::from_raw(info) };
    let kind = unsafe { IOPSGetProvidingPowerSourceType(&*info).as_ref() };
    kind.is_some_and(|kind| kind.to_string() == "Battery Power")
}
