//! The Linux backend drives [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/).
//!
//! # Why not a capture of our own
//!
//! The other way would be the ScreenCast portal and PipeWire, with DMA-BUF into VA-API, NVENC or Vulkan Video.
//! That is a backend per maker of graphics cards, the import of buffers with modifiers, and a capture of
//! monitors that does not ask each time, which needs the kernel's mode setting and a helper with special
//! rights. gpu-screen-recorder has had all of this for years on X11 and Wayland, its pictures never leave the
//! graphics card, and it is known as the lightest recorder there. We could not have tested ours on a single real
//! card, so it would have been a promise and not a feature. It has the license GPL-3.0-only, which fits ours,
//! and it stays a program of its own that the user installs.
//!
//! # How it is driven
//!
//! It has a replay of its own, but we do not use it. That would need its command socket (`-ipc`), which Debian
//! 14, Ubuntu 26.10 and NixOS 26.05 do not have yet (it came with 6.0, they have 5.13), or signals, which only
//! know a few fixed lengths. Neither can limit the memory, name the tracks or mute a microphone.
//!
//! Instead it writes a live Matroska stream to its standard output, which is documented and works in all
//! versions since 5.0. [`matroska`] takes the stream apart and the packets go into the same replay as on the
//! other systems. So the limits for memory, clips of any length, recordings and the names of the tracks are the
//! same everywhere. The pipe carries compressed packets only, about 2.5 MB per second.
//!
//! # What is different here
//!
//! - It cannot be told anything while it runs. When the window grows, or the game turns out to play its sound
//!   under another name, it is started again. The replay goes on, with a gap of less than a second.
//! - A recording begins with the next key frame, up to one key interval after it was asked for.
//! - A window on Wayland is chosen by the user in a dialog of the desktop, once per game.
//! - Volumes are not applied, and a microphone always has two channels.
//! - Times have the precision of the container, a millisecond.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod info;
mod matroska;
mod order;

#[cfg(target_os = "linux")]
mod hardware;
#[cfg(target_os = "linux")]
mod program;
#[cfg(target_os = "linux")]
mod recorder;
#[cfg(target_os = "linux")]
mod screens;
#[cfg(target_os = "linux")]
mod session;

#[cfg(target_os = "linux")]
pub use {
    hardware::{hardware, test_encoders},
    recorder::start,
};
