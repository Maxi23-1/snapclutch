//! The graphics card and the programs that run on it.

use crate::catalog::{self, main, ShaderSpec};
use std::{
    collections::HashMap,
    future::Future,
    pin::pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
};

/// Everything is mixed in this format. Eight bits would show steps after a few effects.
pub(crate) const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Bytes for the numbers of one drawing, and the distance between two of them that every card accepts.
pub(crate) const DATA_BYTES: u64 = 128;
pub(crate) const DATA_STEP: u64 = 256;

#[derive(Clone, Debug, PartialEq)]
pub enum GpuError {
    /// There is no graphics card that can do it.
    Missing(String),
    /// The driver failed or was restarted.
    Failed(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Missing(detail) => write!(f, "no graphics card can draw this: {detail}"),
            Self::Failed(detail) => write!(f, "the graphics card failed: {detail}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// What is drawn. Each has a pipeline that is made when it is needed for the first time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Program {
    Place,
    Blend,
    Reduce,
    Backdrop,
    FromNv12,
    FromRgba,
    Output,
    Effect(&'static str),
    Transition(&'static str),
}

type Key = (Program, wgpu::TextureFormat);

/// Can be kept and shared as long as the editor is open, because making pipelines takes a moment.
pub struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) bind_layout: wgpu::BindGroupLayout,
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) nothing: wgpu::TextureView,
    layout: wgpu::PipelineLayout,
    vertex: wgpu::ShaderModule,
    pipelines: Mutex<HashMap<Key, wgpu::RenderPipeline>>,
    failure: Arc<Mutex<Option<String>>>,
    pub name: String,
}

/// On computers `wgpu` answers at once, so this never really waits.
fn now<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

impl Gpu {
    /// The fastest graphics card.
    pub fn open() -> Result<Self, GpuError> {
        Self::with(false)
    }

    /// Draws on the processor. For tests, and for computers whose driver does not work.
    pub fn software() -> Result<Self, GpuError> {
        Self::with(true)
    }

    fn with(software: bool) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = now(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: software,
            ..Default::default()
        }))
        .map_err(|error| GpuError::Missing(error.to_string()))?;
        let name = adapter.get_info().name;
        let largest = adapter
            .limits()
            .max_texture_dimension_2d
            .min(crate::tidy::LARGEST);
        let (device, queue) = now(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits {
                max_texture_dimension_2d: largest,
                ..wgpu::Limits::downlevel_defaults()
            },
            // Frames come and go, but always at the same sizes.
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|error| GpuError::Missing(error.to_string()))?;
        let failure = Arc::new(Mutex::new(None));
        let first = failure.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            let mut first = first.lock().unwrap_or_else(PoisonError::into_inner);
            first.get_or_insert(error.to_string());
        }));
        let lost = failure.clone();
        device.set_device_lost_callback(move |reason, detail| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                let mut lost = lost.lock().unwrap_or_else(PoisonError::into_inner);
                lost.get_or_insert(detail);
            }
        });
        Ok(Self::assemble(device, queue, failure, name))
    }

    fn assemble(
        device: wgpu::Device,
        queue: wgpu::Queue,
        failure: Arc<Mutex<Option<String>>>,
        name: String,
    ) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(DATA_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(2),
                texture(3),
                texture(4),
                texture(5),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Glsl {
                shader: catalog::native_vertex().into(),
                stage: wgpu::naga::ShaderStage::Vertex,
                defines: &[],
            },
        });
        let nothing = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORK,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self {
            nothing: nothing.create_view(&Default::default()),
            device,
            queue,
            bind_layout,
            sampler,
            layout,
            vertex,
            pipelines: Mutex::default(),
            failure,
            name,
        }
    }

    /// The first thing that went wrong since it was opened. After that nothing it draws can be trusted.
    pub fn check(&self) -> Result<(), GpuError> {
        let failure = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
        failure
            .clone()
            .map_or(Ok(()), |detail| Err(GpuError::Failed(detail)))
    }

    /// Remembers that something went wrong which `wgpu` does not report by itself.
    pub(crate) fn fail(&self, detail: String) {
        let mut failure = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
        failure.get_or_insert(detail);
    }

    pub(crate) fn pipeline(
        &self,
        program: Program,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        let key = (program, format);
        let known = || {
            self.pipelines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        if let Some(pipeline) = known().get(&key) {
            return pipeline.clone();
        }
        // Without the lock, so that several can be made at the same time.
        let pipeline = self.make_pipeline(program, format);
        known().entry(key).or_insert(pipeline).clone()
    }

    fn make_pipeline(&self, program: Program, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let stages = catalog::stages();
        let own = |body: &str| body.to_owned() + &main("stage");
        let of =
            |spec: Option<&ShaderSpec>| spec.expect("kinds come from the catalog").shader.clone();
        let text = match program {
            Program::Place => stages.place,
            Program::Blend => stages.blend,
            Program::Reduce => stages.reduce,
            Program::Backdrop => stages.backdrop,
            Program::FromNv12 => own(include_str!("../../shaders/native/from_nv12.glsl")),
            Program::FromRgba => own(include_str!("../../shaders/native/from_rgba.glsl")),
            Program::Output => own(include_str!("../../shaders/native/output.glsl")),
            Program::Effect(kind) => of(catalog::picture_effect(kind)),
            Program::Transition(kind) => of(catalog::transition(kind)),
        };
        let fragment = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Glsl {
                    shader: (catalog::native_prelude() + &text).into(),
                    stage: wgpu::naga::ShaderStage::Fragment,
                    defines: &[],
                },
            });
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module: &self.vertex,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &fragment,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    /// Makes pipelines at the same time that would otherwise be made one after the other.
    pub(crate) fn prepare_programs(&self, programs: &[(Program, wgpu::TextureFormat)]) {
        std::thread::scope(|scope| {
            for &(program, format) in programs {
                scope.spawn(move || self.pipeline(program, format));
            }
        });
    }
}
