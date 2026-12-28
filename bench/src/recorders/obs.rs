//! OBS Studio with its replay buffer: a copy of the installed program with settings of its own, so the owner's
//! scenes, keys and accounts are neither read nor changed.

use super::{end, quiet, version, wait_for, Automatic, Setting};
use crate::{
    game::{Ready, CLASS, TITLE},
    results::Recorder,
};
use serde_json::json;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Child,
};

pub struct Obs {
    installed: PathBuf,
    /// The copy.
    program: PathBuf,
    /// Files that the script in OBS and this talk through.
    talk: PathBuf,
    clips: PathBuf,
    /// With the settings of the encoder as close to Snapclutch's as OBS allows, and not as OBS suggests them.
    light: bool,
    setting: (u32, u32, u32),
    running: Option<Child>,
}

/// Add-ons that come with OBS. Those of the owner would not be fair to measure.
const PLUGINS: [&str; 23] = [
    "aja",
    "aja-output-ui",
    "coreaudio-encoder",
    "decklink",
    "decklink-captions",
    "decklink-output-ui",
    "frontend-tools",
    "image-source",
    "nv-filters",
    "obs-browser",
    "obs-ffmpeg",
    "obs-filters",
    "obs-nvenc",
    "obs-outputs",
    "obs-qsv11",
    "obs-text",
    "obs-transitions",
    "obs-vst",
    "obs-webrtc",
    "obs-websocket",
    "obs-x264",
    "rtmp-services",
    "win-capture",
];
const MORE_PLUGINS: [&str; 4] = ["text-freetype2", "vlc-video", "win-dshow", "win-wasapi"];

