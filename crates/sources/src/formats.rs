//! Chooses among the files that yt-dlp lists for a video. It could do that itself, but without FFmpeg it
//! never takes picture and sound apart from each other.

use serde_json::Value;

use crate::quality::{Codec, Quality, MAX_VIDEO_BYTES};
use crate::SourceError;

/// What to ask yt-dlp for.
#[derive(Debug, PartialEq)]
pub(crate) struct Choice {
    pub picture: Format,
    /// `None` if the picture brings its sound along, or if there is none.
    pub sound: Option<Format>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Format {
    pub id: String,
    pub bytes: Option<u64>,
}

struct Listed<'a> {
    value: &'a Value,
    bytes: Option<u64>,
}

impl<'a> Listed<'a> {
    fn new(value: &'a Value) -> Option<Self> {
        let size = |key: &str| value[key].as_f64().map(|bytes| bytes as u64);
        let bytes = size("filesize").or_else(|| size("filesize_approx"));
        let is_protected = value["has_drm"] == true;
        let is_storyboard = value["protocol"] == "mhtml";
        let fits = bytes.is_none_or(|bytes| bytes <= MAX_VIDEO_BYTES);
        (fits && !is_protected && !is_storyboard).then_some(Self { value, bytes })
    }

    /// Only `none` means that there is none. Many sites do not say.
    fn has(&self, key: &str) -> bool {
        self.value[key] != "none"
    }

    fn number(&self, key: &str) -> f64 {
        self.value[key].as_f64().unwrap_or(0.0)
    }

    fn text(&self, key: &str) -> &str {
        self.value[key].as_str().unwrap_or("")
    }

    fn is_dubbed(&self) -> bool {
        self.number("language_preference") < 0.0
    }

    /// Whole files arrive faster than those that come in pieces.
    fn is_in_pieces(&self) -> bool {
        !self.text("protocol").starts_with("http") || self.text("protocol").contains("dash")
    }

    fn quality(&self) -> Quality {
        let range = self.text("dynamic_range");
        Quality {
            codec: match (self.text("vcodec"), self.text("ext")) {
                // Sites that do not say it have the one that plays everywhere.
                ("", "mp4") => Codec::H264,
                (codec, _) => Codec::named(codec),
            },
            width: self.number("width") as u64,
            height: self.number("height") as u64,
            fps: self.number("fps").round() as u64,
            bitrate: self.number("tbr") as u64,
            in_pieces: self.is_in_pieces(),
            hdr: !range.is_empty() && range != "SDR",
        }
    }

    fn format(&self) -> Option<Format> {
        Some(Format {
            id: self.value["format_id"].as_str()?.to_owned(),
            bytes: self.bytes,
        })
    }
}

pub(crate) fn choose(info: &Value, max_height: u32) -> Result<Choice, SourceError> {
    if info["is_live"] == true || info["live_status"] == "is_upcoming" {
        return Err(SourceError::Unsupported("live streams".into()));
    }
    let formats = info["formats"].as_array().map_or(&[][..], Vec::as_slice);
    let formats: Vec<_> = formats.iter().filter_map(Listed::new).collect();
    let picture = formats
        .iter()
        .filter(|format| format.has("vcodec"))
        .min_by_key(|format| {
            // Watermarks and other flaws count below zero.
            let is_flawed = format.number("preference") < 0.0;
            let quality = format.quality();
            (is_flawed, format.is_dubbed(), quality.rank(max_height))
        });
    let no_video = || SourceError::Unsupported("no video here".into());
    let picture = picture.ok_or_else(no_video)?;
    let sound = formats
        .iter()
        .filter(|format| !format.has("vcodec") && format.has("acodec"))
        .min_by_key(|format| {
            // What MP4 files usually have comes first.
            let is_other =
                !format.text("acodec").starts_with("mp4a") && format.text("ext") != "m4a";
            let bitrate = format.number("abr").max(format.number("tbr")) as u64;
            let order = std::cmp::Reverse(bitrate);
            (format.is_dubbed(), is_other, format.is_in_pieces(), order)
        });
    Ok(Choice {
        sound: match sound {
            Some(sound) if !picture.has("acodec") => sound.format(),
            _ => None,
        },
        picture: picture.format().ok_or_else(no_video)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chosen(formats: Value, max_height: u32) -> (String, Option<String>) {
        let choice = choose(&json!({ "formats": formats }), max_height).unwrap();
        (choice.picture.id, choice.sound.map(|sound| sound.id))
    }

    fn picture(id: &str, codec: &str, height: u64, acodec: &str) -> Value {
        json!({ "format_id": id, "vcodec": codec, "acodec": acodec, "width": height * 2,
                "height": height, "ext": "mp4", "protocol": "https", "tbr": 1000.0 })
    }

    fn sound(id: &str, codec: &str, abr: f64) -> Value {
        json!({ "format_id": id, "vcodec": "none", "acodec": codec, "abr": abr,
                "ext": "x", "protocol": "https" })
    }

    #[test]
    fn takes_picture_and_sound_apart_only_if_needed() {
        let formats = json!([
            sound("opus", "opus", 160.0),
            sound("low", "mp4a.40.2", 48.0),
            sound("high", "mp4a.40.2", 128.0),
            picture("whole", "avc1", 360, "mp4a.40.2"),
            picture("large", "avc1", 1080, "none"),
            picture("huge", "vp9", 2160, "none"),
        ]);
        let high = Some("high".to_owned());
        assert_eq!(
            chosen(formats.clone(), 1080),
            ("large".into(), high.clone())
        );
        assert_eq!(chosen(formats.clone(), 4320), ("huge".into(), high));
        assert_eq!(chosen(formats, 360), ("whole".into(), None));
        let silent = json!([picture("silent", "avc1", 720, "none")]);
        assert_eq!(chosen(silent, 1080), ("silent".into(), None));
    }

    #[test]
    fn leaves_out_flawed_and_unusable_files() {
        let mut marked = picture("marked", "h264", 1080, "aac");
        marked["preference"] = json!(-2);
        let mut huge = picture("too large", "h264", 1080, "aac");
        huge["filesize"] = json!(MAX_VIDEO_BYTES + 1);
        let mut pieces = picture("pieces", "h264", 720, "aac");
        pieces["protocol"] = "m3u8_native".into();
        pieces["tbr"] = json!(2000);
        let mut clean = picture("clean", "h264", 720, "aac");
        clean["vcodec"] = Value::Null;
        let formats = json!([marked, huge, pieces, clean]);
        assert_eq!(chosen(formats, 1080).0, "clean");
        // Files of unknown size and kind are better than none.
        let unknown = json!([{ "format_id": "0", "ext": "mp4", "protocol": "https" }]);
        assert_eq!(chosen(unknown, 1080), ("0".into(), None));
    }

    #[test]
    fn says_why_there_is_nothing() {
        let error = |info: Value| choose(&info, 1080).err();
        let unsupported = |what: &str| Some(SourceError::Unsupported(what.into()));
        assert_eq!(
            error(json!({ "is_live": true })),
            unsupported("live streams")
        );
        let song = json!({ "formats": [sound("song", "mp3", 128.0)] });
        assert_eq!(error(song), unsupported("no video here"));
    }
}
