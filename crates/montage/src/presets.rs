//! Several effects that make a look together.

use crate::{Animated, Ease, PictureEffect};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct PicturePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// One short plain sentence.
    pub about: &'static str,
    pub effects: Vec<PictureEffect>,
}

fn effect<const N: usize>(kind: &str, params: [(&str, f32); N]) -> PictureEffect {
    PictureEffect {
        kind: kind.into(),
        enabled: true,
        params: params
            .map(|(id, value)| (id.to_owned(), Animated::still(value)))
            .into(),
    }
}

/// The same with one parameter that moves.
fn moving(mut effect: PictureEffect, id: &str, keys: &[(f64, f32, Ease)]) -> PictureEffect {
    effect
        .params
        .insert(id.into(), Animated::keyed(keys.iter().copied()));
    effect
}

pub fn picture_presets() -> Vec<PicturePreset> {
    let preset = |id, name, group, about, effects| PicturePreset {
        id,
        name,
        group,
        about,
        effects,
    };
    const PLAY: &str = "Gameplay";
    const FILM: &str = "Film";
    const FUN: &str = "Memes";
    const OLD: &str = "Retro";
    vec![
        preset(
            "montage",
            "Montage",
            PLAY,
            "Crisp, colourful and with a little shine.",
            vec![
                effect("contrast", [("amount", 22.0)]),
                effect("vibrance", [("amount", 45.0)]),
                effect("sharpen", [("amount", 35.0)]),
                effect("glow", [("amount", 28.0), ("threshold", 68.0)]),
                effect("vignette", [("amount", 35.0)]),
            ],
        ),
        preset(
            "clean",
            "Clear view",
            PLAY,
            "Opens dark corners and brings out detail.",
            vec![
                effect("highlights", [("highlights", -25.0), ("shadows", 45.0)]),
                effect("vibrance", [("amount", 25.0)]),
                effect("sharpen", [("amount", 40.0)]),
            ],
        ),
        preset(
            "beat",
            "On the beat",
            PLAY,
            "Punches in twice a second. Set the repeat to your song.",
            vec![
                effect("zoompunch", [("amount", 45.0), ("every", 0.5)]),
                effect("rgbsplit", [("amount", 30.0), ("every", 0.5)]),
            ],
        ),
        preset(
            "impact",
            "Impact",
            PLAY,
            "A flash and a shake at the start, for the moment of the hit.",
            vec![
                effect(
                    "shake",
                    [
                        ("amount", 85.0),
                        ("speed", 22.0),
                        ("fade", 65.0),
                        ("blur", 60.0),
                    ],
                ),
                effect("zoompunch", [("amount", 60.0), ("length", 55.0)]),
                effect("flash", [("amount", 80.0), ("length", 0.3)]),
            ],
        ),
        preset(
            "rush",
            "Rush",
            PLAY,
            "Lines and blur that fly towards the middle.",
            vec![
                effect("zoomblur", [("amount", 18.0)]),
                effect("speedlines", [("amount", 70.0), ("size", 55.0)]),
                effect("contrast", [("amount", 15.0)]),
            ],
        ),
        preset(
            "focus",
            "Slow focus",
            PLAY,
            "The world gets dark and soft around the middle, for slow motion.",
            vec![
                moving(
                    effect("tiltshift", [("size", 35.0), ("softness", 60.0)]),
                    "amount",
                    &[(0.0, 0.0, Ease::InOut), (0.6, 70.0, Ease::Hold)],
                ),
                effect("vignette", [("amount", 70.0), ("size", 60.0)]),
                effect("saturation", [("amount", 80.0)]),
            ],
        ),
        preset(
            "cinematic",
            "Cinematic",
            FILM,
            "Teal and orange with cinema bars and fine grain.",
            vec![
                effect("cinematic", [("amount", 85.0)]),
                effect("grain", [("amount", 18.0)]),
                effect("vignette", [("amount", 40.0)]),
                effect("bars", [("shape", 2.35)]),
            ],
        ),
        preset(
            "noir",
            "Noir",
            FILM,
            "Hard black and white from an old crime film.",
            vec![
                effect("bw", [("filter", 1.0), ("contrast", 70.0)]),
                effect("contrast", [("amount", 35.0)]),
                effect("grain", [("amount", 45.0), ("color", 0.0)]),
                effect("vignette", [("amount", 80.0)]),
            ],
        ),
        preset(
            "war",
            "War film",
            FILM,
            "Bleached, cold and rough.",
            vec![
                effect("bleach", [("amount", 85.0)]),
                effect("temperature", [("warmth", -18.0)]),
                effect("grain", [("amount", 35.0)]),
                effect("shake", [("amount", 10.0), ("speed", 6.0)]),
            ],
        ),
        preset(
            "dream",
            "Memory",
            FILM,
            "Soft and bright, like something long ago.",
            vec![
                effect("dream", [("amount", 90.0)]),
                effect("lightleak", [("amount", 45.0)]),
                effect("vignette", [("amount", 45.0), ("color", 16_772_829.0)]),
            ],
        ),
        preset(
            "neon",
            "Neon night",
            FILM,
            "Pink and cyan with streaks of light.",
            vec![
                effect("neon", [("amount", 75.0)]),
                effect("streaks", [("amount", 45.0)]),
                effect("vignette", [("amount", 50.0)]),
            ],
        ),
        preset(
            "memezoom",
            "Meme zoom",
            FUN,
            "Creeps closer to the face and stays there.",
            vec![
                moving(
                    effect("fisheye", []),
                    "amount",
                    &[(0.0, 0.0, Ease::In), (1.2, 80.0, Ease::Hold)],
                ),
                moving(
                    effect("zoomblur", []),
                    "amount",
                    &[
                        (0.0, 0.0, Ease::In),
                        (1.2, 22.0, Ease::Out),
                        (1.5, 0.0, Ease::Hold),
                    ],
                ),
                effect("contrast", [("amount", 25.0)]),
            ],
        ),
        preset(
            "deepfried",
            "Deep fried",
            FUN,
            "Saved and shared far too often.",
            vec![
                effect("deepfried", [("amount", 85.0), ("blocks", 60.0)]),
                effect("sharpen", [("amount", 80.0), ("size", 2.0)]),
            ],
        ),
        preset(
            "tooloud",
            "Too loud",
            FUN,
            "Red, shaking and overdriven.",
            vec![
                effect("saturation", [("amount", 210.0)]),
                effect("temperature", [("warmth", 70.0)]),
                effect("shake", [("amount", 70.0), ("speed", 30.0)]),
                effect("rgbsplit", [("amount", 60.0)]),
            ],
        ),
        preset(
            "sadending",
            "Sad ending",
            FUN,
            "Everything slowly loses its colour.",
            vec![
                moving(
                    effect("bw", [("contrast", 20.0)]),
                    "amount",
                    &[(0.0, 0.0, Ease::InOut), (1.5, 100.0, Ease::Hold)],
                ),
                effect("vignette", [("amount", 70.0)]),
                effect("grain", [("amount", 25.0)]),
            ],
        ),
        preset(
            "oldtape",
            "Old tape",
            OLD,
            "A video from a cupboard, played too often.",
            vec![
                effect("vhs", [("amount", 80.0), ("tracking", 60.0)]),
                effect("vintage", [("amount", 45.0)]),
            ],
        ),
        preset(
            "arcade",
            "Arcade",
            OLD,
            "Large pixels on a curved screen.",
            vec![
                effect("pixelate", [("size", 6.0)]),
                effect("posterize", [("steps", 8.0)]),
                effect("crt", [("curve", 60.0), ("lines", 55.0)]),
            ],
        ),
        preset(
            "hacked",
            "Hacked",
            OLD,
            "The signal is about to break.",
            vec![
                effect(
                    "outlines",
                    [("amount", 35.0), ("dark", 25.0), ("color", 65_416.0)],
                ),
                effect("glitch", [("amount", 60.0)]),
            ],
        ),
        preset(
            "comic",
            "Comic",
            OLD,
            "Printed dots and ink.",
            vec![
                effect("posterize", [("steps", 5.0)]),
                effect("halftone", [("amount", 75.0), ("size", 9.0)]),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture_effect;

    #[test]
    fn presets_only_use_what_the_catalog_has() {
        for preset in picture_presets() {
            assert!(preset.about.ends_with('.'));
            for effect in &preset.effects {
                let spec =
                    picture_effect(&effect.kind).unwrap_or_else(|| panic!("{}", effect.kind));
                for (id, value) in &effect.params {
                    let param = spec.params.iter().find(|param| param.id == id);
                    let param = param.unwrap_or_else(|| panic!("{}.{id}", effect.kind));
                    let keys = value.keys.iter().map(|key| key.value);
                    for value in keys.chain([value.value]) {
                        assert!(
                            (param.min..=param.max).contains(&value),
                            "{}.{id}",
                            effect.kind
                        );
                    }
                }
            }
        }
    }
}
