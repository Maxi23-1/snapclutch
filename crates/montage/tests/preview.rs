//! Keeps `tests/data/preview.json` and the code the same. The window checks its own code against that file.
//! After a change that is meant, run it with `UPDATE_PREVIEW=1`.

use serde_json::{json, Value};
use snapclutch_montage::*;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/preview.json");

const EASES: [Ease; 8] = [
    Ease::Hold,
    Ease::Linear,
    Ease::In,
    Ease::Out,
    Ease::InOut,
    Ease::Back,
    Ease::Bounce,
    Ease::Elastic,
];

fn number(value: f64) -> Value {
    json!((value * 1e6).round() / 1e6)
}

fn eases() -> Value {
    let times = [0.0, 0.1, 0.25, 0.4, 0.5, 0.65, 0.8, 0.95, 1.0];
    EASES
        .iter()
        .map(|ease| {
            let values: Vec<_> = times
                .iter()
                .map(|&t| json!([t, number(ease.at(t))]))
                .collect();
            json!({ "ease": ease, "values": values })
        })
        .collect()
}

fn animated() -> Value {
    let lines = [
        ("value", Animated::still(0.75)),
        (
            "value",
            Animated::keyed([
                (1.0, 10.0, Ease::Linear),
                (2.0, 20.0, Ease::InOut),
                (4.0, 0.0, Ease::Linear),
            ]),
        ),
        (
            "value",
            Animated::keyed([
                (0.0, 0.0, Ease::Back),
                (1.0, 1.0, Ease::Linear),
                (1.0, 3.0, Ease::Hold),
                (2.0, 5.0, Ease::Linear),
            ]),
        ),
        (
            "color",
            Animated::keyed([
                (0.0, 0xff8000 as f32, Ease::Linear),
                (2.0, 0x0040ff as f32, Ease::Linear),
            ]),
        ),
    ];
    let times = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0];
    lines
        .iter()
        .map(|(kind, line)| {
            let at = |t: f64| {
                if *kind == "color" {
                    line.color_at(t)
                } else {
                    line.at(t)
                }
            };
            let values: Vec<_> = times
                .iter()
                .map(|&t| json!([t, number(at(t) as f64)]))
                .collect();
            json!({ "kind": kind, "animated": line, "values": values })
        })
        .collect()
}

fn places() -> Value {
    let clip = |change: &dyn Fn(&mut PictureClip)| {
        let mut clip = PictureClip {
            length: 4.0,
            ..Default::default()
        };
        change(&mut clip);
        clip
    };
    let cases = [
        (clip(&|_| {}), (1920.0, 1080.0), (1920, 1080), 0.0),
        (clip(&|_| {}), (1366.0, 768.0), (1920, 1080), 0.0),
        (clip(&|_| {}), (1920.0, 1080.0), (1080, 1920), 0.0),
        (
            clip(&|it| it.fit = Fit::Cover),
            (1920.0, 1080.0),
            (1080, 1920),
            0.0,
        ),
        (
            clip(&|it| it.fit = Fit::Stretch),
            (640.0, 480.0),
            (1920, 1080),
            0.0,
        ),
        (
            clip(&|it| it.crop = [0.1, 0.2, 0.3, 0.0]),
            (2560.0, 1440.0),
            (1920, 1080),
            0.0,
        ),
        (
            clip(&|it| {
                it.scale = Animated::keyed([(0.0, 1.0, Ease::InOut), (2.0, 1.5, Ease::Linear)]);
                it.x = Animated::still(0.25);
                it.y = Animated::keyed([(0.0, 0.0, Ease::Linear), (2.0, 1.0, Ease::Linear)]);
                it.rotation = Animated::still(90.0);
            }),
            (1280.0, 720.0),
            (1920, 1080),
            0.5,
        ),
    ];
    cases
        .iter()
        .map(|(clip, source, canvas, at)| {
            let place = clip.place(*at, Natural::Pixels(source.0, source.1), *canvas);
            let parts = [place.x, place.y, place.width, place.height, place.turn];
            let names = ["x", "y", "width", "height", "turn"];
            let place: serde_json::Map<_, _> = names
                .iter()
                .zip(parts)
                .map(|(name, part)| (name.to_string(), number(part as f64)))
                .collect();
            json!({
                "clip": clip,
                "source": [source.0, source.1],
                "canvas": [canvas.0, canvas.1],
                "at": at,
                "place": place,
            })
        })
        .collect()
}

