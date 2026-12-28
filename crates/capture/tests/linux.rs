//! Runs the Linux backend against a stand-in for gpu-screen-recorder.
//!
//! A runner for tests has no graphics card and no monitor, and the real program does nothing without them. The
//! stand-in is this file under another name. It refuses every option and value that the real one refuses
//! (`src/args_parser.c` of version 6.2.4) and sends a stream that FFmpeg's muxer wrote. What it cannot show is
//! whether capture and encoder work on a real desktop.

#[cfg(target_os = "linux")]
#[path = "common/mod.rs"]
mod common;

fn main() {
    #[cfg(target_os = "linux")]
    linux::main();
    #[cfg(not(target_os = "linux"))]
    eprintln!("skipped: these tests are for Linux");
}

#[cfg(target_os = "linux")]
mod linux {
    use super::common::{decode, tracks};
    use snapclutch_capture::{hardware, start, CaptureError, CaptureEvent, Recorder};
    use snapclutch_core::{AudioRole, AudioTrackConfig, CaptureConfig, Codec, EncoderKind};
    use std::{
        fs,
        io::Write,
        path::{Path, PathBuf},
        sync::{
            atomic::{AtomicBool, Ordering::Relaxed},
            Arc, Mutex,
        },
        time::{Duration, Instant},
    };

    const PROGRAM: &str = "gpu-screen-recorder";
    const LIVE: &[u8] = include_bytes!("data/live.mkv");
    const LENGTH: f64 = 5.0;

