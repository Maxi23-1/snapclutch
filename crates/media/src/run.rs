//! Starts FFmpeg, listens to it and ends it.

use crate::{leash, Cancel, Ffmpeg, MediaError, Result};
use std::cell::Cell;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// How often a cancelled job is noticed while FFmpeg says nothing.
const PATIENCE: Duration = Duration::from_millis(40);
/// The end of what FFmpeg wrote is enough to say what went wrong.
const LOG_LIMIT: usize = 256 * 1024;

/// Arguments for one call. Text and paths mix freely.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args(pub Vec<OsString>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }

    /// Several arguments, separated by spaces. Only for text that is written in the source.
    pub fn add(&mut self, words: &str) -> &mut Self {
        self.0
            .extend(words.split_ascii_whitespace().map(Into::into));
        self
    }

    pub fn one(&mut self, argument: impl Into<OsString>) -> &mut Self {
        self.0.push(argument.into());
        self
    }

    pub fn pair(&mut self, name: &str, value: impl Into<OsString>) -> &mut Self {
        self.one(name).one(value)
    }

    pub fn path(&mut self, path: &Path) -> &mut Self {
        self.one(path.as_os_str())
    }

    /// Opens `path` from `from` on, for `length` seconds if there is one.
    pub fn input(&mut self, path: &Path, from: f64, length: Option<f64>) -> &mut Self {
        if from > 0.0 {
            self.pair("-ss", seconds(from));
        }
        if let Some(length) = length {
            self.pair("-t", seconds(length));
        }
        // Files that people drop in may name others, and those must not be on another computer.
        self.add("-protocol_whitelist file,pipe -i").path(path)
    }

    pub fn join(&mut self, other: Args) -> &mut Self {
        self.0.extend(other.0);
        self
    }
}

