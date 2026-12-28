//! What is seen at one moment. `PREVIEW.md` has the same rules in words, and `tests/data` has values to check
//! another implementation against.

use crate::*;
use snapclutch_dsp::EffectConfig;

/// Two moments closer than this are the same. Far shorter than a frame.
pub(crate) const CLOSE: f64 = 1e-4;

/// One picture track at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown<'a> {
    pub layer: Seen<'a>,
    pub transition: Option<Change<'a>>,
}

/// A clip at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen<'a> {
    pub clip: &'a PictureClip,
    /// Seconds after the start of the clip. During a transition it can be beyond the end.
    pub at: f64,
}

/// A transition that is under way.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<'a> {
    pub by: &'a Transition,
    /// Eased, so it can leave 0 to 1 for a moment.
    pub progress: f32,
    /// Seconds since it began.
    pub since: f64,
    pub side: Side<'a>,
}

/// What is on the other side of a transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side<'a> {
    /// The clip comes in, after another one or out of nothing.
    Enters(Option<Seen<'a>>),
    /// The clip leaves, and nothing follows.
    Leaves,
}

impl Project {
    /// Where the last clip ends. Adjust clips alone do not make a project longer.
    pub fn length(&self) -> f64 {
        let pictures = self
            .pictures
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.content != Content::Adjust)
            .map(PictureClip::end);
        let sounds = self.sounds.iter().flat_map(|track| &track.clips);
        pictures
            .chain(sounds.map(|clip| clip.end()))
            .fold(0.0, f64::max)
    }

    pub fn media(&self, id: &str) -> Option<&Media> {
        self.media.iter().find(|media| media.id == id)
    }

    /// From the bottom to the top.
    pub fn shown(&self, at: f64) -> Vec<Shown<'_>> {
        let tracks = self.pictures.iter().filter(|track| !track.hidden);
        tracks.filter_map(|track| track.shown(at)).collect()
    }
}

impl PictureTrack {
    /// A track shows one clip at a time, the one that began last. Only a transition shows two.
    pub fn shown(&self, at: f64) -> Option<Shown<'_>> {
        let (index, clip) = self.current(self.clips.len(), at)?;
        let local = at - clip.start;
        let layer = Seen {
            clip,
            at: local.max(0.0),
        };
        let (enter, leave) = clip.transition_lengths();
        if let Some(by) = clip.enter.as_ref().filter(|_| local < enter - CLOSE) {
            // What was seen right before this clip goes on, even if it was cut there.
            let before = self.current(index, clip.start - 2.0 * CLOSE);
            let change = Change {
                by,
                progress: by.ease.at(local / enter) as f32,
                since: local.max(0.0),
                side: Side::Enters(before.map(|(_, clip)| Seen {
                    clip,
                    at: at - clip.start,
                })),
            };
            return Some(Shown {
                layer,
                transition: Some(change),
            });
        }
        let since = local - (clip.length - leave);
        if let Some(by) = clip
            .leave
            .as_ref()
            .filter(|_| leave > 0.0 && since > -CLOSE)
        {
            if !self.is_followed(index) {
                let change = Change {
                    by,
                    progress: by.ease.at(since / leave) as f32,
                    since: since.max(0.0),
                    side: Side::Leaves,
                };
                return Some(Shown {
                    layer,
                    transition: Some(change),
                });
            }
        }
        Some(Shown {
            layer,
            transition: None,
        })
    }

    /// The clip among the first `count` that began last and is still there.
    fn current(&self, count: usize, at: f64) -> Option<(usize, &PictureClip)> {
        let begun = self.clips[..count].partition_point(|clip| clip.start <= at + CLOSE);
        let clips = self.clips[..begun].iter().enumerate().rev();
        clips.into_iter().find(|(_, clip)| clip.end() > at + CLOSE)
    }

    /// Whether another clip comes in with a transition at the end of this one, and so takes its place.
    fn is_followed(&self, index: usize) -> bool {
        let end = self.clips[index].end();
        let later = self.clips[index + 1..].iter();
        later
            .take_while(|clip| clip.start <= end + CLOSE)
            .any(|clip| clip.enter.is_some())
    }
}

impl PictureClip {
    pub fn end(&self) -> f64 {
        self.start + self.length
    }

    /// Transitions never overlap within a clip. The first one comes first.
    pub fn transition_lengths(&self) -> (f64, f64) {
        let length = |it: &Option<Transition>| it.as_ref().map_or(0.0, |it| it.length);
        let enter = length(&self.enter).min(self.length);
        (enter, length(&self.leave).min(self.length - enter))
    }

    /// Seconds in the source that are shown `at` seconds after the start of the clip. A source without a
    /// known duration has none that is too late. Reversed clips show the picture that ends at this moment.
    pub fn source_time(&self, at: f64, duration: f64) -> f64 {
        let time = if self.freeze {
            self.from
        } else if self.reverse {
            self.from + (self.length - at) * self.speed
        } else {
            self.from + at * self.speed
        };
        let last = if duration > 0.0 { duration } else { f64::MAX };
        time.clamp(0.0, last)
    }

