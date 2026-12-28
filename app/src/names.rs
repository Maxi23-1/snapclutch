//! File names from the pattern in the settings, good on every system.

use crate::clock::Clock;
use std::path::{Path, PathBuf};

/// Letters. Together with a folder and an extension this stays below what Windows takes.
const LONGEST: usize = 110;
/// macOS and Linux count bytes, of which a letter can have four, and take 255 of them. The rest is for a number and
/// what an unfinished file has at its end.
const MOST_BYTES: usize = if cfg!(windows) { LONGEST * 4 } else { 220 };
pub const PATTERN: &str = "{game} {date} {time}";

/// The front of a name that has at most so many bytes, without half a letter.
fn cut(name: &str, most: usize) -> &str {
    let mut end = most.min(name.len());
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

/// Characters no file system objects to.
pub fn safe(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|letter| match letter {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            letter if letter.is_control() => ' ',
            letter => letter,
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(LONGEST).collect();
    let name = cut(&name, MOST_BYTES).trim_matches([' ', '.']);
    // Windows still keeps these for devices, with any extension.
    let first = name.split('.').next().unwrap_or_default().to_uppercase();
    let is_device = ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str())
        || (first.len() == 4
            && (first.starts_with("COM") || first.starts_with("LPT"))
            && first.ends_with(|digit: char| digit.is_ascii_digit()));
    if is_device {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

pub struct Parts<'a> {
    pub game: &'a str,
    pub title: &'a str,
    pub clock: Clock,
}

/// `{game} {date} {time}` becomes `Portal 2 2026-12-27 17-03-22`.
pub fn fill(pattern: &str, parts: &Parts) -> String {
    let name = pattern
        .replace("{game}", &safe(parts.game))
        .replace("{title}", &safe(parts.title))
        .replace("{date}", &parts.clock.date())
        .replace("{time}", &parts.clock.time());
    let name = safe(&name);
    if name.is_empty() {
        fill(PATTERN, parts)
    } else {
        name
    }
}

/// `name.mp4`, or `name (2).mp4` if that is taken.
pub fn free_path(
    folder: &Path,
    name: &str,
    ext: &str,
    is_taken: impl Fn(&Path) -> bool,
) -> PathBuf {
    let first = folder.join(format!("{name}.{ext}"));
    if !is_taken(&first) {
        return first;
    }
    (2..)
        .map(|number| folder.join(format!("{name} ({number}).{ext}")))
        .find(|path| !is_taken(path))
        .expect("there are enough numbers")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts<'a>(game: &'a str) -> Parts<'a> {
        Parts {
            game,
            title: "My clip",
            clock: Clock {
                year: 2026,
                month: 12,
                day: 27,
                hour: 17,
                minute: 3,
                second: 22,
            },
        }
    }

    #[test]
    fn patterns_are_filled() {
        assert_eq!(
            fill(PATTERN, &parts("Portal 2")),
            "Portal 2 2026-12-27 17-03-22"
        );
        assert_eq!(
            fill("{title} ({game})", &parts("Halo: Infinite?")),
            "My clip (Halo Infinite)"
        );
        // A pattern of nothing falls back to the usual one.
        assert_eq!(fill("???", &parts("A")), "A 2026-12-27 17-03-22");
        assert_eq!(fill("../../{game}", &parts("A")), "A");
    }

    #[test]
    fn names_are_safe_everywhere() {
        assert_eq!(safe("a/b\\c:d*e?f\"g<h>i|j"), "a b c d e f g h i j");
        assert_eq!(safe(" .hidden. "), "hidden");
        assert_eq!(safe("con"), "_con");
        assert_eq!(safe("COM1.mp4"), "_COM1.mp4");
        assert_eq!(safe("Comet"), "Comet");
        assert_eq!(safe("tab\tand\nline"), "tab and line");
        assert!(safe(&"ä".repeat(500)).chars().count() <= LONGEST);
    }

    #[test]
    fn names_are_cut_between_letters() {
        assert_eq!(cut("short", 220), "short");
        assert_eq!(cut("日本語", 7), "日本");
        assert_eq!(cut("日本語", 9), "日本語");
        assert_eq!(cut("a🎮", 4), "a");
        assert!(safe(&"語".repeat(500)).len() <= MOST_BYTES);
    }

    #[test]
    fn taken_names_get_a_number() {
        let folder = Path::new("clips");
        let taken = [folder.join("a.mp4"), folder.join("a (2).mp4")];
        let free = |name| free_path(folder, name, "mp4", |path| taken.iter().any(|t| t == path));
        assert_eq!(free("a"), folder.join("a (3).mp4"));
        assert_eq!(free("b"), folder.join("b.mp4"));
    }
}
