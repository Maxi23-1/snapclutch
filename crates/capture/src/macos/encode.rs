//! VideoToolbox, which takes the picture's IOSurface as it is.

use super::{
    plan,
    system::{check, dictionary, moment, time, Anywhere},
};
use crate::{
    units::{add_unit, start_codes},
    CaptureError,
};
use objc2_core_foundation::{
    kCFBooleanFalse, kCFBooleanTrue, CFArray, CFBoolean, CFData, CFDictionary, CFNumber,
    CFRetained, CFString, CFType,
};
use objc2_core_media::{
    kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms, kCMSampleAttachmentKey_NotSync,
    kCMTimeInvalid, kCMTimePositiveInfinity, kCMVideoCodecType_AV1, kCMVideoCodecType_H264,
    kCMVideoCodecType_HEVC, CMFormatDescription, CMSampleBuffer,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
    CMVideoFormatDescriptionGetHEVCParameterSetAtIndex,
};
use objc2_core_video::{
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, CVPixelBuffer,
};
use objc2_video_toolbox::*;
use snapclutch_core::{Codec, EncoderKind};
use snapclutch_replay::Time;
use std::{
    ffi::c_void,
    ptr::{null_mut, NonNull},
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        Mutex,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Kilobits per second.
    pub bitrate: u32,
    pub key_interval: f32,
}

/// Gets each encoded picture with its time and whether it is a key frame, on a thread of the encoder.
pub type Take = Box<dyn Fn(Time, bool, &[u8]) + Send + Sync>;

struct Output {
    codec: Codec,
    take: Take,
    /// Pictures that went in and did not come out yet.
    inside: AtomicUsize,
    /// Used again for each picture.
    data: Mutex<Vec<u8>>,
}

pub struct Encoder {
    session: Anywhere<CFRetained<VTCompressionSession>>,
    want_key: Anywhere<CFRetained<CFDictionary<CFString, CFType>>>,
    /// The encoder holds a pointer to it.
    output: Box<Output>,
}

fn yes() -> &'static CFBoolean {
    unsafe { kCFBooleanTrue }.expect("it is a constant of the system")
}

fn no() -> &'static CFBoolean {
    unsafe { kCFBooleanFalse }.expect("it is a constant of the system")
}

pub fn codec_type(codec: Codec) -> u32 {
    match codec {
        Codec::H264 => kCMVideoCodecType_H264,
        Codec::Hevc => kCMVideoCodecType_HEVC,
        Codec::Av1 => kCMVideoCodecType_AV1,
    }
}

impl Encoder {
    pub fn new(kind: EncoderKind, settings: &Settings, take: Take) -> Result<Self, CaptureError> {
        let output = Box::new(Output {
            codec: settings.codec,
            take,
            inside: AtomicUsize::new(0),
            data: Mutex::default(),
        });
        let is_hardware: &CFType = if kind == EncoderKind::Software {
            no()
        } else {
            yes()
        };
        let (enable, require) = unsafe {
            (
                kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder,
                kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
            )
        };
        let wanted = dictionary(&[(enable, is_hardware), (require, is_hardware)]);
        let mut session = null_mut();
        let status = unsafe {
            VTCompressionSession::create(
                None,
                settings.width as i32,
                settings.height as i32,
                codec_type(settings.codec),
                Some(wanted.as_opaque()),
                None,
                None,
                Some(encoded),
                (&raw const *output).cast_mut().cast(),
                NonNull::from(&mut session),
            )
        };
        let session = NonNull::new(session)
            .filter(|_| status == 0)
            .ok_or_else(|| {
                CaptureError::NoEncoder(format!(
                    "{kind:?} does not take {:?}: {status}",
                    settings.codec
                ))
            })?;
        let encoder = Self {
            session: Anywhere(unsafe { CFRetained::from_raw(session) }),
            want_key: Anywhere(dictionary(&[(
                unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame },
                yes(),
            )])),
            output,
        };
        encoder.configure(settings)?;
        Ok(encoder)
    }

    fn set(&self, key: &CFString, value: &CFType) -> Result<(), CaptureError> {
        let status = unsafe { VTSessionSetProperty(&self.session.0, key, Some(value)) };
        check(status, &key.to_string())
    }

    fn configure(&self, settings: &Settings) -> Result<(), CaptureError> {
        let bits = settings.bitrate.max(100) as i32 * 1000;
        let interval = settings.key_interval.max(0.1);
        unsafe {
            // The replay counts on these.
            self.set(kVTCompressionPropertyKey_AllowFrameReordering, no())?;
            self.set(
                kVTCompressionPropertyKey_AverageBitRate,
                &CFNumber::new_i32(bits),
            )?;
            let frames = CFNumber::new_i32((interval * settings.fps as f32).ceil() as i32);
            self.set(kVTCompressionPropertyKey_MaxKeyFrameInterval, &frames)?;
            // Some encoders do not know all of these and work without them.
            let _ = self.set(kVTCompressionPropertyKey_RealTime, yes());
            let seconds = CFNumber::new_f64(interval as f64);
            let _ = self.set(
                kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
                &seconds,
            );
            let _ = self.set(
                kVTCompressionPropertyKey_MaxFrameDelayCount,
                &CFNumber::new_i32(1),
            );
            let fps = CFNumber::new_i32(settings.fps as i32);
            let _ = self.set(kVTCompressionPropertyKey_ExpectedFrameRate, &fps);
            // At most this many bytes within one second.
            let (bytes, second) = (CFNumber::new_i32(bits / 8 * 3 / 2), CFNumber::new_i32(1));
            let limits = CFArray::from_objects(&[&*bytes, &*second]);
            let _ = self.set(kVTCompressionPropertyKey_DataRateLimits, &limits);
            let profile = match settings.codec {
                Codec::H264 => Some(kVTProfileLevel_H264_High_AutoLevel),
                Codec::Hevc => Some(kVTProfileLevel_HEVC_Main_AutoLevel),
                Codec::Av1 => None,
            };
            if let Some(profile) = profile {
                let _ = self.set(kVTCompressionPropertyKey_ProfileLevel, profile);
            }
            for (key, value) in [
                (
                    kVTCompressionPropertyKey_ColorPrimaries,
                    kCVImageBufferColorPrimaries_ITU_R_709_2,
                ),
                (
                    kVTCompressionPropertyKey_TransferFunction,
                    kCVImageBufferTransferFunction_ITU_R_709_2,
                ),
                (
                    kVTCompressionPropertyKey_YCbCrMatrix,
                    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                ),
            ] {
                let _ = self.set(key, value);
            }
            check(
                self.session.0.prepare_to_encode_frames(),
                "preparing the encoder",
            )
        }
    }

    /// Pictures that are being encoded right now.
    pub fn inside(&self) -> usize {
        self.output.inside.load(SeqCst)
    }

    pub fn encode(
        &self,
        picture: &CVPixelBuffer,
        time: Time,
        key: bool,
    ) -> Result<(), CaptureError> {
        self.output.inside.fetch_add(1, SeqCst);
        let options = key.then(|| self.want_key.0.as_opaque());
        let status = unsafe {
            let (time, length) = (moment(time), kCMTimeInvalid);
            self.session
                .0
                .encode_frame(picture, time, length, options, null_mut(), null_mut())
        };
        if status != 0 {
            // Then it does not come out either.
            self.output.inside.fetch_sub(1, SeqCst);
        }
        check(status, "encoding a picture")
    }

    /// Waits until everything came out.
    pub fn finish(&self) {
        unsafe { self.session.0.complete_frames(kCMTimePositiveInfinity) };
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Afterwards nobody uses the pointer to the output any more.
        self.finish();
        unsafe { self.session.0.invalidate() };
    }
}

