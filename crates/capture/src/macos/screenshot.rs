//! Writes a picture as PNG.

use super::system::check;
use crate::CaptureError;
use objc2_core_foundation::{CFRetained, CFString, CFURL};
use objc2_core_video::CVPixelBuffer;
use objc2_image_io::CGImageDestination;
use objc2_video_toolbox::VTCreateCGImageFromCVPixelBuffer;
use std::{
    path::Path,
    ptr::{null_mut, NonNull},
};

pub fn write(picture: &CVPixelBuffer, path: &Path) -> Result<(), CaptureError> {
    let failed = || CaptureError::Other(format!("cannot write {}", path.display()));
    let mut image = null_mut();
    let status =
        unsafe { VTCreateCGImageFromCVPixelBuffer(picture, None, NonNull::from(&mut image)) };
    check(status, "reading the picture")?;
    let image = unsafe { CFRetained::from_raw(NonNull::new(image).ok_or_else(failed)?) };
    let url = CFURL::from_file_path(path).ok_or_else(failed)?;
    let png = CFString::from_static_str("public.png");
    unsafe {
        let file = CGImageDestination::with_url(&url, &png, 1, None).ok_or_else(failed)?;
        file.add_image(&image, None);
        file.finalize().then_some(()).ok_or_else(failed)
    }
}
