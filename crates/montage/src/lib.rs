//! The video editor behind the window. A [`Project`] only says what goes where; no source is ever changed.
//! `docs/ARCHITECTURE.md` explains how the preview and the export stay the same.

mod animate;
mod catalog;
mod export;
mod layout;
mod presets;
mod project;
pub mod render;
mod scene;
mod tidy;

pub use catalog::*;
pub use export::{Export, Progress, Sample};
pub use layout::*;
pub use presets::*;
pub use project::*;
pub use scene::*;
pub use tidy::*;
