//! NVIDIA's encoder without Media Foundation in between. The driver brings the library, so nothing has to be
//! installed, and it is only loaded on computers with such a card.

use super::{nvenc_api::*, Encoded, Encoder, Settings};
use crate::{
    windows::{
        d3d::{Device, Usage, NVIDIA},
        system::{other, Event},
    },
    CaptureError,
};
use snapclutch_core::{Codec, EncoderKind};
use snapclutch_replay::Time;
use std::{collections::VecDeque, ffi::c_void, mem::zeroed, ptr::null_mut, sync::OnceLock};
use windows::{
    core::{s, w, Interface, GUID},
    Win32::{
        Foundation::HANDLE,
        Graphics::{
            Direct3D11::{ID3D11Texture2D, D3D11_BIND_FLAG},
            Dxgi::Common::DXGI_FORMAT_NV12,
        },
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

/// Pictures that can be on their way at once. A picture takes about 3 ms, so even a card that is busy for
/// three frames loses nothing.
const SURFACES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// 1, the fastest, to 7, the best.
    pub preset: usize,
    pub b_frames: u32,
    /// A first look at a quarter of the resolution makes the rate control wiser.
    pub two_pass: bool,
    pub adaptive: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            preset: 4,
            b_frames: 0,
            two_pass: false,
            adaptive: false,
        }
    }
}

fn functions() -> Result<&'static FunctionList, CaptureError> {
    static LIST: OnceLock<Result<FunctionList, String>> = OnceLock::new();
    LIST.get_or_init(|| unsafe { load() })
        .as_ref()
        .map_err(|problem| CaptureError::NoEncoder(problem.clone()))
}

// Function pointers of a library that is never unloaded.
unsafe impl Sync for FunctionList {}
unsafe impl Send for FunctionList {}

