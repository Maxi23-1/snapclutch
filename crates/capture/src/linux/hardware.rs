//! What this computer has, read from the files of the kernel.

use super::{
    info::Info,
    matroska::{Found, Kind, Reader},
    order::{self, Source},
    program::{self, Program},
};
use crate::unix::free_disk;
use snapclutch_core::{CaptureConfig, Codec, EncoderInfo, EncoderKind, Gpu, Hardware, Monitor};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc::channel,
    time::Duration,
};

const GIGABYTE: u64 = 1 << 30;

pub fn hardware(clips_folder: &Path) -> Hardware {
    let root = Path::new("/");
    let gpus = gpus(root);
    let info = program::known().ok().map(|(_, info)| info);
    let mut monitors = super::screens::monitors();
    if let Some(info) = info.as_ref().filter(|_| monitors.is_empty()) {
        monitors = known_monitors(info);
    }
    let processor = Processor::read(&text(&root.join("proc/cpuinfo")));
    Hardware {
        cpu: processor.name,
        cores: processor.cores,
        threads: std::thread::available_parallelism().map_or(1, |count| count.get() as u32),
        memory: memory(&text(&root.join("proc/meminfo"))),
        encoders: info.map_or_else(Vec::new, |info| encoders(&info, &gpus)),
        gpus,
        monitors,
        free_disk: free_disk(clips_folder),
        on_battery: on_battery(root),
    }
}

fn text(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.trim_end().to_owned()
}

/// For desktops that do not say it themselves.
fn known_monitors(info: &Info) -> Vec<Monitor> {
    let monitors = info.monitors.iter().enumerate();
    monitors
        .map(|(index, (name, (width, height)))| Monitor {
            id: name.clone(),
            name: name.clone(),
            width: *width,
            height: *height,
            refresh: 60.0,
            primary: index == 0,
            hdr: false,
        })
        .collect()
}

fn encoders(info: &Info, gpus: &[Gpu]) -> Vec<EncoderInfo> {
    let is_maker = |gpu: &&Gpu| (gpu.vendor == "NVIDIA") == info.nvidia;
    let card = gpus.iter().find(is_maker).or(gpus.first());
    let card = card.map_or(String::new(), |gpu| gpu.name.clone());
    let encoder = |(kind, codec)| EncoderInfo {
        kind,
        codec,
        gpu: card.clone(),
        tested: false,
        speed: None,
    };
    info.encoders().into_iter().map(encoder).collect()
}

#[derive(Debug, Default, PartialEq)]
struct Processor {
    name: String,
    cores: u32,
}

impl Processor {
    fn read(text: &str) -> Self {
        let mut found = Self::default();
        let mut cores = HashSet::new();
        for processor in text.split("\n\n") {
            let value = |name: &str| {
                let mut lines = processor.lines().filter_map(|line| line.split_once(':'));
                lines
                    .find(|(key, _)| key.trim() == name)
                    .map(|(_, value)| value.trim())
            };
            if let Some(name) = value("model name").filter(|_| found.name.is_empty()) {
                found.name = name.to_owned();
            }
            if let Some(core) = value("core id") {
                cores.insert((value("physical id").unwrap_or_default(), core));
            }
        }
        found.cores = cores.len() as u32;
        if cores.is_empty() {
            // Not every processor says it.
            found.cores = text
                .lines()
                .filter(|line| line.starts_with("processor"))
                .count() as u32;
        }
        found
    }
}

fn memory(text: &str) -> u32 {
    let line = text.lines().find_map(|line| line.strip_prefix("MemTotal:"));
    let kilobytes = line.and_then(|line| line.trim().trim_end_matches("kB").trim().parse().ok());
    (kilobytes.unwrap_or(0u64) / 1024) as u32
}

fn gpus(root: &Path) -> Vec<Gpu> {
    let folder = root.join("sys/class/drm");
    let cards = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let mut cards: Vec<_> = cards
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        // `card0-DP-1` is a plug of a card.
        .filter(|name| name.starts_with("card") && !name.contains('-'))
        .collect();
    cards.sort();
    let names = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"];
    let names = names
        .iter()
        .map(|path| root.join(path))
        .find(|path| path.exists());
    let names = names.map_or(String::new(), |path| {
        String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned()
    });
    cards
        .iter()
        .filter_map(|card| gpu(root, &folder.join(card).join("device"), &names))
        .collect()
}

