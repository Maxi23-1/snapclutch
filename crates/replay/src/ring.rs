use crate::{disk, pool::BLOCK};
use std::{
    collections::BTreeSet,
    fs::{File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
};

const PREFIX: &str = "snapclutch-";
const SUFFIX: &str = ".ring";

/// One file with a fixed number of places for blocks. A place is used again when nothing refers to it any more.
pub struct Ring {
    file: File,
    folder: PathBuf,
    places: Mutex<Places>,
    #[cfg(test)]
    pub broken: Arc<Broken>,
}

/// Lets tests pull the plug.
#[cfg(test)]
#[derive(Default)]
pub struct Broken {
    pub writes: std::sync::atomic::AtomicBool,
    pub reads: std::sync::atomic::AtomicBool,
}

/// Games and the system need some of the drive too. A replay that is a little shorter is better than a full one.
const LEFT: u64 = 2 << 30;

fn leave_room(folder: &Path, bytes: u64) -> io::Result<()> {
    match disk::free(folder) {
        Some(free) if free < bytes + LEFT => Err(io::ErrorKind::StorageFull.into()),
        _ => Ok(()),
    }
}

struct Places {
    free: BTreeSet<u32>,
    count: u32,
    /// Where the search for a free place goes on, so that writing stays sequential.
    next: u32,
}

impl Ring {
    /// Reserves the space at once, so that a full disk shows here and the file stays in one piece.
    pub fn create(folder: &Path, places: u32) -> io::Result<Arc<Self>> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(folder)?;
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("{PREFIX}{}-{number}{SUFFIX}", std::process::id()));
        let bytes = places as u64 * BLOCK as u64;
        leave_room(folder, bytes)?;
        let file = open(&path)?;
        file.set_len(bytes)?;
        Ok(Arc::new(Self {
            file,
            folder: folder.to_owned(),
            places: Mutex::new(Places {
                free: (0..places).collect(),
                count: places,
                next: 0,
            }),
            #[cfg(test)]
            broken: Default::default(),
        }))
    }

    pub fn bytes(&self) -> u64 {
        self.places.lock().unwrap().count as u64 * BLOCK as u64
    }

    /// The next free place. Only for the one thread that writes.
    pub fn take(self: &Arc<Self>) -> io::Result<Slot> {
        let mut places = self.places.lock().unwrap();
        if places.free.is_empty() {
            // The picture became harder to compress, or a snapshot holds on to old places.
            let old = places.count;
            let count = old + (old / 8).max(16);
            // Nobody has to wait for the disk to give back a place.
            drop(places);
            leave_room(&self.folder, (count - old) as u64 * BLOCK as u64)?;
            self.file.set_len(count as u64 * BLOCK as u64)?;
            places = self.places.lock().unwrap();
            places.free.extend(old..count);
            places.count = count;
        }
        let next = places.next;
        let index = places.free.range(next..).next().or(places.free.first());
        let index = *index.expect("there is a free place");
        places.free.remove(&index);
        places.next = index + 1;
        Ok(Slot {
            ring: self.clone(),
            index,
        })
    }
}

/// A block in the file. Its place is not written again before this is dropped.
pub struct Slot {
    ring: Arc<Ring>,
    index: u32,
}

impl Slot {
    /// Writes a full block.
    pub fn write(&self, block: &[u8]) -> io::Result<()> {
        debug_assert_eq!(block.len(), BLOCK);
        #[cfg(test)]
        if self.ring.broken.writes.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        write_at(&self.ring.file, block, self.index as u64 * BLOCK as u64)
    }

    /// Fills `block`, which has the size of a block.
    pub fn read(&self, block: &mut [u8]) -> io::Result<()> {
        #[cfg(test)]
        if self.ring.broken.reads.load(Ordering::Relaxed) {
            return Err(io::Error::other("the disk is gone"));
        }
        read_at(&self.ring.file, block, self.index as u64 * BLOCK as u64)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.ring.places.lock().unwrap().free.insert(self.index);
    }
}

/// Deletes ring files that a power cut left behind. The ones in use cannot be deleted.
pub fn clean(folder: &Path) {
    let Ok(files) = std::fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// The system deletes the file when the last handle is closed, also after a crash.
#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
}

#[cfg(unix)]
fn open(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)?;
    // The open file stays usable without its name.
    std::fs::remove_file(path)?;
    Ok(file)
}

#[cfg(windows)]
fn write_at(file: &File, mut data: &[u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !data.is_empty() {
        let written = file.seek_write(data, at)?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        data = &data[written..];
        at += written as u64;
    }
    Ok(())
}

#[cfg(windows)]
fn read_at(file: &File, mut data: &mut [u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !data.is_empty() {
        let read = file.seek_read(data, at)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        data = &mut data[read..];
        at += read as u64;
    }
    Ok(())
}

#[cfg(unix)]
fn write_at(file: &File, data: &[u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, data, at)
}

#[cfg(unix)]
fn read_at(file: &File, data: &mut [u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, data, at)
}
