//! Monitors and windows, asked from X11 or Wayland directly. Both talk through a socket, without a library.

use crate::size::Rect;
use snapclutch_core::Monitor;
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_output, wl_registry::WlRegistry},
    Connection as Wayland, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::{self, ZxdgOutputManagerV1},
    zxdg_output_v1::{self, ZxdgOutputV1},
};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::{ConnectionExt as _, ModeFlag, ModeInfo},
        xproto::{AtomEnum, ConnectionExt as _, MapState},
    },
    rust_connection::RustConnection,
};

/// The monitors under the names that gpu-screen-recorder knows too. Empty without a desktop.
pub fn monitors() -> Vec<Monitor> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        if let Some(found) = wayland_monitors().filter(|found| !found.is_empty()) {
            return found;
        }
    }
    X11::connect()
        .and_then(|x11| x11.monitors())
        .unwrap_or_default()
}

/// Where a monitor is on the whole desktop, after the scale that the user chose.
pub fn place_of(monitor: &str) -> Option<Rect> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        if let Some(place) = wayland_place(monitor) {
            return Some(place);
        }
    }
    X11::connect()?.place_of(monitor)
}

pub struct X11 {
    connection: RustConnection,
    root: u32,
    windows: u32,
    process: u32,
}

type Shape = (u32, u32);

impl X11 {
    pub fn connect() -> Option<Self> {
        let (connection, screen) = RustConnection::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
        let (windows, process) = (atom(b"_NET_CLIENT_LIST")?, atom(b"_NET_WM_PID")?);
        Some(Self {
            connection,
            root,
            windows,
            process,
        })
    }

    fn numbers(&self, window: u32, property: u32, kind: AtomEnum) -> Option<Vec<u32>> {
        let answer = self
            .connection
            .get_property(false, window, property, kind, 0, 4096)
            .ok()?;
        Some(answer.reply().ok()?.value32()?.collect())
    }

    /// `None` when it is gone.
    pub fn size(&self, window: u32) -> Option<Shape> {
        let shape = self.connection.get_geometry(window).ok()?.reply().ok()?;
        Some((shape.width as u32, shape.height as u32))
    }

    /// The largest window that these processes show.
    pub fn window_of(&self, processes: &[u32]) -> Option<(u32, Shape)> {
        let windows = self.numbers(self.root, self.windows, AtomEnum::WINDOW)?;
        let seen = |window: &u32| {
            let state = self
                .connection
                .get_window_attributes(*window)
                .ok()?
                .reply()
                .ok()?;
            Some(state.map_state == MapState::VIEWABLE)
        };
        windows
            .into_iter()
            .filter(|window| {
                let of = self.numbers(*window, self.process, AtomEnum::CARDINAL);
                of.is_some_and(|of| of.first().is_some_and(|id| processes.contains(id)))
            })
            .filter(|window| seen(window) == Some(true))
            .filter_map(|window| Some((window, self.size(window)?)))
            .max_by_key(|(_, (width, height))| *width as u64 * *height as u64)
    }

    fn place_of(&self, monitor: &str) -> Option<Rect> {
        let all = self
            .connection
            .randr_get_screen_resources_current(self.root);
        for output in all.ok()?.reply().ok()?.outputs {
            let about = self.connection.randr_get_output_info(output, 0);
            let about = about.ok()?.reply().ok()?;
            if about.crtc != 0 && about.name == monitor.as_bytes() {
                let shown = self.connection.randr_get_crtc_info(about.crtc, 0);
                let shown = shown.ok()?.reply().ok()?;
                let (left, top) = (shown.x as i32, shown.y as i32);
                return Some(Rect {
                    left,
                    top,
                    right: left + shown.width as i32,
                    bottom: top + shown.height as i32,
                });
            }
        }
        None
    }

    fn monitors(&self) -> Option<Vec<Monitor>> {
        let all = self
            .connection
            .randr_get_screen_resources_current(self.root)
            .ok()?
            .reply()
            .ok()?;
        let primary = self
            .connection
            .randr_get_output_primary(self.root)
            .ok()?
            .reply()
            .ok()?
            .output;
        let monitor = |output: u32| {
            let about = self
                .connection
                .randr_get_output_info(output, 0)
                .ok()?
                .reply()
                .ok()?;
            // Zero means that nothing is shown on it.
            (about.crtc != 0).then_some(())?;
            let shown = self
                .connection
                .randr_get_crtc_info(about.crtc, 0)
                .ok()?
                .reply()
                .ok()?;
            let mode = all.modes.iter().find(|mode| mode.id == shown.mode);
            let name = String::from_utf8_lossy(&about.name).into_owned();
            Some(Monitor {
                id: name.clone(),
                name,
                width: shown.width as u32,
                height: shown.height as u32,
                refresh: mode.map_or(0.0, refresh),
                primary: output == primary,
                hdr: false,
            })
        };
        Some(
            all.outputs
                .iter()
                .filter_map(|output| monitor(*output))
                .collect(),
        )
    }
}

