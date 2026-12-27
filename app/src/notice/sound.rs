//! Short, soft tunes. They are made when they are needed, so nothing is kept for them.

use std::f32::consts::TAU;

const RATE: u32 = 24_000;
/// Loudest sample at full volume. This is heard next to a game, not instead of it.
const LOUDEST: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tune {
    Saved,
    Up,
    Down,
    Sorry,
}

impl Tune {
    /// Start in seconds, and pitch in hertz.
    fn notes(self) -> &'static [(f32, f32)] {
        match self {
            Self::Saved => &[(0.0, 659.3), (0.075, 987.8)],
            Self::Up => &[(0.0, 784.0)],
            Self::Down => &[(0.0, 523.3)],
            Self::Sorry => &[(0.0, 392.0), (0.11, 311.1)],
        }
    }
}

fn samples(tune: Tune, volume: f32) -> Vec<i16> {
    const NOTE: f32 = 0.26;
    let notes = tune.notes();
    let last = notes.last().map_or(0.0, |note| note.0);
    let count = ((last + NOTE) * RATE as f32) as usize;
    let sample = |at: usize| {
        let now = at as f32 / RATE as f32;
        let sum: f32 = notes
            .iter()
            .filter(|(start, _)| (*start..start + NOTE).contains(&now))
            .map(|(start, pitch)| {
                let t = now - start;
                let rise = (t / 0.006).min(1.0);
                // Ends in silence, so that nothing clicks.
                let fall = (-t * 14.0).exp() * ((NOTE - t) / 0.03).min(1.0);
                let wave = (TAU * pitch * t).sin() + 0.25 * (TAU * pitch * 2.0 * t).sin();
                wave * rise * fall
            })
            .sum();
        (sum * LOUDEST * volume.clamp(0.0, 1.0) * f32::from(i16::MAX)) as i16
    };
    (0..count).map(sample).collect()
}

/// A WAV file in memory. Mono, 16 bits.
fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + bytes as usize);
    file.extend(b"RIFF");
    file.extend((36 + bytes).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend(bytes.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    file
}

/// Returns when it has been heard.
#[cfg(windows)]
pub fn play(tune: Tune, volume: f32) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    let file = wav(&samples(tune, volume));
    let flags = SND_MEMORY | SND_SYNC | SND_NODEFAULT;
    unsafe { PlaySoundW(file.as_ptr().cast(), std::ptr::null_mut(), flags) };
}

#[cfg(not(windows))]
pub fn play(tune: Tune, volume: f32) {
    use snapclutch_playback::{Engine, Play, Settings};
    let path = std::env::temp_dir().join(format!("snapclutch-{}.wav", crate::util::new_id()));
    if std::fs::write(&path, wav(&samples(tune, volume))).is_err() {
        return;
    }
    let engine = Engine::new(Settings::default(), |_| ());
    engine.play(Play {
        sound: "notice".into(),
        path: path.clone(),
        gain: 1.0,
        start: 0.0,
        looping: false,
        duration: None,
    });
    std::thread::sleep(std::time::Duration::from_millis(900));
    drop(engine);
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tunes_are_short_and_soft() {
        for tune in [Tune::Saved, Tune::Up, Tune::Down, Tune::Sorry] {
            let loud = samples(tune, 1.0);
            assert!(loud.len() < RATE as usize / 2);
            let peak = loud.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((2000..14_000).contains(&peak), "{tune:?}: {peak}");
            // It starts and ends without a click.
            assert!(loud[0].abs() < 50 && loud[loud.len() - 1].abs() < 50);
            assert!(samples(tune, 0.0).iter().all(|s| *s == 0));
        }
        let file = wav(&[1, 2, 3]);
        assert_eq!(file.len(), 50);
        assert_eq!(&file[36..40], b"data");
    }
}