fn sources() -> Value {
    let base = PictureClip {
        start: 5.0,
        length: 2.0,
        from: 1.0,
        ..Default::default()
    };
    let clips = [
        base.clone(),
        PictureClip {
            speed: 2.0,
            ..base.clone()
        },
        PictureClip {
            speed: 0.25,
            ..base.clone()
        },
        PictureClip {
            speed: 2.0,
            reverse: true,
            ..base.clone()
        },
        PictureClip {
            freeze: true,
            ..base.clone()
        },
        PictureClip { from: 9.0, ..base },
    ];
    clips
        .iter()
        .map(|clip| {
            let values: Vec<_> = [0.0, 1.0 / 60.0, 0.5, 1.0, 1.99, 2.5]
                .iter()
                .map(|&at| {
                    let time = number(clip.source_time(at, 10.0));
                    json!({ "at": number(at), "time": time, "frame": clip.source_frame(at, 10.0, 30.0) })
                })
                .collect();
            json!({ "clip": clip, "duration": 10.0, "fps": 30.0, "values": values })
        })
        .collect()
}

/// Two tracks with everything that can happen between clips.
fn scene() -> (Project, Value) {
    let clip = |id: &str, start: f64, length: f64| PictureClip {
        id: id.into(),
        content: Content::Solid {
            color: "#336699".into(),
        },
        start,
        length,
        ..Default::default()
    };
    let by = |kind: &str, length: f64, ease: Ease| {
        Some(Transition {
            kind: kind.into(),
            length,
            ease,
            params: Default::default(),
        })
    };
    let bottom = vec![
        PictureClip {
            enter: by("fade", 0.5, Ease::Linear),
            ..clip("a", 0.0, 2.0)
        },
        PictureClip {
            enter: by("slide", 1.0, Ease::InOut),
            ..clip("b", 2.0, 2.0)
        },
        PictureClip {
            enter: by("zoom", 0.5, Ease::Linear),
            leave: by("fade", 1.0, Ease::Out),
            ..clip("c", 3.5, 2.5)
        },
    ];
    let top = vec![
        PictureClip {
            leave: by("wipe", 0.5, Ease::Linear),
            ..clip("d", 1.0, 1.0)
        },
        PictureClip {
            enter: by("push", 3.0, Ease::Linear),
            leave: by("push", 3.0, Ease::Linear),
            ..clip("e", 3.0, 1.0)
        },
        PictureClip {
            content: Content::Adjust,
            ..clip("f", 5.0, 4.0)
        },
    ];
    let track = |id: &str, clips| PictureTrack {
        id: id.into(),
        clips,
        ..Default::default()
    };
    let hidden = PictureTrack {
        hidden: true,
        ..track("t3", vec![clip("g", 0.0, 6.0)])
    };
    let project = Project {
        id: "p".into(),
        pictures: vec![track("t1", bottom), track("t2", top), hidden],
        ..Default::default()
    };
    let times = [
        0.0, 0.25, 0.75, 1.0, 1.75, 2.0, 2.5, 3.25, 3.5, 3.75, 4.0, 5.25, 5.9, 6.0, 8.0,
    ];
    let moments = times.iter().map(|&at| {
        let shown: Vec<_> = project
            .shown(at)
            .iter()
            .map(|it| {
                let other = |seen: &Seen| json!({ "clip": seen.clip.id, "at": number(seen.at) });
                let transition = it.transition.as_ref().map(|change| {
                    let before = match &change.side {
                        Side::Enters(before) => before.as_ref().map(other),
                        Side::Leaves => None,
                    };
                    json!({
                        "kind": change.by.kind,
                        "progress": number(change.progress as f64),
                        "since": number(change.since),
                        "leaves": change.side == Side::Leaves,
                        "before": before,
                    })
                });
                json!({ "clip": it.layer.clip.id, "at": number(it.layer.at), "transition": transition })
            })
            .collect();
        json!({ "at": at, "shown": shown })
    });
    let moments = moments.collect();
    (project, moments)
}

fn all() -> Value {
    let (project, moments) = scene();
    json!({
        "about": "Made by tests/preview.rs. The rules are in PREVIEW.md.",
        "eases": eases(),
        "animated": animated(),
        "places": places(),
        "sources": sources(),
        "scene": { "length": number(project.length()), "project": project, "moments": moments },
    })
}

#[test]
fn the_shared_values_are_up_to_date() {
    let now = all();
    if std::env::var_os("UPDATE_PREVIEW").is_some() {
        std::fs::write(FILE, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
    }
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    // Through text, because that rounds numbers the same way on both sides.
    let now: Value = serde_json::from_str(&now.to_string()).unwrap();
    for part in ["eases", "animated", "places", "sources", "scene"] {
        assert_eq!(
            saved[part], now[part],
            "{part} differ, see the comment at the top of this test"
        );
    }
}
