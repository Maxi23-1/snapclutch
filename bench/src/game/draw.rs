//! Direct3D 11: one frame of the test game.

use super::work::{Work, PART, SIDE};
use windows::{
    core::{Interface, Result, PCSTR},
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct3D::{
                Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3},
                ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            },
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};

/// Draws and boxes per draw. Many small draws keep the driver as busy as a game does.
const BATCHES: u32 = 400;
const BOXES: u32 = 8;
/// Times of the graphics card arrive some frames later.
const CLOCKS: usize = 6;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Now {
    time: f32,
    stamp: u32,
    load: u32,
    waiting: u32,
    size: [f32; 2],
    batch: u32,
    seed: u32,
}

/// What changes from frame to frame.
pub struct Moment {
    pub time: f32,
    pub stamp: u32,
    pub load: u32,
    pub waiting: bool,
}

struct Clock {
    whole: ID3D11Query,
    begin: ID3D11Query,
    end: ID3D11Query,
    running: bool,
}

struct Surface {
    target: ID3D11RenderTargetView,
    texture: ID3D11ShaderResourceView,
}

pub struct Scene {
    context: ID3D11DeviceContext,
    chain: IDXGISwapChain1,
    device: ID3D11Device,
    size: (u32, u32),
    screen: ID3D11VertexShader,
    boxes: ID3D11VertexShader,
    /// World, paint, across, down, finish.
    pixels: [ID3D11PixelShader; 5],
    now: ID3D11Buffer,
    ground: ID3D11ShaderResourceView,
    moving: (ID3D11Texture2D, ID3D11ShaderResourceView),
    picture: Surface,
    /// Half the size, one for each direction.
    glow: [Surface; 2],
    depth: ID3D11DepthStencilView,
    clocks: Vec<Clock>,
    frame: usize,
}

fn compile(entry: &[u8], target: &[u8]) -> Result<ID3DBlob> {
    let source = include_str!("scene.hlsl");
    let (mut code, mut errors) = (None, None);
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            None,
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let (Err(_), Some(errors)) = (&result, errors) {
        eprintln!("{}", String::from_utf8_lossy(bytes(&errors)));
    }
    result?;
    Ok(code.expect("it was compiled"))
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn texture(
    device: &ID3D11Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    bind: D3D11_BIND_FLAG,
    content: Option<&[u32]>,
) -> Result<ID3D11Texture2D> {
    let mut texture = None;
    let content = content.map(|content| D3D11_SUBRESOURCE_DATA {
        pSysMem: content.as_ptr().cast(),
        SysMemPitch: width * 4,
        SysMemSlicePitch: 0,
    });
    unsafe {
        device.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: bind.0 as u32,
                ..Default::default()
            },
            content.as_ref().map(|content| content as *const _),
            Some(&mut texture),
        )?;
    }
    Ok(texture.expect("it was made"))
}

fn view(device: &ID3D11Device, of: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
    let mut view = None;
    unsafe { device.CreateShaderResourceView(of, None, Some(&mut view))? };
    Ok(view.expect("it was made"))
}

fn surface(device: &ID3D11Device, size: (u32, u32)) -> Result<Surface> {
    let bind = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
    let made = texture(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT, bind, None)?;
    let mut target = None;
    unsafe { device.CreateRenderTargetView(&made, None, Some(&mut target))? };
    Ok(Surface {
        target: target.expect("it was made"),
        texture: view(device, &made)?,
    })
}

