//! The backend for macOS 13 and later, on Apple silicon and Intel.
//!
//! ScreenCaptureKit scales each picture on the graphics card and hands over an IOSurface. The same surface goes
//! into VideoToolbox, so nothing is copied and nothing is drawn by us.
//!
//! Each track of sound is a stream of its own, because ScreenCaptureKit mixes everything that one stream
//! contains: one with only the game's program, one with everything else. Such a stream has pictures too, so it
//! gets the smallest size and a picture per minute, which nobody takes.
//!
//! The microphone is a stream of ScreenCaptureKit on macOS 15. That one keeps the rate of the device, so a
//! device with another rate than ours, and everything before macOS 15, goes through an audio queue of
//! AudioToolbox, which converts it.
//!
//! All times come from the host clock, which every part here shares.
//!
//! `plan` holds what can be decided without the system, and its tests run everywhere.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

mod plan;

#[cfg(target_os = "macos")]
mod aac;
#[cfg(target_os = "macos")]
mod content;
#[cfg(target_os = "macos")]
mod encode;
#[cfg(target_os = "macos")]
mod generated;
#[cfg(target_os = "macos")]
mod hardware;
#[cfg(target_os = "macos")]
mod microphone;
#[cfg(target_os = "macos")]
mod pictures;
#[cfg(target_os = "macos")]
mod recorder;
#[cfg(target_os = "macos")]
mod screen;
#[cfg(target_os = "macos")]
mod screenshot;
#[cfg(target_os = "macos")]
mod sound;
#[cfg(target_os = "macos")]
mod stream;
#[cfg(target_os = "macos")]
mod system;

#[cfg(target_os = "macos")]
pub use {
    generated::start_generated,
    hardware::{hardware, test_encoders},
    recorder::start,
};
