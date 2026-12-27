//! Draws projects with the graphics card. It knows nothing about files: whoever uses it brings the pictures
//! and takes the result.

mod draw;
mod gpu;
mod raster;
mod readback;

pub use draw::{Picture, Renderer, Upload};
pub use gpu::{Gpu, GpuError};
pub use raster::{Raster, Rasters};
pub use readback::{Copier, Format, Readback, Slot};
