//! Media Foundation's encoders. AMD, Intel and NVIDIA all bring one, and Windows has one for the processor.

use super::{kind_of, Encoded, Encoder, Settings};
use crate::{
    windows::{
        d3d::{Adapter, Device, Usage},
        system::{other, Event},
    },
    CaptureError,
};
use snapclutch_core::{Codec, EncoderKind};
use snapclutch_replay::Time;
use std::{
    collections::VecDeque,
    mem::ManuallyDrop,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Arc,
    },
};
use windows::{
    core::{implement, IUnknownImpl, Interface, Ref, Result, GUID},
    Win32::{
        Foundation::{E_FAIL, HANDLE, VARIANT_BOOL},
        Graphics::{
            Direct3D11::{ID3D11Texture2D, D3D11_BIND_FLAG, D3D11_BIND_VIDEO_ENCODER},
            Dxgi::Common::DXGI_FORMAT_NV12,
        },
        Media::MediaFoundation::*,
        System::{
            Com::CoTaskMemFree,
            Variant::{VARIANT, VT_BOOL, VT_UI4},
        },
    },
};

const SURFACES: usize = 6;

/// Media Foundation, started for as long as the value lives. Starts are counted by the system.
pub struct Foundation;

impl Foundation {
    pub fn new() -> Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map(|()| Self)
    }
}

impl Drop for Foundation {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

/// What such encoders take at least. They do not say it before they are open.
pub fn limit(codec: Codec) -> (u32, u32) {
    match codec {
        Codec::H264 => (4096, 4096),
        Codec::Hevc | Codec::Av1 => (8192, 4320),
    }
}

fn subtype(codec: Codec) -> GUID {
    match codec {
        Codec::H264 => MFVideoFormat_H264,
        Codec::Hevc => MFVideoFormat_HEVC,
        Codec::Av1 => MFVideoFormat_AV1,
    }
}

/// Encoders for this format, those of the given card or those that run on the processor.
fn find(codec: Codec, adapter: Option<i64>) -> Result<Vec<IMFActivate>> {
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype(codec),
    };
    let (mut list, mut count) = (std::ptr::null_mut(), 0);
    unsafe {
        let mut attributes = None;
        let flags = match adapter {
            Some(luid) => {
                MFCreateAttributes(&mut attributes, 1)?;
                if let Some(attributes) = &attributes {
                    attributes.SetBlob(&MFT_ENUM_ADAPTER_LUID, &luid.to_ne_bytes())?;
                }
                MFT_ENUM_FLAG_HARDWARE
            }
            None => MFT_ENUM_FLAG_SYNCMFT,
        };
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags | MFT_ENUM_FLAG_SORTANDFILTER,
            None,
            Some(&output),
            attributes.as_ref(),
            &mut list,
            &mut count,
        )?;
        let found = (0..count as usize)
            .filter_map(|index| list.add(index).read())
            .collect();
        CoTaskMemFree(Some(list.cast()));
        Ok(found)
    }
}

/// What is listed for one card, without trying it.
pub fn hardware(adapter: &Adapter) -> Vec<(EncoderKind, Codec)> {
    let Some(kind) = kind_of(adapter.vendor) else {
        return Vec::new();
    };
    let Ok(_foundation) = Foundation::new() else {
        return Vec::new();
    };
    [Codec::H264, Codec::Hevc, Codec::Av1]
        .into_iter()
        .filter(|codec| find(*codec, Some(adapter.luid)).is_ok_and(|found| !found.is_empty()))
        .map(|codec| (kind, codec))
        .collect()
}

/// Follows the events of an encoder that works in the background.
#[implement(IMFAsyncCallback)]
struct Listener {
    events: IMFMediaEventGenerator,
    state: Arc<State>,
}

struct State {
    /// How many pictures the encoder asked for.
    wanted: AtomicUsize,
    /// How many are finished.
    finished: AtomicUsize,
    failed: AtomicBool,
    closed: AtomicBool,
    news: Event,
}

impl IMFAsyncCallback_Impl for Listener_Impl {
    fn GetParameters(&self, _: *mut u32, _: *mut u32) -> Result<()> {
        // Means the default queue.
        Err(windows::Win32::Foundation::E_NOTIMPL.into())
    }