    /// The same as the number of a picture in a source with this frame rate.
    pub fn source_frame(&self, at: f64, duration: f64, fps: f64) -> u64 {
        let frame = self.source_time(at, duration) * fps;
        let last = if duration > 0.0 {
            (duration * fps - CLOSE * fps).floor().max(0.0)
        } else {
            f64::MAX
        };
        // Times that were rounded on their way still mean the same picture.
        let frame = if self.reverse && !self.freeze {
            (frame - CLOSE * fps).ceil() - 1.0
        } else {
            (frame + CLOSE * fps).floor()
        };
        frame.clamp(0.0, last) as u64
    }
}

impl PictureEffect {
    /// The numbers for the shader, in the order of the catalog. `None` for effects that are switched off or
    /// that this version does not know.
    pub fn values(&self, at: f64) -> Option<(&'static ShaderSpec, [f32; MOST_PARAMS])> {
        let spec = picture_effect(&self.kind).filter(|_| self.enabled)?;
        let mut values = [0.0; MOST_PARAMS];
        for (value, param) in values.iter_mut().zip(spec.params) {
            *value = self.params.get(param.id).map_or(param.default, |animated| {
                let raw = if param.unit == "color" {
                    animated.color_at(at)
                } else {
                    animated.at(at)
                };
                ShaderSpec::sanitize(param, raw)
            });
        }
        Some((spec, values))
    }
}

impl Transition {
    /// A kind that this version does not know becomes a cross fade.
    pub fn values(&self) -> (&'static ShaderSpec, [f32; MOST_PARAMS]) {
        let spec = transition(&self.kind).unwrap_or(&transition_catalog()[0]);
        let mut values = [0.0; MOST_PARAMS];
        for (value, param) in values.iter_mut().zip(spec.params) {
            let raw = self.params.get(param.id).copied().unwrap_or(param.default);
            *value = ShaderSpec::sanitize(param, raw);
        }
        (spec, values)
    }
}

impl Project {
    /// Starts a project from a clip of the library: one picture and one sound for each track of the
    /// recording, all with the same link.
    pub fn from_clip(clip: &snapclutch_core::Clip, id: &str) -> Self {
        const MEDIA: &str = "m1";
        const LINK: &str = "l1";
        let is_still = clip.duration <= 0.0;
        let length = if is_still {
            STILL_LENGTH
        } else {
            clip.duration
        };
        let picture = PictureClip {
            id: "p1".into(),
            link: Some(LINK.into()),
            name: clip.title.clone(),
            content: Content::Media {
                media: MEDIA.into(),
            },
            length,
            ..Default::default()
        };
        let sounds = clip
            .tracks
            .iter()
            .enumerate()
            .map(|(at, track)| snapclutch_studio::Track {
                id: format!("ts{}", at + 1),
                name: track.name.clone(),
                color: at as u8,
                clips: vec![snapclutch_studio::Clip {
                    id: format!("s{}", at + 1),
                    link: Some(LINK.into()),
                    name: track.name.clone(),
                    media: format!("{MEDIA}.{}", track.index),
                    length,
                    ..Default::default()
                }],
                ..Default::default()
            });
        let streams = clip
            .tracks
            .iter()
            .map(|track| track.index + 1)
            .max()
            .unwrap_or(0);
        let name_of = |stream: u32| {
            let track = clip.tracks.iter().find(|track| track.index == stream);
            track.map_or(String::new(), |track| track.name.clone())
        };
        let mut project = Self {
            id: id.into(),
            name: clip.title.clone(),
            clip: Some(clip.id.clone()),
            canvas: Canvas {
                width: if clip.width > 0 { clip.width } else { 1920 },
                height: if clip.height > 0 { clip.height } else { 1080 },
                fps: if clip.fps > 0.0 { clip.fps } else { 60.0 },
                ..Default::default()
            },
            pictures: vec![PictureTrack {
                id: "tp1".into(),
                clips: vec![picture],
                ..Default::default()
            }],
            sounds: sounds.collect(),
            media: vec![Media {
                id: MEDIA.into(),
                name: clip.title.clone(),
                path: clip.path.clone(),
                clip: Some(clip.id.clone()),
                kind: if is_still { "image" } else { "video" }.into(),
                duration: clip.duration,
                width: clip.width,
                height: clip.height,
                fps: clip.fps,
                sounds: (0..streams).map(name_of).collect(),
            }],
            markers: clip.markers.clone(),
            ..Default::default()
        };
        project.tidy();
        project
    }

    /// The side of the project that is heard, for the mixer.
    pub fn sound_project(&self) -> snapclutch_studio::Project {
        let media = self.media.iter().flat_map(|media| {
            media
                .sounds
                .iter()
                .enumerate()
                .map(|(stream, name)| snapclutch_studio::Media {
                    id: format!("{}.{stream}", media.id),
                    name: name.clone(),
                    ext: "pcm".into(),
                    duration: media.duration,
                })
        });
        let effects: Vec<EffectConfig> = self.effects.clone();
        let mut sound = snapclutch_studio::Project {
            id: self.id.clone(),
            name: self.name.clone(),
            sound: None,
            tracks: self.sounds.clone(),
            media: media.collect(),
            volume: self.volume,
            effects,
            tempo: self.tempo,
        };
        sound.tidy();
        sound
    }
}

