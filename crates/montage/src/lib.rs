//! The video editor behind the window. A [`Project`] only says what goes where; no source is ever changed.
//! `docs/ARCHITECTURE.md` explains how the preview and the export stay the same.

mod project;

pub use project::*;
