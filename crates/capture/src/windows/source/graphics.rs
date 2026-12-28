//! Windows.Graphics.Capture: single windows, and monitors on Windows 11. The window manager copies each
//! picture into a texture of ours, and the program that is recorded never knows.

use super::{Frame, Hold, Missing, Source, Subject};
use crate::{
    size::Rect,
    windows::{
        d3d::{describe, Device},
        system::Event,
    },
};
use snapclutch_replay::Time;
use std::sync::Arc;
use windows::{
    core::{factory, IInspectable, Interface, Result},
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Dxgi::IDXGIDevice,
            Gdi::ClientToScreen,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::WindowsAndMessaging::GetClientRect,
    },
};

/// While all are in use the window manager stops copying. That is how a game with 240 pictures per second is
/// copied only 60 times: a picture is taken when it is due, and the next one copied is the one after that.
///
/// One is always held for screenshots, and two are for the time in which the graphics card is busy.
const BUFFERS: i32 = 3;

pub struct Graphics {
    subject: Subject,
    device: IDirect3DDevice,
    format: DirectXPixelFormat,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrival: Arc<Event>,
    size: SizeInt32,
    crop: Rect,
}

impl Graphics {
    /// `every` is the time between two pictures of the recording.
    pub fn new(
        device: &Device,
        subject: Subject,
        cursor: bool,
        hdr: bool,
        every: Time,
    ) -> Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe {
            match subject {
                Subject::Window(window) => interop.CreateForWindow(window),
                Subject::Monitor(monitor) => interop.CreateForMonitor(monitor),
            }
        }?;
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.device.cast::<IDXGIDevice>()?) }?
                .cast()?;
        let format = if hdr {
            DirectXPixelFormat::R16G16B16A16Float
        } else {
            DirectXPixelFormat::B8G8R8A8UIntNormalized
        };
        let mut size = item.Size()?;
        // A window that is just opening has none yet.
        (size.Width, size.Height) = (size.Width.max(2), size.Height.max(2));
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, BUFFERS, size)?;
        let arrival = Arc::new(Event::new()?);
        let bell = arrival.clone();
        pool.FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
                bell.set();
                Ok(())
            }),
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        // Each of these is missing in some version of Windows, and then its default has to do.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(cursor);
        // Windows holds back what comes sooner. A third of the interval, because with more it would
        // decide which pictures of a game are taken, and it only looks at the last one.
        let _ = session.SetMinUpdateInterval(TimeSpan {
            Duration: every / 100 / 3,
        });
        session.StartCapture()?;
        let mut source = Self {
            subject,
            device,
            format,
            pool,
            session,
            arrival,
            size,
            crop: Rect::default(),
        };
        source.crop = source.crop();
        Ok(source)
    }

    /// The inside of a window, without its title bar and borders.
    fn crop(&self) -> Rect {
        let all = Rect::of(self.size.Width as u32, self.size.Height as u32);
        let Subject::Window(window) = self.subject else {
            return all;
        };
        inside(window)
            .map(|inside| inside.within(all.right as u32, all.bottom as u32))
            .filter(|inside| inside.width() > 1 && inside.height() > 1)
            .unwrap_or(all)
    }
}

/// The client area, counted from the visible corner of the window, which is where the picture begins.
fn inside(window: HWND) -> Option<Rect> {
    let (mut frame, mut client, mut corner) = (RECT::default(), RECT::default(), POINT::default());
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        GetClientRect(window, &mut client).ok()?;
        ClientToScreen(window, &mut corner).ok().ok()?;
    }
    let (left, top) = (corner.x - frame.left, corner.y - frame.top);
    Some(Rect {
        left,
        top,
        right: left + client.right,
        bottom: top + client.bottom,
    })
}

impl Source for Graphics {
    fn arrival(&self) -> Option<Arc<Event>> {
        Some(self.arrival.clone())
    }

    fn take(&mut self, _: u32) -> std::result::Result<Frame, Missing> {
        // An error only means that there is none.
        let Ok(frame) = self.pool.TryGetNextFrame() else {
            return Err(Missing::Nothing);
        };
        let hold = Hold::Graphics(frame.clone());
        let texture: ID3D11Texture2D = unsafe {
            frame
                .Surface()?
                .cast::<IDirect3DDxgiInterfaceAccess>()?
                .GetInterface()
        }?;
        let now = frame.ContentSize()?;
        if now != self.size && now.Width > 1 && now.Height > 1 {
            self.size = now;
            self.crop = self.crop();
            self.pool
                .Recreate(&self.device, self.format, BUFFERS, now)?;
        }
        let size = describe(&texture);
        Ok(Frame {
            crop: self.crop.within(size.Width, size.Height),
            texture,
            time: frame.SystemRelativeTime()?.Duration * 100,
            pointer: None,
            _hold: hold,
        })
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
