//! The graphics device that everything of one recorder shares, and textures on it.

use super::system::other;
use crate::CaptureError;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{E_FAIL, HMODULE},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput,
            },
            Gdi::HMONITOR,
        },
    },
};

pub const NVIDIA: u32 = 0x10de;
pub const AMD: u32 = 0x1002;
pub const INTEL: u32 = 0x8086;

#[derive(Clone)]
pub struct Device {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub adapter: Adapter,
}

#[derive(Clone)]
pub struct Adapter {
    pub adapter: IDXGIAdapter1,
    pub vendor: u32,
    pub luid: i64,
    pub name: String,
}

pub fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&wide[..end.unwrap_or(wide.len())])
}

/// Every graphics card, without the one that Windows emulates.
pub fn adapters() -> Result<Vec<Adapter>> {
    const EMULATED: u32 = 0x1414;
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    let mut found = Vec::new();
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(found.len() as u32) } {
        let desc = unsafe { adapter.GetDesc1() }?;
        found.push(Adapter {
            adapter,
            vendor: desc.VendorId,
            luid: (desc.AdapterLuid.HighPart as i64) << 32 | desc.AdapterLuid.LowPart as i64,
            name: text(&desc.Description),
        });
    }
    found.retain(|adapter| adapter.vendor != EMULATED);
    Ok(found)
}

pub fn outputs(adapter: &IDXGIAdapter1) -> impl Iterator<Item = IDXGIOutput> + '_ {
    (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok())
}

/// The output that shows this monitor.
pub fn output_of(adapter: &IDXGIAdapter1, monitor: HMONITOR) -> Option<IDXGIOutput> {
    outputs(adapter)
        .find(|output| unsafe { output.GetDesc() }.is_ok_and(|desc| desc.Monitor == monitor))
}

impl Device {
    pub fn new(adapter: &Adapter) -> std::result::Result<Self, CaptureError> {
        let (mut device, mut context) = (None, None);
        // The driver's helper threads speed up games that draw thousands of things. Here they only cost.
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT
            | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
        unsafe {
            D3D11CreateDevice(
                &adapter.adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(other)?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(other(E_FAIL.into()));
        };
        // The system's capture and encoders use the device from threads of their own.
        let shared: ID3D11Multithread = context.cast().map_err(other)?;
        let _ = unsafe { shared.SetMultithreadProtected(true) };
        Ok(Self {
            device,
            context,
            adapter: adapter.clone(),
        })
    }

    pub fn set_priority(&self, priority: i32) -> Result<()> {
        unsafe {
            self.device
                .cast::<IDXGIDevice>()?
                .SetGPUThreadPriority(priority)
        }
    }

    pub fn is_lost(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    pub fn texture(
        &self,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
        usage: Usage,
    ) -> Result<ID3D11Texture2D> {
        let (kind, bind, cpu) = match usage {
            Usage::Target(more) => (D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 | more.0, 0),
            Usage::Read => (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0),
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: kind,
            BindFlags: bind as u32,
            CPUAccessFlags: cpu as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }?;
        texture.ok_or_else(|| E_FAIL.into())
    }
}

#[derive(Clone, Copy)]
pub enum Usage {
    /// The graphics card draws into it. Further uses can be named.
    Target(D3D11_BIND_FLAG),
    /// The processor reads it.
    Read,
}

pub fn describe(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    desc
}
