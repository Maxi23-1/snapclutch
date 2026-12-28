//! Encoders that take pictures straight from the graphics card's memory.
//!
//! NVIDIA's own interface was tried too. It gave the same quality for more memory, see
//! `docs/research/capture-windows.md`, so all cards share one way.

mod transform;

use super::{
    d3d::{Device, AMD, INTEL, NVIDIA},
    system::wait,
};
use crate::CaptureError;
use snapclutch_core::{Codec, EncoderKind};
use snapclutch_replay::Time;
use windows::Win32::{Foundation::HANDLE, Graphics::Direct3D11::ID3D11Texture2D};

use transform::Transform;
pub use transform::{hardware as listed_transforms, limit, Foundation};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Kilobits per second, on average.
    pub bitrate: u32,
}

/// One compressed picture, valid while it is handed over.
pub struct Encoded<'a> {
    pub data: &'a [u8],
    pub pts: Time,
    pub dts: Time,
    pub key: bool,
}

/// Pictures go through a ring of NV12 textures that the encoder owns. Nothing here blocks: a full ring means
/// that a picture has to be left out.
pub trait Encoder {
    fn kind(&self) -> EncoderKind;
    fn surfaces(&self) -> Vec<ID3D11Texture2D>;
    /// The surface to draw the next picture into, or `None` while all are busy.
    fn free(&self) -> Option<usize>;
    /// Encodes what was drawn into a surface. The last surface can be sent again if it is free.
    fn submit(&mut self, surface: usize, pts: Time, key: bool) -> Result<(), CaptureError>;
    /// Set when there may be something to collect. `None` while nothing is on its way.
    fn pending(&self) -> Option<HANDLE>;
    /// It has a picture that it cannot begin with before `collect` is called again.
    fn is_behind(&self) -> bool;
    /// Hands over everything that is ready.
    fn collect(&mut self, out: &mut dyn FnMut(Encoded)) -> Result<(), CaptureError>;
    /// Parameter sets, or nothing if they are only in the first key frame.
    fn headers(&self) -> Vec<u8>;
}

pub fn kind_of(vendor: u32) -> Option<EncoderKind> {
    match vendor {
        NVIDIA => Some(EncoderKind::Nvenc),
        AMD => Some(EncoderKind::Amf),
        INTEL => Some(EncoderKind::QuickSync),
        _ => None,
    }
}

/// Opens the encoder of this card.
pub fn open(device: &Device, settings: Settings) -> Result<Box<dyn Encoder>, CaptureError> {
    prove(Box::new(Transform::hardware(device, settings)?))
}

/// The processor does the work. Only for computers where nothing else is left.
pub fn open_software(
    device: &Device,
    settings: Settings,
) -> Result<Box<dyn Encoder>, CaptureError> {
    prove(Box::new(Transform::software(device, settings)?))
}

/// Encoders are listed that do not work, for example after a driver update without a restart. So each one
/// has to encode a black picture first.
fn prove(mut encoder: Box<dyn Encoder>) -> Result<Box<dyn Encoder>, CaptureError> {
    encoder.submit(0, 0, true)?;
    let mut works = false;
    for _ in 0..20 {
        encoder.collect(&mut |picture| works |= !picture.data.is_empty())?;
        if works {
            return Ok(encoder);
        }
        let Some(pending) = encoder.pending() else {
            break;
        };
        wait(&[pending], 100);
    }
    Err(CaptureError::NoEncoder("it does not answer".into()))
}
