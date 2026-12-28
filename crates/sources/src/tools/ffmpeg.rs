//! FFmpeg, which everything but downloading needs: joining, converting and reading videos.
//!
//! The one we build ourselves is small and has what the editor asks for. One that is already on the
//! computer will do as well if it is not too old.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::install::{parse, unpack, verify, Update};
use super::{newest, system, Tool, Tools};
use crate::net::Http;
use crate::{process, SourceError};

/// Names the folder too. Raise it with every new build, and fill in all of [`FILES`].
const VERSION: &str = "8.1.4";
const RELEASE: &str = "https://github.com/Maxi23-1/snapclutch/releases/download/ffmpeg-8.1.4";
/// System, processor, published file and its SHA-256. Each is a zip with nothing but the program in it.
/// Other systems use the one that they have, if it can do enough.
const FILES: [(&str, &str, &str, &str); 4] = [
    (
        "windows",
        "x86_64",
        "ffmpeg-windows-x86_64.zip",
        "31ac24f3afe20f7aaf3f9d48ed816e0db4327885d39d105875435acc968c659d",
    ),
    (
        "macos",
        "x86_64",
        "ffmpeg-macos-x86_64.zip",
        "23298508c4b679a89a52267955cae3c976ac143d7a7130c3df030bdf3037d3ea",
    ),
    (
        "macos",
        "aarch64",
        "ffmpeg-macos-aarch64.zip",
        "b147762fe837507e9858d60b2e88522c6160976362af2c18de57856733a84a00",
    ),
    (
        "linux",
        "x86_64",
        "ffmpeg-linux-x86_64.zip",
        "cb9a9d744103d0cfb3ac23b7ef1ac07f57296b6c5b5597e9c254a49065671900",
    ),
];
const MAX_BYTES: u64 = 50 * 1024 * 1024;

#[cfg(windows)]
const PROGRAM: &str = "ffmpeg.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "ffmpeg";

/// For people who build FFmpeg or Snapclutch themselves.
const LOCAL: &str = "SNAPCLUTCH_FFMPEG";
/// Of the ones that others installed.
const OLDEST: u64 = 7;
const ENCODERS: [&str; 2] = ["libx264", "aac"];
/// Judges the quality while a wanted size is searched.
const FILTER: &str = "libvmaf";
const ANSWER_TIME: Duration = Duration::from_secs(20);

/// The published file for this system and its checksum.
fn published() -> Option<(&'static str, &'static str)> {
    use std::env::consts::{ARCH, OS};
    let mut files = FILES.iter();
    let (_, _, file, hash) = files.find(|(os, arch, ..)| (*os, *arch) == (OS, ARCH))?;
    Some((file, hash))
}

/// The one that a variable names, then ours, then one that belongs to the system.
pub(super) async fn find(root: &Path) -> Option<Tool> {
    if let Some(path) = std::env::var_os(LOCAL).map(PathBuf::from) {
        if let Some(version) = version_of(&path).await {
            return Some(Tool { path, version });
        }
    }
    if let Some(tool) = newest(&root.join("ffmpeg"), PROGRAM) {
        return Some(tool);
    }
    let path = system::on_path("ffmpeg")?;
    let version = version_of(&path).await?;
    (is_recent(&version) && can_do_enough(&path).await).then_some(Tool { path, version })
}

impl Tools {
    /// Installs or updates our FFmpeg and answers with the one to use. While there is none for this
    /// system, that is the one that was there already.
    pub async fn install_ffmpeg(
        &self,
        http: &Http,
        progress: &(dyn Fn(f32) + Send + Sync),
    ) -> Result<PathBuf, SourceError> {
        let _one_at_a_time = self.installing.lock().await;
        let Some((file, hash)) = published() else {
            let missing = || SourceError::Unsupported("FFmpeg for this system".into());
            return self
                .ffmpeg()
                .await
                .map(|tool| tool.path)
                .ok_or_else(missing);
        };
        if let Some(update) = Update::new(self.root.join("ffmpeg"), VERSION, PROGRAM)? {
            let archive = update.staging.join("download.zip");
            let answer = http.open(&parse(&format!("{RELEASE}/{file}"))?).await?;
            verify(&answer.save(&archive, MAX_BYTES, progress).await?, hash)?;
            set_up(update, archive).await?;
        }
        *self.lock() = None;
        progress(1.0);
        let tool = self.ffmpeg().await;
        tool.map(|tool| tool.path).ok_or(SourceError::NeedsTools)
    }
}