unsafe fn load() -> Result<FunctionList, String> {
    let library = LoadLibraryExW(w!("nvEncodeAPI64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        .map_err(|_| "the NVIDIA driver has no encoder library")?;
    let find = |name| GetProcAddress(library, name).ok_or("the encoder library is broken");
    let newest: MaxSupportedVersion =
        std::mem::transmute(find(s!("NvEncodeAPIGetMaxSupportedVersion"))?);
    let create: CreateInstance = std::mem::transmute(find(s!("NvEncodeAPICreateInstance"))?);
    let mut version = 0;
    // Major version in the upper bits, minor one in the lower four.
    if newest(&mut version) != SUCCESS || version < API_VERSION << 4 {
        return Err("the NVIDIA driver is too old, version 522 or newer is needed".into());
    }
    let mut list: FunctionList = zeroed();
    list.version = FUNCTION_LIST_VER;
    match create(&mut list) {
        SUCCESS => Ok(list),
        code => Err(format!("NVENC does not start ({code})")),
    }
}

struct Session {
    api: &'static FunctionList,
    handle: *mut c_void,
}

macro_rules! call {
    ($session:expr, $function:ident $(, $argument:expr)*) => {{
        let session: &Session = &$session;
        // The library fills in every function or fails to start.
        let code = unsafe { session.api.$function.unwrap()(session.handle $(, $argument)*) };
        session.check(code, stringify!($function))
    }};
}

impl Session {
    fn open(device: &Device) -> Result<Self, CaptureError> {
        let api = functions()?;
        let mut parameters: OpenSession = unsafe { zeroed() };
        parameters.version = OPEN_SESSION_VER;
        parameters.device_type = DEVICE_DIRECTX;
        parameters.device = device.device.as_raw();
        parameters.api_version = API_VERSION;
        let mut handle = null_mut();
        let code = unsafe { api.open_session_ex.unwrap()(&mut parameters, &mut handle) };
        // The handle has to be given back even after an error.
        let session = Self { api, handle };
        session.check(code, "open").map(|()| session)
    }

    fn check(&self, code: i32, step: &str) -> Result<(), CaptureError> {
        if code == SUCCESS {
            return Ok(());
        }
        let text = (!self.handle.is_null())
            .then(|| unsafe {
                let text = self.api.last_error.unwrap()(self.handle);
                (!text.is_null()).then(|| {
                    let text = std::ffi::CStr::from_ptr(text);
                    text.to_string_lossy().into_owned()
                })
            })
            .flatten()
            .unwrap_or_default();
        Err(CaptureError::NoEncoder(format!(
            "NVENC {step} failed ({code}) {text}"
        )))
    }

    fn caps(&self, codec: GUID, caps: u32) -> i32 {
        let mut parameter: CapsParam = unsafe { zeroed() };
        parameter.version = CAPS_PARAM_VER;
        parameter.caps = caps;
        let mut value = 0;
        match call!(self, caps, codec, &mut parameter, &mut value) {
            Ok(()) => value,
            Err(_) => 0,
        }
    }

    fn supports(&self, codec: GUID) -> bool {
        let mut codecs = [GUID::zeroed(); 16];
        let (mut known, mut count) = (0, 0);
        // The list stays empty until somebody has asked how long it is.
        let read = call!(self, codec_count, &mut known).and_then(|()| {
            let room = known.min(codecs.len() as u32);
            call!(self, codecs, codecs.as_mut_ptr(), room, &mut count)
        });
        let count = (count as usize).min(codecs.len());
        read.is_ok() && codecs[..count].contains(&codec)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { self.api.destroy.unwrap()(self.handle) };
        }
    }
}

fn codec_id(codec: Codec) -> GUID {
    match codec {
        Codec::H264 => CODEC_H264,
        Codec::Hevc => CODEC_HEVC,
        Codec::Av1 => CODEC_AV1,
    }
}

/// `None` if this is not an NVIDIA card or it cannot encode this.
pub fn limit(device: &Device, codec: Codec) -> Option<(u32, u32)> {
    if device.adapter.vendor != NVIDIA {
        return None;
    }
    let session = Session::open(device).ok()?;
    let codec = codec_id(codec);
    let size = |caps| session.caps(codec, caps) as u32;
    let limit = (size(CAPS_WIDTH_MAX), size(CAPS_HEIGHT_MAX));
    (session.supports(codec) && limit.0 > 0).then_some(limit)
}

struct Slot {
    texture: ID3D11Texture2D,
    registered: *mut c_void,
    /// Set while the encoder reads the texture.
    mapped: *mut c_void,
    bitstream: *mut c_void,
    done: Event,
}

pub struct Nvenc {
    slots: Vec<Slot>,
    /// Slots in the order in which they were sent.
    sent: VecDeque<usize>,
    /// How many of them have come out or will without another picture.
    ready: usize,
    next: usize,
    order: Order,
    headers: Vec<u8>,
    session: Session,
}

/// Finds decoding times. The encoder only knows when pictures are shown.
struct Order {
    delay: usize,
    interval: Time,
    shown: VecDeque<Time>,
}

impl Order {
    fn new(delay: usize, fps: u32) -> Self {
        Self {
            delay,
            interval: 1_000_000_000 / fps.max(1) as Time,
            shown: VecDeque::new(),
        }
    }

    fn sent(&mut self, pts: Time) {
        if self.shown.is_empty() {
            // Decoding starts earlier by as many pictures as can be out of order.
            for index in (1..=self.delay).rev() {
                self.shown.push_back(pts - self.interval * index as Time);
            }
        }
        self.shown.push_back(pts);
    }

    fn came_out(&mut self, pts: Time) -> Time {
        self.shown.pop_front().unwrap_or(pts).min(pts)
    }
}

impl Nvenc {
    pub fn new(device: &Device, settings: Settings, tuning: Tuning) -> Result<Self, CaptureError> {
        let session = Session::open(device)?;
        let codec = codec_id(settings.codec);
        if !session.supports(codec) {
            return Err(CaptureError::NoEncoder(format!(
                "{} cannot encode {:?}",
                device.adapter.name, settings.codec
            )));
        }
        let b_frames = tuning
            .b_frames
            .min(session.caps(codec, CAPS_MAX_BFRAMES).max(0) as u32);
        configure(&session, codec, settings, tuning, b_frames)?;
        let mut encoder = Self {
            slots: Vec::new(),
            sent: VecDeque::new(),
            ready: 0,
            next: 0,
            order: Order::new(b_frames as usize, settings.fps),
            headers: Vec::new(),
            session,
        };
        for _ in 0..SURFACES + 2 * b_frames as usize {
            encoder.add_slot(device, settings).map_err(|error| {
                CaptureError::NoEncoder(format!("no memory for the encoder: {error}"))
            })?;
        }
        encoder.headers = encoder.read_headers()?;
        Ok(encoder)
    }

    fn add_slot(&mut self, device: &Device, settings: Settings) -> Result<(), CaptureError> {
        let size = (settings.width, settings.height);
        let texture = device
            .texture(size, DXGI_FORMAT_NV12, Usage::Target(D3D11_BIND_FLAG(0)))
            .map_err(other)?;
        let done = Event::lasting().map_err(other)?;

        let mut event: EventParams = unsafe { zeroed() };
        event.version = EVENT_PARAMS_VER;
        event.event = done.handle().0;
        call!(self.session, register_event, &mut event)?;

        let mut resource: RegisterResource = unsafe { zeroed() };
        resource.version = REGISTER_RESOURCE_VER;
        resource.resource_type = RESOURCE_DIRECTX;
        (resource.width, resource.height) = size;
        resource.resource = texture.as_raw();
        resource.format = FORMAT_NV12;
        call!(self.session, register_resource, &mut resource)?;

        let mut buffer: CreateBitstreamBuffer = unsafe { zeroed() };
        buffer.version = CREATE_BITSTREAM_BUFFER_VER;
        // Until here a failure leaves this slot to the end of the session, which frees everything.
        call!(self.session, create_bitstream, &mut buffer)?;
        self.slots.push(Slot {
            texture,
            registered: resource.registered,
            mapped: null_mut(),
            bitstream: buffer.buffer,
            done,
        });
        Ok(())
    }

    fn read_headers(&self) -> Result<Vec<u8>, CaptureError> {
        let mut headers = vec![0u8; 1024];
        let mut length = 0u32;
        let mut payload: SequenceParamPayload = unsafe { zeroed() };
        payload.version = SEQUENCE_PARAM_PAYLOAD_VER;
        payload.size = headers.len() as u32;
        payload.buffer = headers.as_mut_ptr().cast();
        payload.written = &mut length;
        call!(self.session, sequence_params, &mut payload)?;
        headers.truncate(length as usize);
        Ok(headers)
    }
}

fn configure(
    session: &Session,
    codec: GUID,
    settings: Settings,
    tuning: Tuning,
    b_frames: u32,
) -> Result<(), CaptureError> {
    let preset = PRESETS[tuning.preset.clamp(1, 7) - 1];
    let mut chosen: Box<PresetConfig> = Box::new(unsafe { zeroed() });
    chosen.version = PRESET_CONFIG_VER;
    chosen.config.version = CONFIG_VER;
    call!(
        session,
        preset_config_ex,
        codec,
        preset,
        TUNING_HIGH_QUALITY,
        &mut *chosen
    )?;

    let config = &mut chosen.config;
    // Key frames come by the clock and not by counting, because games do not run evenly.
    config.gop_length = INFINITE_GOP;
    config.frame_interval_p = b_frames as i32 + 1;
    let average = settings.bitrate.saturating_mul(1000);
    let peak = average.saturating_add(average / 2);
    config.rc.mode = RC_VBR;
    config.rc.average_bitrate = average;
    config.rc.max_bitrate = peak;
    // One second at the peak.
    config.rc.vbv_size = peak;
    config.rc.vbv_initial_delay = peak / 2;
    config.rc.multi_pass = if tuning.two_pass { TWO_PASS_QUARTER } else { 0 };
    // The best presets look ahead, which needs more pictures in flight than a recorder should hold.
    config.rc.flags &= !(RC_ENABLE_AQ | RC_AQ_STRENGTH | RC_LOOKAHEAD);
    config.rc.lookahead_depth = 0;
    if tuning.adaptive {
        config.rc.flags |= RC_ENABLE_AQ;
    }

    let b_ref = if b_frames > 1 && session.caps(codec, CAPS_BFRAME_REF) & 2 != 0 {
        BFRAME_REF_MIDDLE
    } else {
        0
    };
    unsafe {
        match settings.codec {
            Codec::H264 => {
                config.profile = PROFILE_H264_HIGH;
                let h264 = &mut config.codec.h264;
                h264.idr_period = INFINITE_GOP;
                h264.flags &= !H264_REPEAT_HEADERS;
                h264.bframes_as_ref = b_ref;
                describe_colour(&mut h264.vui);
            }
            Codec::Hevc => {
                config.profile = PROFILE_HEVC_MAIN;
                let hevc = &mut config.codec.hevc;
                hevc.idr_period = INFINITE_GOP;
                hevc.flags &= !HEVC_REPEAT_HEADERS;
                hevc.bframes_as_ref = b_ref;
                describe_colour(&mut hevc.vui);
            }
            Codec::Av1 => {
                config.profile = PROFILE_AV1_MAIN;
                let av1 = &mut config.codec.av1;
                av1.idr_period = INFINITE_GOP;
                av1.flags |= AV1_REPEAT_HEADERS;
                av1.bframes_as_ref = b_ref;
                (av1.primaries, av1.transfer, av1.matrix) = (BT709, BT709, BT709);
                av1.full_range = 0;
            }
        }
    }

    let mut parameters: Box<InitializeParams> = Box::new(unsafe { zeroed() });
    parameters.version = INITIALIZE_PARAMS_VER;
    parameters.codec = codec;
    parameters.preset = preset;
    parameters.tuning = TUNING_HIGH_QUALITY;
    (parameters.width, parameters.height) = (settings.width, settings.height);
    (parameters.aspect_width, parameters.aspect_height) = (settings.width, settings.height);
    (parameters.fps_num, parameters.fps_den) = (settings.fps, 1);
    parameters.enable_async = 1;
    parameters.enable_ptd = 1;
    parameters.config = config;
    call!(session, initialize, &mut *parameters)
}

fn describe_colour(vui: &mut Vui) {
    vui.signal_type_present = 1;
    vui.video_format = 5;
    vui.full_range = 0;
    vui.colour_present = 1;
    (vui.primaries, vui.transfer, vui.matrix) = (BT709, BT709, BT709);
}

impl Encoder for Nvenc {
    fn kind(&self) -> EncoderKind {
        EncoderKind::Nvenc
    }

    fn surfaces(&self) -> Vec<ID3D11Texture2D> {
        self.slots.iter().map(|slot| slot.texture.clone()).collect()
    }

    fn free(&self) -> Option<usize> {
        (self.sent.len() < self.slots.len()).then_some(self.next)
    }

    fn submit(&mut self, surface: usize, pts: Time, key: bool) -> Result<(), CaptureError> {
        let slot = &mut self.slots[surface];
        let mut map: MapInputResource = unsafe { zeroed() };
        map.version = MAP_INPUT_RESOURCE_VER;
        map.registered = slot.registered;
        call!(self.session, map_input, &mut map)?;
        slot.mapped = map.mapped;
        slot.done.reset();

        let mut picture: PicParams = unsafe { zeroed() };
        picture.version = PIC_PARAMS_VER;
        let size = super::super::d3d::describe(&slot.texture);
        (picture.width, picture.height) = (size.Width, size.Height);
        picture.input = map.mapped;
        picture.output = slot.bitstream;
        picture.completion_event = slot.done.handle().0;
        picture.buffer_format = map.mapped_format;
        picture.picture_struct = PIC_STRUCT_FRAME;
        picture.timestamp = pts as u64;
        picture.flags = if key { PIC_FLAG_FORCE_IDR } else { 0 };

        let code = unsafe { self.session.api.encode.unwrap()(self.session.handle, &mut picture) };
        self.sent.push_back(surface);
        self.next = (surface + 1) % self.slots.len();
        self.order.sent(pts);
        match code {
            // It waits for later pictures.
            NEED_MORE_INPUT => Ok(()),
            code => {
                self.session.check(code, "encode")?;
                self.ready = self.sent.len();
                Ok(())
            }
        }
    }

    fn pending(&self) -> Option<HANDLE> {
        let first = *self.sent.front()?;
        (self.ready > 0).then(|| self.slots[first].done.handle())
    }

    fn collect(&mut self, out: &mut dyn FnMut(Encoded)) -> Result<(), CaptureError> {
        while self.ready > 0 {
            let slot = &mut self.slots[self.sent[0]];
            if !slot.done.is_set() {
                break;
            }
            let mut lock: LockBitstream = unsafe { zeroed() };
            lock.version = LOCK_BITSTREAM_VER;
            lock.buffer = slot.bitstream;
            call!(self.session, lock_bitstream, &mut lock)?;
            let pts = lock.timestamp as Time;
            // Locked until the call below, so nobody changes it.
            let data =
                unsafe { std::slice::from_raw_parts(lock.data as *const u8, lock.size as usize) };
            out(Encoded {
                data,
                pts,
                dts: self.order.came_out(pts),
                key: lock.picture_type == PIC_TYPE_IDR,
            });
            call!(self.session, unlock_bitstream, slot.bitstream)?;
            call!(self.session, unmap_input, slot.mapped)?;
            slot.mapped = null_mut();
            self.sent.pop_front();
            self.ready -= 1;
        }
        Ok(())
    }

    fn headers(&self) -> Vec<u8> {
        self.headers.clone()
    }
}

impl Drop for Nvenc {
    fn drop(&mut self) {
        if self.slots.is_empty() {
            return;
        }
        let mut end: PicParams = unsafe { zeroed() };
        end.version = PIC_PARAMS_VER;
        end.flags = PIC_FLAG_EOS;
        end.completion_event = self.slots[self.next].done.handle().0;
        // Errors mean that the card is gone, and with it everything that this would free.
        let _ = call!(self.session, encode, &mut end);
        for slot in &self.slots {
            if !slot.mapped.is_null() {
                let _ = call!(self.session, unmap_input, slot.mapped);
            }
            let _ = call!(self.session, unregister_resource, slot.registered);
            let _ = call!(self.session, destroy_bitstream, slot.bitstream);
            let mut event: EventParams = unsafe { zeroed() };
            event.version = EVENT_PARAMS_VER;
            event.event = slot.done.handle().0;
            let _ = call!(self.session, unregister_event, &mut event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_times_rise_and_never_pass_the_showing() {
        for delay in [0usize, 1, 2] {
            let mut order = Order::new(delay, 50);
            // Uneven, as games are.
            let shown: Vec<Time> = (0..30).map(|at| 1000 + at * 20_000_000 + at % 3).collect();
            let mut last = Time::MIN;
            let mut out = |order: &mut Order, pts: Time| {
                let dts = order.came_out(pts);
                assert!(dts > last && dts <= pts, "{delay}: {dts} {pts}");
                last = dts;
            };
            order.sent(shown[0]);
            out(&mut order, shown[0]);
            for group in shown[1..].chunks_exact(delay + 1) {
                for pts in group {
                    order.sent(*pts);
                }
                out(&mut order, group[delay]);
                for pts in &group[..delay] {
                    out(&mut order, *pts);
                }
            }
        }
    }
}
