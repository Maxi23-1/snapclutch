use crate::error::{AppError, Result};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use tauri::{AppHandle, Manager};

/// Points the app at another data folder, for tests. Clips go there too.
const OVERRIDE: &str = "SNAPCLUTCH_DATA_DIR";
/// The folder of the portable version, next to the program.
const PORTABLE: &str = "data";

/// Where the portable version keeps everything: next to the program, if there is a file called
/// `portable` or the folder is already there.
fn portable_folder(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    let marked = ["portable", "portable.txt"]
        .iter()
        .any(|name| folder.join(name).is_file());
    let data = folder.join(PORTABLE);
    (marked || data.is_dir()).then_some(data)
}

/// The data folder of the portable version, if this is it. Only on Windows: an AppImage or an app
/// on a Mac cannot write next to itself.
fn portable() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        let program = std::env::current_exe().ok().filter(|_| cfg!(windows))?;
        portable_folder(&program)
    };
    FOLDER.get_or_init(find).as_deref()
}

/// A data folder that is not where the system says.
fn own_root() -> Option<PathBuf> {
    let named = std::env::var_os(OVERRIDE).map(PathBuf::from);
    named.or_else(|| portable().map(Path::to_owned))
}

pub fn is_portable() -> bool {
    !is_test() && portable().is_some()
}

/// Somebody tries things out, so nothing outside of the data folder may change.
pub fn is_test() -> bool {
    std::env::var_os(OVERRIDE).is_some()
}

/// Another data folder is another Snapclutch, which may run next to the usual one.
pub fn instance_name(identifier: &str) -> String {
    match own_root() {
        Some(root) => {
            let mut hasher = DefaultHasher::new();
            root.as_os_str().hash(&mut hasher);
            format!("{identifier}.{:x}", hasher.finish())
        }
        None => identifier.to_owned(),
    }
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
    /// Set only for a data folder of our own; otherwise the system decides.
    pub browser: Option<PathBuf>,
    /// Where clips go unless the user chose another folder.
    pub videos: PathBuf,
}

impl Paths {
    pub fn new(app: &AppHandle) -> Result<Self> {
        let own = own_root();
        let system = app.path();
        let videos = match &own {
            Some(root) if is_test() => root.join("clips"),
            _ => system
                .video_dir()
                .or_else(|_| system.home_dir())?
                .join("Snapclutch"),
        };
        let paths = Self {
            browser: own.as_ref().map(|root| root.join("browser")),
            root: match own {
                Some(root) => root,
                None => system.local_data_dir()?.join("Snapclutch"),
            },
            videos,
        };
        paths.prepare().map_err(|error| {
            // The user is told which folder it is.
            AppError::other(format!("{}\n{error}", paths.root.display()))
        })?;
        Ok(paths)
    }

    /// Fails if nothing can be written there.
    fn prepare(&self) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        try_writing(&self.root)?;
        self.clear_leftovers()
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn hardware(&self) -> PathBuf {
        self.root.join("hardware.json")
    }

    pub fn games(&self) -> PathBuf {
        self.root.join("games.json")
    }

    pub fn window(&self) -> PathBuf {
        self.root.join("window.json")
    }

    /// The index of all clips and its journal.
    pub fn library(&self) -> PathBuf {
        self.root.join("library")
    }

    /// A folder for each project of the editor.
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    /// Things that can be made again, but are kept because that takes a while.
    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Small pictures of clips.
    pub fn pictures(&self) -> PathBuf {
        self.cache().join("pictures")
    }

    pub fn icons(&self) -> PathBuf {
        self.cache().join("icons")
    }

    /// Lighter copies of videos for the editor.
    pub fn previews(&self) -> PathBuf {
        self.cache().join("previews")
    }

    /// Decoded sound of the editor. The number goes up when the format of the files changes.
    pub fn decoded(&self) -> PathBuf {
        self.cache().join("sound-1")
    }

    /// The sounds of clips by themselves, and their waves.
    pub fn clip_sounds(&self) -> PathBuf {
        self.cache().join("clip-sounds")
    }

    /// What was looked at before it is downloaded.
    pub fn looked_at(&self) -> PathBuf {
        self.temporary().join("previews")
    }

