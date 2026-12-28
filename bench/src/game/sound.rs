//! Quiet noise. A recorder has to encode real sound, but nobody should have to hear much of it.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::{
    core::Result,
    Win32::{
        Media::Audio::{
            eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
            MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            WAVEFORMATEX,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
};

/// About 55 dB below full scale.
const LOUDNESS: f32 = 0.0018;
const RATE: u32 = 48_000;

pub fn play(stop: &AtomicBool) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            0,
            0,
            &WAVEFORMATEX {
                // Floating point.
                wFormatTag: 3,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            },
            None,
        )?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        let output: IAudioRenderClient = client.GetService()?;
        let room = client.GetBufferSize()?;
        client.Start()?;
        let mut state = 1u32;
        while !stop.load(Relaxed) {
            WaitForSingleObject(event, 200);
            let free = room - client.GetCurrentPadding()?;
            if free == 0 {
                continue;
            }
            let samples = output.GetBuffer(free)?.cast::<f32>();
            for index in 0..free as usize * 2 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                samples
                    .add(index)
                    .write((state as i32 as f32 / i32::MAX as f32) * LOUDNESS);
            }
            output.ReleaseBuffer(free, 0)?;
        }
        client.Stop()
    }
}