    fn Invoke(&self, result: Ref<IMFAsyncResult>) -> Result<()> {
        let event = unsafe { self.events.EndGetEvent(result.as_ref()) };
        if self.state.closed.load(Relaxed) {
            return Ok(());
        }
        match event.and_then(|event| unsafe { event.GetStatus()?.ok().and(event.GetType()) }) {
            Ok(kind) if kind == METransformNeedInput.0 as u32 => {
                self.state.wanted.fetch_add(1, Relaxed);
            }
            Ok(kind) if kind == METransformHaveOutput.0 as u32 => {
                self.state.finished.fetch_add(1, Relaxed);
            }
            Ok(_) => {}
            Err(_) => self.state.failed.store(true, Relaxed),
        }
        self.state.news.set();
        if self.state.failed.load(Relaxed) {
            return Ok(());
        }
        let this: IMFAsyncCallback = self.to_interface();
        unsafe { self.events.BeginGetEvent(&this, None) }
    }
}

pub struct Transform {
    kind: EncoderKind,
    transform: IMFTransform,
    activate: IMFActivate,
    control: Option<ICodecAPI>,
    /// `None` for an encoder that works while it is called.
    state: Option<Arc<State>>,
    surfaces: Vec<ID3D11Texture2D>,
    samples: Vec<IMFSample>,
    next: usize,
    /// Drawn and waiting until the encoder asks: surface, time and key frame.
    waiting: VecDeque<(usize, Time, bool)>,
    /// Times of the pictures inside the encoder.
    inside: VecDeque<Time>,
    /// For encoders that want the memory for their output from outside.
    output: Option<IMFSample>,
    streams: (u32, u32),
    _device_manager: Option<IMFDXGIDeviceManager>,
    _foundation: Foundation,
}

impl Transform {
    pub fn hardware(
        device: &Device,
        settings: Settings,
    ) -> std::result::Result<Self, CaptureError> {
        let kind = kind_of(device.adapter.vendor).ok_or_else(|| {
            CaptureError::NoEncoder(format!("{} is not known", device.adapter.name))
        })?;
        Self::open(device, settings, kind)
    }

    pub fn software(
        device: &Device,
        settings: Settings,
    ) -> std::result::Result<Self, CaptureError> {
        Self::open(device, settings, EncoderKind::Software)
    }

    fn open(
        device: &Device,
        settings: Settings,
        kind: EncoderKind,
    ) -> std::result::Result<Self, CaptureError> {
        let problem =
            |error: windows::core::Error| CaptureError::NoEncoder(other(error).to_string());
        let foundation = Foundation::new().map_err(problem)?;
        let adapter = (kind != EncoderKind::Software).then_some(device.adapter.luid);
        let found = find(settings.codec, adapter).map_err(problem)?;
        let activate = found.into_iter().next().ok_or_else(|| {
            CaptureError::NoEncoder(format!("Windows lists none for {:?}", settings.codec))
        })?;
        unsafe { Self::set_up(device, settings, kind, activate, foundation) }.map_err(problem)
    }

