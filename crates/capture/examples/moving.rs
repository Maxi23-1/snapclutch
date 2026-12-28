//! A window that behaves like a game, to test recorders with. It draws a moving scene and, once per second, a white
//! bar together with a quiet tone. The blocks in its upper left corner hold the time of the picture in binary.
//!
//! `cargo run --example moving -- [--size 1920x1080] [--fps 60] [--load 40] [--seconds 20] [--sound] [--top]
//! [--resize 1280x720] [--minimise] [--hidden]`. Without `--fps` it follows the monitor, and `--fps 0` is as fast as
//! it can. `--hidden` keeps it out of recordings of the monitor.
//! It prints its window and process first and its own speed at the end, which shows what a recorder costs it.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    game::main()
}

#[cfg(windows)]
mod game {
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering::Relaxed},
            Arc,
        },
        time::Duration,
    };
    use windows::{
        core::{s, w, Interface, Result, PCSTR},
        Win32::{
            Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::{
                Direct3D::{
                    Fxc::D3DCompile, ID3DBlob, D3D_DRIVER_TYPE_HARDWARE,
                    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                },
                Direct3D11::*,
                Dxgi::{Common::*, *},
            },
            Media::{
                timeBeginPeriod,
                Audio::{
                    eConsole, eRender, IAudioClient, IAudioClock, IAudioRenderClient,
                    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
                },
            },
            System::{
                Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
                LibraryLoader::GetModuleHandleW,
                Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
                Threading::{CreateEventW, WaitForSingleObject},
            },
            UI::{
                HiDpi::{
                    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                },
                WindowsAndMessaging::*,
            },
        },
    };

    const SCENE: &str = r#"
        cbuffer Now : register(b0) { float time; uint stamp; float2 size; float flash; uint load; };
        float4 vertex(uint id : SV_VertexID) : SV_Position {
            float2 corner = float2((id << 1) & 2, id & 2);
            return float4(corner * float2(2, -2) + float2(-1, 1), 0, 1);
        }
        float hash(float2 p) {
            float3 q = frac(float3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return frac((q.x + q.y) * q.z);
        }
        float noise(float2 p) {
            float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
            return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x),
                        lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
        }
        float ground(float2 p) {
            return noise(p) * 0.5 + noise(p * 2.1) * 0.25 + noise(p * 4.3) * 0.13 + noise(p * 9.1) * 0.06;
        }
        float4 pixel(float4 position : SV_Position) : SV_Target {
            uint2 at = position.xy;
            if (at.y < 16 && at.x < 512) return (stamp >> (at.x / 16)) & 1 ? 1 : 0;
            if (flash > 0 && position.y > size.y * 0.9) return 1;
            float2 view = (position.xy * 2 - size) / size.y;
            float turn = sin(time * 0.7) * 0.8;
            float3 ray = normalize(float3(view.x, -view.y - 0.25, 1.3));
            ray.xz = float2(ray.x * cos(turn) + ray.z * sin(turn), ray.z * cos(turn) - ray.x * sin(turn));
            float3 from = float3(time * 2.5, 1.35 + sin(time * 5) * 0.03, time * 4);
            float travelled = 0; float3 spot = from; float height = 0;
            for (uint step = 0; step < load; step++) {
                spot = from + ray * travelled;
                height = ground(spot.xz) * 1.3;
                float above = spot.y - height;
                if (above < 0.002 * travelled) break;
                travelled += above * 0.45;
                if (travelled > 40) break;
            }
            float3 sky = lerp(float3(0.75, 0.8, 0.85), float3(0.2, 0.4, 0.8), saturate(ray.y * 2 + 0.3));
            float3 colour = sky;
            if (travelled < 40) {
                float2 e = float2(0.01, 0);
                float3 normal = normalize(float3(height - ground(spot.xz + e.xy) * 1.3, 0.01,
                                                 height - ground(spot.xz + e.yx) * 1.3));
                float light = saturate(dot(normal, normalize(float3(0.5, 0.8, 0.3))));
                float detail = noise(spot.xz * 40) * 0.5 + noise(spot.xz * 90) * 0.5;
                float3 grass = lerp(float3(0.12, 0.3, 0.08), float3(0.5, 0.42, 0.3), saturate(height * 2 - 0.6));
                colour = lerp(grass * (0.5 + detail) * (0.25 + light), sky, 1 - exp(-travelled * 0.06));
            }
            // Sparks, as in an explosion.
            float2 cell = floor(position.xy / 24 + float2(0, time * 30));
            float spark = hash(cell + floor(time * 20));
            if (spark > 0.985) {
                float2 inside = frac(position.xy / 24 + float2(0, time * 30)) - 0.5;
                colour += float3(1, 0.6, 0.2) * saturate(1 - length(inside) * 4);
            }
            // The interface that every game has.
            if (abs(view.x) < 0.002 && abs(view.y) < 0.03 || abs(view.y) < 0.002 && abs(view.x) < 0.03) colour = 1;
            return float4(pow(saturate(colour), 1 / 2.2), 1);
        }
    "#;

    fn argument(name: &str) -> Option<String> {
        let mut arguments = std::env::args().skip_while(|argument| argument != name);
        arguments.next()?;
        Some(arguments.next().unwrap_or_default())
    }

    fn pair(text: &str) -> Option<(i32, i32)> {
        let (width, height) = text.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    }

    fn seconds() -> f64 {
        let (mut ticks, mut frequency) = (0, 1);
        unsafe {
            let _ = QueryPerformanceCounter(&mut ticks);
            let _ = QueryPerformanceFrequency(&mut frequency);
        }
        ticks as f64 / frequency as f64
    }

    extern "system" fn procedure(
        window: HWND,
        message: u32,
        first: WPARAM,
        second: LPARAM,
    ) -> LRESULT {
        if message == WM_DESTROY {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(window, message, first, second) }
    }

    fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
        let (mut code, mut errors) = (None, None);
        let result = unsafe {
            D3DCompile(
                SCENE.as_ptr().cast(),
                SCENE.len(),
                None,
                None,
                None,
                entry,
                target,
                0,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        if let (Err(_), Some(errors)) = (&result, errors) {
            let text = unsafe { std::ffi::CStr::from_ptr(errors.GetBufferPointer().cast()) };
            eprintln!("{}", text.to_string_lossy());
        }
        result?;
        Ok(code.unwrap())
    }

    fn bytes(blob: &ID3DBlob) -> &[u8] {
        unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
    }

    #[repr(C)]
    #[derive(Default)]
    struct Now {
        time: f32,
        stamp: u32,
        size: [f32; 2],
        flash: f32,
        load: u32,
        empty: [u32; 2],
    }

    pub fn main() -> Result<()> {
        let has = |name: &str| std::env::args().any(|argument| argument == name);
        let (width, height) = argument("--size")
            .and_then(|text| pair(&text))
            .unwrap_or((1920, 1080));
        let number = |name: &str| argument(name).and_then(|text| text.parse::<f64>().ok());
        let fps = number("--fps");
        let load = number("--load").unwrap_or(40.0) as u32;
        let length = number("--seconds").unwrap_or(20.0);
        let title = has("--title-bar");
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let module = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module.into(),
                lpszClassName: w!("SnapclutchMoving"),
                ..Default::default()
            });
            let style = if title { WS_OVERLAPPEDWINDOW } else { WS_POPUP };
            let mut area = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            AdjustWindowRect(&mut area, style, false)?;
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("SnapclutchMoving"),
                w!("Moving test picture"),
                style,
                0,
                0,
                area.right - area.left,
                area.bottom - area.top,
                None,
                None,
                Some(module.into()),
                None,
            )?;
            // Behind everything, so that nobody is disturbed. It is composed and recorded all the same.
            let order = if has("--top") {
                HWND_TOPMOST
            } else {
                HWND_BOTTOM
            };
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(window, Some(order), 0, 0, 0, 0, keep | SWP_SHOWWINDOW)?;
            if has("--hidden") {
                SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)?;
            }

            let (mut device, mut context, mut chain) = (None, None, None);
            D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&DXGI_SWAP_CHAIN_DESC {
                    BufferDesc: DXGI_MODE_DESC {
                        Width: width as u32,
                        Height: height as u32,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        ..Default::default()
                    },
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 3,
                    OutputWindow: window,
                    Windowed: true.into(),
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
                }),
                Some(&mut chain),
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context, chain) = (device.unwrap(), context.unwrap(), chain.unwrap());
            let (vertex_code, pixel_code) = (
                compile(s!("vertex"), s!("vs_5_0"))?,
                compile(s!("pixel"), s!("ps_5_0"))?,
            );
            let (mut vertex, mut pixel, mut buffer) = (None, None, None);
            device.CreateVertexShader(bytes(&vertex_code), None, Some(&mut vertex))?;
            device.CreatePixelShader(bytes(&pixel_code), None, Some(&mut pixel))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Now>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut buffer),
            )?;
            let buffer = buffer.unwrap();
            timeBeginPeriod(1);

            println!(
                "window {} process {}",
                window.0 as usize,
                std::process::id()
            );
            let stop = Arc::new(AtomicBool::new(false));
            let sound = has("--sound").then(|| {
                let stop = stop.clone();
                std::thread::spawn(move || play(&stop))
            });

            let start = seconds();
            let mut size = (width, height);
            let mut resize = argument("--resize").and_then(|text| pair(&text));
            let mut minimise = has("--minimise");
            let mut times = Vec::with_capacity(1 << 16);
            let mut next = start;
            'game: loop {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_QUIT {
                        break 'game;
                    }
                    DispatchMessageW(&message);
                }
                let now = seconds();
                if now - start > length {
                    break;
                }
                if now - start > length / 3.0 {
                    if std::mem::take(&mut minimise) {
                        let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
                    }
                    if let Some(new) = resize.take() {
                        size = new;
                        SetWindowPos(
                            window,
                            None,
                            0,
                            0,
                            new.0,
                            new.1,
                            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                        )?;
                        context.ClearState();
                        chain.ResizeBuffers(
                            0,
                            new.0 as u32,
                            new.1 as u32,
                            DXGI_FORMAT_UNKNOWN,
                            DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING,
                        )?;
                    }
                }
                if now - start > length * 2.0 / 3.0 && IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(window, Some(order), 0, 0, 0, 0, keep);
                }

                let values = Now {
                    time: (now - start) as f32,
                    stamp: ((now * 1e5) as u64) as u32,
                    size: [size.0 as f32, size.1 as f32],
                    flash: (now.fract() < 0.1) as u8 as f32,
                    load,
                    ..Default::default()
                };
                context.UpdateSubresource(&buffer, 0, None, (&raw const values).cast(), 0, 0);
                let target: ID3D11Texture2D = chain.GetBuffer(0)?;
                let mut view = None;
                device.CreateRenderTargetView(&target, None, Some(&mut view))?;
                context.OMSetRenderTargets(Some(&[view]), None);
                context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    Width: size.0 as f32,
                    Height: size.1 as f32,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]));
                context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                context.VSSetShader(vertex.as_ref(), None);
                context.PSSetShader(pixel.as_ref(), None);
                context.PSSetConstantBuffers(0, Some(&[Some(buffer.clone())]));
                context.Draw(3, 0);
                let _ = match fps {
                    Some(_) => chain.Present(0, DXGI_PRESENT_ALLOW_TEARING),
                    None => chain.Present(1, DXGI_PRESENT(0)),
                };
                times.push(seconds());
                if let Some(fps) = fps.filter(|fps| *fps > 0.0) {
                    next = (next + 1.0 / fps).max(seconds() - 0.05);
                    while seconds() < next {
                        std::thread::sleep(Duration::from_micros(300));
                    }
                }
            }
            stop.store(true, Relaxed);
            if let Some(sound) = sound {
                let _ = sound.join();
            }
            let _ = DestroyWindow(window);
            let _ = chain.cast::<IDXGISwapChain>();

            let mut gaps: Vec<f64> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
            gaps.sort_by(f64::total_cmp);
            let average = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
            let slow = &gaps[gaps.len() * 99 / 100..];
            let slow = slow.iter().sum::<f64>() / slow.len().max(1) as f64;
            println!(
                "game: {:.1} fps, slowest 1%: {:.1} fps, longest {:.1} ms",
                1.0 / average,
                1.0 / slow,
                gaps.last().unwrap_or(&0.0) * 1000.0
            );
        }
        Ok(())
    }

    /// A tone of a tenth of a second at the start of every second, 50 dB below full scale.
    fn play(stop: &AtomicBool) -> Result<()> {
        const RATE: u32 = 48_000;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                0,
                0,
                &WAVEFORMATEX {
                    wFormatTag: 3,
                    nChannels: 2,
                    nSamplesPerSec: RATE,
                    nAvgBytesPerSec: RATE * 8,
                    nBlockAlign: 8,
                    wBitsPerSample: 32,
                    cbSize: 0,
                },
                None,
            )?;
            let event = CreateEventW(None, false, false, None)?;
            client.SetEventHandle(event)?;
            let output: IAudioRenderClient = client.GetService()?;
            let clock: IAudioClock = client.GetService()?;
            let room = client.GetBufferSize()?;
            client.Start()?;
            let (mut written, frequency) = (0u64, clock.GetFrequency()? as f64);
            while !stop.load(Relaxed) {
                WaitForSingleObject(event, 200);
                let free = room - client.GetCurrentPadding()?;
                if free == 0 {
                    continue;
                }
                let (mut position, mut moment) = (0, 0);
                clock.GetPosition(&mut position, Some(&mut moment))?;
                // When the next sample will be heard.
                let ahead = written as f64 / RATE as f64 - position as f64 / frequency;
                let heard = moment as f64 / 1e7 + ahead;
                let data = output.GetBuffer(free)? as *mut [f32; 2];
                for index in 0..free as usize {
                    let time = heard + index as f64 / RATE as f64;
                    let tone = (time * 1000.0 * std::f64::consts::TAU).sin() as f32 * 0.003;
                    let sample = if time.fract() < 0.1 { tone } else { 0.0 };
                    data.add(index).write([sample; 2]);
                }
                output.ReleaseBuffer(free, 0)?;
                written += free as u64;
            }
            client.Stop()
        }
    }
}
