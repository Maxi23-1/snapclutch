//! The microphone: a stream of ScreenCaptureKit since macOS 15, otherwise an audio queue.

use super::{
    aac::float_format,
    content::Content,
    plan::{pairs_of_mixed, RATE},
    sound::{heard, Inbox, Source},
    stream::{smallest, Stream},
    system::{check, now, time},
};
use crate::CaptureError;
use block2::RcBlock;
use objc2::{runtime::Bool, sel};
use objc2_audio_toolbox::*;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_audio::*;
use objc2_core_audio_types::{AudioStreamPacketDescription, AudioTimeStamp, AudioTimeStampFlags};
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_media::{CMClock, CMSampleBuffer};
use objc2_foundation::{NSObjectProtocol, NSString};
use objc2_screen_capture_kit::SCStreamOutputType;
use snapclutch_replay::Time;
use std::{
    ffi::c_void,
    ptr::{null, null_mut, NonNull},
    sync::{mpsc::sync_channel, Arc},
    time::Duration,
};

/// A microphone always hears something, so this long without a block means that it is gone.
const SILENCE: Time = 3_000_000_000;
/// Fiftieths of a second in each buffer of the queue.
const PARTS: u32 = 50;
const BUFFERS: usize = 8;

/// The system asks the user the first time, and this waits for the answer.
pub fn ask_for_permission() -> Result<(), CaptureError> {
    let denied = || CaptureError::NotAllowed("microphone".into());
    let kind = unsafe { AVMediaTypeAudio }.ok_or_else(denied)?;
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(kind) };
    if status == AVAuthorizationStatus::Authorized {
        return Ok(());
    }
    if status != AVAuthorizationStatus::NotDetermined {
        return Err(denied());
    }
    let (send, answer) = sync_channel(1);
    let block = RcBlock::new(move |allowed: Bool| {
        let _ = send.try_send(allowed.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &block) };
    match answer.recv_timeout(Duration::from_secs(60)) {
        Ok(true) => Ok(()),
        _ => Err(denied()),
    }
}

/// `None` is the usual microphone, also when it changes later.
pub fn open(wanted: Option<&str>) -> Result<Box<dyn Source>, CaptureError> {
    let usual = usual_microphone();
    let device = match wanted {
        Some(id) if device_of(id).is_some() => id.to_owned(),
        Some(_) => {
            return Err(CaptureError::Other(
                "the chosen microphone is not there".into(),
            ))
        }
        None => usual
            .clone()
            .ok_or_else(|| CaptureError::Other("there is no microphone".into()))?,
    };
    let inbox = Arc::new(Inbox::default());
    let stream = match open_stream(&device, &inbox) {
        Some(stream) => Way::Stream(stream),
        None => Way::Queue(Queue::open(&device, &inbox)?),
    };
    Ok(Box::new(Microphone {
        follows: wanted.is_none().then_some(device),
        heard: now(),
        inbox,
        _way: stream,
    }))
}

struct Microphone {
    /// The usual microphone at the time, if that is what was asked for.
    follows: Option<String>,
    heard: Time,
    inbox: Arc<Inbox>,
    _way: Way,
}

#[expect(dead_code, reason = "they only have to stay alive")]
enum Way {
    Stream(Stream),
    Queue(Queue),
}

impl Source for Microphone {
    fn read(&mut self, take: &mut dyn FnMut(Time, &[f32])) -> bool {
        let (heard, goes_on) = self.inbox.read(take);
        self.heard = self.heard.max(heard.unwrap_or(0));
        goes_on && now() - self.heard < SILENCE
    }

    fn is_outdated(&self) -> bool {
        self.follows.is_some() && usual_microphone() != self.follows
    }
}

/// `None` when the system is too old, or when the device does not have our rate.
fn open_stream(device: &str, inbox: &Arc<Inbox>) -> Option<Stream> {
    let settings = smallest();
    if !settings.respondsToSelector(sel!(setCaptureMicrophone:)) {
        return None;
    }
    unsafe {
        settings.setCaptureMicrophone(true);
        settings.setMicrophoneCaptureDeviceID(Some(&NSString::from_str(device)));
    }
    let filter = Content::now().ok()?.sound_without(&[]).ok()?;
    let (send, rate) = sync_channel(1);
    let (own, end) = (inbox.clone(), inbox.clone());
    let take = move |sample: &CMSampleBuffer| {
        if let Some((time, rate, samples)) = heard(sample) {
            let _ = send.try_send(rate);
            if rate == RATE {
                own.put(time, samples);
            }
        }
    };
    let stream = Stream::open(
        &filter,
        &settings,
        SCStreamOutputType::Microphone,
        take,
        move |_| end.lose(),
    );
    let rate = stream
        .as_ref()
        .ok()
        .and_then(|_| rate.recv_timeout(Duration::from_secs(1)).ok());
    if rate == Some(RATE) {
        return stream.ok();
    }
    drop(stream);
    // Nothing of the attempt may confuse what comes instead.
    inbox.start_over();
    None
}

/// An audio queue, which converts to our rate.
struct Queue {
    queue: AudioQueueRef,
    /// The queue holds a pointer to it.
    _input: Box<Input>,
}

struct Input {
    inbox: Arc<Inbox>,
    channels: usize,
}