unsafe extern "C-unwind" fn encoded(
    output: *mut c_void,
    _picture: *mut c_void,
    status: i32,
    _flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    let output = unsafe { &*output.cast_const().cast::<Output>() };
    if let Some(sample) = unsafe { sample.as_ref() }.filter(|_| status == 0) {
        output.hand_on(sample);
    }
    output.inside.fetch_sub(1, SeqCst);
}

impl Output {
    /// `None` when there is something wrong with it. A picture is lost then, and that shows in the file.
    fn hand_on(&self, sample: &CMSampleBuffer) -> Option<()> {
        let time = time(unsafe { sample.presentation_time_stamp() })?;
        let is_key = is_key(sample);
        let mut data = self.data.lock().unwrap();
        data.clear();
        if is_key {
            let format = unsafe { sample.format_description() }?;
            add_headers(self.codec, &format, &mut data);
        }
        let headers = data.len();
        let block = unsafe { sample.data_buffer() }?;
        let length = unsafe { block.data_length() };
        data.resize(headers + length, 0);
        let into = NonNull::new(data[headers..].as_mut_ptr())?;
        (unsafe { block.copy_data_bytes(0, length, into.cast()) } == 0).then_some(())?;
        let mut start = 0;
        if self.codec != Codec::Av1 {
            start_codes(&mut data[headers..]).then_some(())?;
        } else if plan::has_av1_header(&data[headers..]) {
            start = headers;
        }
        (self.take)(time, is_key, &data[start..]);
        Some(())
    }
}

/// The encoder only marks the pictures that are none.
fn is_key(sample: &CMSampleBuffer) -> bool {
    let about = unsafe { sample.sample_attachments_array(false) };
    let about = about.as_ref().and_then(|about| {
        let about = unsafe { about.cast_unchecked::<CFDictionary<CFString, CFType>>() };
        about.get(0)
    });
    let Some(mark) = about.and_then(|about| about.get(unsafe { kCMSampleAttachmentKey_NotSync }))
    else {
        return true;
    };
    !mark
        .downcast_ref::<CFBoolean>()
        .is_some_and(CFBoolean::as_bool)
}

fn add_headers(codec: Codec, format: &CMFormatDescription, data: &mut Vec<u8>) {
    let get = match codec {
        Codec::H264 => CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
        Codec::Hevc => CMVideoFormatDescriptionGetHEVCParameterSetAtIndex,
        Codec::Av1 => {
            if let Some(config) = av1_config(format) {
                data.extend(plan::av1_header(&config.to_vec()));
            }
            return;
        }
    };
    let mut index = 0;
    loop {
        let (mut unit, mut length, mut count) = (std::ptr::null(), 0, 0);
        let status = unsafe {
            get(
                format,
                index,
                &mut unit,
                &mut length,
                &mut count,
                null_mut(),
            )
        };
        if status != 0 || unit.is_null() {
            return;
        }
        add_unit(data, unsafe { std::slice::from_raw_parts(unit, length) });
        index += 1;
        if index >= count {
            return;
        }
    }
}

fn av1_config(format: &CMFormatDescription) -> Option<CFRetained<CFData>> {
    let atoms =
        unsafe { format.extension(kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms) }?;
    let atoms = atoms.downcast_ref::<CFDictionary>()?;
    let atoms = unsafe { atoms.cast_unchecked::<CFString, CFType>() };
    atoms
        .get(&CFString::from_static_str("av1C"))?
        .downcast::<CFData>()
        .ok()
}
