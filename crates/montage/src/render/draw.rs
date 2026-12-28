//! Draws one moment of a project.

use super::gpu::{Gpu, Program, DATA_BYTES, DATA_STEP, WORK};
use crate::*;
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

/// The numbers of one drawing, in the order of `shaders/prelude/common.glsl`.
type Data = [f32; DATA_BYTES as usize / 4];

/// A picture on the graphics card that is ready to be placed.
#[derive(Clone)]
pub struct Picture {
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    /// Pixels for each pixel of the canvas, for text. Others are brought to the canvas by `fit`.
    density: Option<f32>,
}

/// Where a source leaves its pictures.
pub struct Upload {
    planes: Vec<wgpu::Texture>,
    /// Memory that pictures travel in. It is used again once the card has read it, because fresh memory costs
    /// more than the copy itself.
    free: Arc<Mutex<Vec<wgpu::Buffer>>>,
    views: Vec<wgpu::TextureView>,
    picture: Picture,
    is_video: bool,
}

/// A texture of the size of the canvas that goes back into the pool once nobody needs it any more.
type Layer = Rc<wgpu::TextureView>;

pub struct Renderer {
    pub(crate) gpu: Arc<Gpu>,
    pub width: u32,
    pub height: u32,
    layers: Vec<Layer>,
    /// Smaller copies for blurs, with a view of each size and one of all.
    copies: Vec<Rc<Copies>>,
    numbers: wgpu::Buffer,
    /// What `numbers` will hold for the frame that is being drawn.
    pending: Vec<u8>,
    encoder: Option<wgpu::CommandEncoder>,
    /// Buffers of uploads that the frame being drawn reads from, and where they go back to.
    lent: Vec<(wgpu::Buffer, Arc<Mutex<Vec<wgpu::Buffer>>>)>,
    colors: HashMap<[u8; 3], Picture>,
}

struct Copies {
    all: wgpu::TextureView,
    levels: Vec<(wgpu::TextureView, u32, u32)>,
}

/// Drawings that fit into one frame. More than anybody stacks up, and they are dropped beyond it.
const MOST_DRAWINGS: u64 = 4096;

/// The widest blur of any stage or effect, as a share of the height of the canvas.
const WIDEST_BLUR: f64 = 0.09;

/// How many smaller copies a canvas has: as many as the widest blur needs. The same as in `renderer.ts`, and what
/// `blurred_of` in the shaders counts with.
pub(crate) fn blur_levels(height: u32) -> u32 {
    let level = (f64::from(height) * WIDEST_BLUR / 0.764).log2().ceil();
    (level as u32).clamp(1, 10)
}