impl Scene {
    pub fn new(window: HWND, size: (u32, u32), seed: &[u32]) -> Result<Self> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.expect("no error"), context.expect("no error"));
            let card: IDXGIDevice1 = device.cast()?;
            card.SetMaximumFrameLatency(2)?;
            let factory: IDXGIFactory2 = card.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(
                &device,
                window,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 3,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
                    ..Default::default()
                },
                None,
                None,
            )?;
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;

            let vertex = |entry: &[u8]| -> Result<ID3D11VertexShader> {
                let mut shader = None;
                let code = compile(entry, b"vs_5_0\0")?;
                device.CreateVertexShader(bytes(&code), None, Some(&mut shader))?;
                Ok(shader.expect("it was made"))
            };
            let pixel = |entry: &[u8]| -> Result<ID3D11PixelShader> {
                let mut shader = None;
                let code = compile(entry, b"ps_5_0\0")?;
                device.CreatePixelShader(bytes(&code), None, Some(&mut shader))?;
                Ok(shader.expect("it was made"))
            };
            let mut now = None;
            let constant = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Now>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            device.CreateBuffer(&constant, None, Some(&mut now))?;
            let plain = (SIDE as u32, SIDE as u32);
            let bind = D3D11_BIND_SHADER_RESOURCE;
            let format = DXGI_FORMAT_R8G8B8A8_UNORM;
            let ground = texture(&device, plain, format, bind, Some(seed))?;
            let moving = texture(&device, plain, format, bind, Some(seed))?;
            let bind = D3D11_BIND_DEPTH_STENCIL;
            let deep = texture(&device, size, DXGI_FORMAT_D32_FLOAT, bind, None)?;
            let mut depth = None;
            device.CreateDepthStencilView(&deep, None, Some(&mut depth))?;
            let query = |kind| -> Result<ID3D11Query> {
                let mut query = None;
                let wanted = D3D11_QUERY_DESC {
                    Query: kind,
                    MiscFlags: 0,
                };
                device.CreateQuery(&wanted, Some(&mut query))?;
                Ok(query.expect("it was made"))
            };
            let clock = |_| -> Result<Clock> {
                Ok(Clock {
                    whole: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
                    begin: query(D3D11_QUERY_TIMESTAMP)?,
                    end: query(D3D11_QUERY_TIMESTAMP)?,
                    running: false,
                })
            };
            let half = (size.0 / 2, size.1 / 2);
            let scene = Self {
                chain,
                size,
                screen: vertex(b"screen\0")?,
                boxes: vertex(b"box\0")?,
                pixels: [
                    pixel(b"world\0")?,
                    pixel(b"paint\0")?,
                    pixel(b"across\0")?,
                    pixel(b"down\0")?,
                    pixel(b"finish\0")?,
                ],
                now: now.expect("it was made"),
                ground: view(&device, &ground)?,
                moving: (moving.clone(), view(&device, &moving)?),
                picture: surface(&device, size)?,
                glow: [surface(&device, half)?, surface(&device, half)?],
                depth: depth.expect("it was made"),
                clocks: (0..CLOCKS).map(clock).collect::<Result<_>>()?,
                frame: 0,
                context,
                device,
            };
            scene.prepare()?;
            Ok(scene)
        }
    }

    /// The state that never changes.
    fn prepare(&self) -> Result<()> {
        let mut smooth = None;
        let wanted = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
            AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
            AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        // Boxes are drawn from both sides, so their corners may come in any order.
        let mut sides = None;
        let raster = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        unsafe {
            self.device.CreateSamplerState(&wanted, Some(&mut smooth))?;
            self.device
                .CreateRasterizerState(&raster, Some(&mut sides))?;
            let context = &self.context;
            let now = [Some(self.now.clone())];
            context.PSSetSamplers(0, Some(&[smooth]));
            context.RSSetState(sides.as_ref());
            context.VSSetConstantBuffers(0, Some(&now));
            context.PSSetConstantBuffers(0, Some(&now));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
        Ok(())
    }

    /// One pass over the whole target.
    fn pass(&self, target: &ID3D11RenderTargetView, half: bool, shader: &ID3D11PixelShader) {
        let scale = if half { 0.5 } else { 1.0 };
        unsafe {
            self.context
                .OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            self.context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: self.size.0 as f32 * scale,
                Height: self.size.1 as f32 * scale,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            self.context.VSSetShader(&self.screen, None);
            self.context.PSSetShader(shader, None);
            self.context.Draw(3, 0);
        }
    }

    fn read(&self, slot: u32, texture: Option<&ID3D11ShaderResourceView>) {
        unsafe {
            self.context
                .PSSetShaderResources(slot, Some(&[texture.cloned()]))
        };
    }

    /// Hands a frame to the graphics card and shows it. Returns how long the card worked on an earlier one, in
    /// milliseconds.
    pub fn draw(&mut self, moment: &Moment, work: &Work) -> Result<Option<f64>> {
        let mut now = Now {
            time: moment.time,
            stamp: moment.stamp,
            load: moment.load,
            waiting: moment.waiting.into(),
            size: [self.size.0 as f32, self.size.1 as f32],
            batch: 0,
            seed: self.frame as u32 % 512,
        };
        let context = &self.context;
        let at = self.frame % CLOCKS;
        let taken = self.time_of(&self.clocks[at]);
        unsafe {
            context.Begin(&self.clocks[at].whole);
            context.End(&self.clocks[at].begin);
            for (index, part) in work.parts().enumerate() {
                let top = (index * PART) as u32;
                let place = D3D11_BOX {
                    left: 0,
                    top,
                    front: 0,
                    right: SIDE as u32,
                    bottom: top + PART as u32,
                    back: 1,
                };
                let pixels = part.as_ptr().cast();
                let pitch = SIDE as u32 * 4;
                context.UpdateSubresource(&self.moving.0, 0, Some(&place), pixels, pitch, 0);
            }
            let set = |now: &Now| {
                context.UpdateSubresource(&self.now, 0, None, (now as *const Now).cast(), 0, 0)
            };
            set(&now);
            let [world, paint, across, down, finish] = &self.pixels;
            self.read(0, Some(&self.ground));
            self.read(1, Some(&self.moving.1));
            self.pass(&self.picture.target, false, world);

            context.ClearDepthStencilView(&self.depth, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            context.OMSetRenderTargets(Some(&[Some(self.picture.target.clone())]), &self.depth);
            context.VSSetShader(&self.boxes, None);
            context.PSSetShader(paint, None);
            for batch in 0..BATCHES {
                now.batch = batch;
                set(&now);
                context.DrawInstanced(36, BOXES, 0, 0);
            }

            // A texture cannot be read while it is drawn on.
            context.OMSetRenderTargets(None, None);
            self.read(2, Some(&self.picture.texture));
            self.pass(&self.glow[0].target, true, across);
            self.read(3, Some(&self.glow[0].texture));
            self.pass(&self.glow[1].target, true, down);
            self.read(3, Some(&self.glow[1].texture));
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let mut target = None;
            self.device
                .CreateRenderTargetView(&back, None, Some(&mut target))?;
            self.pass(&target.expect("it was made"), false, finish);
            self.read(2, None);
            self.read(3, None);
            context.OMSetRenderTargets(None, None);
            context.End(&self.clocks[at].end);
            context.End(&self.clocks[at].whole);
            self.chain.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok()?;
        }
        self.clocks[at].running = true;
        self.frame += 1;
        Ok(taken)
    }

    fn time_of(&self, clock: &Clock) -> Option<f64> {
        if !clock.running {
            return None;
        }
        let mut whole = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
        let (mut begin, mut end) = (0u64, 0u64);
        let get = |query: &ID3D11Query, value: *mut std::ffi::c_void, size: usize| unsafe {
            let context = &self.context;
            context.GetData(
                query,
                Some(value),
                size as u32,
                D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
            )
        };
        get(&clock.whole, (&raw mut whole).cast(), size_of_val(&whole)).ok()?;
        get(&clock.begin, (&raw mut begin).cast(), 8).ok()?;
        get(&clock.end, (&raw mut end).cast(), 8).ok()?;
        let usable = !whole.Disjoint.as_bool() && whole.Frequency > 0 && end > begin;
        usable.then(|| (end - begin) as f64 / whole.Frequency as f64 * 1000.0)
    }

    /// Whether the system shows the game's own pictures, or puts them together with other windows first. A game in
    /// front that fills the screen is normally shown directly, which some recorders prevent.
    pub fn is_direct(&self) -> Option<bool> {
        let chain: IDXGISwapChainMedia = self.chain.cast().ok()?;
        let mut statistics = DXGI_FRAME_STATISTICS_MEDIA::default();
        // The first answer after a change is only that something changed.
        let mut ask = || unsafe { chain.GetFrameStatisticsMedia(&mut statistics) };
        ask().or_else(|_| ask()).ok()?;
        match statistics.CompositionMode {
            DXGI_FRAME_PRESENTATION_MODE_OVERLAY => Some(true),
            DXGI_FRAME_PRESENTATION_MODE_COMPOSED => Some(false),
            _ => None,
        }
    }
}