fn gpu(root: &Path, device: &Path, names: &str) -> Option<Gpu> {
    let id = |name: &str| {
        text(&device.join(name))
            .trim_start_matches("0x")
            .to_lowercase()
    };
    let (maker, model) = (id("vendor"), id("device"));
    if maker.is_empty() {
        return None;
    }
    let about = text(&device.join("uevent"));
    let about = |name: &str| {
        let line = about
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        line.unwrap_or_default().to_owned()
    };
    let slot = about("PCI_SLOT_NAME");
    let vendor = match maker.as_str() {
        "10de" => "NVIDIA",
        "1002" => "AMD",
        "8086" => "Intel",
        _ => "",
    };
    let own = text(&device.join("mem_info_vram_total"))
        .parse::<u64>()
        .unwrap_or(0);
    let known = text(
        &root
            .join("proc/driver/nvidia/gpus")
            .join(&slot)
            .join("information"),
    );
    let known = known.lines().find_map(|line| line.strip_prefix("Model:"));
    let name = match known {
        Some(name) => name.trim().to_owned(),
        None => card_name(names, &maker, &model).unwrap_or_else(|| format!("{vendor} {model}")),
    };
    let nvidia = text(&root.join("sys/module/nvidia/version"));
    let driver = if maker == "10de" && !nvidia.is_empty() {
        nvidia
    } else {
        // Mesa does not say its version without being loaded. It usually changes together with the kernel.
        format!(
            "{} {}",
            about("DRIVER"),
            text(&root.join("proc/sys/kernel/osrelease"))
        )
    };
    Some(Gpu {
        name,
        vendor: vendor.into(),
        memory: (own / 1024 / 1024) as u32,
        integrated: match vendor {
            // Intel puts it there in every processor. Its cards have other places.
            "Intel" => slot.ends_with("00:02.0"),
            "AMD" => own <= 4 * GIGABYTE,
            _ => false,
        },
        driver,
    })
}

/// Looks into the list of all PCI devices. What is in brackets is the name on the box.
fn card_name(names: &str, maker: &str, model: &str) -> Option<String> {
    let own = names.split_once(&format!("\n{maker}  "))?.1;
    let line = own
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .find_map(|line| {
            line.strip_prefix('\t')?
                .strip_prefix(model)?
                .strip_prefix("  ")
        })?;
    let short = line
        .rsplit_once('[')
        .and_then(|(_, rest)| rest.strip_suffix(']'));
    Some(short.unwrap_or(line).to_owned())
}

fn on_battery(root: &Path) -> bool {
    let sources = std::fs::read_dir(root.join("sys/class/power_supply"));
    sources.into_iter().flatten().flatten().any(|source| {
        let is = |name: &str, value: &str| text(&source.path().join(name)) == value;
        // Mice and controllers have batteries too.
        is("type", "Battery") && is("status", "Discharging") && !is("scope", "Device")
    })
}

pub fn test_encoders() -> Vec<EncoderInfo> {
    let Ok((program, info)) = program::known() else {
        return Vec::new();
    };
    let mut found = encoders(&info, &gpus(Path::new("/")));
    if program.may_ask_for_password(info.wayland) || info.monitors.is_empty() {
        // Nobody wants to type a password for a test, so what the driver lists has to be enough.
        return found;
    }
    let mut works = HashSet::new();
    for encoder in &mut found {
        // They come with the best one first, and the others are only for when it fails.
        if !works.contains(&encoder.codec) && try_out(&program, &info, encoder.kind, encoder.codec)
        {
            encoder.tested = true;
            works.insert(encoder.codec);
        }
    }
    found
}