fn is_foreign(path: &Path, name: &str) -> bool {
    let is_plugin = path.ends_with("obs-plugins/64bit") && name.ends_with(".dll");
    // The browser engine has libraries of its own next to its add-on.
    let engine = [
        "libcef.dll",
        "chrome_elf.dll",
        "libEGL.dll",
        "libGLESv2.dll",
    ]
    .contains(&name);
    let stem = name.trim_end_matches(".dll");
    is_plugin && !engine && !PLUGINS.contains(&stem) && !MORE_PLUGINS.contains(&stem)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else if !name.ends_with(".pdb") && !is_foreign(from, &name) {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A path as OBS writes it into its own files.
fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Obs {
    pub fn new(setting: &Setting, light: bool) -> Self {
        let plan = &setting.plan;
        let folder = setting.folder.join("obs");
        Self {
            installed: setting.obs.clone(),
            program: folder.join("program"),
            talk: folder.join("talk"),
            clips: folder.join("clips"),
            light,
            setting: (plan.replay_seconds, plan.fps, plan.bitrate),
            running: None,
        }
    }

    fn profile(&self) -> &'static str {
        if self.light {
            "Light"
        } else {
            "Usual"
        }
    }

    fn configure(&self) -> io::Result<()> {
        let (replay, fps, bitrate) = self.setting;
        let config = self.program.join("config/obs-studio");
        let profile = config.join("basic/profiles").join(self.profile());
        let scenes = config.join("basic/scenes");
        for folder in [&profile, &scenes, &self.talk, &self.clips] {
            fs::create_dir_all(folder)?;
        }
        // `FirstRun` keeps the wizard away, `LastVersion` the news.
        let general = "[General]\nFirstRun=true\nPre31Migrated=true\nLastVersion=4294967295\nInfoIncrement=99\n\
                       EnableAutoUpdates=false\n[BasicWindow]\nSysTrayEnabled=true\nSysTrayMinimizeToTray=true\n";
        fs::write(config.join("global.ini"), general)?;
        fs::write(config.join("user.ini"), general)?;
        let name = self.profile();
        let clips = plain(&self.clips);
        // Megabytes for the replay: enough that only the time counts.
        fs::write(
            profile.join("basic.ini"),
            format!(
                "[General]\nName={name}\n\
                 [Output]\nMode=Advanced\nFilenameFormatting={name} %hh-%mm-%ss\n\
                 [AdvOut]\nRecType=Standard\nRecFilePath={clips}\nRecFormat2=mp4\nRecEncoder=obs_nvenc_h264_tex\n\
                 RecAudioEncoder=ffmpeg_aac\nRecTracks=1\nTrack1Bitrate=160\n\
                 RecRB=true\nRecRBTime={replay}\nRecRBSize=1024\n\
                 [Video]\nBaseCX=1920\nBaseCY=1080\nOutputCX=1920\nOutputCY=1080\nFPSType=1\nFPSInt={fps}\n\
                 [Audio]\nSampleRate=48000\nChannelSetup=Stereo\n"
            ),
        )?;
        let mut encoder = json!({
            "rate_control": "VBR",
            "bitrate": bitrate,
            "max_bitrate": bitrate * 3 / 2,
            "keyint_sec": 1,
        });
        if self.light {
            for (name, value) in [
                ("preset", json!("p1")),
                ("multipass", json!("disabled")),
                ("adaptive_quantization", json!(false)),
                ("psycho_aq", json!(false)),
                ("lookahead", json!(false)),
                ("bf", json!(0)),
            ] {
                encoder[name] = value;
            }
        }
        fs::write(profile.join("recordEncoder.json"), encoder.to_string())?;
        let script = config.join("bench.lua");
        fs::write(&script, include_str!("bench.lua"))?;
        let game = format!("{TITLE}:{CLASS}:snapclutch-bench.exe");
        let collection = json!({
            "name": "Bench",
            "current_scene": "Game",
            "current_program_scene": "Game",
            "scene_order": [{ "name": "Game" }],
            "sources": [
                {
                    "id": "game_capture",
                    "versioned_id": "game_capture",
                    "name": "The game",
                    "uuid": "5e0f7a0e-3f1c-4d53-9d0b-000000000001",
                    "settings": { "capture_mode": "window", "window": game, "priority": 1, "capture_cursor": true },
                },
                {
                    "id": "scene",
                    "versioned_id": "scene",
                    "name": "Game",
                    "uuid": "5e0f7a0e-3f1c-4d53-9d0b-000000000002",
                    "settings": { "id_counter": 1, "items": [{
                        "name": "The game",
                        "source_uuid": "5e0f7a0e-3f1c-4d53-9d0b-000000000001",
                        "id": 1,
                        "visible": true,
                        "pos": { "x": 0.0, "y": 0.0 },
                        "scale": { "x": 1.0, "y": 1.0 },
                    }] },
                },
            ],
            "DesktopAudioDevice1": {
                "id": "wasapi_output_capture",
                "versioned_id": "wasapi_output_capture",
                "name": "Desktop Audio",
                "settings": { "device_id": "default" },
                "mixers": 255,
                "volume": 1.0,
            },
            "modules": { "scripts-tool": [
                { "path": plain(&script), "settings": { "folder": plain(&self.talk) } },
            ] },
        });
        fs::write(scenes.join("Bench.json"), collection.to_string())
    }

    /// OBS says that only in its log.
    fn sees_the_game(&self) -> bool {
        let logs = fs::read_dir(self.program.join("config/obs-studio/logs"));
        let logs = logs.into_iter().flatten().flatten();
        let newest = logs.max_by_key(|log| log.metadata().and_then(|data| data.modified()).ok());
        let text = newest.and_then(|log| fs::read(log.path()).ok());
        let text = text.unwrap_or_default();
        String::from_utf8_lossy(&text).contains("texture capture successful")
    }

    fn forget(&self) {
        for name in ["ready", "save", "saved"] {
            let _ = fs::remove_file(self.talk.join(name));
        }
    }
}

impl Automatic for Obs {
    fn about(&self) -> Recorder {
        let (replay, fps, bitrate) = self.setting;
        let encoder = if self.light {
            "The encoder is set as light as it goes: preset P1, one pass, no B-frames, no adaptive quantisation."
        } else {
            "The encoder has OBS' own default settings (preset P5, two passes, two B-frames, lookahead and adaptive quantisation)."
        };
        Recorder {
            key: if self.light { "obs-light" } else { "obs" }.into(),
            name: if self.light { "OBS Studio, light" } else { "OBS Studio" }.into(),
            version: version(&self.installed.join("bin/64bit/obs64.exe")),
            settings: format!(
                "Replay buffer of {replay} s, 1080p, {fps} FPS, NVENC H.264, {bitrate} kbit/s on average, game \
                 capture, desktop sound as one track, in the tray. {encoder}"
            ),
            manual: false,
        }
    }

    fn prepare(&mut self) -> Result<(), String> {
        let original = self.installed.join("bin/64bit/obs64.exe");
        let copied = self.program.join("bin/64bit/obs64.exe");
        let time = |path: &Path| path.metadata().and_then(|data| data.modified()).ok();
        if time(&original).is_none() {
            return Err(format!("{} is not there, see --obs", original.display()));
        }
        let failed = |error: io::Error| format!("no copy of OBS: {error}");
        if time(&original) != time(&copied) {
            println!("Copying OBS to {}", self.program.display());
            let _ = fs::remove_file(&copied);
            copy(&self.installed, &self.program).map_err(failed)?;
        }
        self.configure().map_err(failed)
    }

    fn start(&mut self, _: &Ready) -> Result<u32, String> {
        self.forget();
        // Its log is asked below, and those of earlier starts would give a wrong answer.
        let _ = fs::remove_dir_all(self.program.join("config/obs-studio/logs"));
        let folder = self.program.join("bin/64bit");
        let child = quiet(&folder.join("obs64.exe"))
            .current_dir(&folder)
            .args([
                "--portable",
                "--multi",
                "--minimize-to-tray",
                "--startreplaybuffer",
            ])
            .args([
                "--disable-updater",
                "--disable-shutdown-check",
                "--disable-missing-files-check",
            ])
            .args(["--collection", "Bench", "--profile", self.profile()])
            .spawn()
            .map_err(|error| error.to_string())?;
        let process = child.id();
        self.running = Some(child);
        let ready = self.talk.join("ready");
        wait_for("the replay buffer of OBS", 20.0, || {
            ready.exists().then_some(())
        })?;
        // Until then it records a black picture, which is easy work.
        wait_for("finding the game in OBS", 15.0, || {
            self.sees_the_game().then_some(process)
        })
    }

    fn save(&mut self) -> Result<PathBuf, String> {
        fs::write(self.talk.join("save"), "").map_err(|error| error.to_string())?;
        let saved = self.talk.join("saved");
        let path = wait_for("saving in OBS", 15.0, || {
            let text = fs::read_to_string(&saved).ok()?;
            (!text.is_empty()).then(|| PathBuf::from(text))
        })?;
        Ok(path)
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.running.take() {
            // OBS has no way to be ended from outside that does not ask back. It is our own copy and has nothing to
            // lose.
            end(&mut child, 0.0);
        }
        self.forget();
    }
}