    pub fn main() {
        let own = std::env::args_os()
            .next()
            .map(PathBuf::from)
            .unwrap_or_default();
        if own.file_name().is_some_and(|name| name == PROGRAM) {
            let arguments: Vec<String> = std::env::args().skip(1).collect();
            std::process::exit(stand_in(own.parent().unwrap(), &arguments));
        }
        let folder =
            std::env::temp_dir().join(format!("snapclutch-capture-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let copy = folder.join(PROGRAM);
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let first = std::iter::once(folder.clone());
        let path = std::env::join_paths(first.chain(std::env::split_paths(&path))).unwrap();
        std::env::set_var("PATH", path);
        // What it finds must not depend on the desktop of whoever runs this.
        for name in ["DISPLAY", "WAYLAND_DISPLAY"] {
            std::env::remove_var(name);
        }
        type Test = fn(&Path);
        let tests: [(&str, Test); 5] = [
            ("describes the computer", describes),
            ("records, saves and ends", records),
            ("comes back after a crash", comes_back),
            ("mutes and leaves the rest alone", mutes),
            ("says why it cannot start", refuses),
        ];
        for (name, test) in tests {
            fs::write(folder.join("mode"), "").unwrap();
            let _ = fs::remove_file(folder.join("orders"));
            test(&folder);
            println!("ok: {name}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    fn sounds(roles: &[AudioRole]) -> Vec<AudioTrackConfig> {
        let track = |role: &AudioRole| AudioTrackConfig {
            role: *role,
            ..AudioTrackConfig::default()
        };
        roles.iter().map(track).collect()
    }

    fn config() -> CaptureConfig {
        CaptureConfig {
            fps: 30,
            audio: sounds(&[AudioRole::Mic, AudioRole::System]),
            ..CaptureConfig::default()
        }
    }

    type Events = Arc<Mutex<Vec<CaptureEvent>>>;

    fn begin(config: CaptureConfig) -> (Box<dyn Recorder>, Events) {
        let events = Events::default();
        let own = events.clone();
        let on_event = Box::new(move |event| own.lock().unwrap().push(event));
        (start(config, on_event).unwrap(), events)
    }

    fn wait(seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds));
    }

    fn orders(folder: &Path) -> Vec<String> {
        let text = fs::read_to_string(folder.join("orders")).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    fn describes(_: &Path) {
        let found = hardware(Path::new("/tmp"));
        assert!(found.memory > 0 && found.threads > 0);
        let kinds: Vec<_> = found.encoders.iter().map(|e| (e.kind, e.codec)).collect();
        let expected = [
            (EncoderKind::Vaapi, Codec::H264),
            (EncoderKind::Software, Codec::H264),
        ];
        assert_eq!(kinds, expected);
        assert_eq!(
            (found.monitors[0].id.as_str(), found.monitors[0].width),
            ("DP-1", 2560)
        );
    }

    fn records(folder: &Path) {
        let (recorder, events) = begin(config());
        let order = orders(folder).pop().unwrap();
        assert!(order.contains("-w screen -s 1920x1080 -f 30"), "{order}");
        assert!(
            order.contains("-a default_input -a default_output -ac aac"),
            "{order}"
        );

        wait(1.2);
        let recording = folder.join("recording.mp4");
        recorder.start_recording(&recording).unwrap();
        wait(2.0);
        let saved = recorder.stop_recording().unwrap();
        assert!((0.7..=2.4).contains(&saved.duration), "{saved:?}");

        let clip = folder.join("clip.mp4");
        let before = Instant::now();
        let saved = recorder.save_replay(None, &clip).unwrap();
        assert!(before.elapsed() < Duration::from_secs(2));
        assert_eq!((saved.width, saved.height), (320, 180));
        assert!((2.8..=4.5).contains(&saved.duration), "{saved:?}");
        let short = folder.join("short.mp4");
        let shorter = recorder.save_replay(Some(1.0), &short).unwrap();
        assert!((1.0..=2.2).contains(&shorter.duration), "{shorter:?}");
        for (path, duration) in [(&clip, saved.duration), (&short, shorter.duration)] {
            let tracks = tracks(path);
            let names: Vec<_> = tracks.iter().map(|track| track.kind.as_str()).collect();
            assert_eq!(names, ["vide", "soun", "soun"]);
            assert!(tracks[0].keys as f64 >= duration.floor());
            assert!(
                (tracks[0].samples as f64 - duration * 30.0).abs() < 4.0,
                "{tracks:?}"
            );
            for sound in &tracks[1..] {
                assert!((sound.seconds - duration).abs() < 0.25, "{tracks:?}");
            }
            decode(path);
        }
        decode(&recording);

        let picture = folder.join("picture.png");
        recorder.screenshot(&picture).unwrap();
        assert_eq!(fs::read(&picture).unwrap(), b"picture");
        let stats = recorder.stats();
        assert_eq!(
            (stats.encoder, stats.width),
            (Some(EncoderKind::Vaapi), 320)
        );
        assert!((25.0..=35.0).contains(&stats.fps), "{stats:?}");
        assert!(stats.recording.is_none() && stats.dropped == 0);

        recorder.end_capture();
        // What was seen can still be saved, and nobody waits for more.
        let before = Instant::now();
        let kept = recorder.save_replay(None, &clip).unwrap();
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(kept.duration >= saved.duration, "{kept:?}");

        let process = fs::read_to_string(folder.join("process")).unwrap();
        let before = Instant::now();
        drop(recorder);
        assert!(
            before.elapsed() < Duration::from_secs(1),
            "{:?}",
            before.elapsed()
        );
        assert!(!Path::new("/proc").join(process).exists());
        assert_eq!(*events.lock().unwrap(), []);
    }

    fn comes_back(folder: &Path) {
        fs::write(folder.join("mode"), "crash").unwrap();
        let (recorder, events) = begin(config());
        wait(1.0);
        fs::write(folder.join("mode"), "").unwrap();
        // It crashed after a second and a half and is back a second later.
        wait(4.0);
        assert_eq!(orders(folder).len(), 2);
        let events = events.lock().unwrap();
        assert!(
            matches!(&events[..], [CaptureEvent::Warning(text)] if text.contains("the driver is gone"))
        );
        let clip = folder.join("both.mp4");
        let saved = recorder.save_replay(None, &clip).unwrap();
        assert!(saved.duration > 3.5, "{saved:?}");
        decode(&clip);
    }

    fn mutes(folder: &Path) {
        let (recorder, _) = begin(config());
        recorder.mute(AudioRole::Mic, true);
        wait(2.5);
        let clip = folder.join("muted.mp4");
        recorder.save_replay(None, &clip).unwrap();
        let tracks = tracks(&clip);
        assert_eq!(tracks[1].name, "Microphone");
        assert!(
            tracks[1].samples.abs_diff(tracks[2].samples) <= 2,
            "{tracks:?}"
        );
        decode(&clip);
    }

    fn refuses(folder: &Path) {
        let start = |config| start(config, Box::new(|_| ())).err().unwrap();
        let config = config();
        let av1 = CaptureConfig {
            codec: Codec::Av1,
            ..config.clone()
        };
        assert!(matches!(start(av1), CaptureError::NoEncoder(_)));
        for (mode, expected) in [
            ("60", CaptureError::NotAllowed("screen".into())),
            ("51", CaptureError::TargetGone),
            ("54", CaptureError::NoEncoder("the driver is gone".into())),
        ] {
            fs::write(folder.join("mode"), mode).unwrap();
            assert_eq!(start(config.clone()), expected);
        }
        let missing = CaptureConfig {
            target: snapclutch_core::Target::Monitor {
                id: "HDMI-9".into(),
            },
            ..config
        };
        assert_eq!(start(missing), CaptureError::TargetGone);
    }

    static ENDED: AtomicBool = AtomicBool::new(false);

    extern "C" fn end(_: libc::c_int) {
        ENDED.store(true, Relaxed);
    }

    /// Does what gpu-screen-recorder does and returns its exit code.
    fn stand_in(folder: &Path, arguments: &[String]) -> i32 {
        match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["--info"] => {
                print!(
                    "section=system_info\ndisplay_server|x11\nsupports_app_audio|yes\nis_steam_deck|no\n\
                     gsr_version|6.2.4\nsection=gpu_info\nvendor|amd\ncard_path|/dev/dri/card0\n\
                     section=video_codecs\nh264\nh264_software\nsection=video_yuv444\n\
                     section=image_formats\njpeg\npng\nsection=containers\nmp4\nmkv\n\
                     section=capture_options\nwindow\nfocused\nDP-1|2560x1440\nregion\n"
                );
                return 0;
            }
            ["--list-audio-devices"] => {
                println!("default_output|Default output\ndefault_input|Default input");
                return 0;
            }
            _ => {}
        }
        let mut orders = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join("orders"))
            .unwrap();
        let options = match check(arguments) {
            Ok(options) => options,
            Err(error) => {
                writeln!(orders, "refused: {error}").unwrap();
                eprintln!("gsr error: {error}");
                return 1;
            }
        };
        let value = |name: &str| {
            options
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
        };
        if let Some(path) = value("-o") {
            assert!(path.ends_with(".png"));
            fs::write(path, "picture").unwrap();
            return 0;
        }
        writeln!(orders, "{}", arguments.join(" ")).unwrap();
        fs::write(folder.join("process"), std::process::id().to_string()).unwrap();
        let mode = fs::read_to_string(folder.join("mode")).unwrap();
        eprintln!("gsr info: a word about nothing");
        if let Ok(code) = mode.parse() {
            eprintln!("gsr error: the driver is gone");
            return code;
        }
        unsafe {
            libc::signal(
                libc::SIGINT,
                end as extern "C" fn(libc::c_int) as libc::sighandler_t,
            )
        };
        let start = Instant::now();
        let mut out = std::io::stdout();
        let mut sent = 0;
        while !ENDED.load(Relaxed) {
            let part = (start.elapsed().as_secs_f64() / LENGTH).min(1.0);
            let due = (LIVE.len() as f64 * part) as usize;
            out.write_all(&LIVE[sent..due]).unwrap();
            out.flush().unwrap();
            sent = due;
            if mode == "crash" && start.elapsed() > Duration::from_millis(1500) {
                eprintln!("gsr error: the driver is gone");
                return 3;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // The real one says at the end where it wrote to.
        println!("/dev/stdout");
        0
    }

    fn check(arguments: &[String]) -> Result<Vec<(String, String)>, String> {
        const YES: &[&str] = &["yes", "no"];
        const ANY: &[&str] = &[];
        let known: &[(&str, &[&str])] = &[
            ("-w", ANY),
            ("-c", &["mp4", "mkv", "flv", "webm", "mov", "ts"]),
            ("-f", ANY),
            ("-s", ANY),
            ("-a", ANY),
            ("-q", ANY),
            ("-o", ANY),
            (
                "-k",
                &[
                    "auto",
                    "h264",
                    "hevc",
                    "av1",
                    "h264_vulkan",
                    "hevc_vulkan",
                    "av1_vulkan",
                ],
            ),
            ("-ac", &["aac", "opus", "flac", "mp3"]),
            ("-fm", &["cfr", "vfr", "content"]),
            ("-bm", &["auto", "qp", "vbr", "cbr"]),
            ("-v", YES),
            ("-cursor", YES),
            ("-keyint", ANY),
            ("-encoder", &["gpu", "cpu"]),
            ("-restore-portal-session", YES),
            ("-portal-session-token-filepath", ANY),
            ("-ffmpeg-opts", ANY),
        ];
        let mut found: Vec<(String, String)> = Vec::new();
        for pair in arguments.chunks(2) {
            let [name, value] = pair else {
                return Err(format!("missing value for argument '{}'", pair[0]));
            };
            let (_, values) = known
                .iter()
                .find(|(key, _)| key == name)
                .ok_or(format!("invalid argument '{name}'"))?;
            if name != "-a" && found.iter().any(|(key, _)| key == name) {
                return Err(format!(
                    "expected argument '{name}' to only be specified once"
                ));
            }
            if !values.is_empty() && !values.contains(&value.as_str()) {
                return Err(format!("{name} got: '{value}'"));
            }
            found.push((name.clone(), value.clone()));
        }
        let value = |name: &str| {
            found
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let is_number = |name: &str, from: f64, to: f64| {
            let number = value(name).map(|value| value.parse::<f64>().unwrap_or(f64::NAN));
            number.is_none_or(|number| (from..=to).contains(&number))
        };
        if !is_number("-f", 1.0, 1000.0) || !is_number("-keyint", 0.0, 500.0) {
            return Err("a number is out of its range".into());
        }
        if value("-bm") == Some("cbr") && !value("-q").is_some_and(|q| q.parse::<i64>().is_ok()) {
            return Err("option '-q' is required when using '-bm cbr' option".into());
        }
        let size = value("-s").map(|size| size.split_once('x'));
        if size.is_some_and(|size| {
            !size.is_some_and(|(w, h)| w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok())
        }) {
            return Err("invalid value for option -s".into());
        }
        if value("-o").is_none() && value("-c").is_none() {
            return Err("option -c is required when not using option -o".into());
        }
        if value("-w").is_none() {
            return Err("option -a is required when option -w is not used".into());
        }
        Ok(found)
    }
}
