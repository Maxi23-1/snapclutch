//! Brings finished frames back from the graphics card, several at a time.

use super::{
    draw::{Picture, Renderer},
    gpu::GpuError,
};
use crate::{Project, Seen};
use std::{
    sync::mpsc::{channel, Receiver, Sender},
    time::Duration,
};

/// For news about a frame that is ready. It takes a moment only if another thread has it.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// How a frame arrives in memory. The same two as in `snapclutch_media::Pixels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Straight alpha.
    Rgba,
    /// BT.709, limited range. The size has to be even.
    Nv12,
}

pub(crate) const PLANES: [wgpu::TextureFormat; 3] = [
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::R8Unorm,
    wgpu::TextureFormat::Rg8Unorm,
];

struct Plane {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    format: wgpu::TextureFormat,
    /// See `output.glsl`.
    part: u32,
    /// Bytes of a line, and of a line with the gap that the card needs behind it.
    line: usize,
    step: usize,
    lines: usize,
    offset: usize,
}

/// Memory that a finished frame comes back in.
pub struct Slot {
    buffer: wgpu::Buffer,
    /// What the frame is, for whoever takes it.
    pub number: u64,
}

/// Frames on their way back. The card is never asked for one frame and waited for: while it draws the next
/// ones, those before travel.
pub struct Readback {
    planes: Vec<Plane>,
    free: Vec<Slot>,
    slots: usize,
    under_way: std::collections::VecDeque<(Option<wgpu::SubmissionIndex>, Slot)>,
    sender: Sender<Result<(), String>>,
    mapped: Receiver<Result<(), String>>,
}

impl Readback {
    pub fn new(renderer: &Renderer, format: Format, slots: usize) -> Self {
        let device = &renderer.gpu.device;
        let (width, height) = (renderer.width, renderer.height);
        let mut offset = 0;
        let mut plane = |part: u32, width: u32, height: u32| {
            let format = PLANES[part as usize];
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let line = width as usize
                * format
                    .block_copy_size(None)
                    .expect("plain formats have a size") as usize;
            let step = line.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
            let plane = Plane {
                view: texture.create_view(&Default::default()),
                texture,
                format,
                part,
                line,
                step,
                lines: height as usize,
                offset,
            };
            offset += step * height as usize;
            plane
        };
        let planes = match format {
            Format::Rgba => vec![plane(0, width, height)],
            Format::Nv12 => vec![plane(1, width, height), plane(2, width / 2, height / 2)],
        };
        let slot = || Slot {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: offset as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            number: 0,
        };
        let (sender, mapped) = channel();
        Self {
            free: (0..slots.max(1)).map(|_| slot()).collect(),
            planes,
            slots: slots.max(1),
            under_way: Default::default(),
            sender,
            mapped,
        }
    }

    /// Whether `draw` can be called without giving slots back first.
    pub fn has_room(&self) -> bool {
        !self.free.is_empty()
    }

    /// Whether all slots are here, so nothing is under way or being copied.
    pub fn is_whole(&self) -> bool {
        self.free.len() == self.slots
    }