impl Queue {
    fn open(device: &str, inbox: &Arc<Inbox>) -> Result<Self, CaptureError> {
        // With more channels than the device has, the others would stay silent.
        let channels = device_of(device).map_or(1, channels).clamp(1, 2);
        let input = Box::new(Input {
            inbox: inbox.clone(),
            channels,
        });
        let mut format = float_format(channels);
        let mut queue = null_mut();
        unsafe {
            let user = (&raw const *input).cast_mut().cast();
            let status = AudioQueueNewInput(
                NonNull::from(&mut format),
                Some(filled),
                user,
                None,
                None,
                0,
                NonNull::from(&mut queue),
            );
            check(status, "opening the microphone")?;
            let queue = Self {
                queue,
                _input: input,
            };
            let name = CFString::from_str(device);
            let mut name = CFRetained::as_ptr(&name);
            let status = AudioQueueSetProperty(
                queue.queue,
                kAudioQueueProperty_CurrentDevice,
                NonNull::from(&mut name).cast(),
                size_of_val(&name) as u32,
            );
            check(status, "choosing the microphone")?;
            for _ in 0..BUFFERS {
                let mut buffer = null_mut();
                let size = RATE / PARTS * format.mBytesPerFrame;
                let status =
                    AudioQueueAllocateBuffer(queue.queue, size, NonNull::from(&mut buffer));
                check(status, "preparing the microphone")?;
                check(
                    AudioQueueEnqueueBuffer(queue.queue, buffer, 0, null()),
                    "preparing the microphone",
                )?;
            }
            check(
                AudioQueueStart(queue.queue, null()),
                "starting the microphone",
            )?;
            Ok(queue)
        }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        // At once, so that nothing uses the pointer to the input any more. It frees the buffers too.
        unsafe { AudioQueueDispose(self.queue, true) };
    }
}

/// Runs on a thread of the queue.
unsafe extern "C-unwind" fn filled(
    input: *mut c_void,
    queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
    start: NonNull<AudioTimeStamp>,
    _: u32,
    _: *const AudioStreamPacketDescription,
) {
    let (input, start) = unsafe { (&*input.cast_const().cast::<Input>(), start.as_ref()) };
    let samples: &[f32] = unsafe {
        let buffer = &*buffer;
        std::slice::from_raw_parts(
            buffer.mAudioData.cast().as_ptr(),
            buffer.mAudioDataByteSize as usize / 4,
        )
    };
    let length = (samples.len() / input.channels) as Time * 1_000_000_000 / RATE as Time;
    let known = start.mFlags.contains(AudioTimeStampFlags::HostTimeValid);
    let known =
        known.then(|| time(unsafe { CMClock::make_host_time_from_system_units(start.mHostTime) }));
    let mut both = Vec::with_capacity(samples.len() * 2);
    pairs_of_mixed(samples, input.channels, &mut both);
    input
        .inbox
        .put(known.flatten().unwrap_or_else(|| now() - length), both);
    unsafe { AudioQueueEnqueueBuffer(queue, buffer, 0, null()) };
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// `T` has to be the plain type that belongs to the property.
fn ask<T: Default>(object: u32, selector: u32, about: Option<NonNull<CFString>>) -> Option<T> {
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    let (about_size, about) = match &about {
        Some(about) => (size_of_val(about) as u32, (&raw const *about).cast()),
        None => (0, null()),
    };
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            about_size,
            about,
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

/// The device with this id, which stays the same after it was unplugged.
fn device_of(id: &str) -> Option<u32> {
    let id = CFString::from_str(id);
    let id = Some(CFRetained::as_ptr(&id));
    let device = ask(
        kAudioObjectSystemObject as u32,
        kAudioHardwarePropertyTranslateUIDToDevice,
        id,
    );
    device.filter(|device| *device != 0)
}

fn usual_microphone() -> Option<String> {
    let device = ask::<u32>(
        kAudioObjectSystemObject as u32,
        kAudioHardwarePropertyDefaultInputDevice,
        None,
    );
    let device = device.filter(|device| *device != 0)?;
    let id: usize = ask(device, kAudioDevicePropertyDeviceUID, None)?;
    let id = NonNull::new(id as *mut CFString)?;
    // It is ours to give back.
    Some(unsafe { CFRetained::from_raw(id) }.to_string())
}

fn channels(device: u32) -> usize {
    let mut address = address(
        kAudioDevicePropertyStreamConfiguration,
        kAudioObjectPropertyScopeInput,
    );
    let address = NonNull::from(&mut address);
    let mut size = 0;
    unsafe { AudioObjectGetPropertyDataSize(device, address, 0, null(), NonNull::from(&mut size)) };
    // Eight bytes each, because the list holds pointers.
    let mut list = vec![0u64; (size as usize).div_ceil(8).max(4)];
    let mut size = size_of_val(list.as_slice()) as u32;
    let into = NonNull::from(list.as_mut_slice()).cast();
    let status = unsafe {
        AudioObjectGetPropertyData(device, address, 0, null(), NonNull::from(&mut size), into)
    };
    if status != 0 {
        return 1;
    }
    // A number, and for each stream its channels, its size and a pointer.
    let count = list[0] as u32 as usize;
    list[1..]
        .as_chunks::<2>()
        .0
        .iter()
        .take(count)
        .map(|[stream, _]| *stream as u32 as usize)
        .sum()
}
