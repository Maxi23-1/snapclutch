//! Pictures from the renderer, drawn on the processor so that no graphics card is needed.

use serde_json::{json, Value};
use snapclutch_montage::{render::*, *};
use std::sync::{Arc, OnceLock};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn gpu() -> Option<Arc<Gpu>> {
    static GPU: OnceLock<Option<Arc<Gpu>>> = OnceLock::new();
    // Windows always has a software adapter. Elsewhere it is a package that may be missing.
    GPU.get_or_init(|| match Gpu::software() {
        Ok(gpu) => Some(Arc::new(gpu)),
        Err(error) if cfg!(windows) => panic!("{error}"),
        Err(_) => None,
    })
    .clone()
}

struct Stand {
    renderer: Renderer,
    sources: Vec<(&'static str, Picture)>,
}

impl Stand {
    fn new() -> Option<Self> {
        let mut renderer = Renderer::new(gpu()?, WIDTH, HEIGHT);
        let sources = [("a", scene(false)), ("b", scene(true))].map(|(id, rgba)| {
            let upload = renderer.upload(WIDTH, HEIGHT, false, None);
            (id, renderer.set(&upload, &rgba))
        });
        Some(Self {
            renderer,
            sources: sources.into(),
        })
    }

    fn draw(&mut self, project: &Project, at: f64, format: Format) -> Vec<u8> {
        let sources = &self.sources;
        let mut pictures = |_: &mut Renderer, seen: &Seen| match &seen.clip.content {
            Content::Media { media } => sources
                .iter()
                .find(|it| it.0 == media)
                .map(|it| it.1.clone()),
            _ => None,
        };
        self.renderer
            .picture(project, at, format, &mut pictures)
            .unwrap()
    }
}

/// A landscape and a city at night, with as little as possible.
fn scene(night: bool) -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (u, v) = (x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
            let sun = ((u - 0.7) * 1.78).hypot(v - 0.35);
            let hill = 0.68 + 0.08 * (u * 9.0).sin();
            let mut color = if night {
                [0.05 + 0.2 * v, 0.03, 0.2 + 0.15 * v]
            } else {
                [0.3 + 0.6 * v, 0.55 + 0.2 * v, 0.9 - 0.3 * v]
            };
            if sun < 0.12 {
                color = [1.0, 0.95, 0.75];
            }
            if v > hill {
                color = if night {
                    [0.1, 0.12, 0.2]
                } else {
                    [0.35, 0.45, 0.2]
                };
            }
            if v > hill - 0.3 && (x / 20) % 3 == 0 && u < 0.6 {
                color = if (x / 5 + y / 6) % 2 == 0 && night {
                    [1.0, 0.75, 0.3]
                } else {
                    [0.4, 0.3, 0.28]
                };
            }
            rgba.extend(color.map(|part: f32| (part * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    rgba
}

fn clip(media: &str, start: f64, length: f64) -> PictureClip {
    PictureClip {
        id: media.into(),
        content: Content::Media {
            media: media.into(),
        },
        start,
        length,
        ..Default::default()
    }
}

fn solid(color: &str) -> PictureClip {
    PictureClip {
        id: color.into(),
        content: Content::Solid {
            color: color.into(),
        },
        length: 10.0,
        ..Default::default()
    }
}

fn project(tracks: Vec<Vec<PictureClip>>) -> Project {
    Project {
        canvas: Canvas {
            width: WIDTH,
            height: HEIGHT,
            ..Default::default()
        },
        pictures: tracks
            .into_iter()
            .map(|clips| PictureTrack {
                clips,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn effect(kind: &str, params: &[(&str, f32)]) -> PictureEffect {
    PictureEffect {
        kind: kind.into(),
        enabled: true,
        params: params
            .iter()
            .map(|&(id, value)| (id.to_owned(), Animated::still(value)))
            .collect(),
    }
}

fn pixel(picture: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = (y * WIDTH + x) as usize * 4;
    picture[at..at + 4].try_into().unwrap()
}

/// Average and largest difference.
fn apart(a: &[u8], b: &[u8]) -> (f64, u8) {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum();
    let most = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    (sum as f64 / a.len() as f64, most)
}

#[test]
fn a_video_that_is_not_changed_stays_exactly_as_it_is() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    // Brightness that changes with every pixel, and colours that change slowly.
    let mut nv12: Vec<u8> = (0..WIDTH * HEIGHT)
        .map(|at| (60 + (at * 7 + at / WIDTH * 13) % 120) as u8)
        .collect();
    for y in 0..HEIGHT / 2 {
        for x in 0..WIDTH / 2 {
            nv12.extend([(118 + x / 16) as u8, (134 - y / 10) as u8]);
        }
    }
    let upload = stand.renderer.upload(WIDTH, HEIGHT, true, None);
    let picture = stand.renderer.set(&upload, &nv12);
    stand.sources.push(("video", picture));
    let result = stand.draw(
        &project(vec![vec![clip("video", 0.0, 1.0)]]),
        0.0,
        Format::Nv12,
    );
    let bright = (WIDTH * HEIGHT) as usize;
    let wrong: Vec<_> = (0..bright)
        .filter(|&at| result[at] != nv12[at])
        .map(|at| (at, nv12[at], result[at]))
        .collect();
    // The software adapter of Linux calculates less exactly.
    let few = match cfg!(windows) {
        true => 0,
        false => bright / 100,
    };
    assert!(
        wrong.len() <= few && wrong.iter().all(|(_, is, was)| is.abs_diff(*was) <= 1),
        "{} {:?}",
        wrong.len(),
        &wrong[..8.min(wrong.len())]
    );
    assert!(apart(&result[bright..], &nv12[bright..]).1 <= 1);
}

#[test]
fn soft_changes_have_no_steps() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let mut shown = solid("#808080");
    shown.effects = vec![effect("vignette", &[("amount", 30.0), ("softness", 100.0)])];
    let picture = stand.draw(&project(vec![vec![shown]]), 0.0, Format::Rgba);
    // The brightness only grows towards the middle. Plain rounding would give long equal steps that never go
    // back, and the pattern mixes neighbouring values where one becomes the other.
    let row: Vec<u8> = (0..WIDTH / 4).map(|x| pixel(&picture, x, 10)[1]).collect();
    let back = row.windows(2).filter(|pair| pair[1] < pair[0]).count();
    assert!(
        row[row.len() - 1] > row[0] + 4 && back >= 5,
        "{back}: {row:?}"
    );
}

#[test]
fn things_are_where_they_should_be() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let mut sign = solid("#ff0000");
    sign.scale = Animated::still(0.5);
    sign.x = Animated::still(0.25);
    sign.opacity = Animated::still(0.5);
    let picture = stand.draw(
        &project(vec![vec![solid("#0000ff")], vec![sign]]),
        0.0,
        Format::Rgba,
    );
    assert_eq!(pixel(&picture, 200, 90), [0, 0, 255, 255]);
    assert_eq!(pixel(&picture, 80, 44), [0, 0, 255, 255]);
    let [red, _, blue, _] = pixel(&picture, 80, 90);
    assert!(red.abs_diff(128) <= 1 && blue.abs_diff(128) <= 1);
    assert_eq!(pixel(&picture, 159, 45)[0], red);
    assert_eq!(pixel(&picture, 160, 45)[0], 0);
}

#[test]
fn an_adjust_clip_changes_everything_below_and_nothing_above() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let mut above = solid("#00ff00");
    above.scale = Animated::still(0.2);
    let invert = PictureClip {
        content: Content::Adjust,
        effects: vec![effect("invert", &[])],
        length: 10.0,
        ..Default::default()
    };
    let picture = stand.draw(
        &project(vec![vec![solid("#ff0000")], vec![invert], vec![above]]),
        0.0,
        Format::Rgba,
    );
    assert_eq!(pixel(&picture, 10, 10), [0, 255, 255, 255]);
    assert_eq!(pixel(&picture, 160, 90), [0, 255, 0, 255]);
}

#[test]
fn transitions_begin_with_the_old_and_end_with_the_new_picture() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let old = stand.draw(&project(vec![vec![clip("a", 0.0, 1.0)]]), 0.0, Format::Rgba);
    let new = stand.draw(&project(vec![vec![clip("b", 0.0, 1.0)]]), 0.0, Format::Rgba);
    let mut wrong = Vec::new();
    for spec in transition_catalog() {
        let by = Transition {
            kind: spec.kind.into(),
            length: 1.0,
            ease: Ease::Linear,
            params: Default::default(),
        };
        let second = PictureClip {
            enter: Some(by),
            ..clip("b", 1.0, 2.0)
        };
        let project = project(vec![vec![clip("a", 0.0, 1.0), second]]);
        for (at, wanted) in [(1.0, &old), (1.9998, &new)] {
            let (average, _) = apart(&stand.draw(&project, at, Format::Rgba), wanted);
            if average > 0.6 {
                wrong.push(format!("{} at {at}: {average:.2}", spec.kind));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn effects_that_are_turned_down_change_nothing() {
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let plain = stand.draw(&project(vec![vec![clip("a", 0.0, 5.0)]]), 1.3, Format::Rgba);
    let mut wrong = Vec::new();
    let neutral: &[(&str, &[(&str, f32)])] = &[
        ("exposure", &[("stops", 0.0)]),
        ("saturation", &[("amount", 100.0)]),
        ("highlights", &[("highlights", 0.0), ("shadows", 0.0)]),
        ("temperature", &[("warmth", 0.0)]),
        ("wheels", &[]),
        ("hue", &[("angle", 0.0)]),
        ("blur", &[("size", 0.0)]),
        ("motionblur", &[("length", 0.0)]),
        ("lightleak", &[("amount", 0.0)]),
        ("swirl", &[("angle", 0.0)]),
        ("magnifier", &[("size", 0.0), ("ring", 0.0)]),
    ];
    let by_amount = [
        "contrast",
        "vibrance",
        "bw",
        "sepia",
        "duotone",
        "invert",
        "cinematic",
        "vintage",
        "neon",
        "night",
        "bleach",
        "dream",
        "thermal",
        "glow",
        "streaks",
        "flash",
        "vignette",
        "sparkles",
        "zoomblur",
        "sharpen",
        "tiltshift",
        "shake",
        "zoompunch",
        "rgbsplit",
        "glitch",
        "halftone",
        "wave",
        "fisheye",
        "spotlight",
        "grain",
        "speedlines",
        "bars",
        "shadow",
        "blurarea",
    ];
    let by_amount = by_amount
        .iter()
        .map(|&kind| effect(kind, &[("amount", 0.0)]));
    for effect in neutral
        .iter()
        .map(|(kind, params)| effect(kind, params))
        .chain(by_amount)
    {
        let kind = effect.kind.clone();
        let shown = PictureClip {
            effects: vec![effect],
            ..clip("a", 0.0, 5.0)
        };
        let (average, _) = apart(
            &stand.draw(&project(vec![vec![shown]]), 1.3, Format::Rgba),
            &plain,
        );
        if average > 0.6 {
            wrong.push(format!("{kind}: {average:.2}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The picture in a few numbers: the average colour of each of 16 by 9 fields.
fn fields(picture: &[u8]) -> Vec<u8> {
    let size = WIDTH / 16;
    let mut fields = Vec::new();
    for field in 0..16 * 9 {
        let (left, top) = (field % 16 * size, field / 16 * size);
        for part in 0..3 {
            let pixels = (0..size * size)
                .map(|at| pixel(picture, left + at % size, top + at / size)[part] as u32);
            fields.push((pixels.sum::<u32>() / (size * size)) as u8);
        }
    }
    fields
}

/// Notices when an effect or a transition looks different than before. After a change that is meant, look at
/// the pictures of `examples/effects.rs` and run this with `UPDATE_LOOKS=1`.
#[test]
fn everything_looks_as_before() {
    const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/looks.json");
    let Some(mut stand) = Stand::new() else {
        return;
    };
    let mut looks = serde_json::Map::new();
    for spec in picture_catalog() {
        let shown = PictureClip {
            effects: vec![effect(spec.kind, &[])],
            ..clip("a", 0.0, 5.0)
        };
        let picture = stand.draw(
            &project(vec![vec![clip("b", 0.0, 5.0)], vec![shown]]),
            0.1,
            Format::Rgba,
        );
        looks.insert(spec.kind.into(), json!(fields(&picture)));
    }
    for spec in transition_catalog() {
        let by = Transition {
            kind: spec.kind.into(),
            length: 1.0,
            ease: Ease::Linear,
            params: Default::default(),
        };
        let second = PictureClip {
            enter: Some(by),
            ..clip("b", 1.0, 2.0)
        };
        let picture = stand.draw(
            &project(vec![vec![clip("a", 0.0, 1.0), second]]),
            1.4,
            Format::Rgba,
        );
        looks.insert(format!("to {}", spec.kind), json!(fields(&picture)));
    }
    if std::env::var_os("UPDATE_LOOKS").is_some() {
        let lines: Vec<_> = looks
            .iter()
            .map(|(name, look)| format!("  {}: {look}", json!(name)))
            .collect();
        std::fs::write(FILE, format!("{{\n{}\n}}\n", lines.join(",\n"))).unwrap();
    }
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    let mut wrong = Vec::new();
    for (name, look) in &looks {
        let read = |value: &Value| -> Vec<u8> {
            serde_json::from_value(value.clone()).unwrap_or_default()
        };
        let (now, before) = (read(look), read(&saved[name]));
        if now.len() != before.len() || apart(&now, &before).0 > 1.5 {
            wrong.push(name.as_str());
        }
    }
    assert!(wrong.is_empty(), "{wrong:?} changed");
    assert_eq!(saved.as_object().unwrap().len(), looks.len());
}
