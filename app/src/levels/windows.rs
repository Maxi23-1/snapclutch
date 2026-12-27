use super::{Peaks, SoundProgram, Wanted};
use crate::games::{description, path_of};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, Result, HSTRING},
    Win32::{
        Media::Audio::{
            eCapture, eCommunications, eRender, AudioSessionStateExpired,
            Endpoints::IAudioMeterInformation, IAudioClient, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED,
        },
    },
};

/// Programs come and go.
const LIST_EVERY: Duration = Duration::from_secs(1);
/// Of the microphone's stream that nobody reads, in units of 100 nanoseconds.
const BUFFER: i64 = 2_000_000;

struct Com;

impl Com {
    fn begin() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// Everybody who plays sound, on any device.
fn sessions(devices: &IMMDeviceEnumerator) -> Result<Vec<(PathBuf, IAudioSessionControl2)>> {
    let mut found = Vec::new();
    unsafe {
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for at in 0..outputs.GetCount()? {
            let manager: IAudioSessionManager2 = outputs.Item(at)?.Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            for at in 0..list.GetCount()? {
                let session: IAudioSessionControl2 = list.GetSession(at)?.cast()?;
                let is_over = session.GetState()? == AudioSessionStateExpired;
                let process = session.GetProcessId().unwrap_or(0);
                if is_over || process == 0 || process == std::process::id() {
                    continue;
                }
                found.extend(path_of(process).map(|path| (path, session)));
            }
        }
    }
    Ok(found)
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn programs() -> Vec<SoundProgram> {
    let find = || {
        let _com = Com::begin()?;
        let found = sessions(&enumerator()?)?;
        Ok::<_, windows::core::Error>(found.into_iter().map(|(path, _)| path).collect::<Vec<_>>())
    };
    let mut programs: Vec<SoundProgram> = find()
        .unwrap_or_default()
        .iter()
        .map(|path| SoundProgram {
            program: file_name(path),
            name: description(path).unwrap_or_else(|| {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }),
        })
        .collect();
    programs.sort_by_key(|one| (one.name.to_lowercase(), one.program.clone()));
    programs.dedup_by(|a, b| a.program == b.program);
    programs
}

/// A microphone is only measured while somebody listens to it, so this does.
struct Microphone {
    meter: IAudioMeterInformation,
    client: IAudioClient,
}

impl Microphone {
    fn open(devices: &IMMDeviceEnumerator, id: Option<&str>) -> Result<Self> {
        unsafe {
            let own = id.and_then(|id| devices.GetDevice(&HSTRING::from(id)).ok());
            let device: IMMDevice = match own {
                Some(device) => device,
                None => devices.GetDefaultAudioEndpoint(eCapture, eCommunications)?,
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let begun = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER, 0, format, None);
            CoTaskMemFree(Some(format as *const _));
            begun?;
            client.Start()?;
            Ok(Self {
                meter: device.Activate(CLSCTX_ALL, None)?,
                client,
            })
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// Calls `each` until it returns false.
pub fn measure(wanted: impl Fn() -> Wanted, mut each: impl FnMut(Peaks) -> bool) {
    let Ok(_com) = Com::begin() else {
        return;
    };
    let Ok(devices) = enumerator() else {
        return;
    };
    let mut now = wanted();
    let mut microphone = Microphone::open(&devices, now.mic.as_deref()).ok();
    let mut meters: Vec<(String, IAudioMeterInformation)> = Vec::new();
    let mut listed: Option<Instant> = None;
    loop {
        if listed.is_none_or(|at| at.elapsed() > LIST_EVERY) {
            listed = Some(Instant::now());
            let next = wanted();
            if next.mic != now.mic || microphone.is_none() {
                drop(microphone.take());
                microphone = Microphone::open(&devices, next.mic.as_deref()).ok();
            }
            now = next;
            let found = sessions(&devices).unwrap_or_default().into_iter();
            meters = found
                .filter_map(|(path, session)| Some((file_name(&path), session.cast().ok()?)))
                .collect();
        }
        let mut peaks = Peaks::default();
        for (program, meter) in &meters {
            let peak = unsafe { meter.GetPeakValue() }.unwrap_or(0.0);
            peaks.add(&now, program, peak);
        }
        if let Some(microphone) = &microphone {
            peaks.mic = unsafe { microphone.meter.GetPeakValue() }.unwrap_or(0.0);
        }
        if !each(peaks) {
            return;
        }
    }
}
