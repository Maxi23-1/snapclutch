//! Finds gpu-screen-recorder and runs it.

use super::{
    info::{players, version, Info, Player},
    order::OLDEST,
};
use crate::CaptureError;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc::channel, Mutex},
    time::{Duration, Instant},
};

const NAME: &str = "gpu-screen-recorder";
const FLATPAK: &str = "com.dec05eba.gpu_screen_recorder";

#[derive(Clone, Debug, PartialEq)]
pub enum Program {
    Installed(PathBuf),
    Flatpak(PathBuf),
}

/// A program of this name that the user could start.
pub fn in_path(name: &str) -> Option<PathBuf> {
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders)
        .map(|folder| folder.join(name))
        .find(|path| path.is_file())
}

impl Program {
    fn find() -> Option<Self> {
        if let Some(path) = in_path(NAME) {
            return Some(Self::Installed(path));
        }
        let own =
            std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/share/flatpak"));
        let mut places = [Some(PathBuf::from("/var/lib/flatpak")), own]
            .into_iter()
            .flatten();
        places
            .any(|place| place.join("app").join(FLATPAK).is_dir())
            .then_some(())?;
        in_path("flatpak").map(Self::Flatpak)
    }

    pub fn is_flatpak(&self) -> bool {
        matches!(self, Self::Flatpak(_))
    }

    pub fn command(&self, arguments: &[String]) -> Command {
        let mut command = match self {
            Self::Installed(path) => Command::new(path),
            Self::Flatpak(path) => {
                let mut command = Command::new(path);
                command.args(["run", "--command=gpu-screen-recorder", FLATPAK]);
                command
            }
        };
        command.args(arguments).stdin(Stdio::null());
        if std::env::var_os("APPIMAGE").is_some() {
            // Our own libraries are not made for it.
            command.env_remove("LD_LIBRARY_PATH");
        }
        command
    }

    /// Recording a monitor on Wayland asks for a password when a helper lacks its right. Packages give it.
    pub fn may_ask_for_password(&self, wayland: bool) -> bool {
        let Self::Installed(path) = self else {
            return true;
        };
        let path = path.canonicalize().unwrap_or_else(|_| path.clone());
        let helper = path.with_file_name("gsr-kms-server");
        wayland && !has_rights(&helper)
    }
}

fn has_rights(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let name = c"security.capability";
    unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0) > 0 }
}

/// How a program ended, and what it said.
pub struct Answer {
    pub code: Option<i32>,
    pub text: String,
    pub errors: String,
}

/// Runs a program that answers and ends.
pub fn ask(mut command: Command, patience: Duration) -> std::io::Result<Answer> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let read = |from: Option<Box<dyn Read + Send>>| {
        let (send, text) = channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut from) = from {
                let _ = from.read_to_end(&mut bytes);
            }
            let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        text
    };
    let text = read(child.stdout.take().map(|pipe| Box::new(pipe) as _));
    let errors = read(child.stderr.take().map(|pipe| Box::new(pipe) as _));
    let code = end(&mut child, patience);
    // Not longer, because a helper of it could still hold the pipe.
    const REST: Duration = Duration::from_millis(500);
    Ok(Answer {
        code,
        text: text.recv_timeout(REST).unwrap_or_default(),
        errors: errors.recv_timeout(REST).unwrap_or_default(),
    })
}

/// Waits for a program and kills it when that takes too long. Returns its exit code.
pub fn end(child: &mut Child, patience: Duration) -> Option<i32> {
    let until = Instant::now() + patience;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Asks it to finish what it does. Only for a child that nobody has waited for yet, because the number could
/// belong to another process afterwards.
pub fn interrupt(child: &Child) {
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGINT) };
}

/// The program and what it says about this computer, asked once because that takes a moment.
pub fn known() -> Result<(Program, Info), CaptureError> {
    static KNOWN: Mutex<Option<(Program, Info)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap();
    if let Some(known) = &*known {
        return Ok(known.clone());
    }
    let program = Program::find().ok_or_else(|| CaptureError::Missing(advice(&release())))?;
    let answer = |argument: &str| {
        ask(program.command(&[argument.into()]), Duration::from_secs(15))
            .map_err(|error| CaptureError::Other(format!("{NAME} cannot be started: {error}")))
    };
    let info = answer("--info")?;
    let mut found = Info::read(&info.text);
    if found.version == [0, 0, 0] {
        // Before 5.0 it was not in the answer.
        found.version = version(&answer("--version")?.text);
    }
    if found.version < OLDEST {
        let [major, minor, _] = found.version;
        return Err(CaptureError::Missing(format!(
            "{NAME} is too old here ({major}.{minor}), it has to be 5.0 or newer. {}",
            advice(&release())
        )));
    }
    if info.code != Some(0) {
        let why = last_words(&info.errors);
        return Err(CaptureError::Other(format!(
            "{NAME} finds no usable graphics driver: {why}"
        )));
    }
    Ok(known.insert((program, found)).clone())
}

fn release() -> String {
    std::fs::read_to_string("/etc/os-release").unwrap_or_default()
}

