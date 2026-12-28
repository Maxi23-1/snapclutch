//! Snapclutch: the app as people use it, and its recorder alone.

use super::{end, new_video, quiet, version, videos, wait_for, Automatic, Setting};
use crate::{game::Ready, results::Recorder};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{channel, Receiver},
    time::Duration,
};

/// The app with a data folder of its own, so the installed one and its clips stay as they are.
pub struct App {
    program: PathBuf,
    data: PathBuf,
    setting: (u32, u32, u32),
    running: Option<Child>,
}

impl App {
    pub fn new(setting: &Setting) -> Self {
        let plan = &setting.plan;
        Self {
            program: setting.app.clone(),
            data: setting.folder.join("snapclutch"),
            setting: (plan.replay_seconds, plan.fps, plan.bitrate),
            running: None,
        }
    }

    fn command(&self) -> Command {
        let mut command = quiet(&self.program);
        command.env("SNAPCLUTCH_DATA_DIR", &self.data);
        command
    }

    fn write(&self, name: &str, value: &serde_json::Value) -> Result<(), String> {
        let path = self.data.join(name);
        fs::write(&path, value.to_string()).map_err(|error| format!("{}: {error}", path.display()))
    }

    fn quit(&mut self) {
        if let Some(mut child) = self.running.take() {
            // A second start hands its arguments to the first one.
            if let Ok(mut asks) = self.command().arg("--quit").spawn() {
                end(&mut asks, 5.0);
            }
            end(&mut child, 10.0);
        }
    }
}

impl Automatic for App {
    fn about(&self) -> Recorder {
        let (replay, fps, bitrate) = self.setting;
        Recorder {
            key: "snapclutch".into(),
            name: "Snapclutch".into(),
            version: version(&self.program),
            settings: format!(
                "Replay of {replay} s, 1080p, {fps} FPS, H.264, {bitrate} kbit/s on average, game and system sound \
                 as two tracks, no microphone, window closed. Everything else as installed."
            ),
            manual: false,
        }
    }

    fn prepare(&mut self) -> Result<(), String> {
        if !self.program.is_file() {
            return Err(format!(
                "{} is not there, build it first",
                self.program.display()
            ));
        }
        fs::create_dir_all(&self.data).map_err(|error| error.to_string())?;
        let (replay_seconds, fps, bitrate) = self.setting;
        let track = |role: &str, enabled: bool| json!({ "role": role, "enabled": enabled });
        self.write(
            "settings.json",
            &json!({
                "version": 1,
                "welcomed": true,
                // No request to the network and no sound in the middle of a measurement.
                "checkUpdates": false,
                "sound": false,
                "mode": "games",
                "record": {
                    "automatic": false,
                    "quality": "custom",
                    "codec": "h264",
                    "height": 1080,
                    "fps": fps,
                    "bitrate": bitrate,
                    "replaySeconds": replay_seconds,
                    "audio": [track("game", true), track("mic", false), track("system", true)],
                },
            }),
        )?;
        self.write(
            "games.json",
            &json!({ "profiles": [{
                "id": "snapclutch-test-game",
                "name": "Snapclutch test game",
                "programs": ["snapclutch-bench.exe"],
                "custom": true,
            }] }),
        )?;
        // The first start tests the encoders once and may fetch FFmpeg. That is not what a player has every day.
        let hardware = self.data.join("hardware.json");
        self.running = Some(
            self.command()
                .arg("--hidden")
                .spawn()
                .map_err(|error| error.to_string())?,
        );
        let tested = wait_for("the first start of Snapclutch", 90.0, || {
            hardware.metadata().ok().filter(|data| data.len() > 20)
        });
        // A download in the middle of a measurement would spoil it. Without a network there is none.
        let tools = self.data.join("tools/yt-dlp");
        let _ = wait_for("fetching the tools", 60.0, || {
            let versions = fs::read_dir(&tools).ok()?.flatten();
            versions
                .into_iter()
                .find(|version| !version.file_name().to_string_lossy().starts_with('.'))
        });
        self.quit();
        tested.map(|_| ())
    }

