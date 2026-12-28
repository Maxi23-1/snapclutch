//! Where pictures come from.

mod drawn;
mod duplication;
mod graphics;

use super::system::Event;
use crate::size::Rect;
use snapclutch_replay::Time;
use std::sync::Arc;
use windows::Win32::{
    Foundation::HWND,
    Graphics::{Direct3D11::ID3D11Texture2D, Gdi::HMONITOR},
};

pub use drawn::Drawn;
pub use duplication::Duplication;
pub use graphics::Graphics;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subject {
    Window(HWND),
    Monitor(HMONITOR),
}

/// A picture that belongs to the system. It has to be given back soon, which dropping it does.
pub struct Frame {
    pub texture: ID3D11Texture2D,
    /// The part of the texture that counts.
    pub crop: Rect,
    pub time: Time,
    pub pointer: Option<Pointer>,
    /// Gives it back.
    _hold: Hold,
}

/// The mouse pointer, where the system does not draw it into the picture.
pub struct Pointer {
    pub texture: ID3D11Texture2D,
    pub left: i32,
    pub top: i32,
}

enum Hold {
    Graphics(windows::Graphics::Capture::Direct3D11CaptureFrame),
    /// The source gives it back by itself before it takes the next one.
    Source,
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Hold::Graphics(frame) = self {
            let _ = frame.Close();
        }
    }
}

pub enum Missing {
    /// Nothing new to see.
    Nothing,
    /// The source has to be made again: another mode, another desktop, a program in exclusive full screen.
    Lost(windows::core::Error),
}

impl From<windows::core::Error> for Missing {
    fn from(error: windows::core::Error) -> Self {
        Self::Lost(error)
    }
}

pub trait Source {
    /// Set when a picture arrives. `None` if [`Self::take`] has to wait for it itself.
    fn arrival(&self) -> Option<Arc<Event>>;
    /// The oldest picture that was not taken yet.
    fn take(&mut self, milliseconds: u32) -> Result<Frame, Missing>;
}
