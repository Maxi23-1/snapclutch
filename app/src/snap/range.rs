//! Byte ranges, so that a video can be played from anywhere without reading all of it.

/// Most bytes in one answer to an open range. A web view asks again for what follows, and until then
/// everything it was sent waits in memory.
const PIECE: u64 = 4 << 20;
/// The same if somebody asks for a certain range, or for everything.
const LARGEST: u64 = 64 << 20;

/// The part `from..=to` of `size` bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub from: u64,
    /// The last byte. Smaller than `from` if there is none.
    to: u64,
    size: u64,
}

impl Slice {
    /// What to send for a `Range` header. `None` if there is nothing there.
    pub fn of(header: Option<&str>, size: u64) -> Option<Self> {
        let Some(header) = header else {
            return (size > 0).then(|| Self {
                from: 0,
                to: size - 1,
                size,
            });
        };
        // Only the first one, if there are several. That is allowed, and nobody sends more.
        let range = header.trim().strip_prefix("bytes=")?.split(',').next()?;
        let (from, to) = range.trim().split_once('-')?;
        let last = size.checked_sub(1)?;
        let (from, to) = match (from.trim(), to.trim()) {
            ("", "") => return None,
            ("", tail) => {
                let tail: u64 = tail.parse().ok().filter(|tail| *tail > 0)?;
                (size.saturating_sub(tail), last)
            }
            (from, "") => {
                let from: u64 = from.parse().ok()?;
                (from, last.min(from.saturating_add(PIECE - 1)))
            }
            (from, to) => (from.parse().ok()?, last.min(to.parse().ok()?)),
        };
        let to = to.min(from.saturating_add(LARGEST - 1));
        (from <= to).then_some(Self { from, to, size })
    }

    pub fn length(self) -> u64 {
        self.to + 1 - self.from
    }

    /// For `Content-Range`.
    pub fn header(self) -> String {
        format!("bytes {}-{}/{}", self.from, self.to, self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(header: &str, size: u64) -> Option<(u64, u64)> {
        Slice::of(Some(header), size).map(|slice| (slice.from, slice.to))
    }

    #[test]
    fn ranges_are_understood() {
        assert_eq!(of("bytes=0-", 1000), Some((0, 999)));
        assert_eq!(of("bytes=10-19", 1000), Some((10, 19)));
        assert_eq!(of("bytes=10-5000", 1000), Some((10, 999)));
        assert_eq!(of("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(of("bytes=-5000", 1000), Some((0, 999)));
        assert_eq!(of("bytes=1-2, 5-6", 1000), Some((1, 2)));
        assert_eq!(Slice::of(None, 7).unwrap().length(), 7);
    }

    #[test]
    fn nonsense_is_refused() {
        for header in [
            "bytes=1000-",
            "bytes=5-2",
            "bytes=-",
            "bytes=-0",
            "bytes=a-b",
            "lines=1-2",
            "",
        ] {
            assert_eq!(of(header, 1000), None, "{header}");
        }
        assert_eq!(of("bytes=0-", 0), None);
        assert_eq!(Slice::of(None, 0), None);
        assert_eq!(of("bytes=18446744073709551615-", 10), None);
    }

    #[test]
    fn long_files_come_in_pieces() {
        let size = 1 << 32;
        assert_eq!(of("bytes=5-", size), Some((5, 5 + PIECE - 1)));
        assert_eq!(of("bytes=0-99999999999", size), Some((0, LARGEST - 1)));
    }
}
