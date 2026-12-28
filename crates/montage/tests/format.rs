//! Saved projects: nothing gets lost, and nothing that is broken does any harm.

use snapclutch_montage::*;

fn rich() -> Project {
    let mut project = Project::from_clip(
        &snapclutch_core::Clip {
            id: "c1".into(),
            title: "Clutch".into(),
            path: "D:/clips/a b.mp4".into(),
            duration: 20.0,
            width: 1920,
            height: 1080,
            fps: 59.94,
            tracks: vec![snapclutch_core::TrackInfo {
                index: 0,
                role: None,
                name: "Game".into(),
            }],
            markers: vec![snapclutch_core::Marker {
                at: 3.0,
                label: "kill".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        "p1",
    );
    let clip = &mut project.pictures[0].clips[0];
    clip.x = Animated::keyed([(0.0, 0.2, Ease::Back), (1.5, 0.8, Ease::Elastic)]);
    clip.blend = Blend::SoftLight;
    clip.effects = picture_presets()
        .into_iter()
        .flat_map(|preset| preset.effects)
        .take(20)
        .collect();
    clip.enter = Some(Transition {
        kind: "slide".into(),
        length: 0.5,
        ease: Ease::Out,
        params: [("side".to_owned(), 2.0)].into(),
    });
    project.pictures.push(PictureTrack {
        id: "tt".into(),
        clips: vec![PictureClip {
            id: "text".into(),
            content: Content::Text(Text {
                text: "ACE ✨".into(),
                box_color: Some("#112233".into()),
                ..Default::default()
            }),
            length: 3.0,
            ..Default::default()
        }],
        ..Default::default()
    });
    project.tempo = Some(snapclutch_studio::Tempo {
        bpm: 128.0,
        start: 0.25,
    });
    project.canvas.blur = 0.8;
    project.tidy();
    project
}

#[test]
fn a_project_survives_saving() {
    let project = rich();
    let json = serde_json::to_string(&project).unwrap();
    assert_eq!(Project::read(&json).unwrap(), project);
}

#[test]
fn tidying_twice_changes_nothing() {
    let once = rich();
    let mut twice = once.clone();
    twice.tidy();
    assert_eq!(once, twice);
}

#[test]
fn fields_that_did_not_exist_yet_take_their_default() {
    let project = Project::read(
        r##"{"name":"old","pictures":[{"clips":[{"content":{"type":"solid","color":"#fff"},"length":2,
            "enter":{"kind":"fade","length":1}}]}]}"##,
    )
    .unwrap();
    let clip = &project.pictures[0].clips[0];
    assert_eq!(clip.enter.as_ref().unwrap().ease, Ease::InOut);
    assert_eq!((clip.speed, clip.scale.value), (1.0, 1.0));
    assert!(!clip.id.is_empty());
    assert_eq!(project.version, VERSION);
}

#[test]
fn one_broken_part_does_not_take_the_rest_with_it() {
    let project = Project::read(
        r##"{"canvas":{"width":"wide"},"volume":"loud","tempo":{"bpm":"fast"},"markers":[{"at":1},7],"media":[{"id":"m"},{"id":5}],
            "effects":[{"nonsense":1}],
            "pictures":[{"clips":[
              {"id":"good","content":{"type":"adjust"},"length":1,"effects":[{"kind":"blur"},{"kind":3}],"enter":"yes"},
              {"id":"bad","content":{"type":"hologram"},"length":1},
              {"id":"worse","length":"long"}]}, "not a track"],
            "sounds":[{"clips":[{"id":"s","media":"m.0","length":2},{"start":[]}]}]}"##,
    )
    .unwrap();
    assert_eq!(project.pictures.len(), 1);
    let clips = &project.pictures[0].clips;
    assert_eq!(clips.len(), 1);
    assert_eq!((clips[0].id.as_str(), clips[0].effects.len()), ("good", 1));
    assert_eq!(clips[0].enter, None);
    assert_eq!(project.sounds[0].clips.len(), 1);
    assert_eq!((project.media.len(), project.markers.len()), (1, 1));
    assert_eq!(project.canvas, Canvas::default());
    assert_eq!(project.tempo, None);
}

#[test]
fn odd_numbers_are_put_right() {
    let mut project = rich();
    let clip = &mut project.pictures[0].clips[0];
    clip.start = f64::NAN;
    clip.length = f64::INFINITY;
    clip.speed = -4.0;
    clip.crop = [0.9, f32::NAN, 0.9, 5.0];
    clip.scale = Animated::keyed([
        (2.0, 1.0, Ease::Linear),
        (f64::NAN, 1.0, Ease::Linear),
        (1.0, -9.0, Ease::Linear),
    ]);
    let clip = clip.clone();
    project.pictures[0].clips.push(clip);
    project.canvas = Canvas {
        width: 3,
        height: 1_000_001,
        fps: f32::NAN,
        background: "sky".into(),
        blur: 7.0,
    };
    project.tidy();
    assert_eq!((project.canvas.width, project.canvas.height), (16, 8192));
    assert_eq!(
        (project.canvas.fps, project.canvas.background.as_str()),
        (60.0, "#000000")
    );
    assert_eq!(project.canvas.blur, 1.0);
    // A length that is no number is none at all.
    assert!(project.pictures[0].clips.is_empty());

    let mut project = rich();
    let clip = &mut project.pictures[0].clips[0];
    clip.crop = [0.9, f32::NAN, 0.9, 5.0];
    clip.scale = Animated::keyed([
        (2.0, 1.0, Ease::Linear),
        (f64::NAN, 1.0, Ease::Linear),
        (1.0, -9.0, Ease::Linear),
    ]);
    let clip = clip.clone();
    project.pictures[0].clips.push(clip);
    project.tidy();
    let clips = &project.pictures[0].clips;
    assert_ne!(clips[0].id, clips[1].id);
    let [left, top, right, bottom] = clips[0].crop;
    assert!(left + right < 1.0 && top == 0.0 && bottom < 1.0);
    let keys: Vec<_> = clips[0]
        .scale
        .keys
        .iter()
        .map(|key| (key.at, key.value))
        .collect();
    assert_eq!(keys, [(1.0, 0.0), (2.0, 1.0)]);
}

#[test]
fn what_is_no_project_is_an_error() {
    for text in ["", "[]", "null", "{", "\"text\""] {
        assert!(
            matches!(Project::read(text), Err(ReadError::Broken(_))),
            "{text}"
        );
    }
    assert!(matches!(
        Project::read(r#"{"version":999}"#),
        Err(ReadError::TooNew(999))
    ));
}