    unsafe fn set_up(
        device: &Device,
        settings: Settings,
        kind: EncoderKind,
        activate: IMFActivate,
        foundation: Foundation,
    ) -> Result<Self> {
        let transform: IMFTransform = activate.ActivateObject()?;
        let attributes = transform.GetAttributes().ok();
        let asynchronous = attributes
            .as_ref()
            .is_some_and(|attributes| attributes.GetUINT32(&MF_TRANSFORM_ASYNC) == Ok(1));
        if let Some(attributes) = &attributes {
            if asynchronous {
                attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            }
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
        }

        let mut device_manager = None;
        if kind != EncoderKind::Software {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&device.device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            device_manager = Some(manager);
        }

        let (mut input, mut output) = ([0], [0]);
        // Not having names for the streams means that they are 0.
        let streams = match transform.GetStreamIDs(&mut input, &mut output) {
            Ok(()) => (input[0], output[0]),
            Err(_) => (0, 0),
        };

        let control: Option<ICodecAPI> = transform.cast().ok();
        if let Some(control) = &control {
            // Not every encoder knows every one, and each is only an improvement.
            for (name, value) in [
                (
                    CODECAPI_AVEncCommonRateControlMode,
                    number(eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32),
                ),
                (
                    CODECAPI_AVEncCommonMeanBitRate,
                    number(settings.bitrate * 1000),
                ),
                (
                    CODECAPI_AVEncCommonMaxBitRate,
                    number(settings.bitrate * 1500),
                ),
                (
                    CODECAPI_AVEncCommonBufferSize,
                    number(settings.bitrate * 1500),
                ),
                (CODECAPI_AVEncMPVDefaultBPictureCount, number(0)),
                // Key frames come by the clock. This is only an upper limit.
                (CODECAPI_AVEncMPVGOPSize, number(settings.fps * 60)),
                (CODECAPI_AVLowLatencyMode, flag(true)),
            ] {
                let _ = control.SetValue(&name, &value);
            }
        }

        let coded = MFCreateMediaType()?;
        describe(&coded, settings, subtype(settings.codec))?;
        coded.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate * 1000)?;
        if settings.codec == Codec::H264 {
            coded.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        }
        transform.SetOutputType(streams.1, &coded, 0)?;
        let plain = MFCreateMediaType()?;
        describe(&plain, settings, MFVideoFormat_NV12)?;
        transform.SetInputType(streams.0, &plain, 0)?;

        let mut surfaces = Vec::new();
        let mut samples = Vec::new();
        for _ in 0..SURFACES {
            let size = (settings.width, settings.height);
            // AMD and Intel want to know what it is for, and not every card allows both.
            let texture = [D3D11_BIND_VIDEO_ENCODER, D3D11_BIND_FLAG(0)]
                .into_iter()
                .find_map(|bind| {
                    device
                        .texture(size, DXGI_FORMAT_NV12, Usage::Target(bind))
                        .ok()
                })
                .ok_or(E_FAIL)?;
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &texture, 0, false)?;
            buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            surfaces.push(texture);
            samples.push(sample);
        }

        let info = transform.GetOutputStreamInfo(streams.1)?;
        let provides =
            (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        let output = if info.dwFlags & provides == 0 {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1 << 20))?)?;
            Some(sample)
        } else {
            None
        };

        let state = if asynchronous {
            let state = Arc::new(State {
                wanted: AtomicUsize::new(0),
                finished: AtomicUsize::new(0),
                failed: AtomicBool::new(false),
                closed: AtomicBool::new(false),
                news: Event::new()?,
            });
            let events: IMFMediaEventGenerator = transform.cast()?;
            let listener: IMFAsyncCallback = Listener {
                events: events.clone(),
                state: state.clone(),
            }
            .into();
            events.BeginGetEvent(&listener, None)?;
            Some(state)
        } else {
            None
        };
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;

        Ok(Self {
            kind,
            transform,
            activate,
            control,
            state,
            surfaces,
            samples,
            next: 0,
            waiting: VecDeque::with_capacity(SURFACES),
            inside: VecDeque::with_capacity(SURFACES),
            output,
            streams,
            _device_manager: device_manager,
            _foundation: foundation,
        })
    }

    /// Gives the encoder as many pictures as it asked for.
    fn feed(&mut self) -> Result<()> {
        while !self.waiting.is_empty() {
            if let Some(state) = &self.state {
                let took = |wanted: usize| wanted.checked_sub(1);
                if state.wanted.try_update(Relaxed, Relaxed, took).is_err() {
                    return Ok(());
                }
            }
            let Some((surface, pts, key)) = self.waiting.pop_front() else {
                return Ok(());
            };
            let sample = &self.samples[surface];
            unsafe {
                sample.SetSampleTime(pts / 100)?;
                if let (true, Some(control)) = (key, &self.control) {
                    control.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &number(1))?;
                }
                self.transform.ProcessInput(self.streams.0, sample, 0)?;
            }
            self.inside.push_back(pts);
        }
        Ok(())
    }

    /// Takes one finished picture. False if there is none.
    fn take(&mut self, out: &mut dyn FnMut(Encoded)) -> Result<bool> {
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: self.streams.1,
            pSample: ManuallyDrop::new(self.output.clone()),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        let [mut buffer] = buffers;
        let sample = unsafe {
            ManuallyDrop::drop(&mut buffer.pEvents);
            ManuallyDrop::take(&mut buffer.pSample)
        };
        match result {
            Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(false),
            Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                unsafe {
                    let kind = self.transform.GetOutputAvailableType(self.streams.1, 0)?;
                    self.transform.SetOutputType(self.streams.1, &kind, 0)?;
                }
                return Ok(true);
            }
            result => result?,
        }
        let sample = sample.ok_or(E_FAIL)?;
        let pts = self.inside.pop_front().ok_or(E_FAIL)?;
        unsafe {
            let key = sample.GetUINT32(&MFSampleExtension_CleanPoint) == Ok(1);
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            out(Encoded {
                data: std::slice::from_raw_parts(data, length as usize),
                pts,
                // Without B-frames both are the same.
                dts: pts,
                key,
            });
            buffer.Unlock()?;
        }
        Ok(true)
    }
}