/// What to install, for the system that `/etc/os-release` describes.
pub fn advice(release: &str) -> String {
    let value = |name: &str| {
        let line = release
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        line.unwrap_or_default().trim_matches('"').to_lowercase()
    };
    let (id, like) = (value("ID"), value("ID_LIKE"));
    let version: f32 = value("VERSION_ID").parse().unwrap_or(0.0);
    let is = |name: &str| id == name || like.split(' ').any(|word| word == name);
    let package = if id == "steamos" {
        // Packages are gone there after an update.
        None
    } else if is("arch") {
        Some("sudo pacman -S gpu-screen-recorder")
    } else if (id == "ubuntu" && version >= 26.10)
        || (id == "debian" && (version >= 14.0 || version == 0.0))
    {
        Some("sudo apt install gpu-screen-recorder-cli")
    } else if id == "opensuse-tumbleweed" {
        Some("sudo zypper install gpu-screen-recorder")
    } else if id == "nixos" {
        Some("programs.gpu-screen-recorder.enable = true;")
    } else if id == "void" {
        Some("sudo xbps-install gpu-screen-recorder")
    } else if id == "solus" {
        Some("sudo eopkg install gpu-screen-recorder")
    } else {
        None
    };
    let flatpak = format!("flatpak install --system flathub {FLATPAK}");
    match package {
        Some(package) => format!("{NAME}: {package}"),
        None => format!("{NAME}: {flatpak}"),
    }
}

/// The last lines of what it said about a problem.
pub fn last_words(errors: &str) -> String {
    let lines: Vec<_> = errors
        .lines()
        .map(|line| line.trim_start_matches("gsr error: ").trim())
        .filter(|line| !line.is_empty() && !line.starts_with("gsr info"))
        .collect();
    lines[lines.len().saturating_sub(3)..].join("; ")
}

/// Who plays sound right now.
pub fn who_plays() -> Vec<Player> {
    let Some(path) = in_path("pw-dump") else {
        return Vec::new();
    };
    let answer = ask(Command::new(path), Duration::from_secs(3));
    answer.map_or_else(|_| Vec::new(), |answer| players(&answer.text))
}

/// The process and everything it started, because launchers and Wine stay in between.
pub fn family(process: u32) -> Vec<u32> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let parents: Vec<(u32, u32)> = all
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.parse().ok()?;
            let line = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            Some((id, parent(&line)?))
        })
        .collect();
    let mut found = vec![process];
    let mut at = 0;
    while at < found.len() {
        let children = parents.iter().filter(|(_, parent)| *parent == found[at]);
        let new: Vec<_> = children
            .map(|(id, _)| *id)
            .filter(|id| !found.contains(id))
            .collect();
        found.extend(new);
        at += 1;
    }
    found
}

/// From a line of `/proc/<id>/stat`. The name before it can contain anything.
fn parent(line: &str) -> Option<u32> {
    line.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

pub fn runs(process: u32) -> bool {
    Path::new("/proc").join(process.to_string()).exists()
}

/// What a process was started with: its own name, its file, and for Wine the program for Windows.
pub fn names_of_process(process: u32) -> Vec<String> {
    let folder = Path::new("/proc").join(process.to_string());
    let line = std::fs::read(folder.join("cmdline")).unwrap_or_default();
    let first = line.split(|byte| *byte == 0).next().unwrap_or_default();
    let first = String::from_utf8_lossy(first).into_owned();
    let file = std::fs::read_link(folder.join("exe")).unwrap_or_default();
    let name = std::fs::read_to_string(folder.join("comm")).unwrap_or_default();
    let is_wine = first.to_lowercase().ends_with(".exe");
    let mut names = vec![first, name.trim().to_owned()];
    if !is_wine {
        names.push(file.to_string_lossy().into_owned());
    }
    names.retain(|name| !name.is_empty());
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_gets_its_own_advice() {
        let of = |text: &str| advice(text);
        assert!(of("ID=cachyos\nID_LIKE=arch\n").contains("pacman"));
        assert!(of("ID=ubuntu\nVERSION_ID=\"26.10\"\nID_LIKE=debian\n").contains("apt install"));
        assert!(of("ID=ubuntu\nVERSION_ID=\"24.04\"\nID_LIKE=debian\n").contains("flatpak"));
        assert!(of("ID=debian\nVERSION_ID=\"13\"\n").contains("flatpak"));
        assert!(of("ID=debian\n").contains("apt install"));
        assert!(of("ID=fedora\nVERSION_ID=43\n").contains("flatpak"));
        assert!(of("ID=steamos\nID_LIKE=arch\n").contains("flatpak"));
        assert!(of("ID=\"opensuse-tumbleweed\"\n").contains("zypper"));
        assert!(of("").starts_with("gpu-screen-recorder: flatpak"));
    }

    #[test]
    fn keeps_what_matters_of_the_errors() {
        let text =
            "gsr info: using KMS\ngsr error: one\n\ngsr error: two\nthree\ngsr error: four\n";
        assert_eq!(last_words(text), "two; three; four");
        assert_eq!(last_words(""), "");
    }

    #[test]
    fn finds_families() {
        assert_eq!(parent("42 (a) b (c)) S 7 42 42 0"), Some(7));
        let own = std::process::id();
        let mut child = Command::new("sleep").arg("5").spawn().unwrap();
        assert!(family(own).contains(&child.id()));
        assert!(runs(child.id()));
        assert!(names_of_process(child.id()).contains(&"sleep".to_owned()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!runs(child.id()));
    }

    #[test]
    fn a_program_that_hangs_is_killed() {
        let mut command = Command::new("sh");
        command.args(["-c", "echo hello; exec sleep 9"]);
        let start = Instant::now();
        let answer = ask(command, Duration::from_millis(300)).unwrap();
        assert_eq!((answer.code, answer.text.as_str()), (None, "hello\n"));
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
