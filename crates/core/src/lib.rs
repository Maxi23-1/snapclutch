//! Types that every part of Snapclutch shares: what to record, how, and what came out of it.
//!
//! Everything here is plain data. It crosses the bridge to the window as camelCase JSON, and
//! `ui/src/lib/api.ts` mirrors it by hand. Fields that are missing in a saved file take their default,
//! so old settings always load.

mod capture;
mod clip;
mod hardware;
mod settings;

pub use capture::*;
pub use clip::*;
pub use hardware::*;
pub use settings::*;
