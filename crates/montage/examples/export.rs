//! Measures exports of a video: plain, and with text, colour and a transition.
//!
//! `cargo run --release -p snapclutch-montage --example export -- <video> <folder> [plain|edited|effects|fit|small...]`

use snapclutch_core::{ExportSettings, TrackInfo};
use snapclutch_media::*;
use snapclutch_montage::{render::*, Export, *};
use snapclutch_studio::Store;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [video, folder, kinds @ ..] = &args[..] else {
        panic!("usage: <video> <folder> [plain|edited|effects|fit|small...]");
    };
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&paths)
        .map(|it| it.join(name))
        .find(|it| it.is_file());
    let ffmpeg = Ffmpeg {
        path: found.expect("FFmpeg in the PATH"),
    };
    let info = probe(&ffmpeg, Path::new(video)).unwrap();
    let shown = info.video.as_ref().unwrap();
    let clip = snapclutch_core::Clip {
        id: "c".into(),
        path: video.into(),
        duration: info.duration,
        width: shown.width,
        height: shown.height,
        fps: shown.fps as f32,
        tracks: (0..info.sounds.len() as u32)
            .map(|index| TrackInfo {
                index,
                role: None,
                name: index.to_string(),
            })
            .collect(),
        ..Default::default()
    };
    let begun = Instant::now();
    best_encoder(&ffmpeg, Default::default());
    println!(
        "choosing an encoder: {:.2} s",
        begun.elapsed().as_secs_f64()
    );
    let begun = Instant::now();
    let gpu = Arc::new(Gpu::open().unwrap());
    println!(
        "{}: opened in {:.2} s",
        gpu.name,
        begun.elapsed().as_secs_f64()
    );
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let store = Arc::new(Store::new(folder.join("sounds")).unwrap());
    let mut rasters = Rasters::default();
    rasters.set("text", 0, letters());

    for kind in kinds {
        let mut project = Project::from_clip(&clip, "p");
        let mut output = Output::default();
        let length = project.length();
        match kind.as_str() {
            "plain" => {}
            "edited" => edit(&mut project, length, &["temperature", "contrast"]),
            "effects" => edit(
                &mut project,
                length,
                &["glow", "vhs", "crt", "grain", "vignette"],
            ),
            "fit" => {
                edit(&mut project, length, &["temperature", "contrast"]);
                output.target_mb = Some(20.0);
            }
            "fast" => {
                edit(&mut project, length, &["temperature", "contrast"]);
                output.effort = snapclutch_core::Effort::Fast;
            }
            "small" => output.target_mb = Some(10.0),
            other => panic!("{other} is not known"),
        }
        let export = Export {
            project: &project,
            from: None,
            to: None,
            output: &output,
            settings: &ExportSettings::default(),
            rasters: &rasters,
            store: &store,
            ffmpeg: &ffmpeg,
            gpu: &gpu,
        };
        let begun = Instant::now();
        let to = folder.join(format!("{kind}.mp4"));
        let (mut first, mut last) = (0.0, 0.0);
        let mut note = |progress: snapclutch_montage::Progress| {
            let now = begun.elapsed().as_secs_f64();
            if first == 0.0 && progress.share > 0.0 {
                first = now;
            }
            if progress.share < 1.0 {
                last = now;
            }
        };
        let done = export.run(&to, &Cancel::default(), &mut note).unwrap();
        println!(
            "{kind}: {:.2} s for {length:.1} s, pictures from {first:.2} to {last:.2} s, {:?}",
            begun.elapsed().as_secs_f64(),
            done.iter()
                .map(|it| (it.bytes / 1000, it.height, it.fps, it.encoder))
                .collect::<Vec<_>>()
        );
    }
}

/// Cuts the clip in two with a cross zoom between, adds effects to both and a text above.
fn edit(project: &mut Project, length: f64, effects: &[&str]) {
    let clip = &mut project.pictures[0].clips[0];
    clip.effects = effects
        .iter()
        .map(|&kind| PictureEffect {
            kind: kind.into(),
            enabled: true,
            params: Default::default(),
        })
        .collect();
    let mut second = clip.clone();
    clip.length = length / 2.0;
    second.id = "second".into();
    (second.start, second.from, second.length) = (length / 2.0, length / 2.0, length / 2.0);
    second.enter = Some(Transition {
        kind: "zoom".into(),
        length: 0.5,
        ease: Ease::InOut,
        params: Default::default(),
    });
    project.pictures[0].clips.push(second);
    let text = PictureClip {
        id: "text".into(),
        content: Content::Text(Text::default()),
        length,
        y: Animated::still(0.85),
        ..Default::default()
    };
    project.pictures.push(PictureTrack {
        id: "t".into(),
        clips: vec![text],
        ..Default::default()
    });
    project.tidy();
}

/// Stands for a text of the window.
fn letters() -> Raster {
    let (width, height) = (900, 160);
    let rgba = (0..width * height)
        .flat_map(|at| {
            let (x, y) = (at % width, at / width);
            let is_ink = x % 90 < 60 && (x % 90 < 16 || y % 70 < 16);
            if is_ink {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        })
        .collect();
    Raster {
        width,
        height,
        density: 1.0,
        rgba,
    }
}
