use super::{Peaks, SoundProgram, Wanted};

/// These systems have no meters that anybody may read.
pub fn measure(_: impl Fn() -> Wanted, _: impl FnMut(Peaks) -> bool) {}

pub fn programs() -> Vec<SoundProgram> {
    Vec::new()
}
