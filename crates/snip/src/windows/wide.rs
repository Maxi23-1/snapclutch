//! Screens in HDR. The usual way of copying the screen cuts their colors off, so the graphics card is asked for the real
//! ones. The same way also reaches a game that has the screen for itself.

use super::screen::Bitmap;
use crate::{area::Rect, tone::Tone};
use std::time::{Duration, Instant};
use windows::{
    core::{Interface, Result},
    Win32::{
        Devices::Display::{
            DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
            DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
        },
        Foundation::{ERROR_SUCCESS, E_FAIL, HMODULE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{
                Common::{
                    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION_IDENTITY, DXGI_SAMPLE_DESC,
                },
                CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput5, IDXGIOutput6,
                IDXGIOutputDuplication, DXGI_OUTDUPL_FRAME_INFO,
            },
        },
    },
};

/// The first picture is there at once, unless the graphics card is very busy.
const PATIENCE_MS: u32 = 200;

/// A monitor that the graphics card is asked about directly.
pub struct Wide {
    pub area: Rect,
    name: [u16; 32],
    adapter: IDXGIAdapter1,
    output: IDXGIOutput6,
}

// These objects may be used from any thread.
unsafe impl Send for Wide {}

fn all() -> Result<Vec<(Wide, bool)>> {
    let mut found = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for adapter in (0..).map_while(|index| factory.EnumAdapters1(index).ok()) {
            for output in (0..).map_while(|index| adapter.EnumOutputs(index).ok()) {
                let output: IDXGIOutput6 = output.cast()?;
                let desc = output.GetDesc1()?;
                let area = desc.DesktopCoordinates;
                let wide = Wide {
                    area: Rect::new(area.left, area.top, area.right, area.bottom),
                    name: desc.DeviceName,
                    adapter: adapter.clone(),
                    output,
                };
                found.push((
                    wide,
                    desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
                ));
            }
        }
    }
    Ok(found)
}

/// Those that show HDR.
pub fn monitors() -> Vec<Wide> {
    if !has_wide_colors() {
        return Vec::new();
    }
    let all = all().unwrap_or_default().into_iter();
    all.filter(|(_, is_hdr)| *is_hdr)
        .map(|(wide, _)| wide)
        .collect()
}

/// The monitor that covers this place exactly, whatever it shows.
pub fn at(area: Rect) -> Option<Wide> {
    let all = all().ok()?.into_iter();
    all.map(|(wide, _)| wide).find(|wide| wide.area == area)
}

impl Wide {
    fn device(&self) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                &self.adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                // Its helper threads take longer to start than the one copy takes.
                D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        device.zip(context).ok_or_else(|| E_FAIL.into())
    }

    /// Puts what the monitor shows on `bitmap`, with its corner at `place`.
    pub fn copy_to(&self, bitmap: &mut Bitmap, place: Rect) -> Result<()> {
        unsafe {
            let (device, context) = self.device()?;
            let output: IDXGIOutput5 = self.output.cast()?;
            let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];
            let duplication = output.DuplicateOutput1(&device, 0, &formats)?;
            // A turned monitor comes unturned. That is too rare to turn it here.
            if duplication.GetDesc().Rotation.0 > DXGI_MODE_ROTATION_IDENTITY.0 {
                return Err(E_FAIL.into());
            }
            let texture = first_picture(&duplication)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            desc.MipLevels = 1;
            desc.ArraySize = 1;
            desc.SampleDesc = DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            };
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut copy = None;
            device.CreateTexture2D(&desc, None, Some(&mut copy))?;
            let copy = copy.ok_or(E_FAIL)?;
            context.CopyResource(&copy, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let source = Source {
                start: map.pData as usize,
                pitch: map.RowPitch as usize,
                width: desc.Width as usize,
                height: desc.Height as usize,
                tone: (desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT)
                    .then(|| Tone::new(white_of(&self.name))),
            };
            source.copy_to(bitmap, place);
            context.Unmap(&copy, 0);
            Ok(())
        }
    }
}