    fn start(&mut self, _: &Ready) -> Result<u32, String> {
        let child = self
            .command()
            .arg("--hidden")
            .spawn()
            .map_err(|error| error.to_string())?;
        let process = child.id();
        self.running = Some(child);
        // It says nothing while it is hidden. Whether it recorded shows in the use of the encoder.
        std::thread::sleep(Duration::from_secs(2));
        Ok(process)
    }

    fn save(&mut self) -> Result<PathBuf, String> {
        let clips = self.data.join("clips");
        let before = videos(&clips);
        let mut asks = self
            .command()
            .arg("--clip")
            .spawn()
            .map_err(|error| error.to_string())?;
        let file = new_video(&clips, &before, 15.0);
        end(&mut asks, 5.0);
        file
    }

    fn stop(&mut self) {
        self.quit();
    }
}

/// `crates/capture/examples/record.rs`: the same recorder without the app around it.
pub struct Core {
    program: PathBuf,
    folder: PathBuf,
    seconds: f64,
    setting: (u32, u32),
    running: Option<(Child, Receiver<String>)>,
    count: usize,
}

impl Core {
    pub fn new(setting: &Setting) -> Self {
        let plan = &setting.plan;
        Self {
            program: setting.core.clone(),
            folder: setting.folder.join("snapclutch-core"),
            // It saves at the end of a time that is set at its start, so that has to be the end of the measurement.
            seconds: plan.warm_up + plan.seconds + 1.0,
            setting: (plan.fps, plan.bitrate),
            running: None,
            count: 0,
        }
    }

    fn file(&self) -> PathBuf {
        self.folder.join(format!("{}.mp4", self.count))
    }
}

impl Automatic for Core {
    fn about(&self) -> Recorder {
        let (fps, bitrate) = self.setting;
        Recorder {
            key: "snapclutch-core".into(),
            name: "Snapclutch, recorder only".into(),
            version: "development build".into(),
            settings: format!(
                "`crates/capture/examples/record.rs`: replay in memory, 1080p, {fps} FPS, H.264, {bitrate} kbit/s on \
                 average, game and system sound as two tracks, no microphone."
            ),
            manual: false,
        }
    }

    fn prepare(&mut self) -> Result<(), String> {
        fs::create_dir_all(&self.folder).map_err(|error| error.to_string())?;
        let there = self.program.is_file();
        there.then_some(()).ok_or(format!(
            "{} is not there, build it first",
            self.program.display()
        ))
    }

    fn start(&mut self, game: &Ready) -> Result<u32, String> {
        self.count += 1;
        let (fps, bitrate) = self.setting;
        let options = [
            ("--window", game.window.to_string()),
            ("--game", game.process.to_string()),
            ("--seconds", self.seconds.to_string()),
            ("--fps", fps.to_string()),
            ("--bitrate", bitrate.to_string()),
        ];
        let mut command = quiet(&self.program);
        for (name, value) in options {
            command.args([name, &value]);
        }
        command
            .arg("--no-mic")
            .arg(self.file())
            .stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let process = child.id();
        let output = child.stdout.take().expect("it is piped");
        let (tell, told) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = tell.send(line);
            }
        });
        let first = told.recv_timeout(Duration::from_secs(10));
        self.running = Some((child, told));
        match first {
            Ok(line) if line.starts_with("started") => Ok(process),
            Ok(line) => Err(line),
            Err(_) => Err("the recorder did not start".into()),
        }
    }

    fn save(&mut self) -> Result<PathBuf, String> {
        let (child, _) = self.running.as_mut().ok_or("it does not run")?;
        end(child, self.seconds.min(20.0));
        let file = self.file();
        let there = Path::is_file(&file);
        there.then_some(file).ok_or("there is no clip".into())
    }

    fn stop(&mut self) {
        if let Some((mut child, _)) = self.running.take() {
            end(&mut child, 3.0);
        }
    }
}
