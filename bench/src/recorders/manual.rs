//! Recorders that belong to the owner of the computer, with settings that only they may change. The bench says what
//! to do and waits.

use crate::{meter::Program, results::Recorder};

pub struct Manual {
    pub name: &'static str,
    pub program: Program,
    /// Once, long before the run.
    pub setup: &'static [&'static str],
    pub on: &'static str,
    pub off: &'static str,
    /// The keys that save a clip, as they are set when nobody changed them.
    pub save: &'static str,
    /// If one of these runs, it may be recording, so nothing else can be measured. Empty if its processes are there
    /// all the time and say nothing about it.
    pub gives_away: &'static [&'static str],
    /// What is different from the others, whatever is set.
    pub differs: &'static str,
}

pub const ALL: [Manual; 4] = [
    Manual {
        name: "Medal",
        program: Program {
            key: "medal",
            processes: &["medal*"],
            services: &[],
        },
        setup: &[
            "In Medal, open Settings, Recorder (or Clipping), and write down what is set, to restore it later.",
            "Set 1080p, 60 FPS, 20 Mbit/s, H.264 with NVENC, clip length 30 seconds, and no microphone.",
            "Start `snapclutch-bench game --seconds 60`, and add it to Medal as a game (Settings, Games, Add game), \
             or let Medal record the whole screen.",
            "Quit Medal from its tray icon. Closing the window is not enough.",
        ],
        on: "Start Medal, wait until its tray icon is there, and close its window.",
        off: "Quit Medal from its tray icon.",
        save: "F8",
        gives_away: &["medal.exe", "medalencoder.exe"],
        differs: "Its window stays in memory as a hidden browser, also when it is closed.",
    },
    Manual {
        name: "NVIDIA Instant Replay",
        program: Program {
            key: "nvidia",
            processes: &["nvcontainer.exe", "nvidia overlay.exe", "nvidia app.exe", "nvsphelper64.exe"],
            services: &["NvContainerLocalSystem"],
        },
        setup: &[
            "In the NVIDIA App, open Settings and switch the NVIDIA overlay on.",
            "Press Alt+Z, open the settings of the overlay, Video capture, and write down what is set.",
            "Set the Instant Replay length to 30 seconds, 1080p, 60 FPS, 20 Mbit/s and H.264, and the microphone off.",
            "Allow desktop capture in the privacy settings, because the overlay does not know the test game.",
            "Leave Instant Replay off for now (Alt+Shift+F10 switches it).",
        ],
        on: "Press Alt+Shift+F10 to switch Instant Replay on.",
        off: "Press Alt+Shift+F10 to switch Instant Replay off.",
        save: "Alt+F10",
        gives_away: &[],
        differs: "Its processes run all the time if the NVIDIA App is installed, also without a recording. It keeps \
                  the replay on the disk.",
    },
    Manual {
        name: "Xbox Game Bar",
        program: Program {
            key: "gamebar",
            processes: &["gamebar*", "xboxgamebar*", "bcastdvr.exe"],
            services: &["BcastDVRUserService"],
        },
        setup: &[
            "In Windows' settings, open Gaming, Captures, and write down what is set.",
            "Set the length of `Record what happened` to 30 seconds, 60 FPS, video quality High, and the microphone off. \
             Resolution and bitrate cannot be set.",
            "Leave `Record what happened` off for now.",
            "Start `snapclutch-bench game --seconds 60`, press Win+G and tick `Remember this is a game` in the settings \
             of the Game Bar.",
        ],
        on: "In Windows' settings, Gaming, Captures, switch `Record what happened` on.",
        off: "In Windows' settings, Gaming, Captures, switch `Record what happened` off.",
        save: "Win+Alt+G",
        gives_away: &[],
        differs: "Its bitrate cannot be set. The recorder runs in a service of Windows, which is counted.",
    },
    Manual {
        name: "Steam Game Recording",
        program: Program {
            key: "steam",
            processes: &["steam.exe", "steamwebhelper.exe", "gameoverlayui*", "steamservice.exe"],
            services: &["Steam Client Service"],
        },
        setup: &[
            "In Steam, open Settings, Game Recording, and write down what is set.",
            "Choose custom quality: 1080p, 60 FPS, 20 Mbit/s, H.264, and no microphone. Leave the recording off.",
            "Steam only records games it started, and what they start. Add `snapclutch-bench.exe` as a non-Steam game \
             (Games, Add a Non-Steam Game), with the launch options `run --recorders steam`, and leave its overlay on.",
            "Start this run from Steam. It cannot be combined with the others.",
        ],
        on: "In Steam's settings, Game Recording, choose Record in the background.",
        off: "In Steam's settings, Game Recording, switch the recording off.",
        save: "Ctrl+F11",
        gives_away: &[],
        differs: "It writes to the disk all the time. The runs without it have Steam and its overlay too, so only the \
                  recording itself is compared.",
    },
];

impl Manual {
    pub fn find(key: &str) -> Option<&'static Self> {
        ALL.iter().find(|one| one.program.key == key)
    }

    pub fn about(&self) -> Recorder {
        Recorder {
            key: self.program.key.into(),
            name: self.name.into(),
            version: String::new(),
            settings: format!("Set by hand, see the guide. {}", self.differs),
            manual: true,
        }
    }
}
