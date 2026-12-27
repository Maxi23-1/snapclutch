//! Which of several versions of a video to take.

use std::cmp::Reverse;

pub(crate) const MAX_VIDEO_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// In the order that is good for editing: every computer decodes the first ones quickly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Codec {
    H264,
    Vp9,
    Av1,
    /// HEVC, which many browsers cannot show, and whatever else there is.
    Other,
}

impl Codec {
    /// From a name such as `avc1.64002A`.
    pub fn named(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        let is = |starts: &[&str]| starts.iter().any(|start| name.starts_with(start));
        if is(&["avc", "h264"]) {
            Self::H264
        } else if is(&["vp9", "vp09"]) {
            Self::Vp9
        } else if is(&["av01", "av1"]) {
            Self::Av1
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Quality {
    pub codec: Codec,
    /// 0 if nobody knows, as with all of these.
    pub width: u64,
    pub height: u64,
    pub fps: u64,
    pub bitrate: u64,
    /// Slower than one whole file, and often in a container that has to be changed.
    pub in_pieces: bool,
    /// Would have to be converted before it looks right.
    pub hdr: bool,
}

impl Quality {
    /// The best version has the lowest rank.
    pub fn rank(&self, max_height: u32) -> impl Ord + use<> {
        let max = u64::from(max_height);
        let side = match (self.width, self.height) {
            // Some sites only tell one of them.
            (0, side) | (side, 0) => side,
            (width, height) => width.min(height),
        };
        let is_over = side > max;
        // As large as allowed, or as little above it as possible.
        let distance = side.abs_diff(max);
        let is_awkward = self.hdr || self.codec == Codec::Other;
        let smoothness = (Reverse(self.fps), Reverse(self.bitrate));
        let kind = (self.codec, self.in_pieces);
        (is_over, is_awkward, distance, kind, smoothness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_what_is_large_and_easy_to_decode() {
        let version = |codec: &str, width, height, fps| Quality {
            codec: Codec::named(codec),
            width,
            height,
            fps,
            bitrate: 1000,
            in_pieces: false,
            hdr: false,
        };
        let versions = [
            version("av01.0.12M.08", 2560, 1440, 60),
            version("vp9", 2560, 1440, 60),
            version("vp9", 1920, 1080, 60),
            version("avc1.64002A", 1920, 1080, 60),
            version("avc1.64002A", 1920, 1080, 30),
            version("hev1", 1920, 1080, 60),
            version("avc1.4D401F", 854, 480, 30),
        ];
        let best = |max| {
            let ranked = (0..versions.len()).min_by_key(|i| versions[*i].rank(max));
            ranked.unwrap()
        };
        assert_eq!((best(1080), best(1440), best(2160)), (3, 1, 1));
        assert_eq!((best(720), best(240)), (6, 6));
        // An upright video is as sharp as its shorter side.
        let upright = version("h264", 1080, 1920, 30);
        assert!(upright.rank(1080) < version("h264", 720, 1280, 30).rank(1080));
        let hdr = Quality {
            hdr: true,
            ..versions[2]
        };
        assert!(versions[6].rank(1080) < hdr.rank(1080));
        assert!(versions[6].rank(1080) < versions[5].rank(1080));
    }
}
