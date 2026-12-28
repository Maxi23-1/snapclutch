//! Neither macOS nor Linux lets a program draw over a game in a way that works everywhere, so the sound
//! has to do.

use super::Look;

pub fn show(look: Look) {
    crate::timing::note(|| look.text);
}
