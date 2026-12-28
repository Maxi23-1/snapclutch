//! Scales a picture and turns it into the colours that encoders want, all on the graphics card.
//!
//! A shader does it and not the video processor of Direct3D, because the shader takes a fraction of its time.
//! `docs/research/capture-windows.md` has the numbers.
//!
//! The compiled shaders are in the repository, so that no compiler has to be loaded next to a game. After a change, in
//! the folder `shaders`: `fxc -T vs_5_0 -E vertex -O3 -Qstrip_reflect -Qstrip_debug -Fo convert.vertex.cso
//! convert.hlsl`, and the same with `ps_5_0` for `brightness` and `colour`.

use super::d3d::{describe, Device};
use crate::size::{fit, Rect};
use windows::{
    core::Result,
    Win32::{
        Foundation::E_FAIL,
        Graphics::{
            Direct3D::{D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D11_SRV_DIMENSION_TEXTURE2D},
            Direct3D11::*,
            Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R8_UNORM},
        },
    },
};

/// A small picture with transparency that is drawn on top, which is only ever the mouse pointer.
pub struct Overlay<'a> {
    pub texture: &'a ID3D11Texture2D,
    /// Pixels of the source.
    pub left: i32,
    pub top: i32,
}

/// The same as in the shader.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Values {
    scale: [f32; 2],
    start: [f32; 2],
    texel: [f32; 2],
    white: f32,
    has_pointer: f32,
    first: [f32; 2],
    last: [f32; 2],
    pointer_at: [f32; 2],
    pointer_size: [f32; 2],
}

pub struct Converter {
    device: Device,
    vertex: ID3D11VertexShader,
    /// One for brightness and one for colour.
    pixel: [ID3D11PixelShader; 2],
    sampler: ID3D11SamplerState,
    buffer: ID3D11Buffer,
    values: Values,
    /// Both parts of every surface.
    targets: Vec<[ID3D11RenderTargetView; 2]>,
    /// Which part of each surface is covered. The rest is black already.
    places: Vec<Rect>,
    /// Views of the textures that come again and again.
    views: Vec<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    size: (u32, u32),
    source: (u32, u32),
    /// Zero if the source is not HDR.
    white: f32,
    enlarge: bool,
}

