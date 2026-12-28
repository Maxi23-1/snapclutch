//! Runs all shaders in a real browser and compares the pictures with those of the export.
//!
//! `cargo test -p snapclutch-montage --test webgl -- --ignored`. `BROWSER` can name another Chromium.

use serde_json::{json, Value};
use snapclutch_montage::{render::*, *};
use std::{
    path::PathBuf,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 144;

/// Something with soft areas, hard edges, colours and bright lights.
fn scene(second: bool) -> Raster {
    let mut rgba = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (u, v) = (x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
            let ring = ((u - 0.6) * 1.78).hypot(v - 0.4);
            let mut color = if second {
                [0.1 + 0.3 * v, 0.1, 0.35 + 0.4 * u]
            } else {
                [0.9 * v, 0.5, 1.0 - 0.8 * v]
            };
            if ring < 0.18 {
                color = [1.0, 0.95, 0.7];
            }
            if (x / 16 + y / 16) % 2 == 0 && u < 0.35 {
                color = [0.8, 0.15, if second { 0.7 } else { 0.1 }];
            }
            rgba.extend(color.map(|part: f32| (part * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    Raster {
        width: WIDTH,
        height: HEIGHT,
        density: 1.0,
        rgba,
    }
}

fn browser() -> PathBuf {
    let known = [
        std::env::var("BROWSER").unwrap_or_default(),
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe".into(),
        "C:/Program Files/Google/Chrome/Application/chrome.exe".into(),
        "/usr/bin/chromium".into(),
        "/usr/bin/google-chrome".into(),
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
    ];
    known
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .expect("a Chromium browser")
}

fn encoded(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let whole =
            part.iter().fold(0u32, |sum, &byte| sum << 8 | byte as u32) << (8 * (3 - part.len()));
        for at in 0..4 {
            let letter = LETTERS[(whole >> (18 - 6 * at)) as usize & 63] as char;
            text.push(if at <= part.len() { letter } else { '=' });
        }
    }
    text
}

fn decoded(text: &str) -> Vec<u8> {
    let value = |letter: u8| match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut bytes = Vec::new();
    for part in text.trim_end_matches('=').as_bytes().chunks(4) {
        let whole = part
            .iter()
            .fold(0u32, |sum, &letter| sum << 6 | value(letter) as u32)
            << (6 * (4 - part.len()));
        bytes.extend_from_slice(&whole.to_be_bytes()[1..part.len()]);
    }
    bytes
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

/// What to draw: the project for the export, the moment, and the same for the page.
fn tests() -> Vec<(String, Project, f64, Value)> {
    let mut tests = Vec::new();
    let time = 0.75;
    let mut add = |name: String, project: Project, at: f64, more: Value| {
        let mut test = json!({
            "name": name, "place": [0.5, 0.5, 1.0, 1.0], "turn": 0.0, "cut": [0, 0, 0, 0, 0, 0, 0], "mode": 0,
        });
        for (key, value) in more.as_object().unwrap() {
            test[key] = value.clone();
        }
        tests.push((name, project, at, test));
    };
    let page_place = |clip: &PictureClip| {
        let place = clip.place(
            time,
            Natural::Pixels(WIDTH as f64, HEIGHT as f64),
            (WIDTH, HEIGHT),
        );
        (
            json!([place.x, place.y, place.width, place.height]),
            place.turn,
        )
    };
    for spec in picture_catalog() {
        // Once over everything, and once on a small turned clip.
        for is_small in [false, true] {
            let mut shown = clip("a", 0.0, 4.0);
            let effect = PictureEffect {
                kind: spec.kind.into(),
                enabled: true,
                params: Default::default(),
            };
            let values = effect.values(time).unwrap().1;
            shown.effects = vec![effect];
            if is_small {
                shown.scale = Animated::still(0.6);
                shown.x = Animated::still(0.4);
                shown.rotation = Animated::still(20.0);
            }
            let (place, turn) = page_place(&shown);
            let name = format!("{}{}", spec.kind, if is_small { " small" } else { "" });
            add(
                name,
                project(vec![vec![shown]]),
                time,
                json!({
                    "is": "effect", "shader": spec.shader, "passes": spec.passes, "blur": spec.blur, "values": values,
                    "time": time, "length": 4.0, "place": place, "turn": turn,
                }),
            );
        }
    }
    for spec in transition_catalog() {
        for progress in [0.0, 0.3, 0.7] {
            let by = Transition {
                kind: spec.kind.into(),
                length: 1.0,
                ease: Ease::Linear,
                params: Default::default(),
            };
            let values = by.values().1;
            let second = PictureClip {
                enter: Some(by),
                ..clip("b", 1.0, 2.0)
            };
            let name = format!("to {} {progress}", spec.kind);
            add(
                name,
                project(vec![vec![clip("a", 0.0, 1.0), second]]),
                1.0 + progress,
                json!({
                    "is": "transition", "shader": spec.shader, "blur": spec.blur, "values": values, "time": progress,
                    "length": 1.0, "progress": progress,
                }),
            );
        }
    }
    let modes = [
        Blend::Normal,
        Blend::Add,
        Blend::Multiply,
        Blend::Screen,
        Blend::Overlay,
        Blend::SoftLight,
        Blend::Lighten,
        Blend::Darken,
        Blend::Difference,
    ];
    for (mode, blend) in modes.into_iter().enumerate() {
        let mut top = clip("a", 0.0, 4.0);
        top.blend = blend;
        top.crop = [0.1, 0.0, 0.2, 0.3];
        top.scale = Animated::still(1.4);
        top.rotation = Animated::still(-15.0);
        top.corners = 0.4;
        top.flip_x = true;
        let (place, turn) = page_place(&top);
        let cut = [0.1, 0.0, 0.2, 0.3, 1.0, 0.0, 0.4];
        add(
            format!("blend {mode}"),
            project(vec![vec![clip("b", 0.0, 4.0)], vec![top]]),
            time,
            json!({ "is": "blend", "mode": mode, "place": place, "turn": turn, "cut": cut }),
        );
    }
    tests
}

#[test]
#[ignore = "needs a Chromium browser"]
fn the_window_and_the_export_draw_the_same() {
    let tests = tests();
    let sources = [scene(false), scene(true)];
    let picture =
        |it: &Raster| json!({ "width": it.width, "height": it.height, "rgba": encoded(&it.rgba) });
    let input = json!({
        "width": WIDTH, "height": HEIGHT, "prelude": prelude(), "vertex": vertex(), "stages": stages(),
        "pictures": sources.iter().map(picture).collect::<Vec<_>>(),
        "tests": tests.iter().map(|it| &it.3).collect::<Vec<_>>(),
    });
    let folder = std::env::temp_dir().join(format!("snapclutch-webgl-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let page = folder.join("page.html");
    std::fs::write(
        &page,
        include_str!("webgl.html").replace("/*INPUT*/ null", &input.to_string()),
    )
    .unwrap();
    let answer = folder.join("answer.html");
    let mut browser = Command::new(browser())
        .args([
            "--headless=new",
            "--no-first-run",
            "--disable-extensions",
            "--virtual-time-budget=60000",
        ])
        .arg(format!(
            "--user-data-dir={}",
            folder.join("profile").display()
        ))
        .arg("--dump-dom")
        .arg(format!(
            "file:///{}",
            page.display().to_string().replace('\\', "/")
        ))
        .stdout(std::fs::File::create(&answer).unwrap())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // It sometimes stays although it is done, so the answer counts and not its end.
    let begun = Instant::now();
    let text = loop {
        std::thread::sleep(Duration::from_millis(500));
        let is_over = browser.try_wait().unwrap().is_some();
        let text = String::from_utf8_lossy(&std::fs::read(&answer).unwrap()).into_owned();
        if is_over || text.contains("}END") {
            break text;
        }
        assert!(
            begun.elapsed() < Duration::from_secs(300),
            "the browser says nothing"
        );
    };
    let _ = browser.kill();
    let _ = browser.wait();
    // The browser holds on to its files for a moment.
    for _ in 0..20 {
        if std::fs::remove_dir_all(&folder).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let from = text.find("RESULT{").expect("the page says something") + "RESULT".len();
    let to = from + text[from..].find("}END").unwrap() + 1;
    let answer: Value = serde_json::from_str(
        &text[from..to]
            .replace("&gt;", ">")
            .replace("&lt;", "<")
            .replace("&amp;", "&"),
    )
    .unwrap();
    let mut problems: Vec<String> = serde_json::from_value(answer["problems"].clone()).unwrap();
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let gpu = Arc::new(Gpu::open().unwrap());
    let mut renderer = Renderer::new(gpu, WIDTH, HEIGHT);
    let ready = sources.map(|raster| {
        let upload = renderer.upload(raster.width, raster.height, false, None);
        renderer.set(&upload, &raster.rgba)
    });
    let mut worst = Vec::new();
    for (name, project, at, _) in &tests {
        let mut pictures =
            |_: &mut Renderer, seen: &Seen| Some(ready[(seen.clip.id == "b") as usize].clone());
        let ours = renderer
            .picture(project, *at, Format::Rgba, &mut pictures)
            .unwrap();
        let theirs = decoded(answer["results"][name].as_str().unwrap());
        assert_eq!(ours.len(), theirs.len(), "{name}");
        let apart: Vec<u32> = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| a.abs_diff(*b) as u32)
            .collect();
        let average = apart.iter().sum::<u32>() as f64 / apart.len() as f64;
        let far = apart.iter().filter(|&&it| it > 12).count() as f64 / apart.len() as f64;
        worst.push((average, far, name));
        // Single pixels at hard edges may fall to the other side.
        if average > 0.8 || far > 0.01 {
            problems.push(format!(
                "{name}: {average:.2} on average, {:.1}% far apart",
                far * 100.0
            ));
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("largest differences: {:?}", &worst[..5]);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