async fn set_up(update: Update, archive: PathBuf) -> Result<(), SourceError> {
    let staging = update.staging.clone();
    tokio::task::spawn_blocking(move || unpack(&archive, &staging))
        .await
        .map_err(|error| SourceError::Io(error.to_string()))??;
    let program = update.staging.join(PROGRAM);
    make_executable(&program)?;
    if version_of(&program).await.is_none() {
        return Err(SourceError::Other("FFmpeg does not run".into()));
    }
    update.settle().await
}

/// Not every zip remembers it.
fn make_executable(program: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(program, fs::Permissions::from_mode(0o755))?;
    }
    fs::metadata(program).map(drop)
}

async fn lines_of(program: &Path, arguments: &[&str]) -> Option<Vec<String>> {
    let mut lines = Vec::new();
    let mut keep = |line: &str| {
        lines.push(line.to_owned());
        Ok(())
    };
    let finished = process::run(program, arguments, ANSWER_TIME, &mut keep).await;
    finished.ok()?.success.then_some(lines)
}

async fn version_of(program: &Path) -> Option<String> {
    parse_version(lines_of(program, &["-version"]).await?.first()?)
}

/// From "ffmpeg version n8.0-12-g1a2b Copyright", as people build it in many ways.
fn parse_version(line: &str) -> Option<String> {
    let version = line.strip_prefix("ffmpeg version ")?;
    version.split_whitespace().next().map(str::to_owned)
}

fn is_recent(version: &str) -> bool {
    let number = version.trim_start_matches(['n', 'v']);
    let major = number.split(|c: char| !c.is_ascii_digit()).next();
    match major.and_then(|major| major.parse::<u64>().ok()) {
        // Builds of the day are called after the date.
        Some(major) => major >= OLDEST,
        // Or "N-121000-g1a2b". FFmpeg 7 came with number 114000.
        None => {
            let count = version
                .strip_prefix("N-")
                .and_then(|it| it.split('-').next());
            count.is_some_and(|count| count.parse::<u64>().is_ok_and(|count| count >= 114_000))
        }
    }
}

async fn can_do_enough(program: &Path) -> bool {
    let encoders = names_of(program, "-encoders").await;
    ENCODERS
        .iter()
        .all(|one| encoders.iter().any(|it| it == one))
        && names_of(program, "-filters")
            .await
            .iter()
            .any(|it| it == FILTER)
}

/// The second word of each line, as in " V....D libx264  ...".
async fn names_of(program: &Path, list: &str) -> Vec<String> {
    let lines = lines_of(program, &["-hide_banner", list]).await;
    let lines = lines.unwrap_or_default();
    let names = lines
        .iter()
        .filter_map(|line| line.split_whitespace().nth(1));
    names.map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn judges_versions() {
        let version = |line| parse_version(line).unwrap();
        let full = version("ffmpeg version 8.0-full_build-www.gyan.dev Copyright (c) 2000-2025");
        assert_eq!(full, "8.0-full_build-www.gyan.dev");
        assert_eq!(parse_version("something else"), None);
        for recent in [
            &full,
            "n7.1.1",
            "7.0",
            "2026-01-02-git-1a2b",
            "N-121000-g1a2b",
        ] {
            assert!(is_recent(recent), "{recent}");
        }
        for old in ["4.4.2-0ubuntu0.22.04.1", "n6.1", "N-90000-g1a2b", "", "git"] {
            assert!(!is_recent(old), "{old}");
        }
    }

    #[test]
    fn the_table_is_complete() {
        for (os, arch, file, hash) in FILES {
            assert!(file.contains(os) && file.contains(arch) && file.ends_with(".zip"));
            let is_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
            assert!(is_hash, "{file}");
        }
        assert!(super::super::parse_version(VERSION).is_some());
    }

    /// The way of a real download, but with a program that is not one.
    #[test]
    fn a_broken_program_is_not_installed() {
        use std::io::Write;
        let dir = TempDir::new("ffmpeg");
        let folder = dir.path().join("ffmpeg");
        let update = Update::new(folder.clone(), VERSION, PROGRAM)
            .unwrap()
            .unwrap();
        let archive = update.staging.join("download.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(PROGRAM, options).unwrap();
        zip.write_all(b"not a program").unwrap();
        zip.finish().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert!(runtime.block_on(set_up(update, archive)).is_err());
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    }
}