    /// Videos that were made for the clipboard. They stay for a day, because whoever pastes them later
    /// needs the file.
    pub fn shared(&self) -> PathBuf {
        self.cache().join("shared")
    }

    /// Deletes what was made for the clipboard long ago.
    pub fn clear_shared(&self) {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        remove_older(&self.shared(), DAY);
    }

    /// What the image editor needs besides the picture itself: its layers and the original file.
    pub fn images(&self) -> PathBuf {
        self.root.join("images")
    }

    /// Unfinished files and the part of the replay that does not fit into memory. Emptied at every
    /// start and end.
    pub fn temporary(&self) -> PathBuf {
        self.root.join("temporary")
    }

    /// What a run that ended badly left behind. That may be gigabytes, so it is only put aside here
    /// and deleted while the app goes on starting.
    fn clear_leftovers(&self) -> io::Result<()> {
        let folder = self.temporary();
        let aside = self.root.join("old");
        let has_leftovers = fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some());
        if has_leftovers && (aside.exists() || fs::rename(&folder, &aside).is_err()) {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        if aside.exists() {
            crate::util::aside("cleaning", move || {
                // What cannot be deleted now goes with the next start.
                let _ = fs::remove_dir_all(aside);
            });
        }
        Ok(())
    }

    /// For when the app closes.
    pub fn empty_temporary(&self) {
        for file in fs::read_dir(self.temporary())
            .into_iter()
            .flatten()
            .flatten()
        {
            // Whatever is still in use goes with the next start.
            let _ = remove(&file.path());
        }
    }
}

/// Deletes what is in a folder and has not changed for this long.
pub fn remove_older(folder: &Path, than: Duration) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let changed = file.metadata().and_then(|data| data.modified()).ok();
        let age = changed.and_then(|changed| changed.elapsed().ok());
        if age.is_some_and(|age| age > than) {
            let _ = remove(&file.path());
        }
    }
}

pub fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Bytes used by a folder and everything in it.
pub fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(data) if data.is_dir() => folder_size(&entry.path()),
            Ok(data) => data.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Fails if nothing can be written into this folder. Only trying tells, because rights are not all that can forbid it.
pub fn try_writing(folder: &Path) -> io::Result<()> {
    let probe = folder.join(".writable");
    fs::write(&probe, [])?;
    fs::remove_file(probe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    fn paths(root: &Path) -> Paths {
        Paths {
            root: root.to_owned(),
            browser: None,
            videos: root.join("clips"),
        }
    }

    #[test]
    fn a_file_or_a_folder_makes_it_portable() {
        let folder = TestFolder::new();
        let program = folder.0.join("snapclutch.exe");
        let data = folder.0.join("data");
        assert_eq!(portable_folder(&program), None);
        for marker in ["portable", "portable.txt"] {
            let marker = folder.0.join(marker);
            fs::write(&marker, "").unwrap();
            assert_eq!(portable_folder(&program), Some(data.clone()));
            fs::remove_file(marker).unwrap();
        }
        fs::create_dir(&data).unwrap();
        assert_eq!(portable_folder(&program), Some(data));
    }

    #[test]
    fn leftovers_go_and_the_rest_stays() {
        let folder = TestFolder::new();
        let paths = paths(&folder.0);
        paths.prepare().unwrap();
        fs::write(paths.temporary().join("half.mp4"), "x").unwrap();
        fs::create_dir_all(paths.pictures()).unwrap();
        fs::write(paths.pictures().join("kept.jpg"), "x").unwrap();
        paths.prepare().unwrap();
        assert_eq!(folder_size(&paths.temporary()), 0);
        assert_eq!(folder_size(&paths.cache()), 1);
        assert!(!paths.root.join(".writable").exists());
        fs::write(paths.temporary().join("half.mp4"), "x").unwrap();
        paths.empty_temporary();
        assert_eq!(folder_size(&paths.temporary()), 0);
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_noticed() {
        let folder = TestFolder::new();
        let root = folder.0.join("file");
        fs::write(&root, "in the way").unwrap();
        assert!(paths(&root).prepare().is_err());
    }
}
