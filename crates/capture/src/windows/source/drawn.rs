//! Pictures that are made up, to test a whole program without showing or recording anything of the user's screen.
//! `SNAPCLUTCH_SOURCE=drawn` asks for them.

use super::{Frame, Hold, Missing, Source};
use crate::{
    size::Rect,
    windows::{
        d3d::{Device, Usage},
        system::{now, Event},
    },
};
use snapclutch_replay::Time;
use std::{sync::Arc, time::Duration};
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct3D11::{
                ID3D11DeviceContext1, ID3D11RenderTargetView, ID3D11Texture2D,
                D3D11_BIND_SHADER_RESOURCE,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};

/// Enough small blocks that jump about to give an encoder something to do.
const BLOCKS: u32 = 160;

pub struct Drawn {
    context: ID3D11DeviceContext1,
    texture: ID3D11Texture2D,
    view: ID3D11RenderTargetView,
    size: (u32, u32),
    every: Time,
    next: Time,
    count: u32,
}

impl Drawn {
    pub fn new(device: &Device, size: (u32, u32), every: Time) -> Result<Self> {
        let usage = Usage::Target(D3D11_BIND_SHADER_RESOURCE);
        let texture = device.texture(size, DXGI_FORMAT_B8G8R8A8_UNORM, usage)?;
        let mut view = None;
        unsafe {
            device
                .device
                .CreateRenderTargetView(&texture, None, Some(&mut view))
        }?;
        Ok(Self {
            context: device.context.cast()?,
            texture,
            view: view.ok_or(windows::core::Error::empty())?,
            size,
            every,
            next: now(),
            count: 0,
        })
    }

    fn block(&self, left: u32, top: u32, side: u32, color: [f32; 3]) {
        let area = RECT {
            left: left as i32,
            top: top as i32,
            right: (left + side) as i32,
            bottom: (top + side) as i32,
        };
        let [red, green, blue] = color;
        unsafe {
            self.context
                .ClearView(&self.view, &[red, green, blue, 1.0], Some(&[area]))
        };
    }

    fn draw(&self) {
        let (width, height) = self.size;
        let ground = [0.05, 0.07, 0.12, 1.0];
        unsafe { self.context.ClearRenderTargetView(&self.view, &ground) };
        for block in 0..BLOCKS {
            // The same places every time, and other ones in every sixth picture.
            let mixed = (block * 7919 + self.count / 6 * 104_729).wrapping_mul(2_654_435_761);
            let part = |shift: u32| ((mixed >> shift) & 0xFF) as f32 / 255.0;
            self.block(
                mixed % width,
                (mixed >> 12) % height,
                24,
                [part(4), part(12), part(20)],
            );
        }
        // Walks from left to right within two seconds.
        let place = (self.count % 120) * width.saturating_sub(120) / 120;
        self.block(place, height / 2, 120, [0.91, 0.64, 0.0]);
    }
}

impl Source for Drawn {
    fn arrival(&self) -> Option<Arc<Event>> {
        None
    }

    fn take(&mut self, milliseconds: u32) -> std::result::Result<Frame, Missing> {
        let time = now();
        if time < self.next {
            let left = Duration::from_nanos((self.next - time) as u64);
            let most = Duration::from_millis(milliseconds.into());
            std::thread::sleep(left.min(most));
            if left > most {
                return Err(Missing::Nothing);
            }
        }
        let time = now();
        // Without catching up on what nobody took.
        self.next = (self.next + self.every).max(time);
        self.count = self.count.wrapping_add(1);
        self.draw();
        Ok(Frame {
            texture: self.texture.clone(),
            crop: Rect::of(self.size.0, self.size.1),
            time,
            pointer: None,
            _hold: Hold::Source,
        })
    }
}