/// Answers can be about the pointer only and have an empty picture, and while it moves there are many of them.
unsafe fn first_picture(duplication: &IDXGIOutputDuplication) -> Result<ID3D11Texture2D> {
    let until = Instant::now() + Duration::from_millis(2 * u64::from(PATIENCE_MS));
    loop {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut frame = None;
        duplication.AcquireNextFrame(PATIENCE_MS, &mut info, &mut frame)?;
        if info.LastPresentTime != 0 {
            return frame.ok_or(E_FAIL)?.cast();
        }
        duplication.ReleaseFrame()?;
        if Instant::now() > until {
            // Colors that are too bright are better than a black picture.
            return Err(E_FAIL.into());
        }
    }
}

/// A picture in the memory of the graphics card, as it can be read. A number instead of a pointer, because several
/// threads read it.
struct Source {
    start: usize,
    pitch: usize,
    width: usize,
    height: usize,
    tone: Option<Tone>,
}

impl Source {
    fn copy_to(&self, bitmap: &mut Bitmap, place: Rect) {
        const THREADS: usize = 4;
        let (left, top) = (place.left, place.top);
        let line = bitmap.width as usize;
        let shown = Rect::new(0, 0, bitmap.width, bitmap.height).common(&Rect::new(
            left,
            top,
            left + self.width as i32,
            top + self.height as i32,
        ));
        if shown.is_empty() {
            return;
        }
        let columns = shown.left as usize..shown.right as usize;
        let rows =
            &mut bitmap.pixels_mut()[shown.top as usize * line..shown.bottom as usize * line];
        let share = (shown.height() as usize).div_ceil(THREADS);
        std::thread::scope(|threads| {
            for (part, rows) in rows.chunks_mut(share * line).enumerate() {
                let columns = columns.clone();
                threads.spawn(move || {
                    for (row, to) in rows.chunks_exact_mut(line).enumerate() {
                        let y = (shown.top - top) as usize + part * share + row;
                        let from = self.start + y * self.pitch;
                        let skipped = (shown.left - left) as usize;
                        let to = &mut to[columns.clone()];
                        // The picture stays mapped until all threads are done, and the numbers stay inside of it.
                        match &self.tone {
                            Some(tone) => tone.line(
                                unsafe {
                                    std::slice::from_raw_parts(
                                        (from as *const [u16; 4]).add(skipped),
                                        to.len(),
                                    )
                                },
                                to,
                            ),
                            None => to.copy_from_slice(unsafe {
                                std::slice::from_raw_parts(
                                    (from as *const [u8; 4]).add(skipped),
                                    to.len(),
                                )
                            }),
                        }
                    }
                });
            }
        });
    }
}

/// Which output of which card shows on which monitor.
fn paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes)
            != ERROR_SUCCESS
        {
            return Vec::new();
        }
        let mut all = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut details = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let (path_list, mode_list) = (all.as_mut_ptr(), details.as_mut_ptr());
        let found = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_list,
            &mut modes,
            mode_list,
            None,
        );
        all.truncate(if found == ERROR_SUCCESS {
            paths as usize
        } else {
            0
        });
        all
    }
}

/// Whether any monitor shows more than the usual colors. HDR is one reason for that and not the only one, so this only
/// saves asking the graphics card, which takes much longer.
fn has_wide_colors() -> bool {
    paths().iter().any(|path| unsafe {
        let mut colors = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        colors.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            size: size_of_val(&colors) as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        };
        // The second bit says that it is on, the first only that it could be.
        DisplayConfigGetDeviceInfo(&mut colors.header) != 0 || colors.Anonymous.value & 2 != 0
    })
}

/// How bright a monitor shows the white of normal programs, in nits.
fn white_of(name: &[u16; 32]) -> f32 {
    for path in paths() {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of_val(&source) as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        };
        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        white.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            size: size_of_val(&white) as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        };
        let is_known = unsafe {
            DisplayConfigGetDeviceInfo(&mut source.header) == 0
                && source.viewGdiDeviceName == *name
                && DisplayConfigGetDeviceInfo(&mut white.header) == 0
        };
        if is_known {
            // A thousand of these are 80 nits.
            return white.SDRWhiteLevel as f32 * 0.08;
        }
    }
    200.0
}