pub fn seconds(value: f64) -> String {
    format!("{:.6}", value.max(0.0))
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// While this lives, everything that this thread starts only gets what nobody else wants.
pub struct Quiet(());

impl Quiet {
    pub fn start() -> Self {
        QUIET.set(true);
        Self(())
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        QUIET.set(false);
    }
}

/// Runs next to a game, so it must never be more important than one.
pub fn command(ffmpeg: &Ffmpeg, args: &Args) -> Command {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL: u32 = 0x4000;
        const IDLE: u32 = 0x40;
        let priority = if QUIET.get() { IDLE } else { BELOW_NORMAL };
        let mut command = Command::new(&ffmpeg.path);
        command.creation_flags(NO_WINDOW | priority);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new("nice");
        let priority = if QUIET.get() { "19" } else { "5" };
        command.args(["-n", priority]).arg(&ffmpeg.path);
        command
    };
    command.args(["-hide_banner", "-nostdin", "-y"]);
    command.args(&args.0);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

/// A running FFmpeg. It never outlives this value, or this program.
pub struct Process {
    pub child: Child,
    log: Option<JoinHandle<String>>,
}

impl Process {
    pub fn start(ffmpeg: &Ffmpeg, command: &mut Command) -> Result<Self> {
        let started = command.spawn();
        let mut child = match started {
            Ok(child) if ffmpeg.path.is_file() => child,
            Ok(mut child) => {
                // `nice` started, but there is nothing for it to run.
                let _ = child.kill();
                let _ = child.wait();
                return Err(MediaError::NeedsFfmpeg);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(MediaError::NeedsFfmpeg)
            }
            Err(error) => return Err(error.into()),
        };
        leash::hold(&child);
        let mut stderr = child.stderr.take().expect("stderr is piped");
        let log = thread::spawn(move || {
            let mut log = Vec::new();
            let mut part = [0; 4096];
            while let Ok(read @ 1..) = stderr.read(&mut part) {
                log.extend_from_slice(&part[..read]);
                if log.len() > 2 * LOG_LIMIT {
                    log.drain(..LOG_LIMIT);
                }
            }
            String::from_utf8_lossy(&log).into_owned()
        });
        Ok(Self {
            child,
            log: Some(log),
        })
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Waits for the end, and gives what it wrote if it went well.
    pub fn finish(mut self) -> Result<String> {
        let status = self.child.wait()?;
        let log = self.take_log();
        if status.success() {
            Ok(log)
        } else {
            Err(match explain(&log) {
                MediaError::Other(text) => MediaError::Other(format!("{status}: {text}")),
                error => error,
            })
        }
    }

    pub fn take_log(&mut self) -> String {
        self.log
            .take()
            .and_then(|log| log.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            self.kill();
        }
        leash::release(&self.child);
    }
}

/// Runs FFmpeg and hands over what it writes to its output, piece by piece.
pub fn stream(
    ffmpeg: &Ffmpeg,
    args: &Args,
    cancel: &Cancel,
    on_data: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<String> {
    if cancel.is_cancelled() {
        return Err(MediaError::Cancelled);
    }
    let mut process = Process::start(ffmpeg, &mut command(ffmpeg, args))?;
    let mut stdout = process.child.stdout.take().expect("stdout is piped");
    let (sender, pieces) = sync_channel::<Vec<u8>>(4);
    let reader = thread::spawn(move || {
        let mut part = vec![0; 1 << 16];
        while let Ok(read @ 1..) = stdout.read(&mut part) {
            if sender.send(part[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    let result = listen(&pieces, cancel, on_data);
    if result.is_err() {
        process.kill();
    }
    drop(pieces);
    let _ = reader.join();
    result?;
    process.finish()
}

fn listen(
    pieces: &Receiver<Vec<u8>>,
    cancel: &Cancel,
    on_data: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    loop {
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        match pieces.recv_timeout(PATIENCE) {
            Ok(piece) => on_data(&piece)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Runs FFmpeg and gives all that it writes to its output.
pub fn output(ffmpeg: &Ffmpeg, args: &Args, cancel: &Cancel) -> Result<Vec<u8>> {
    let mut all = Vec::new();
    stream(ffmpeg, args, cancel, &mut |piece| {
        all.extend_from_slice(piece);
        Ok(())
    })?;
    Ok(all)
}

/// How far a conversion is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// Seconds of the result that are done.
    pub at: f64,
    /// Bytes written so far.
    pub bytes: u64,
}

/// Runs a conversion that writes files. `on_progress` can end it by returning an error.
pub fn convert(
    ffmpeg: &Ffmpeg,
    args: &Args,
    cancel: &Cancel,
    on_progress: &mut dyn FnMut(Progress) -> Result<()>,
) -> Result<String> {
    let mut with_progress = Args::new();
    with_progress.add("-nostats -stats_period 0.1 -progress pipe:1");
    with_progress.join(args.clone());
    let mut line = Vec::new();
    let mut progress = Progress::default();
    stream(ffmpeg, &with_progress, cancel, &mut |piece| {
        for &byte in piece {
            if byte != b'\n' {
                line.push(byte);
                continue;
            }
            let text = String::from_utf8_lossy(&line);
            if let Some((name, value)) = text.trim().split_once('=') {
                match (name, value.parse::<i64>()) {
                    ("out_time_us", Ok(at)) => progress.at = at.max(0) as f64 / 1e6,
                    ("total_size", Ok(bytes)) => progress.bytes = bytes.max(0) as u64,
                    ("progress", _) => on_progress(progress)?,
                    _ => {}
                }
            }
            line.clear();
        }
        Ok(())
    })
}

/// A file that only gets its final name once it is complete.
pub struct Unfinished {
    pub path: PathBuf,
    target: PathBuf,
}

impl Unfinished {
    /// Next to the target, so that finishing it is only a new name.
    pub fn next_to(target: &Path) -> Result<Self> {
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(Self {
            path: beside(target, ""),
            target: target.to_owned(),
        })
    }

    pub fn finish(self) -> Result<u64> {
        let bytes = std::fs::metadata(&self.path)?.len();
        std::fs::rename(&self.path, &self.target)?;
        Ok(bytes)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A name for a temporary file next to `target`, with the same extension, that nobody else uses.
pub fn beside(target: &Path, extension: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let own = target.extension().unwrap_or_default().to_string_lossy();
    let extension = if extension.is_empty() {
        &own
    } else {
        extension
    };
    let number = NEXT.fetch_add(1, Relaxed);
    target.with_file_name(format!(
        ".snapclutch-{}-{number}.{extension}",
        std::process::id()
    ))
}

impl From<io::Error> for MediaError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull => Self::DiskFull,
            _ => Self::Other(error.to_string()),
        }
    }
}

/// Turns the log of a failed run into an error that says something.
pub fn explain(log: &str) -> MediaError {
    if log.contains("No space left on device") || log.contains("not enough space on the disk") {
        return MediaError::DiskFull;
    }
    const UNREADABLE: [&str; 9] = [
        "Invalid data found when processing input",
        "moov atom not found",
        "does not contain any stream",
        "matches no streams",
        "Decoder not found",
        "Unknown decoder",
        "no decoder found",
        "Could not find codec parameters",
        "No such file or directory",
    ];
    let unreadable = log
        .lines()
        .find(|line| UNREADABLE.iter().any(|text| line.contains(text)));
    if let Some(line) = unreadable {
        return MediaError::Unsupported(line.trim().to_owned());
    }
    let lines: Vec<_> = log.lines().filter(|line| !line.trim().is_empty()).collect();
    const TROUBLE: [&str; 5] = ["rror", "ailed", "nvalid", "annot", "No such"];
    let trouble = |line: &&&str| TROUBLE.iter().any(|word| line.contains(word));
    let mut said: Vec<_> = lines.iter().filter(trouble).copied().take(6).collect();
    if said.is_empty() {
        said = lines[lines.len().saturating_sub(6)..].to_vec();
    }
    MediaError::Other(said.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_say_what_happened() {
        assert_eq!(
            explain("av_interleaved_write_frame(): No space left on device\n"),
            MediaError::DiskFull
        );
        assert!(matches!(
            explain("[mov] moov atom not found\nx.mp4: Invalid data found when processing input"),
            MediaError::Unsupported(text) if text.contains("moov")
        ));
        assert!(matches!(explain("a\n\nb\n"), MediaError::Other(text) if text == "a\nb"));
    }

    #[test]
    fn a_missing_program_is_not_a_crash() {
        let ffmpeg = Ffmpeg {
            path: "/nowhere/ffmpeg".into(),
        };
        let result = output(&ffmpeg, &Args::new(), &Cancel::default());
        assert_eq!(result, Err(MediaError::NeedsFfmpeg));
    }

    #[test]
    fn unfinished_files_disappear() {
        let folder = std::env::temp_dir().join(format!("snapclutch-run-{}", std::process::id()));
        let target = folder.join("a.mp4");
        let file = Unfinished::next_to(&target).unwrap();
        std::fs::write(&file.path, b"half").unwrap();
        let path = file.path.clone();
        assert_eq!(path.extension().unwrap(), "mp4");
        drop(file);
        assert!(!path.exists() && !target.exists());
        let file = Unfinished::next_to(&target).unwrap();
        std::fs::write(&file.path, b"whole").unwrap();
        assert_eq!(file.finish(), Ok(5));
        assert!(target.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