/// Records the screen for a moment and throws it away.
fn try_out(program: &Program, info: &Info, kind: EncoderKind, codec: Codec) -> bool {
    const PICTURES: usize = 30;
    const PATIENCE: Duration = Duration::from_secs(5);
    let config = CaptureConfig {
        codec,
        height: 1080,
        ..CaptureConfig::default()
    };
    let order = order::recording(&config, info.version, &Source::AnyMonitor, None, kind, &[]);
    let mut command = program.command(&order);
    let Ok(mut child) = command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    let pipe = child.stdout.take();
    let (send, result) = channel();
    std::thread::spawn(move || {
        let mut reader = Reader::new(std::io::BufReader::new(pipe?));
        let mut count = 0;
        let mut is_right = false;
        while let Ok(next) = reader.next() {
            match next {
                Found::Tracks(tracks) => {
                    let mut tracks = tracks.iter();
                    is_right = tracks
                        .any(|t| matches!(t.kind, Kind::Video { codec: c, .. } if c == codec));
                }
                Found::Block { .. } => count += 1,
            }
            if count == PICTURES {
                let _ = send.send(is_right);
            }
        }
        Some(())
    });
    let worked = result.recv_timeout(PATIENCE).unwrap_or(false);
    program::interrupt(&child);
    program::end(&mut child, Duration::from_secs(2));
    worked
}

/// A folder for what has to be remembered, after the rules of the desktops.
pub fn state_folder() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = || Some(Path::new(&std::env::var_os("HOME")?).join(".local/state"));
    Some(set.or_else(home)?.join("snapclutch"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_cores_and_not_threads() {
        let one = |id: u32, core: u32| {
            format!("processor\t: {id}\nmodel name\t: AMD Ryzen 7 5800X 8-Core Processor\nphysical id\t: 0\ncore id\t\t: {core}\n")
        };
        let text = [one(0, 0), one(1, 1), one(2, 0), one(3, 1)].join("\n");
        let expected = Processor {
            name: "AMD Ryzen 7 5800X 8-Core Processor".into(),
            cores: 2,
        };
        assert_eq!(Processor::read(&text), expected);
        assert_eq!(
            Processor::read("processor\t: 0\n\nprocessor\t: 1\n").cores,
            2
        );
        assert_eq!(
            memory("MemTotal:       16314356 kB\nMemFree: 1 kB\n"),
            15931
        );
    }

    #[test]
    fn describes_the_cards() {
        let root = std::env::temp_dir().join(format!("snapclutch-cards-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("sys/class/drm/card1/device/vendor", "0x1002\n");
        write("sys/class/drm/card1/device/device", "0x73bf\n");
        write(
            "sys/class/drm/card1/device/mem_info_vram_total",
            "17163091968\n",
        );
        write(
            "sys/class/drm/card1/device/uevent",
            "DRIVER=amdgpu\nPCI_SLOT_NAME=0000:0a:00.0\n",
        );
        write("sys/class/drm/card1-DP-1/status", "connected\n");
        write("sys/class/drm/card0/device/vendor", "0x10de\n");
        write("sys/class/drm/card0/device/device", "0x2484\n");
        write(
            "sys/class/drm/card0/device/uevent",
            "DRIVER=nvidia\nPCI_SLOT_NAME=0000:09:00.0\n",
        );
        write("sys/module/nvidia/version", "610.88\n");
        write("proc/sys/kernel/osrelease", "6.18.2-arch1-1\n");
        write(
            "proc/driver/nvidia/gpus/0000:09:00.0/information",
            "Model: \t\t NVIDIA GeForce RTX 3070\n",
        );
        write("sys/class/power_supply/BAT0/type", "Battery\n");
        write("sys/class/power_supply/BAT0/status", "Discharging\n");
        write(
            "usr/share/hwdata/pci.ids",
            "# list\n1001  Other\n\t73bf  Wrong\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
             \t73af  Navi 21\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n\t\t1002 0e3a  Sub\n",
        );
        let found = gpus(&root);
        assert!(on_battery(&root));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "NVIDIA GeForce RTX 3070");
        assert_eq!(
            (found[0].driver.as_str(), found[0].integrated),
            ("610.88", false)
        );
        assert_eq!(found[1].name, "Radeon RX 6800/6800 XT / 6900 XT");
        assert_eq!((found[1].memory, found[1].integrated), (16368, false));
        assert_eq!(found[1].driver, "amdgpu 6.18.2-arch1-1");
    }

    #[test]
    fn the_disk_of_a_folder_that_is_not_there_yet() {
        assert_eq!(
            free_disk(Path::new("/tmp/not/there/yet")),
            free_disk(Path::new("/tmp"))
        );
    }
}