fn number(value: u32) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_UI4;
        inner.Anonymous.ulVal = value;
    }
    variant
}

fn flag(value: bool) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = VARIANT_BOOL(if value { -1 } else { 0 });
    }
    variant
}

unsafe fn describe(kind: &IMFMediaType, settings: Settings, subtype: GUID) -> Result<()> {
    let pair = |high: u32, low: u32| (high as u64) << 32 | low as u64;
    kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    kind.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
    kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(settings.width, settings.height))?;
    kind.SetUINT64(&MF_MT_FRAME_RATE, pair(settings.fps, 1))?;
    kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
}

impl Encoder for Transform {
    fn kind(&self) -> EncoderKind {
        self.kind
    }

    fn surfaces(&self) -> Vec<ID3D11Texture2D> {
        self.surfaces.clone()
    }

    fn free(&self) -> Option<usize> {
        // One more than is inside, because it may still read a picture whose result is already out.
        (self.waiting.len() + self.inside.len() + 1 < SURFACES).then_some(self.next)
    }

    fn submit(
        &mut self,
        surface: usize,
        pts: Time,
        key: bool,
    ) -> std::result::Result<(), CaptureError> {
        self.waiting.push_back((surface, pts, key));
        self.next = (surface + 1) % SURFACES;
        self.feed().map_err(other)
    }

    fn pending(&self) -> Option<HANDLE> {
        let state = self.state.as_ref()?;
        (!self.waiting.is_empty() || !self.inside.is_empty()).then(|| state.news.handle())
    }

    fn is_behind(&self) -> bool {
        !self.waiting.is_empty()
    }

    fn collect(&mut self, out: &mut dyn FnMut(Encoded)) -> std::result::Result<(), CaptureError> {
        match self.state.clone() {
            Some(state) => {
                if state.failed.load(Relaxed) {
                    return Err(CaptureError::NoEncoder("the encoder stopped".into()));
                }
                let took = |finished: usize| finished.checked_sub(1);
                while state.finished.try_update(Relaxed, Relaxed, took).is_ok() {
                    self.take(out).map_err(other)?;
                }
            }
            None => while self.take(out).map_err(other)? {},
        }
        self.feed().map_err(other)
    }

    fn headers(&self) -> Vec<u8> {
        let mut headers = vec![0; 1024];
        let mut length = 0;
        let read = unsafe {
            self.transform
                .GetOutputCurrentType(self.streams.1)
                .and_then(|kind| {
                    kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut headers, Some(&mut length))
                })
        };
        if read.is_err() {
            return Vec::new();
        }
        headers.truncate(length as usize);
        headers
    }
}

impl Drop for Transform {
    fn drop(&mut self) {
        if let Some(state) = &self.state {
            state.closed.store(true, Relaxed);
        }
        unsafe {
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            // Ends the listener, which otherwise keeps the encoder and itself alive.
            if let Ok(shutdown) = self.transform.cast::<IMFShutdown>() {
                let _ = shutdown.Shutdown();
            }
            let _ = self.activate.ShutdownObject();
        }
    }
}