    /// Draws a moment of the project and sends it on its way. There has to be room.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        project: &Project,
        at: f64,
        number: u64,
        pictures: &mut dyn FnMut(&mut Renderer, &Seen) -> Option<Picture>,
    ) {
        let mut slot = self
            .free
            .pop()
            .expect("the caller checked that there is room");
        slot.number = number;
        let canvas = renderer.scene(project, at, pictures);
        for plane in &self.planes {
            renderer.output(&canvas, &plane.view, plane.format, plane.part);
        }
        for plane in &self.planes {
            renderer.encoder().copy_texture_to_buffer(
                plane.texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &slot.buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: plane.offset as u64,
                        bytes_per_row: Some(plane.step as u32),
                        rows_per_image: None,
                    },
                },
                plane.texture.size(),
            );
        }
        let submission = renderer.submit();
        let sender = self.sender.clone();
        slot.buffer
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = sender.send(result.map_err(|error| error.to_string()));
            });
        self.under_way.push_back((submission, slot));
    }

    /// The oldest frame that is under way. With `wait` it stays until it has arrived.
    pub fn arrived(&mut self, renderer: &Renderer, wait: bool) -> Result<Option<Slot>, GpuError> {
        let failed = |detail: String| GpuError::Failed(detail);
        let Some((submission, _)) = self.under_way.front() else {
            return Ok(None);
        };
        // Nothing arrives from a card that is lost, and waiting for it can end the program.
        renderer.gpu.check()?;
        let how = if wait {
            wgpu::PollType::Wait {
                submission_index: submission.clone(),
                timeout: None,
            }
        } else {
            wgpu::PollType::Poll
        };
        renderer
            .gpu
            .device
            .poll(how)
            .map_err(|error| failed(error.to_string()))?;
        renderer.gpu.check()?;
        let news = if wait {
            // It is ready, but another export on the same card may be the one that was told, and about to pass it on.
            let news = self.mapped.recv_timeout(LONGEST_WAIT);
            news.map_err(|_| failed("a finished frame did not arrive".into()))?
        } else if let Ok(news) = self.mapped.try_recv() {
            news
        } else {
            return Ok(None);
        };
        news.map_err(failed)?;
        Ok(self.under_way.pop_front().map(|(_, slot)| slot))
    }

    /// Gives the memory of a frame back once it was copied.
    pub fn give_back(&mut self, slot: Slot) {
        self.free.push(slot);
    }

    /// Something that can copy frames out of their slots on another thread.
    pub fn copier(&self) -> Copier {
        Copier {
            planes: self
                .planes
                .iter()
                .map(|plane| (plane.offset, plane.line, plane.step, plane.lines))
                .collect(),
        }
    }
}

/// Copies frames out of their slots, and leaves out the gaps between the lines.
#[derive(Clone)]
pub struct Copier {
    planes: Vec<(usize, usize, usize, usize)>,
}

impl Copier {
    pub fn copy(&self, slot: &Slot, frame: &mut Vec<u8>) -> Result<(), GpuError> {
        frame.clear();
        let view = slot.buffer.get_mapped_range(..);
        let view = view.map_err(|error| GpuError::Failed(error.to_string()))?;
        for &(offset, line, step, lines) in &self.planes {
            for row in view[offset..offset + step * lines].chunks(step) {
                frame.extend_from_slice(&row[..line]);
            }
        }
        drop(view);
        slot.buffer.unmap();
        Ok(())
    }
}

impl Renderer {
    /// Draws one moment and waits for it. For tests and single pictures, exports use [`Readback`].
    pub fn picture(
        &mut self,
        project: &Project,
        at: f64,
        format: Format,
        pictures: &mut dyn FnMut(&mut Renderer, &Seen) -> Option<Picture>,
    ) -> Result<Vec<u8>, GpuError> {
        let mut readback = Readback::new(self, format, 1);
        readback.draw(self, project, at, 0, pictures);
        let slot = readback
            .arrived(self, true)?
            .expect("one frame is under way");
        let mut frame = Vec::new();
        readback.copier().copy(&slot, &mut frame)?;
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{render::Gpu, *};

    #[test]
    fn a_card_that_is_lost_is_an_error() {
        // Without a software adapter there is nothing to lose.
        let Ok(gpu) = Gpu::software() else {
            return;
        };
        let mut renderer = Renderer::new(gpu.into(), 64, 36);
        let project = Project {
            pictures: vec![PictureTrack {
                clips: vec![PictureClip {
                    length: 1.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let upload = renderer.upload(64, 36, true, None);
        let bytes = vec![128; 64 * 36 * 3 / 2];
        let draw = |renderer: &mut Renderer| {
            renderer.picture(&project, 0.0, Format::Nv12, &mut |renderer, _| {
                Some(renderer.set(&upload, &bytes))
            })
        };
        assert!(draw(&mut renderer).is_ok());
        renderer.gpu.device.destroy();
        assert!(matches!(draw(&mut renderer), Err(GpuError::Failed(_))));
    }
}