impl Renderer {
    pub fn new(gpu: Arc<Gpu>, width: u32, height: u32) -> Self {
        let numbers = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: MOST_DRAWINGS * DATA_STEP,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            gpu,
            width,
            height,
            layers: Vec::new(),
            copies: Vec::new(),
            numbers,
            pending: Vec::new(),
            encoder: None,
            lent: Vec::new(),
            colors: HashMap::new(),
        }
    }

    /// Room for the pictures of a video, or of a still picture with alpha.
    pub fn upload(&self, width: u32, height: u32, is_video: bool, density: Option<f32>) -> Upload {
        use wgpu::TextureFormat::{R8Unorm, Rg8Unorm, Rgba8Unorm};
        let input = wgpu::TextureUsages::COPY_DST;
        let planes = if is_video {
            vec![
                self.texture(width, height, 1, R8Unorm, input),
                self.texture(width.div_ceil(2), height.div_ceil(2), 1, Rg8Unorm, input),
            ]
        } else {
            vec![self.texture(width, height, 1, Rgba8Unorm, input)]
        };
        let target = self.texture(
            width,
            height,
            1,
            WORK,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        Upload {
            views: planes
                .iter()
                .map(|plane| plane.create_view(&Default::default()))
                .collect(),
            planes,
            free: Arc::default(),
            picture: Picture {
                view: target.create_view(&Default::default()),
                width,
                height,
                density,
            },
            is_video,
        }
    }

    fn texture(
        &self,
        width: u32,
        height: u32,
        levels: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Brings a new picture to the card.
    pub fn set(&mut self, upload: &Upload, bytes: &[u8]) -> Picture {
        let step = |plane: &wgpu::Texture| {
            row_bytes(plane).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        };
        let size: u32 = upload.planes.iter().map(|it| step(it) * it.height()).sum();
        let known = upload
            .free
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let buffer = known.unwrap_or_else(|| {
            self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size as u64,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            })
        });
        let mut view = match buffer.get_mapped_range_mut(..) {
            Ok(view) => view,
            // The driver was restarted. Whoever waits for the frame learns of it.
            Err(error) => {
                self.gpu.fail(error.to_string());
                return upload.picture.clone();
            }
        };
        let (mut from, mut to) = (0, 0);
        for plane in &upload.planes {
            let row = row_bytes(plane) as usize;
            for _ in 0..plane.height() {
                view.slice(to..to + row)
                    .copy_from_slice(&bytes[from..from + row]);
                from += row;
                to += step(plane) as usize;
            }
        }
        drop(view);
        buffer.unmap();
        let mut offset = 0;
        for plane in &upload.planes {
            let layout = wgpu::TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(step(plane)),
                rows_per_image: None,
            };
            self.encoder().copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout,
                },
                plane.as_image_copy(),
                plane.size(),
            );
            offset += (step(plane) * plane.height()) as u64;
        }
        self.lent.push((buffer, upload.free.clone()));
        let Picture {
            view,
            width,
            height,
            ..
        } = &upload.picture;
        let mut data = self.data((*width, *height));
        (data[12], data[13]) = (*width as f32, *height as f32);
        let program = if upload.is_video {
            Program::FromNv12
        } else {
            Program::FromRgba
        };
        let views: Vec<_> = upload.views.iter().collect();
        self.draw(program, WORK, view, &views, &data);
        upload.picture.clone()
    }

    fn data(&self, size: (u32, u32)) -> Data {
        let mut data = [0.0; DATA_BYTES as usize / 4];
        (data[0], data[1]) = (size.0 as f32, size.1 as f32);
        data[3] = blur_levels(size.1) as f32;
        data[8..12].copy_from_slice(&[0.5, 0.5, 1.0, 1.0]);
        data
    }

    fn draw(
        &mut self,
        program: Program,
        format: wgpu::TextureFormat,
        target: &wgpu::TextureView,
        pictures: &[&wgpu::TextureView],
        data: &Data,
    ) {
        let offset = self.pending.len() as u64;
        if offset >= MOST_DRAWINGS * DATA_STEP {
            return;
        }
        self.pending.extend_from_slice(bytemuck::cast_slice(data));
        self.pending.resize((offset + DATA_STEP) as usize, 0);
        let gpu = &self.gpu;
        let pipeline = gpu.pipeline(program, format);
        let picture = |at: usize| {
            wgpu::BindingResource::TextureView(pictures.get(at).copied().unwrap_or(&gpu.nothing))
        };
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &gpu.bind_layout,
            entries: &[
                entry(
                    0,
                    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.numbers,
                        offset: 0,
                        size: wgpu::BufferSize::new(DATA_BYTES),
                    }),
                ),
                entry(1, wgpu::BindingResource::Sampler(&gpu.sampler)),
                entry(2, picture(0)),
                entry(3, picture(1)),
                entry(4, picture(2)),
                entry(5, picture(3)),
            ],
        });
        let encoder = self
            .encoder
            .get_or_insert_with(|| gpu.device.create_command_encoder(&Default::default()));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[offset as u32]);
        pass.draw(0..3, 0..1);
    }

    /// Hands over everything that was drawn since the last time. `None` if the card is lost.
    pub(crate) fn submit(&mut self) -> Option<wgpu::SubmissionIndex> {
        self.gpu.queue.write_buffer(&self.numbers, 0, &self.pending);
        self.pending.clear();
        let commands = self.encoder.take().map(wgpu::CommandEncoder::finish);
        let submission = self.gpu.queue.submit(commands);
        if submission.is_none() {
            self.gpu
                .fail("it does not take any more drawings".to_owned());
        }
        for (buffer, free) in self.lent.drain(..) {
            let again = buffer.clone();
            buffer.map_async(wgpu::MapMode::Write, .., move |result| {
                if result.is_ok() {
                    free.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(again);
                }
            });
        }
        submission
    }

    pub(crate) fn encoder(&mut self) -> &mut wgpu::CommandEncoder {
        let device = &self.gpu.device;
        self.encoder
            .get_or_insert_with(|| device.create_command_encoder(&Default::default()))
    }

    /// An empty layer. The card works in order, so one that nobody holds any more can be used again at once.
    fn layer(&mut self) -> Layer {
        if let Some(free) = self
            .layers
            .iter()
            .find(|layer| Rc::strong_count(layer) == 1)
        {
            return free.clone();
        }
        let texture = self.texture(
            self.width,
            self.height,
            1,
            WORK,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let layer = Rc::new(texture.create_view(&Default::default()));
        self.layers.push(layer.clone());
        layer
    }

    fn free_copies(&mut self) -> Rc<Copies> {
        if let Some(free) = self
            .copies
            .iter()
            .find(|copies| Rc::strong_count(copies) == 1)
        {
            return free.clone();
        }
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let count = blur_levels(self.height);
        let texture = self.texture(
            width,
            height,
            count,
            WORK,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let level = |level: u32| {
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            (view, (width >> level).max(1), (height >> level).max(1))
        };
        let copies = Rc::new(Copies {
            all: texture.create_view(&Default::default()),
            levels: (0..count).map(level).collect(),
        });
        self.copies.push(copies.clone());
        copies
    }

    /// Makes the smaller copies of a layer that `blurred` reads from.
    fn reduce(&mut self, layer: &wgpu::TextureView) -> Rc<Copies> {
        let copies = self.free_copies();
        let mut from = (layer, self.width, self.height);
        for (view, width, height) in &copies.levels {
            let mut data = self.data((*width, *height));
            (data[12], data[13]) = (from.1 as f32, from.2 as f32);
            self.draw(Program::Reduce, WORK, view, &[from.0], &data);
            from = (view, *width, *height);
        }
        copies
    }

    fn color(&mut self, color: [f32; 3]) -> Picture {
        let bytes = color.map(|part| (part * 255.0).round() as u8);
        if let Some(known) = self.colors.get(&bytes) {
            return known.clone();
        }
        let upload = self.upload(1, 1, false, None);
        let picture = self.set(&upload, &[bytes[0], bytes[1], bytes[2], 255]);
        self.colors.insert(bytes, picture.clone());
        picture
    }

    /// Draws the project as it is at `at`. `pictures` gives the picture of a clip with a source or a text, and
    /// `None` leaves the clip out. The answer is a layer of the size of the canvas.
    pub(crate) fn scene(
        &mut self,
        project: &Project,
        at: f64,
        pictures: &mut dyn FnMut(&mut Self, &Seen) -> Option<Picture>,
    ) -> Layer {
        let shown = project.shown(at);
        let mut canvas = self.background(project, &shown, pictures);
        for shown in &shown {
            let clip = shown.layer.clip;
            let mut layer = self.clip(project, &shown.layer, &canvas, pictures);
            if let Some(change) = &shown.transition {
                let nothing = self.gpu.nothing.clone();
                let (old, new) = match &change.side {
                    Side::Enters(before) => {
                        let before = before.as_ref();
                        let old =
                            before.and_then(|seen| self.clip(project, seen, &canvas, pictures));
                        (old, layer.take())
                    }
                    Side::Leaves => (layer.take(), None),
                };
                if old.is_none() && new.is_none() {
                    continue;
                }
                let old = old.as_deref().unwrap_or(&nothing);
                let new = new.as_deref().unwrap_or(&nothing);
                layer = Some(self.change(change, old, new));
            }
            if let Some(layer) = layer {
                canvas = self.blend(&canvas, &layer, 1.0, clip.blend);
            }
        }
        canvas
    }

    fn background(
        &mut self,
        project: &Project,
        shown: &[Shown],
        pictures: &mut dyn FnMut(&mut Self, &Seen) -> Option<Picture>,
    ) -> Layer {
        let canvas = self.layer();
        let size = (self.width, self.height);
        let color = parse_color(&project.canvas.background).unwrap_or_default();
        let picture = self.color(color);
        let mut data = self.data(size);
        (data[12], data[13]) = (1.0, 1.0);
        self.draw(Program::Place, WORK, &canvas, &[&picture.view], &data);
        if project.canvas.background != "blur" {
            return canvas;
        }
        // The lowest clip with a source, filling the canvas.
        let lowest = shown
            .iter()
            .find(|it| matches!(it.layer.clip.content, Content::Media { .. }));
        let Some(lowest) = lowest else {
            return canvas;
        };
        let blur = project.canvas.blur;
        let new = self.backdrop(&lowest.layer, blur, pictures);
        let Some(Change {
            side: Side::Enters(Some(before)),
            progress,
            ..
        }) = &lowest.transition
        else {
            return new.unwrap_or(canvas);
        };
        let old = self.backdrop(before, blur, pictures).unwrap_or(canvas);
        match new {
            Some(new) => self.blend(&old, &new, progress.clamp(0.0, 1.0), Blend::Normal),
            None => old,
        }
    }

    fn backdrop(
        &mut self,
        seen: &Seen,
        blur: f32,
        pictures: &mut dyn FnMut(&mut Self, &Seen) -> Option<Picture>,
    ) -> Option<Layer> {
        if !matches!(seen.clip.content, Content::Media { .. }) {
            return None;
        }
        let picture = pictures(self, seen)?;
        let filling = PictureClip {
            crop: seen.clip.crop,
            flip_x: seen.clip.flip_x,
            flip_y: seen.clip.flip_y,
            fit: Fit::Cover,
            ..Default::default()
        };
        let (placed, _) = self.placed(
            &Seen {
                clip: &filling,
                at: 0.0,
            },
            &picture,
        );
        let copies = self.reduce(&placed);
        let target = self.layer();
        let mut data = self.data((self.width, self.height));
        data[16] = blur;
        self.draw(
            Program::Backdrop,
            WORK,
            &target,
            &[&placed, &placed, &copies.all],
            &data,
        );
        Some(target)
    }

    /// Lays a picture onto an empty layer, as the clip says.
    fn placed(&mut self, seen: &Seen, picture: &Picture) -> (Layer, Place) {
        let clip = seen.clip;
        let (width, height) = (self.width, self.height);
        let natural = match picture.density {
            // Text was drawn for a canvas of another size if the export is larger or smaller.
            Some(share) => Natural::Share(
                picture.width as f64 * share as f64 / width as f64,
                picture.height as f64 * share as f64 / height as f64,
            ),
            None => Natural::Pixels(picture.width as f64, picture.height as f64),
        };
        let place = clip.place(seen.at, natural, (width, height));
        let target = self.layer();
        let mut data = self.data((width, height));
        put_place(&mut data, &place);
        (data[12], data[13]) = (picture.width as f32, picture.height as f32);
        data[16..20].copy_from_slice(&clip.crop);
        data[20] = clip.flip_x as u8 as f32;
        data[21] = clip.flip_y as u8 as f32;
        data[22] = clip.corners;
        self.draw(Program::Place, WORK, &target, &[&picture.view], &data);
        (target, place)
    }

    /// A clip on a layer of its own, with its effects and its opacity.
    fn clip(
        &mut self,
        project: &Project,
        seen: &Seen,
        canvas: &Layer,
        pictures: &mut dyn FnMut(&mut Self, &Seen) -> Option<Picture>,
    ) -> Option<Layer> {
        let clip = seen.clip;
        let opacity = clip.opacity.at(seen.at);
        if opacity <= 0.0 {
            return None;
        }
        let whole = |view: &Layer, this: &Self| Picture {
            view: (**view).clone(),
            width: this.width,
            height: this.height,
            density: None,
        };
        let (mut layer, place) = match &clip.content {
            Content::Media { .. } => {
                let picture = pictures(self, seen)?;
                self.placed(seen, &picture)
            }
            Content::Text(_) => {
                let mut picture = pictures(self, seen)?;
                let scale = self.height as f32 / project.canvas.height as f32;
                picture.density = Some(scale / picture.density.unwrap_or(1.0));
                self.placed(seen, &picture)
            }
            Content::Solid { color } => {
                let mut picture = self.color(parse_color(color).unwrap_or_default());
                // One pixel that stands for a picture of the size of the canvas.
                (picture.width, picture.height) = (self.width, self.height);
                self.placed(seen, &picture)
            }
            Content::Adjust => {
                let picture = whole(canvas, self);
                let natural = Natural::Pixels(self.width as f64, self.height as f64);
                let place = clip.place(seen.at, natural, (self.width, self.height));
                let is_untouched = place == Place::WHOLE
                    && clip.crop == [0.0; 4]
                    && !(clip.flip_x || clip.flip_y)
                    && clip.corners == 0.0;
                if is_untouched {
                    (canvas.clone(), place)
                } else {
                    self.placed(seen, &picture)
                }
            }
        };
        for effect in &clip.effects {
            if let Some((spec, values)) = effect.values(seen.at) {
                layer = self.effect(spec, &values, &layer, &place, seen);
            }
        }
        if opacity < 1.0 {
            let nothing = self.gpu.nothing.clone();
            layer = self.blend_views(&nothing, &layer, opacity, Blend::Normal);
        }
        Some(layer)
    }

    fn effect(
        &mut self,
        spec: &'static ShaderSpec,
        values: &[f32; MOST_PARAMS],
        input: &Layer,
        place: &Place,
        seen: &Seen,
    ) -> Layer {
        let mut layer = input.clone();
        for pass in 0..spec.passes {
            let mut data = self.data((self.width, self.height));
            data[2] = pass as f32;
            data[4] = seen.at as f32;
            data[5] = seen.clip.length as f32;
            put_place(&mut data, place);
            data[16..32].copy_from_slice(values);
            // Only the last one blurs, see `PREVIEW.md`.
            let copies = (spec.blur && pass + 1 == spec.passes).then(|| self.reduce(&layer));
            let target = self.layer();
            let copies = copies
                .as_ref()
                .map_or(&self.gpu.nothing, |copies| &copies.all)
                .clone();
            self.draw(
                Program::Effect(spec.kind),
                WORK,
                &target,
                &[&layer, input, &copies],
                &data,
            );
            layer = target;
        }
        layer
    }

    fn change(
        &mut self,
        change: &Change,
        old: &wgpu::TextureView,
        new: &wgpu::TextureView,
    ) -> Layer {
        let (spec, values) = change.by.values();
        let mut data = self.data((self.width, self.height));
        data[4] = change.since as f32;
        data[5] = change.by.length as f32;
        data[6] = change.progress;
        data[16..32].copy_from_slice(&values);
        let copies = spec.blur.then(|| (self.reduce(old), self.reduce(new)));
        let nothing = self.gpu.nothing.clone();
        let (first, second) = copies
            .as_ref()
            .map_or((&nothing, &nothing), |(old, new)| (&old.all, &new.all));
        let target = self.layer();
        self.draw(
            Program::Transition(spec.kind),
            WORK,
            &target,
            &[old, new, first, second],
            &data,
        );
        target
    }

    fn blend(&mut self, canvas: &Layer, layer: &Layer, opacity: f32, blend: Blend) -> Layer {
        self.blend_views(canvas, layer, opacity, blend)
    }

    fn blend_views(
        &mut self,
        canvas: &wgpu::TextureView,
        layer: &wgpu::TextureView,
        opacity: f32,
        blend: Blend,
    ) -> Layer {
        let target = self.layer();
        let mut data = self.data((self.width, self.height));
        data[16] = opacity;
        data[17] = blend as u8 as f32;
        self.draw(Program::Blend, WORK, &target, &[canvas, layer], &data);
        target
    }

    /// Draws the canvas in one of the output formats. `part` is the number that `output.glsl` explains.
    pub(crate) fn output(
        &mut self,
        canvas: &wgpu::TextureView,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        part: u32,
    ) {
        let mut data = self.data((self.width, self.height));
        data[12] = part as f32;
        self.draw(Program::Output, format, target, &[canvas], &data);
    }
}

fn row_bytes(plane: &wgpu::Texture) -> u32 {
    let pixel = plane.format().block_copy_size(None);
    plane.width() * pixel.expect("plain formats have a size")
}

fn put_place(data: &mut Data, place: &Place) {
    data[7] = place.turn;
    data[8..12].copy_from_slice(&[place.x, place.y, place.width, place.height]);
}

impl Gpu {
    /// Makes everything ready that this project needs, so that the first frames do not wait for it. Call it on a
    /// thread of its own when somebody is about to export. What is ready already costs nothing.
    pub fn prepare(&self, project: &Project) {
        let mut programs = vec![
            Program::Place,
            Program::Blend,
            Program::FromNv12,
            Program::FromRgba,
        ];
        let mut blurs = project.canvas.background == "blur";
        if blurs {
            programs.push(Program::Backdrop);
        }
        for clip in project
            .pictures
            .iter()
            .filter(|it| !it.hidden)
            .flat_map(|it| &it.clips)
        {
            for effect in &clip.effects {
                if let Some((spec, _)) = effect.values(0.0) {
                    programs.push(Program::Effect(spec.kind));
                    blurs |= spec.blur;
                }
            }
            for transition in clip.enter.iter().chain(&clip.leave) {
                let spec = transition.values().0;
                programs.push(Program::Transition(spec.kind));
                blurs |= spec.blur;
            }
        }
        if blurs {
            programs.push(Program::Reduce);
        }
        let mut wanted: Vec<_> = programs
            .into_iter()
            .map(|program| (program, WORK))
            .collect();
        for format in super::readback::PLANES {
            wanted.push((Program::Output, format));
        }
        let mut seen = std::collections::HashSet::new();
        wanted.retain(|key| seen.insert(*key));
        self.prepare_programs(&wanted);
    }
}
