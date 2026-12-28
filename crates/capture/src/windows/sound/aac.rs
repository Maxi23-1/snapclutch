//! The AAC encoder that comes with Windows.

use crate::windows::encode::Foundation;
use snapclutch_replay::Time;
use std::mem::ManuallyDrop;
use windows::{
    core::{Result, GUID},
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::*,
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};

pub const RATE: u32 = 48_000;
/// Samples in one packet.
const BLOCK: usize = 1024;
/// After so many silent blocks nothing from before is left inside the encoder.
const SETTLED: u32 = 4;
/// Silence in as few bytes as the format allows: a pair of channels, or one, without any bands. The encoder
/// would fill it up to its usual size, and most tracks are silent most of the time.
const SILENCE: [&[u8]; 2] = [&[0, 0, 0x20, 0x07], &[0x21, 0x10, 0, 0, 0, 0x1c]];
const ENCODER: GUID = GUID::from_u128(0x93af0c51_2275_45d2_a35b_f2ba21caed00);

pub struct Aac {
    transform: IMFTransform,
    input: IMFSample,
    output: IMFSample,
    channels: usize,
    /// Samples that wait until a block is full.
    waiting: Vec<i16>,
    start: Time,
    packets: i64,
    /// Blocks of silence in a row.
    quiet: u32,
    pub headers: Vec<u8>,
    _foundation: Foundation,
}