/// Seconds that a still picture is shown for at first.
const STILL_LENGTH: f64 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(id: &str, start: f64, length: f64) -> PictureClip {
        PictureClip {
            id: id.into(),
            content: Content::Solid {
                color: "#ffffff".into(),
            },
            start,
            length,
            ..Default::default()
        }
    }

    fn fade(length: f64) -> Option<Transition> {
        Some(Transition {
            kind: "fade".into(),
            length,
            ease: Ease::Linear,
            params: Default::default(),
        })
    }

    fn track(clips: Vec<PictureClip>) -> PictureTrack {
        PictureTrack {
            clips,
            ..Default::default()
        }
    }

    #[test]
    fn the_clip_that_began_last_is_seen() {
        let track = track(vec![clip("a", 0.0, 10.0), clip("b", 2.0, 1.0)]);
        let id = |at| track.shown(at).map(|shown| shown.layer.clip.id.as_str());
        assert_eq!(
            [id(1.0), id(2.0), id(2.999), id(3.0), id(10.0)],
            [Some("a"), Some("b"), Some("b"), Some("a"), None]
        );
    }

    #[test]
    fn a_transition_at_a_cut_lets_the_first_clip_go_on() {
        let mut second = clip("b", 2.0, 3.0);
        second.enter = fade(1.0);
        let track = track(vec![clip("a", 0.0, 2.0), second]);
        let shown = track.shown(2.25).unwrap();
        assert_eq!(shown.layer.clip.id, "b");
        let change = shown.transition.unwrap();
        assert!((change.progress - 0.25).abs() < 1e-6);
        let Side::Enters(Some(before)) = change.side else {
            panic!()
        };
        assert_eq!((before.clip.id.as_str(), before.at), ("a", 2.25));
        assert_eq!(track.shown(3.0).unwrap().transition, None);
    }

    #[test]
    fn a_clip_leaves_only_if_nothing_takes_its_place() {
        let mut first = clip("a", 0.0, 2.0);
        first.leave = fade(0.5);
        let mut second = clip("b", 2.0, 1.0);
        let leaving = |clips: Vec<PictureClip>| {
            track(clips)
                .shown(1.75)
                .unwrap()
                .transition
                .map(|it| it.progress)
        };
        assert_eq!(leaving(vec![first.clone(), second.clone()]), Some(0.5));
        second.enter = fade(0.5);
        assert_eq!(leaving(vec![first, second]), None);
    }

    #[test]
    fn transitions_share_a_short_clip() {
        let mut short = clip("a", 0.0, 1.0);
        short.enter = fade(0.8);
        short.leave = fade(0.8);
        let (enter, leave) = short.transition_lengths();
        assert!((enter - 0.8).abs() < 1e-9 && (leave - 0.2).abs() < 1e-9);
    }

    #[test]
    fn sources_run_at_their_speed_and_backwards() {
        let mut clip = clip("a", 0.0, 2.0);
        clip.from = 1.0;
        clip.speed = 2.0;
        assert_eq!(clip.source_frame(0.5, 60.0, 30.0), 60);
        clip.reverse = true;
        // The first picture of a reversed clip is the last one of its stretch.
        assert_eq!(clip.source_frame(0.0, 60.0, 30.0), 149);
        assert_eq!(clip.source_frame(1.0 / 60.0, 60.0, 30.0), 148);
        clip.freeze = true;
        assert_eq!(clip.source_frame(1.9, 60.0, 30.0), 30);
        clip.freeze = false;
        clip.reverse = false;
        assert_eq!(clip.source_frame(100.0, 5.0, 30.0), 149);
    }

    #[test]
    fn a_recording_becomes_one_picture_and_its_sounds() {
        let names = ["Game", "Mic", "Chat"];
        let recording = snapclutch_core::Clip {
            id: "c".into(),
            title: "Ace".into(),
            duration: 12.0,
            width: 2560,
            height: 1440,
            fps: 60.0,
            tracks: (0..3)
                .map(|index| snapclutch_core::TrackInfo {
                    index,
                    role: None,
                    name: names[index as usize].into(),
                })
                .collect(),
            ..Default::default()
        };
        let project = Project::from_clip(&recording, "x");
        assert_eq!(project.length(), 12.0);
        assert_eq!(project.pictures[0].clips.len(), 1);
        let link = &project.pictures[0].clips[0].link;
        assert!(link.is_some());
        let media: Vec<_> = project
            .sounds
            .iter()
            .map(|track| track.clips[0].media.as_str())
            .collect();
        assert_eq!(media, ["m1.0", "m1.1", "m1.2"]);
        assert!(project
            .sounds
            .iter()
            .all(|track| &track.clips[0].link == link));
        let sound = project.sound_project();
        assert_eq!(sound.media[1].id, "m1.1");
        assert_eq!(sound.length(), 12.0);
    }
}
