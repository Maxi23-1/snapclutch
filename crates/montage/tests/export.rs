//! Whole exports with small videos that FFmpeg makes. The pictures carry their own number, so that every
//! single one can be checked.
//!
//! `cargo test -p snapclutch-montage --test export -- --ignored`

use snapclutch_core::ExportSettings;
use snapclutch_media::*;
use snapclutch_montage::{render::*, Export, Progress, *};
use snapclutch_studio::Store;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
/// Seconds at which the source flashes and beeps.
const FLASH: f64 = 2.0;

fn ffmpeg() -> Ffmpeg {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&paths)
        .map(|folder| folder.join(name))
        .find(|path| path.is_file());
    Ffmpeg {
        path: found.expect("FFmpeg in the PATH"),
    }
}

/// A folder that goes away at the end, with a source in it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("snapclutch-montage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// 6 seconds. The top row is the number of the picture in 16 bits, the rest is grey and white in the flash.
    fn source(&self, fps: u32) -> PathBuf {
        static MADE: Mutex<BTreeMap<u32, Vec<u8>>> = Mutex::new(BTreeMap::new());
        let path = self.0.join(format!("source {fps}.mp4"));
        let mut made = MADE.lock().unwrap();
        if let Some(bytes) = made.get(&fps) {
            std::fs::write(&path, bytes).unwrap();
            return path;
        }
        let picture = format!(
            "color=black:s={WIDTH}x{HEIGHT}:r={fps}:d=6,format=yuv420p,geq=lum='if(lt(Y,80),if(mod(floor(N/pow(2,floor(X/40))),2),235,16),\
             if(between(T,{FLASH},{FLASH}+0.1),235,90))':cb=128:cr=128"
        );
        let sound = format!(
            "aevalsrc='if(between(t,{FLASH},{FLASH}+0.1),0.7*sin(2*PI*1000*t),0)':s=48000:d=6"
        );
        let status = Command::new(ffmpeg().path)
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", &sound,
            ])
            .args([
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "12", "-g", "60", "-c:a", "aac",
                "-b:a", "160k",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        made.insert(fps, std::fs::read(&path).unwrap());
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gpu() -> &'static Arc<Gpu> {
    static GPU: OnceLock<Arc<Gpu>> = OnceLock::new();
    GPU.get_or_init(|| Arc::new(Gpu::open().or_else(|_| Gpu::software()).unwrap()))
}

fn project(source: &Path) -> Project {
    let info = probe(&ffmpeg(), source).unwrap();
    let video = info.video.unwrap();
    let clip = snapclutch_core::Clip {
        id: "c".into(),
        path: source.into(),
        duration: info.duration,
        width: video.width,
        height: video.height,
        fps: video.fps as f32,
        tracks: vec![snapclutch_core::TrackInfo {
            index: 0,
            role: None,
            name: "Game".into(),
        }],
        ..Default::default()
    };
    Project::from_clip(&clip, "p")
}

fn effect(kind: &str) -> PictureEffect {
    PictureEffect {
        kind: kind.into(),
        enabled: true,
        params: Default::default(),
    }
}

fn run(
    folder: &Folder,
    project: &Project,
    stretch: Option<(f64, f64)>,
    output: &Output,
) -> Result<Vec<Done>> {
    run_until(
        folder,
        project,
        stretch,
        output,
        &Cancel::default(),
        &mut |_| {},
    )
}

fn run_until(
    folder: &Folder,
    project: &Project,
    stretch: Option<(f64, f64)>,
    output: &Output,
    cancel: &Cancel,
    progress: &mut dyn FnMut(Progress),
) -> Result<Vec<Done>> {
    let export = Export {
        project,
        from: stretch.map(|it| it.0),
        to: stretch.map(|it| it.1),
        output,
        settings: &ExportSettings::default(),
        rasters: &Rasters::default(),
        store: &Arc::new(Store::new(folder.0.join("sounds")).unwrap()),
        ffmpeg: &ffmpeg(),
        gpu: gpu(),
    };
    export.run(&folder.0.join("result.mp4"), cancel, progress)
}

fn high() -> Output {
    Output {
        quality: 95.0,
        ..Default::default()
    }
}

/// All pictures of a video as brightness.
fn pictures(path: &Path) -> Vec<Vec<u8>> {
    let video = probe(&ffmpeg(), path).unwrap().video.unwrap();
    let settings = FramesSettings {
        from: 0.0,
        width: video.width,
        height: video.height,
        fps: video.fps,
        pixels: Pixels::Nv12,
    };
    let mut frames = Frames::open(&ffmpeg(), path, settings, &Cancel::default()).unwrap();
    let (mut all, mut picture) = (Vec::new(), Vec::new());
    while frames.next(&mut picture).unwrap() {
        all.push(picture[..(video.width * video.height) as usize].to_vec());
    }
    all
}

/// The number that a picture carries in its top row.
fn number(picture: &[u8]) -> u64 {
    let at = |bit: u32| picture[(40 * WIDTH + bit * 40 + 20) as usize] > 125;
    (0..16).filter(|&bit| at(bit)).map(|bit| 1 << bit).sum()
}

fn samples(path: &Path) -> Vec<f32> {
    let mut all = Vec::new();
    let mut take = |samples: &[f32]| {
        all.extend(samples.as_chunks::<2>().0.iter().map(|it| it[0]));
        Ok(())
    };
    extract_sound(&ffmpeg(), path, 0, 0.0, None, &Cancel::default(), &mut take).unwrap();
    all
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_flash_and_its_beep_stay_together() {
    let folder = Folder::new("sync");
    let source = folder.source(60);
    let before = std::fs::read(&source).unwrap();
    let mut project = project(&source);
    // Starts late in the source and has something to draw, so nothing can be copied.
    let clip = &mut project.pictures[0].clips[0];
    (clip.from, clip.length) = (0.75, 4.0);
    clip.effects = vec![effect("temperature")];
    let sound = &mut project.sounds[0].clips[0];
    (sound.from, sound.length) = (0.75, 4.0);
    let mut last = 0.0;
    let done = run_until(
        &folder,
        &project,
        None,
        &high(),
        &Cancel::default(),
        &mut |progress| {
            assert!(progress.share >= last && progress.share <= 1.0);
            last = progress.share;
        },
    )
    .unwrap();
    assert!(last > 0.99);

    let pictures = pictures(&done[0].path);
    assert_eq!(pictures.len(), 240);
    let middle = (HEIGHT / 2 * WIDTH + WIDTH / 2) as usize;
    let flash = pictures
        .iter()
        .position(|picture| picture[middle] > 180)
        .unwrap() as f64
        / 60.0;
    let beep = samples(&done[0].path)
        .iter()
        .position(|sample| sample.abs() > 0.1)
        .unwrap() as f64
        / 48_000.0;
    assert!((flash - (FLASH - 0.75)).abs() < 0.001, "flash at {flash}");
    assert!(
        (beep - flash).abs() < 0.008,
        "flash at {flash}, beep at {beep}"
    );
    assert_eq!(
        std::fs::read(&source).unwrap(),
        before,
        "the source was changed"
    );
}

#[test]
#[ignore = "needs FFmpeg"]
fn every_picture_is_the_right_one() {
    let folder = Folder::new("frames");
    let source = folder.source(60);
    let base = project(&source);
    type Change = fn(&mut PictureClip);
    let cases: [(&str, Change); 8] = [
        ("cut", |it| it.from = 1.0),
        ("fast", |it| it.speed = 2.0),
        ("one and a half", |it| it.speed = 1.5),
        ("backwards at one and a half", |it| {
            (it.reverse, it.speed) = (true, 1.5)
        }),
        ("slow", |it| it.speed = 0.5),
        ("backwards", |it| it.reverse = true),
        ("fast backwards", |it| (it.reverse, it.speed) = (true, 2.0)),
        ("frozen", |it| (it.freeze, it.from) = (true, 1.5)),
    ];
    for (name, change) in cases {
        let mut project = base.clone();
        project.sounds.clear();
        let clip = &mut project.pictures[0].clips[0];
        clip.length = 2.5;
        clip.effects = vec![effect("sharpen")];
        change(clip);
        let clip = clip.clone();
        let done = run(&folder, &project, None, &high()).unwrap();
        let numbers: Vec<_> = pictures(&done[0].path)
            .iter()
            .map(|picture| number(picture))
            .collect();
        let wanted: Vec<_> = (0..150)
            .map(|frame| clip.source_frame(frame as f64 / 60.0, 6.0, 60.0))
            .collect();
        assert_eq!(numbers, wanted, "{name}");
    }
}

#[test]
#[ignore = "needs FFmpeg"]
fn sources_with_another_rate_and_a_stretch_of_the_timeline() {
    let folder = Folder::new("rates");
    let source = folder.source(24);
    let mut project = project(&source);
    project.canvas.fps = 60.0;
    project.pictures[0].clips[0].effects = vec![effect("sharpen")];
    let clip = project.pictures[0].clips[0].clone();
    let done = run(&folder, &project, Some((1.0, 2.5)), &high()).unwrap();
    let numbers: Vec<_> = pictures(&done[0].path)
        .iter()
        .map(|picture| number(picture))
        .collect();
    let wanted: Vec<_> = (0..90)
        .map(|frame| clip.source_frame(1.0 + frame as f64 / 60.0, 6.0, 24.0))
        .collect();
    assert_eq!(numbers, wanted);
    assert!((done[0].duration - 1.5).abs() < 0.02);
}

#[test]
#[ignore = "needs FFmpeg"]
fn drawn_and_passed_on_pictures_keep_their_order() {
    let folder = Folder::new("order");
    let source = folder.source(60);
    let mut project = project(&source);
    // Something lies on the picture for half a second. Before and after that nothing has to be drawn.
    let sign = PictureClip {
        id: "sign".into(),
        content: Content::Solid {
            color: "#ff0000".into(),
        },
        start: 1.0,
        length: 0.5,
        scale: Animated::still(0.2),
        ..Default::default()
    };
    project.pictures.push(PictureTrack {
        id: "t".into(),
        clips: vec![sign],
        ..Default::default()
    });
    let done = run(&folder, &project, Some((0.5, 2.0)), &high()).unwrap();
    let pictures = pictures(&done[0].path);
    let numbers: Vec<_> = pictures.iter().map(|picture| number(picture)).collect();
    assert_eq!(numbers, (30..120).collect::<Vec<_>>());
    let middle = (HEIGHT / 2 * WIDTH + WIDTH / 2) as usize;
    let covered: Vec<_> = pictures
        .iter()
        .map(|picture| picture[middle] < 75)
        .collect();
    assert_eq!(covered.iter().position(|&it| it), Some(30));
    assert_eq!(covered.iter().filter(|&&it| it).count(), 30);
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_vertical_video_from_a_wide_one() {
    let folder = Folder::new("vertical");
    let source = folder.source(60);
    let mut project = project(&source);
    project.canvas = Canvas {
        width: 360,
        height: 640,
        fps: 30.0,
        background: "blur".into(),
        ..Default::default()
    };
    let done = run(&folder, &project, Some((0.0, 1.0)), &high()).unwrap();
    assert_eq!((done[0].width, done[0].height), (360, 640));
    let pictures = pictures(&done[0].path);
    assert_eq!(pictures.len(), 30);
    // The blurred copy above and below is darker than the clip, but not black.
    let at = |y: usize| pictures[10][y * 360 + 180];
    assert!(at(205) > 25 && at(205) < 80, "{}", at(205));
    assert!((at(340) as i32 - 90).abs() < 6, "{}", at(340));
}

#[test]
#[ignore = "needs FFmpeg"]
fn an_unedited_piece_is_only_copied() {
    let folder = Folder::new("plain");
    let source = folder.source(60);
    let mut project = project(&source);
    let copy = Output::default();
    let done = run(&folder, &project, Some((1.0, 3.0)), &copy).unwrap();
    assert_eq!(done[0].encoder, None);
    // Cut in two, but nothing was moved.
    let mut second = project.pictures[0].clips[0].clone();
    project.pictures[0].clips[0].length = 2.0;
    (second.id, second.start, second.from, second.length) = ("p2".into(), 2.0, 2.0, 4.0);
    project.pictures[0].clips.push(second);
    assert_eq!(
        run(&folder, &project, None, &copy).unwrap()[0].encoder,
        None
    );
    // Moved a little, so it has to be drawn.
    project.pictures[0].clips[1].from = 2.5;
    assert!(run(&folder, &project, Some((1.0, 3.0)), &copy).unwrap()[0]
        .encoder
        .is_some());
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_cancelled_export_leaves_nothing_behind() {
    let folder = Folder::new("cancel");
    let source = folder.source(60);
    let mut project = project(&source);
    project.pictures[0].clips[0].effects = vec![effect("blur")];
    let cancel = Cancel::default();
    let result = run_until(&folder, &project, None, &high(), &cancel, &mut |progress| {
        if progress.share > 0.2 {
            cancel.cancel();
        }
    });
    assert!(matches!(result, Err(MediaError::Cancelled)), "{result:?}");
    let left: Vec<_> = std::fs::read_dir(&folder.0)
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_missing_source_is_an_error() {
    let folder = Folder::new("missing");
    let source = folder.source(60);
    let project = project(&source);
    std::fs::remove_file(&source).unwrap();
    assert!(run(&folder, &project, None, &high()).is_err());
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_project_fits_into_a_size() {
    let folder = Folder::new("fit");
    let source = folder.source(60);
    let mut project = project(&source);
    project.pictures[0].clips[0].effects = vec![effect("grain")];
    let output = Output {
        target_mb: Some(0.6),
        ..Default::default()
    };
    let done = run(&folder, &project, None, &output).unwrap();
    assert!(done[0].bytes <= 600_000, "{}", done[0].bytes);
    assert!((done[0].duration - 6.0).abs() < 0.1);
}
