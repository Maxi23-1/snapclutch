//! Streams that deliver what programs play and what microphones hear.

use super::aac::RATE;
use crate::windows::system::{now, Event};
use snapclutch_replay::Time;
use std::{
    mem::ManuallyDrop,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{sync_channel, SyncSender},
        Arc,
    },
    time::Duration,
};
use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::{E_FAIL, PROPERTYKEY},
        Media::Audio::*,
        System::{
            Com::{CoCreateInstance, StructuredStorage::PROPVARIANT, BLOB, CLSCTX_ALL},
            Variant::VT_BLOB,
        },
    },
};

/// How much a stream shall hold while nobody looks. Those of programs hold 30 ms all the same.
const BUFFER: Duration = Duration::from_secs(1);
const FLOAT: u16 = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// A program and everything it started.
    Program(u32),
    /// Everything but a program and what it started.
    AllBut(u32),
    /// This microphone, or the one that the system prefers.
    Microphone(Option<String>),
}

pub struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Stream {
    /// Always delivers two channels of floats.
    pub fn open(what: &What) -> Result<Self> {
        unsafe {
            let (client, flags) = match what {
                What::Program(process) => (
                    process_loopback(*process, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)?,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                ),
                What::AllBut(process) => {
                    let client = process_loopback(
                        *process,
                        PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
                    )
                    // Windows before version 2004 cannot tell programs apart.
                    .or_else(|_| device(eRender, None))?;
                    (client, AUDCLNT_STREAMFLAGS_LOOPBACK)
                }
                What::Microphone(id) => (device(eCapture, id.as_deref())?, 0),
            };
            let format = WAVEFORMATEX {
                wFormatTag: FLOAT,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER.as_nanos() as i64 / 100,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture })
        }
    }

    /// Hands over every block that has arrived, with the moment at which it was heard.
    pub fn read(&self, out: &mut dyn FnMut(Time, &[f32])) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut moment) = (std::ptr::null_mut(), 0, 0, 0);
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut moment),
                )?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    let is_wrong = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0;
                    let time = heard((!is_wrong).then_some(moment), now());
                    out(
                        time,
                        std::slice::from_raw_parts(data.cast(), frames as usize * 2),
                    );
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

/// When a block was heard. Some drivers send nonsense without saying so, and nothing would be heard any more after
/// a time from the future.
fn heard(moment: Option<u64>, now: Time) -> Time {
    const OLDEST: Time = 2_000_000_000;
    const NEWEST: Time = 50_000_000;
    moment
        .and_then(|moment| Time::try_from(moment).ok()?.checked_mul(100))
        .filter(|time| (now - OLDEST..=now + NEWEST).contains(time))
        .unwrap_or(now)
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

unsafe fn device(flow: EDataFlow, id: Option<&str>) -> Result<IAudioClient> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = match id {
        Some(id) => devices.GetDevice(&HSTRING::from(id))?,
        None => devices.GetDefaultAudioEndpoint(flow, eConsole)?,
    };
    device.Activate(CLSCTX_ALL, None)
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

unsafe fn process_loopback(process: u32, mode: PROCESS_LOOPBACK_MODE) -> Result<IAudioClient> {
    let mut wanted = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process,
                ProcessLoopbackMode: mode,
            },
        },
    };
    let mut parameters = PROPVARIANT::default();
    let inner = &mut *parameters.Anonymous.Anonymous;
    inner.vt = VT_BLOB;
    inner.Anonymous.blob = BLOB {
        cbSize: size_of_val(&wanted) as u32,
        pBlobData: (&raw mut wanted).cast(),
    };
    // Points at `wanted`, which must not be freed as if it came from COM.
    let parameters = ManuallyDrop::new(parameters);

    let (done, waiting) = sync_channel(1);
    let done: IActivateAudioInterfaceCompletionHandler = Done(done).into();
    let operation = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&*parameters),
        &done,
    )?;
    waiting
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| windows::core::Error::from(E_FAIL))?;
    let (mut result, mut client) = (HRESULT(0), None::<IUnknown>);
    operation.GetActivateResult(&mut result, &mut client)?;
    result.ok()?;
    client
        .ok_or_else(|| windows::core::Error::from(E_FAIL))?
        .cast()
}

/// Says when microphones come, go, or change their rank.
pub struct Devices {
    devices: IMMDeviceEnumerator,
    client: IMMNotificationClient,
    state: Arc<State>,
}

struct State {
    changed: AtomicBool,
    wake: Arc<Event>,
}

#[implement(IMMNotificationClient)]
struct Watcher(Arc<State>);

impl Watcher_Impl {
    fn tell(&self) -> Result<()> {
        self.0.changed.store(true, Relaxed);
        self.0.wake.set();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell()
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.tell()
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.tell()
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eCapture && role == eConsole {
            self.tell()?;
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl Devices {
    pub fn new(wake: Arc<Event>) -> Result<Self> {
        let state = Arc::new(State {
            changed: AtomicBool::new(false),
            wake,
        });
        let client: IMMNotificationClient = Watcher(state.clone()).into();
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices.RegisterEndpointNotificationCallback(&client)?;
            Ok(Self {
                devices,
                client,
                state,
            })
        }
    }

    /// True once after every change.
    pub fn changed(&self) -> bool {
        self.state.changed.swap(false, Relaxed)
    }

    /// Id of the microphone that the system prefers.
    pub fn default_microphone(&self) -> Option<String> {
        use windows::Win32::System::Com::CoTaskMemFree;
        unsafe {
            let device = self
                .devices
                .GetDefaultAudioEndpoint(eCapture, eConsole)
                .ok()?;
            let id = device.GetId().ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0 as *const _));
            text
        }
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_from_a_driver_is_not_believed() {
        const SECOND: Time = 1_000_000_000;
        let now = 5_000 * SECOND;
        let stamp = |time: Time| Some(time as u64 / 100);
        assert_eq!(heard(stamp(now - SECOND / 10), now), now - SECOND / 10);
        for wrong in [
            None,
            Some(0),
            Some(u64::MAX),
            stamp(now + SECOND),
            stamp(now - 60 * SECOND),
        ] {
            assert_eq!(heard(wrong, now), now);
        }
    }
}