impl Aac {
    /// `start` is when the first sample was heard.
    pub fn new(channels: u16, start: Time) -> Result<Self> {
        let foundation = Foundation::new()?;
        // Bytes per second. One channel needs less for the same quality.
        let speed = if channels == 1 { 12_000 } else { 20_000 };
        unsafe {
            let transform: IMFTransform = CoCreateInstance(&ENCODER, None, CLSCTX_INPROC_SERVER)?;
            let kind = |subtype| {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels as u32)?;
                Ok::<_, windows::core::Error>(kind)
            };
            let plain = kind(&MFAudioFormat_PCM)?;
            plain.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels as u32 * 2)?;
            plain.SetUINT32(
                &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                RATE * channels as u32 * 2,
            )?;
            let coded = kind(&MFAudioFormat_AAC)?;
            coded.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, speed)?;
            transform.SetInputType(0, &plain, 0)?;
            transform.SetOutputType(0, &coded, 0)?;

            let sample = |bytes| {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(bytes)?)?;
                Ok::<_, windows::core::Error>(sample)
            };
            let input = sample((BLOCK * channels as usize * 2) as u32)?;
            let output = sample(transform.GetOutputStreamInfo(0)?.cbSize.max(8192))?;

            // Twelve bytes of a structure come before the part that belongs into files.
            let mut headers = vec![0; 64];
            let mut length = 0;
            transform.GetOutputCurrentType(0)?.GetBlob(
                &MF_MT_USER_DATA,
                &mut headers,
                Some(&mut length),
            )?;
            headers.truncate(length as usize);
            if headers.len() < 14 {
                return Err(E_FAIL.into());
            }
            headers.drain(..12);
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                transform,
                input,
                output,
                channels: channels as usize,
                waiting: Vec::with_capacity(BLOCK * channels as usize),
                start,
                packets: 0,
                quiet: 0,
                headers,
                _foundation: foundation,
            })
        }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Length of one packet.
    pub fn duration() -> Time {
        BLOCK as Time * 1_000_000_000 / RATE as Time
    }

    /// Takes interleaved samples and hands over the packets that are complete, with their time.
    pub fn push(
        &mut self,
        samples: impl Iterator<Item = f32>,
        out: &mut dyn FnMut(Time, &[u8]),
    ) -> Result<()> {
        for sample in samples {
            self.waiting
                .push((sample * 32768.0).clamp(-32768.0, 32767.0) as i16);
            if self.waiting.len() == BLOCK * self.channels {
                let result = self.encode(out);
                self.waiting.clear();
                result?;
            }
        }
        Ok(())
    }

    /// Leaves out the whole blocks of a silence of `length` samples, and says how many samples are left of it.
    /// Only while it is silent already.
    pub fn skip(&mut self, length: usize) -> usize {
        debug_assert!(self.quiet > SETTLED);
        self.packets += (length / BLOCK) as i64;
        length % BLOCK
    }

    fn encode(&mut self, out: &mut dyn FnMut(Time, &[u8])) -> Result<()> {
        if self.waiting.iter().any(|sample| *sample != 0) {
            self.quiet = 0;
        } else {
            self.quiet += 1;
            if self.quiet > SETTLED {
                let time = self.next_time();
                out(time, SILENCE[self.channels - 1]);
                return Ok(());
            }
        }
        unsafe {
            let buffer = self.input.GetBufferByIndex(0)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(
                self.waiting.as_ptr().cast(),
                data,
                self.waiting.len() * 2,
            );
            buffer.Unlock()?;
            buffer.SetCurrentLength(self.waiting.len() as u32 * 2)?;
            // The encoder insists on a time, but it only passes it on. `take` counts packets instead.
            self.input.SetSampleTime(0)?;
            self.input.SetSampleDuration(Self::duration() / 100)?;
            self.transform.ProcessInput(0, &self.input, 0)?;
        }
        while self.take(out)? {}
        Ok(())
    }

    /// This encoder leaves out what others put in front, so there is no delay to take off.
    fn next_time(&mut self) -> Time {
        let samples = self.packets * BLOCK as i64;
        self.packets += 1;
        self.start + samples * 1_000_000_000 / RATE as i64
    }

    fn take(&mut self, out: &mut dyn FnMut(Time, &[u8])) -> Result<bool> {
        unsafe {
            let buffer = self.output.GetBufferByIndex(0)?;
            buffer.SetCurrentLength(0)?;
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
                pSample: ManuallyDrop::new(Some(self.output.clone())),
                ..Default::default()
            }];
            let result = self.transform.ProcessOutput(0, &mut buffers, &mut 0);
            ManuallyDrop::drop(&mut buffers[0].pSample);
            ManuallyDrop::drop(&mut buffers[0].pEvents);
            match result {
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(false),
                result => result?,
            }
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let data = std::slice::from_raw_parts(data, length as usize);
            let time = self.next_time();
            out(time, data);
            buffer.Unlock()?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::system::Com;

    #[test]
    fn sound_comes_out_where_it_went_in() {
        let _com = Com::new();
        let mut aac = Aac::new(2, 0).unwrap();
        let click = 20 * BLOCK + 500;
        // Never quite silent, so that every block is really encoded.
        let samples = (0..40 * BLOCK).flat_map(|at| match at {
            at if at == click => [0.9; 2],
            at => [(at % 2) as f32 / 30_000.0; 2],
        });
        let mut packets = Vec::new();
        // All packets have the same size. What is not needed is filled with zeros.
        let used = |data: &[u8]| data.iter().filter(|byte| **byte != 0).count();
        aac.push(samples, &mut |_, data| packets.push(used(data)))
            .unwrap();
        // Decoded, it is at the very sample where it was. `next_time` relies on that.
        let fullest = (0..packets.len()).max_by_key(|at| packets[*at]).unwrap();
        assert_eq!(fullest, click / BLOCK);
    }

    #[test]
    fn silence_is_small_and_keeps_the_time() {
        let _com = Com::new();
        let mut aac = Aac::new(2, 0).unwrap();
        let mut packets = Vec::new();
        for level in [0.5, 0.0, 0.5] {
            let tone = (0..20 * BLOCK * 2).map(|at| (at as f32 * 0.05).sin() * level);
            aac.push(tone, &mut |time, data| packets.push((time, data.len())))
                .unwrap();
        }
        let small = packets.iter().filter(|(_, size)| *size < 10).count();
        assert_eq!(small, 20 - SETTLED as usize);
        assert!(packets
            .windows(2)
            .all(|pair| (pair[1].0 - pair[0].0).abs_diff(Aac::duration()) <= 1));
    }

    #[test]
    fn a_skipped_silence_keeps_the_time() {
        let _com = Com::new();
        let mut aac = Aac::new(2, 0).unwrap();
        let mut packets = Vec::new();
        let used = |data: &[u8]| data.iter().filter(|byte| **byte != 0).count();
        let mut push = |aac: &mut Aac, samples: usize, level: f32| {
            let tone = (0..samples * 2).map(|at| (at as f32 * 0.3).sin() * level);
            aac.push(tone, &mut |time, data| packets.push((used(data), time)))
                .unwrap();
        };
        push(&mut aac, 10 * BLOCK + 5, 0.0);
        let left = aac.skip(1000 * BLOCK + 7);
        assert_eq!(left, 7);
        push(&mut aac, left + 10 * BLOCK - 12, 0.0);
        // Block 1020 is the only loud one.
        push(&mut aac, BLOCK, 0.9);
        push(&mut aac, 10 * BLOCK, 0.0);
        let expected = 1020 * BLOCK as Time * 1_000_000_000 / RATE as Time;
        let loud = packets.iter().max().unwrap().1;
        assert!((loud - expected).abs() <= Aac::duration(), "{loud}");
    }
}
