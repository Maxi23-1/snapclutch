//! Sound out of a file, as plain numbers.

use crate::run::{self, Args};
use crate::{Cancel, Ffmpeg, Result};
use std::path::Path;

pub const SAMPLE_RATE: u32 = 48_000;

/// Reads one audio stream as stereo at 48 kHz, left and right in turn, and hands it over piece by piece.
/// `stream` counts among the audio streams. Without `to` it reads until the end.
pub fn extract_sound(
    ffmpeg: &Ffmpeg,
    path: &Path,
    stream: u32,
    from: f64,
    to: Option<f64>,
    cancel: &Cancel,
    on_samples: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<()> {
    let mut args = Args::new();
    args.add("-vn -sn -dn");
    args.input(path, from, to.map(|to| to - from));
    args.pair("-map", format!("0:a:{stream}"));
    // Sound that starts late, or has holes, must stay in step with the pictures.
    args.pair("-af", "aresample=async=1:first_pts=0");
    args.pair("-ar", SAMPLE_RATE.to_string());
    args.add("-ac 2 -c:a pcm_f32le -f f32le pipe:1");
    let mut rest = Vec::new();
    let mut samples = Vec::new();
    run::stream(ffmpeg, &args, cancel, &mut |piece| {
        rest.extend_from_slice(piece);
        // Whole pairs only.
        let whole = rest.len() / 8 * 8;
        samples.clear();
        samples.extend(
            rest[..whole]
                .chunks_exact(4)
                .map(|bytes| f32::from_le_bytes(bytes.try_into().expect("four bytes"))),
        );
        rest.drain(..whole);
        on_samples(&samples)
    })?;
    Ok(())
}
