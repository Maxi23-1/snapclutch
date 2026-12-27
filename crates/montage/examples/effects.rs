//! Draws every effect, transition and preset into a folder, to look at them.
//!
//! `cargo run -p snapclutch-montage --example effects -- <picture> <another picture> <green screen> <folder> [name...]`

use snapclutch_montage::{render::*, *};
use std::{path::Path, sync::Arc, time::Instant};

const SIZE: (u32, u32) = (1280, 720);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [first, second, green, folder, wanted @ ..] = &args[..] else {
        panic!("usage: <picture> <another picture> <green screen> <folder> [name...]");
    };
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder).unwrap();
    let is_wanted =
        |name: &str| wanted.is_empty() || wanted.iter().any(|it| name.contains(it.as_str()));
    let gpu = Arc::new(Gpu::open().unwrap());
    println!("{}", gpu.name);
    let read = |path: &str| {
        let bytes = std::fs::read(path).unwrap();
        Raster::from_png(&bytes, 1.0).unwrap()
    };
    let sources = [("a", read(first)), ("b", read(second)), ("g", read(green))];
    let mut renderer = Renderer::new(gpu.clone(), SIZE.0, SIZE.1);
    let ready: Vec<_> = sources
        .iter()
        .map(|(id, raster)| {
            let upload = renderer.upload(raster.width, raster.height, false, None);
            let picture = renderer.set(&upload, &raster.rgba);
            (*id, picture)
        })
        .collect();
    let mut draw = |name: String, project: &Project, at: f64| {
        let begun = Instant::now();
        renderer.prepare(project);
        let made = begun.elapsed();
        let mut pictures = |_: &mut Renderer, seen: &Seen| match &seen.clip.content {
            Content::Media { media } => {
                ready.iter().find(|it| it.0 == media).map(|it| it.1.clone())
            }
            _ => None,
        };
        let frame = renderer
            .picture(project, at, Format::Rgba, &mut pictures)
            .unwrap();
        println!("{name}: {:.0} ms to compile", made.as_secs_f64() * 1000.0);
        save(&folder.join(name + ".png"), &frame);
    };

    let clip = |media: &str, start: f64, length: f64| PictureClip {
        id: format!("{media}{start}"),
        content: Content::Media {
            media: media.into(),
        },
        start,
        length,
        ..Default::default()
    };
    let project = |clips: Vec<PictureClip>| Project {
        canvas: Canvas {
            width: SIZE.0,
            height: SIZE.1,
            ..Default::default()
        },
        pictures: vec![PictureTrack {
            clips,
            ..Default::default()
        }],
        ..Default::default()
    };
    let with = |media: &str, effects: Vec<PictureEffect>| {
        let mut shown = clip(media, 0.0, 10.0);
        let small = effects
            .iter()
            .any(|it| ["border", "shadow", "feather"].contains(&it.kind.as_str()));
        if small {
            shown.scale = Animated::still(0.7);
            shown.corners = 0.12;
        }
        shown.effects = effects;
        let mut project = project(vec![shown]);
        if small || media == "g" {
            let behind = PictureTrack {
                clips: vec![clip("b", 0.0, 10.0)],
                ..Default::default()
            };
            project.pictures.insert(0, behind);
        }
        project
    };
    for spec in picture_catalog() {
        let name = format!("effect-{}", spec.kind);
        if is_wanted(&name) {
            let media = match spec.kind {
                "chromakey" => "g",
                "glow" | "streaks" | "neon" | "outlines" | "lumakey" => "b",
                _ => "a",
            };
            let effect = PictureEffect {
                kind: spec.kind.into(),
                enabled: true,
                params: Default::default(),
            };
            let at = if ["flash", "zoompunch"].contains(&spec.kind) {
                0.08
            } else {
                1.37
            };
            draw(name, &with(media, vec![effect]), at);
        }
    }
    for preset in picture_presets() {
        let name = format!("preset-{}", preset.id);
        if is_wanted(&name) {
            let at = if preset.id == "impact" { 0.12 } else { 1.55 };
            draw(
                name,
                &with(if preset.id == "neon" { "b" } else { "a" }, preset.effects),
                at,
            );
        }
    }
    for spec in transition_catalog() {
        for step in [25, 50, 75] {
            let name = format!("transition-{}-{step}", spec.kind);
            if is_wanted(&name) {
                let mut second = clip("b", 1.0, 5.0);
                second.enter = Some(Transition {
                    kind: spec.kind.into(),
                    length: 1.0,
                    ease: Ease::Linear,
                    params: Default::default(),
                });
                draw(
                    name,
                    &project(vec![clip("a", 0.0, 1.0), second]),
                    1.0 + step as f64 / 100.0,
                );
            }
        }
    }
}

fn save(path: &Path, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(rgba)
        .unwrap();
}
