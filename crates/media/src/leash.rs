//! Ends every FFmpeg together with this program, also if it crashes or is killed. FFmpeg reads from files, so by itself
//! it would go on until the end of a long video, and leave a file that nobody asks for.

pub use system::{hold, release};

#[cfg(windows)]
mod system {
    use std::mem::size_of;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::ptr;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// A job object. Windows ends its processes when the last handle closes. Nobody closes this one, so that happens
    /// when this program ends.
    struct Job(HANDLE);

    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Job {}
    // SAFETY: as above; shared references expose nothing.
    unsafe impl Sync for Job {}

    static JOB: OnceLock<Option<Job>> = OnceLock::new();

    fn create() -> Option<Job> {
        // SAFETY: null arguments ask for an unnamed job with default security.
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if job.is_null() {
            return None;
        }
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the handle is open, and the pointer and size describe `limits`.
        let limited = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if limited == 0 {
            // SAFETY: the handle is ours and still open.
            unsafe { CloseHandle(job) };
            return None;
        }
        Some(Job(job))
    }

    /// If it fails, everything still works as long as nobody pulls the plug.
    pub fn hold(child: &Child) {
        if let Some(job) = JOB.get_or_init(create) {
            // SAFETY: both handles are open.
            unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
        }
    }

    pub fn release(_child: &Child) {}
}

/// Linux could send a signal by itself, but it does so when the thread that started the process ends, which is too early.
/// macOS has nothing of the kind.
#[cfg(unix)]
mod system {
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::{Mutex, PoisonError};

    /// A shell that knows which processes run. Its input ends when this program does, however that happens.
    const WATCH: &str = r#"while read -r what id; do
    case $what in
        +) all="$all $id" ;;
        -) left=; for one in $all; do [ "$one" = "$id" ] || left="$left $one"; done; all=$left ;;
    esac
done
[ -z "$all" ] || kill -9 $all"#;

    static WATCHER: Mutex<Option<ChildStdin>> = Mutex::new(None);

    fn start() -> Option<ChildStdin> {
        let mut command = Command::new("sh");
        command.args(["-c", WATCH]).stdin(Stdio::piped());
        command.stdout(Stdio::null()).stderr(Stdio::null());
        // Ctrl+C in a terminal goes to a whole group, and it has to survive that.
        command.process_group(0).spawn().ok()?.stdin.take()
    }

    fn tell(what: char, child: &Child) {
        let mut watcher = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
        if watcher.is_none() {
            *watcher = start();
        }
        let line = format!("{what} {}\n", child.id());
        if let Some(Err(_)) = watcher
            .as_mut()
            .map(|input| input.write_all(line.as_bytes()))
        {
            *watcher = None;
        }
    }

    pub fn hold(child: &Child) {
        tell('+', child);
    }

    /// It was waited for, so its number may soon belong to somebody else.
    pub fn release(child: &Child) {
        tell('-', child);
    }
}

#[cfg(test)]
mod tests {
    use crate::run::Process;
    use crate::Ffmpeg;
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const FILE: &str = "SNAPCLUTCH_TEST_LEASH";

    /// Something that writes `file` after a second or two.
    fn slow(file: &Path) -> (PathBuf, Command) {
        #[cfg(windows)]
        let (shell, arguments) = {
            // Batch files avoid the quoting rules of cmd.exe.
            let script = file.with_extension("cmd");
            let work = "@ping -n 3 127.0.0.1 >nul\r\n@echo done >\"%~dpn0.txt\"\r\n";
            std::fs::write(&script, work).unwrap();
            let shell = std::env::var_os("ComSpec").unwrap();
            (shell, vec!["/C".into(), script.into_os_string()])
        };
        #[cfg(unix)]
        let (shell, arguments) = {
            let work = format!("sleep 2; echo done >'{}'", file.display());
            ("/bin/sh", vec!["-c".to_owned(), work])
        };
        let shell = PathBuf::from(shell);
        let mut command = Command::new(&shell);
        command.args(arguments).stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        (shell, command)
    }

    /// This starts itself a second time, as the program that gets killed.
    #[test]
    fn programs_end_with_this_one() {
        if let Some(file) = std::env::var_os(FILE) {
            let (path, mut command) = slow(Path::new(&file));
            let process = Process::start(&Ffmpeg { path }, &mut command).unwrap();
            println!("started");
            process.finish().unwrap();
            return;
        }
        let folder = std::env::temp_dir();
        for killed in [true, false] {
            let name = format!("snapclutch-leash-{}-{killed}.txt", std::process::id());
            let file = folder.join(name);
            let mut other = Command::new(std::env::current_exe().unwrap())
                .args(["leash::tests::programs_end_with_this_one", "--exact"])
                .arg("--nocapture")
                .env(FILE, &file)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let lines = BufReader::new(other.stdout.take().unwrap()).lines();
            let ready = lines
                .map_while(Result::ok)
                .any(|line| line.contains("started"));
            assert!(ready);
            if killed {
                other.kill().unwrap();
            }
            other.wait().unwrap();
            std::thread::sleep(Duration::from_millis(if killed { 3000 } else { 100 }));
            let written = file.exists();
            for extension in ["txt", "cmd"] {
                let _ = std::fs::remove_file(file.with_extension(extension));
            }
            assert_eq!(written, !killed);
        }
    }
}
