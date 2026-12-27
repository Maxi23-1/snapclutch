//! The AAC encoder of AudioToolbox.

use super::{
    plan::{aac_headers, packet_time, BLOCK, RATE},
    system::check,
};
use crate::CaptureError;
use objc2_audio_toolbox::*;
use objc2_core_audio_types::*;
use snapclutch_replay::Time;
use std::{
    ffi::c_void,
    ptr::{null_mut, NonNull},
};

/// Our own answer when it asks for more than there is. Any number that is not zero works.
const NO_MORE: i32 = i32::from_be_bytes(*b"wait");

pub struct Aac {
    converter: AudioConverterRef,
    channels: usize,
    /// Samples that wait until a block is full.
    waiting: Vec<f32>,
    packet: Vec<u8>,
    start: Time,
    packets: i64,
    delay: i64,
}

// The converter may move between threads, only not be used by two at once.
unsafe impl Send for Aac {}

pub fn float_format(channels: usize) -> AudioStreamBasicDescription {
    let bytes = channels as u32 * 4;
    AudioStreamBasicDescription {
        mSampleRate: RATE as f64,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: bytes,
        mFramesPerPacket: 1,
        mBytesPerFrame: bytes,
        mChannelsPerFrame: channels as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    }
}

impl Aac {
    /// `start` is when the first sample was heard.
    pub fn new(channels: usize, start: Time) -> Result<Self, CaptureError> {
        let mut from = float_format(channels);
        let mut to = AudioStreamBasicDescription {
            mSampleRate: RATE as f64,
            mFormatID: kAudioFormatMPEG4AAC,
            mFormatFlags: 0,
            mBytesPerPacket: 0,
            mFramesPerPacket: BLOCK as u32,
            mBytesPerFrame: 0,
            mChannelsPerFrame: channels as u32,
            mBitsPerChannel: 0,
            mReserved: 0,
        };
        let mut converter = null_mut();
        let status = unsafe {
            AudioConverterNew(
                NonNull::from(&mut from),
                NonNull::from(&mut to),
                NonNull::from(&mut converter),
            )
        };
        check(status, "opening the encoder for sound")?;
        let mut aac = Self {
            converter,
            channels,
            waiting: Vec::with_capacity(BLOCK * channels),
            packet: Vec::new(),
            start,
            packets: 0,
            delay: 0,
        };
        // One channel needs less for the same quality.
        let mut bits: u32 = if channels == 1 { 96_000 } else { 160_000 };
        let status = unsafe {
            let bits = NonNull::from(&mut bits).cast();
            AudioConverterSetProperty(converter, kAudioConverterEncodeBitRate, 4, bits)
        };
        check(status, "setting the quality of the sound")?;
        let largest: u32 = aac.get(kAudioConverterPropertyMaximumOutputPacketSize)?;
        aac.packet.resize(largest as usize, 0);
        aac.delay = aac
            .get::<AudioConverterPrimeInfo>(kAudioConverterPrimeInfo)?
            .leadingFrames as i64;
        Ok(aac)
    }

    /// `T` has to be the plain structure that belongs to the property.
    fn get<T>(&self, property: AudioConverterPropertyID) -> Result<T, CaptureError> {
        let mut value = std::mem::MaybeUninit::<T>::zeroed();
        let mut size = size_of::<T>() as u32;
        let status = unsafe {
            let into = NonNull::new_unchecked(value.as_mut_ptr()).cast();
            AudioConverterGetProperty(self.converter, property, NonNull::from(&mut size), into)
        };
        check(status, "asking the encoder for sound")?;
        Ok(unsafe { value.assume_init() })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn headers(&self) -> Vec<u8> {
        aac_headers(self.channels)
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
    ) -> Result<(), CaptureError> {
        for sample in samples {
            self.waiting.push(sample.clamp(-1.0, 1.0));
            if self.waiting.len() == BLOCK * self.channels {
                let result = self.encode(out);
                self.waiting.clear();
                result?;
            }
        }
        Ok(())
    }

    fn encode(&mut self, out: &mut dyn FnMut(Time, &[u8])) -> Result<(), CaptureError> {
        let mut input = Input {
            samples: &mut self.waiting,
            channels: self.channels,
            is_taken: false,
        };
        loop {
            let mut count = 1;
            let mut buffers = AudioBufferList {
                mNumberBuffers: 1,
                mBuffers: [AudioBuffer {
                    mNumberChannels: self.channels as u32,
                    mDataByteSize: self.packet.len() as u32,
                    mData: self.packet.as_mut_ptr().cast(),
                }],
            };
            // The encoder for AAC wants to say how long the packet is, although the buffer says it too.
            let mut about = AudioStreamPacketDescription {
                mStartOffset: 0,
                mVariableFramesInPacket: 0,
                mDataByteSize: 0,
            };
            let status = unsafe {
                AudioConverterFillComplexBuffer(
                    self.converter,
                    Some(give),
                    (&raw mut input).cast(),
                    NonNull::from(&mut count),
                    NonNull::from(&mut buffers),
                    &mut about,
                )
            };
            if status != NO_MORE {
                check(status, "encoding sound")?;
            }
            if count > 0 {
                let length = (buffers.mBuffers[0].mDataByteSize as usize).min(self.packet.len());
                let time = packet_time(self.start, self.packets, self.delay);
                self.packets += 1;
                out(time, &self.packet[..length]);
            }
            if status == NO_MORE || count == 0 {
                return Ok(());
            }
        }
    }
}

impl Drop for Aac {
    fn drop(&mut self) {
        unsafe { AudioConverterDispose(self.converter) };
    }
}

struct Input<'a> {
    samples: &'a mut Vec<f32>,
    channels: usize,
    is_taken: bool,
}

/// The encoder calls it from within `encode`, on the same thread.
unsafe extern "C-unwind" fn give(
    _: AudioConverterRef,
    mut count: NonNull<u32>,
    mut buffers: NonNull<AudioBufferList>,
    _: *mut *mut AudioStreamPacketDescription,
    input: *mut c_void,
) -> i32 {
    let (input, count, buffers) = unsafe {
        (
            &mut *input.cast::<Input>(),
            count.as_mut(),
            buffers.as_mut(),
        )
    };
    if std::mem::replace(&mut input.is_taken, true) {
        *count = 0;
        return NO_MORE;
    }
    *count = (input.samples.len() / input.channels) as u32;
    buffers.mBuffers[0] = AudioBuffer {
        mNumberChannels: input.channels as u32,
        mDataByteSize: size_of_val(input.samples.as_slice()) as u32,
        mData: input.samples.as_mut_ptr().cast(),
    };
    0
}