fn refresh(mode: &ModeInfo) -> f32 {
    let mut lines = mode.vtotal as f64;
    if mode.mode_flags.contains(ModeFlag::DOUBLE_SCAN) {
        lines *= 2.0;
    }
    if mode.mode_flags.contains(ModeFlag::INTERLACE) {
        lines /= 2.0;
    }
    (mode.dot_clock as f64 / (mode.htotal as f64 * lines).max(1.0)) as f32
}

/// Collects what the outputs say about themselves, and whether they stand on their side.
#[derive(Default)]
struct Outputs(Vec<(Monitor, bool)>);

/// Name and place of every output.
#[derive(Default)]
struct Places(Vec<(String, Rect)>);

impl Dispatch<WlRegistry, GlobalListContents> for Places {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZxdgOutputManagerV1, ()> for Places {
    fn event(
        _: &mut Self,
        _: &ZxdgOutputManagerV1,
        _: zxdg_output_manager_v1::Event,
        _: &(),
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, usize> for Places {
    fn event(
        places: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            places.0[*index].0 = name;
        }
    }
}

impl Dispatch<ZxdgOutputV1, usize> for Places {
    fn event(
        places: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        index: &usize,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        let place = &mut places.0[*index].1;
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                let (width, height) = (place.right - place.left, place.bottom - place.top);
                *place = Rect {
                    left: x,
                    top: y,
                    right: x + width,
                    bottom: y + height,
                };
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                (place.right, place.bottom) = (place.left + width, place.top + height);
            }
            _ => {}
        }
    }
}

fn wayland_place(monitor: &str) -> Option<Rect> {
    let connection = Wayland::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Places>(&connection).ok()?;
    let handle = queue.handle();
    let manager: ZxdgOutputManagerV1 = globals.bind(&handle, 2..=3, ()).ok()?;
    let mut places = Places::default();
    let list = globals.contents().clone_list();
    for global in list
        .iter()
        .filter(|global| global.interface == "wl_output" && global.version >= 4)
    {
        let index = places.0.len();
        places.0.push(Default::default());
        let output: wl_output::WlOutput = globals.registry().bind(global.name, 4, &handle, index);
        manager.get_xdg_output(&output, &handle, index);
    }
    queue.roundtrip(&mut places).ok()?;
    let found = places.0.into_iter().find(|(name, _)| name == monitor);
    found
        .map(|(_, place)| place)
        .filter(|place| place.width() > 0)
}

impl Dispatch<WlRegistry, GlobalListContents> for Outputs {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, usize> for Outputs {
    fn event(
        outputs: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        let (monitor, is_turned) = &mut outputs.0[*index];
        match event {
            wl_output::Event::Name { name } => monitor.id = name,
            wl_output::Event::Description { description } => monitor.name = description,
            wl_output::Event::Geometry {
                transform: WEnum::Value(turned),
                ..
            } => {
                // Every second one is a quarter turn, with or without a mirror.
                *is_turned = turned as u32 % 2 == 1;
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                refresh,
            } if flags.contains(wl_output::Mode::Current) => {
                (monitor.width, monitor.height) = (width as u32, height as u32);
                monitor.refresh = refresh as f32 / 1000.0;
            }
            _ => {}
        }
    }
}

fn wayland_monitors() -> Option<Vec<Monitor>> {
    let connection = Wayland::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Outputs>(&connection).ok()?;
    let handle = queue.handle();
    let mut outputs = Outputs::default();
    let list = globals.contents().clone_list();
    // Names came with version 4, in 2022.
    for global in list
        .iter()
        .filter(|global| global.interface == "wl_output" && global.version >= 4)
    {
        let index = outputs.0.len();
        outputs.0.push(Default::default());
        globals
            .registry()
            .bind::<wl_output::WlOutput, _, _>(global.name, 4, &handle, index);
    }
    queue.roundtrip(&mut outputs).ok()?;
    let upright = |(mut monitor, is_turned): (Monitor, bool)| {
        if is_turned {
            (monitor.width, monitor.height) = (monitor.height, monitor.width);
        }
        monitor
    };
    let mut monitors: Vec<_> = outputs.0.into_iter().map(upright).collect();
    monitors.retain(|monitor| !monitor.id.is_empty() && monitor.width > 0);
    // Wayland has no main monitor. gpu-screen-recorder takes the first one as well.
    if let Some(first) = monitors.first_mut() {
        first.primary = true;
    }
    Some(monitors)
}