impl Converter {
    pub fn new(device: &Device, surfaces: Vec<ID3D11Texture2D>) -> Result<Self> {
        let size = surfaces.first().map(describe).ok_or(E_FAIL)?;
        let own = &device.device;
        let (mut vertex, mut sampler, mut buffer) = (None, None, None);
        let pixel = |code: &[u8]| {
            let mut shader = None;
            unsafe { own.CreatePixelShader(code, None, Some(&mut shader)) }?;
            shader.ok_or_else(|| windows::core::Error::from(E_FAIL))
        };
        let target = |surface: &ID3D11Texture2D, format: DXGI_FORMAT| {
            let desc = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut view = None;
            unsafe { own.CreateRenderTargetView(surface, Some(&desc), Some(&mut view)) }?;
            view.ok_or_else(|| windows::core::Error::from(E_FAIL))
        };
        unsafe {
            own.CreateVertexShader(
                include_bytes!("shaders/convert.vertex.cso"),
                None,
                Some(&mut vertex),
            )?;
            own.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            own.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Values>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut buffer),
            )?;
        }
        Ok(Self {
            device: device.clone(),
            vertex: vertex.ok_or(E_FAIL)?,
            pixel: [
                pixel(include_bytes!("shaders/convert.brightness.cso"))?,
                pixel(include_bytes!("shaders/convert.colour.cso"))?,
            ],
            sampler: sampler.ok_or(E_FAIL)?,
            buffer: buffer.ok_or(E_FAIL)?,
            values: Values::default(),
            targets: surfaces
                .iter()
                .map(|surface| {
                    // The formats pick the part of the texture.
                    Ok([
                        target(surface, DXGI_FORMAT_R8_UNORM)?,
                        target(surface, DXGI_FORMAT_R8G8_UNORM)?,
                    ])
                })
                .collect::<Result<_>>()?,
            places: vec![Rect::default(); surfaces.len()],
            views: Vec::new(),
            size: (size.Width, size.Height),
            source: (0, 0),
            white: 0.0,
            enlarge: true,
        })
    }

    /// For HDR monitors: how bright they show the white of normal programs, in nits.
    pub fn set_white(&mut self, white: Option<f32>) {
        // In the format of HDR sources 1.0 is 80 nits.
        self.white = white.map_or(0.0, |white| 80.0 / white.max(80.0));
    }

    /// Whether a picture that is smaller than the recording fills it or gets a border.
    pub fn set_enlarging(&mut self, enlarge: bool) {
        self.enlarge = enlarge;
    }

    fn view(&mut self, texture: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
        /// More than any pool has. Beyond it the textures are other ones every time.
        const KNOWN: usize = 6;
        if let Some((_, view)) = self.views.iter().find(|(known, _)| known == texture) {
            return Ok(view.clone());
        }
        let desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: describe(texture).Format,
            ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        let mut view = None;
        unsafe {
            self.device
                .device
                .CreateShaderResourceView(texture, Some(&desc), Some(&mut view))
        }?;
        let view: ID3D11ShaderResourceView = view.ok_or(E_FAIL)?;
        if self.views.len() == KNOWN {
            self.views.remove(0);
        }
        self.views.push((texture.clone(), view.clone()));
        Ok(view)
    }

    /// Draws the part `crop` of the picture into a surface of the encoder.
    pub fn convert(
        &mut self,
        picture: &ID3D11Texture2D,
        crop: Rect,
        surface: usize,
        overlay: Option<Overlay>,
    ) -> Result<()> {
        let size = describe(picture);
        if (size.Width, size.Height) != self.source {
            // The old textures would stay in memory for as long as somebody knows them.
            self.views.clear();
            self.source = (size.Width, size.Height);
        }
        let place = fit((crop.width(), crop.height()), self.size, self.enlarge);
        let scale = [
            crop.width() as f32 / place.width() as f32,
            crop.height() as f32 / place.height() as f32,
        ];
        let mut values = Values {
            scale,
            start: [
                crop.left as f32 - place.left as f32 * scale[0],
                crop.top as f32 - place.top as f32 * scale[1],
            ],
            texel: [1.0 / size.Width as f32, 1.0 / size.Height as f32],
            white: self.white,
            // Half a pixel inside, or the smooth sampler mixes in what is next to it.
            first: [crop.left as f32 + 0.5, crop.top as f32 + 0.5],
            last: [crop.right as f32 - 0.5, crop.bottom as f32 - 0.5],
            ..Values::default()
        };
        let mut views = [Some(self.view(picture)?), None];
        if let Some(overlay) = overlay {
            let shape = describe(overlay.texture);
            values.has_pointer = 1.0;
            values.pointer_at = [overlay.left as f32, overlay.top as f32];
            values.pointer_size = [shape.Width as f32, shape.Height as f32];
            views[1] = Some(self.view(overlay.texture)?);
        }

        let context = &self.device.context;
        unsafe {
            if values != self.values {
                context.UpdateSubresource(&self.buffer, 0, None, (&raw const values).cast(), 0, 0);
                self.values = values;
            }
            if self.places[surface] != place {
                self.places[surface] = place;
                let [brightness, colour] = &self.targets[surface];
                context.ClearRenderTargetView(brightness, &[16.0 / 255.0; 4]);
                context.ClearRenderTargetView(colour, &[128.0 / 255.0; 4]);
            }
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.buffer.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetShaderResources(0, Some(&views));
            for (part, shrink) in [(0, 1.0), (1, 0.5)] {
                context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    TopLeftX: place.left as f32 * shrink,
                    TopLeftY: place.top as f32 * shrink,
                    Width: place.width() as f32 * shrink,
                    Height: place.height() as f32 * shrink,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]));
                context
                    .OMSetRenderTargets(Some(&[Some(self.targets[surface][part].clone())]), None);
                context.PSSetShader(&self.pixel[part], None);
                context.Draw(3, 0);
            }
            // The encoder and the system want to use both next.
            context.OMSetRenderTargets(None, None);
            context.PSSetShaderResources(0, Some(&[None, None]));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::d3d::{adapters, Usage};
    use windows::{
        core::Interface,
        Win32::{
            Foundation::RECT,
            Graphics::Dxgi::Common::{
                DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_FORMAT_R16G16B16A16_FLOAT,
            },
        },
    };

    fn device() -> Device {
        Device::new(&adapters().unwrap()[0]).unwrap()
    }

    /// A picture in one colour, or in two halves.
    fn picture(device: &Device, format: DXGI_FORMAT, halves: [[f32; 4]; 2]) -> ID3D11Texture2D {
        let texture = device
            .texture(
                (640, 360),
                format,
                Usage::Target(D3D11_BIND_SHADER_RESOURCE),
            )
            .unwrap();
        let mut view = None;
        unsafe {
            device
                .device
                .CreateRenderTargetView(&texture, None, Some(&mut view))
                .unwrap();
            let context: ID3D11DeviceContext1 = device.context.cast().unwrap();
            for (index, colour) in halves.iter().enumerate() {
                let left = index as i32 * 320;
                let half = RECT {
                    left,
                    top: 0,
                    right: left + 320,
                    bottom: 360,
                };
                context.ClearView(view.as_ref().unwrap(), colour, Some(&[half]));
            }
        }
        texture
    }

    /// Reads brightness and both colours at one place of an NV12 texture.
    fn read(device: &Device, texture: &ID3D11Texture2D, x: usize, y: usize) -> [u8; 3] {
        let size = describe(texture);
        let copy = device
            .texture((size.Width, size.Height), DXGI_FORMAT_NV12, Usage::Read)
            .unwrap();
        unsafe {
            device.context.CopyResource(&copy, texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            device
                .context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .unwrap();
            let data = map.pData as *const u8;
            let pitch = map.RowPitch as usize;
            let colour = data.add(pitch * (size.Height as usize + y / 2) + x / 2 * 2);
            [*data.add(pitch * y + x), *colour, *colour.add(1)]
        }
    }

    fn assert_near(found: [u8; 3], wanted: [u8; 3]) {
        let far = found.iter().zip(wanted).any(|(a, b)| a.abs_diff(b) > 2);
        assert!(!far, "{found:?} instead of {wanted:?}");
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn colours_are_bt709_in_the_limited_range() {
        let device = device();
        let surface = device
            .texture(
                (1280, 720),
                DXGI_FORMAT_NV12,
                Usage::Target(D3D11_BIND_FLAG(0)),
            )
            .unwrap();
        let mut converter = Converter::new(&device, vec![surface.clone()]).unwrap();
        for (colour, wanted) in [
            ([1.0, 1.0, 1.0, 1.0], [235, 128, 128]),
            ([0.0, 0.0, 0.0, 1.0], [16, 128, 128]),
            ([1.0, 0.0, 0.0, 1.0], [63, 102, 240]),
            ([0.0, 1.0, 0.0, 1.0], [173, 42, 26]),
            ([0.0, 0.0, 1.0, 1.0], [32, 240, 118]),
        ] {
            let picture = picture(&device, DXGI_FORMAT_B8G8R8A8_UNORM, [colour; 2]);
            converter
                .convert(&picture, Rect::of(640, 360), 0, None)
                .unwrap();
            assert_near(read(&device, &surface, 600, 300), wanted);
        }
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn crops_scales_and_leaves_black_bars() {
        let device = device();
        let surface = device
            .texture(
                (1280, 720),
                DXGI_FORMAT_NV12,
                Usage::Target(D3D11_BIND_FLAG(0)),
            )
            .unwrap();
        let mut converter = Converter::new(&device, vec![surface.clone()]).unwrap();
        let (red, white) = ([1.0, 0.0, 0.0, 1.0], [1.0; 4]);
        let picture = picture(&device, DXGI_FORMAT_B8G8R8A8_UNORM, [red, white]);
        // Only a square of the right half, so nothing red may be left.
        let crop = Rect {
            left: 330,
            top: 10,
            right: 630,
            bottom: 310,
        };
        converter.convert(&picture, crop, 0, None).unwrap();
        assert_near(read(&device, &surface, 20, 360), [16, 128, 128]);
        assert_near(read(&device, &surface, 300, 360), [235, 128, 128]);
        assert_near(read(&device, &surface, 1260, 360), [16, 128, 128]);

        // A pointer that hangs over the edge.
        let pointer = device
            .texture(
                (64, 64),
                DXGI_FORMAT_B8G8R8A8_UNORM,
                Usage::Target(D3D11_BIND_SHADER_RESOURCE),
            )
            .unwrap();
        unsafe {
            let mut view = None;
            device
                .device
                .CreateRenderTargetView(&pointer, None, Some(&mut view))
                .unwrap();
            device
                .context
                .ClearRenderTargetView(view.as_ref().unwrap(), &[0.0, 0.0, 0.0, 1.0]);
        }
        let overlay = Overlay {
            texture: &pointer,
            left: 600,
            top: -10,
        };
        let all = Rect::of(640, 360);
        converter.convert(&picture, all, 0, Some(overlay)).unwrap();
        assert_near(read(&device, &surface, 1240, 60), [16, 128, 128]);
        assert_near(read(&device, &surface, 1240, 160), [235, 128, 128]);
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn hdr_keeps_dark_parts_and_squeezes_bright_ones() {
        let device = device();
        let surface = device
            .texture(
                (640, 360),
                DXGI_FORMAT_NV12,
                Usage::Target(D3D11_BIND_FLAG(0)),
            )
            .unwrap();
        // White of normal programs at 200 nits is 2.5 here.
        let mut converter = Converter::new(&device, vec![surface.clone()]).unwrap();
        converter.set_white(Some(200.0));
        let grey = |level: f32| [level * 2.5, level * 2.5, level * 2.5, 1.0];
        let mut brightness = |level| {
            let picture = picture(&device, DXGI_FORMAT_R16G16B16A16_FLOAT, [grey(level); 2]);
            converter
                .convert(&picture, Rect::of(640, 360), 0, None)
                .unwrap();
            read(&device, &surface, 100, 100)[0]
        };
        // A linear 0.2140 is the middle grey of normal screens, which is 126 in the limited range.
        assert!(brightness(0.2140).abs_diff(126) <= 2);
        let (white, sun, brighter) = (brightness(1.0), brightness(2.0), brightness(8.0));
        assert!((218..=230).contains(&white), "{white}");
        assert!(
            white < sun && sun <= brighter && brighter <= 235,
            "{sun} {brighter}"
        );
    }
}
