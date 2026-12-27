//! Decoded sounds, in one folder for each project, because media are only unique within one.

use crate::util::{lock, Id};
use snapclutch_studio::Store;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
    time::SystemTime,
};

/// Bytes of decoded sound that are kept, about 90 minutes. Decoding a clip again takes a moment.
const MOST: u64 = 2 << 30;

/// The stores that somebody still uses. An export may outlive the editor.
#[derive(Default)]
pub struct Stores(Mutex<HashMap<Id, Weak<Store>>>);

/// When it was last used, its size and where it is.
type Folder = (Option<SystemTime>, u64, PathBuf);

fn look(folder: &Path) -> Folder {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let about = files.filter_map(|file| file.metadata().ok());
    let (used, size) = about.fold((None, 0), |(used, size), file| {
        (file.modified().ok().max(used), size + file.len())
    });
    (used, size, folder.to_owned())
}

/// Folders that have to go, oldest first.
fn too_much(mut folders: Vec<Folder>, most: u64) -> Vec<PathBuf> {
    folders.sort();
    let mut size: u64 = folders.iter().map(|(_, size, _)| size).sum();
    let mut gone = Vec::new();
    for (_, bytes, folder) in folders {
        if size <= most {
            break;
        }
        size -= bytes;
        gone.push(folder);
    }
    gone
}

impl Stores {
    pub fn open(&self, root: &Path, project: &str) -> io::Result<Arc<Store>> {
        let mut stores = lock(&self.0);
        stores.retain(|_, store| store.strong_count() > 0);
        if let Some(store) = stores.get(project).and_then(Weak::upgrade) {
            return Ok(store);
        }
        let store = Arc::new(Store::new(root.join(project))?);
        stores.insert(project.to_owned(), Arc::downgrade(&store));
        Ok(store)
    }

    fn is_used(&self, project: &str) -> bool {
        lock(&self.0)
            .get(project)
            .is_some_and(|store| store.strong_count() > 0)
    }

    pub fn forget(&self, root: &Path, project: &str) {
        if !self.is_used(project) {
            let _ = fs::remove_dir_all(root.join(project));
        }
    }

    /// Deletes what was not used for the longest time.
    pub fn tidy(&self, root: &Path) {
        let folders = fs::read_dir(root).into_iter().flatten().flatten();
        let folders = folders
            .filter(|folder| !self.is_used(&folder.file_name().to_string_lossy()))
            .map(|folder| look(&folder.path()));
        for folder in too_much(folders.collect(), MOST) {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;
    use std::time::Duration;

    #[test]
    fn the_oldest_sounds_go_first() {
        let at = |seconds| Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        let folders = vec![
            (at(3), 50, "c".into()),
            (at(1), 40, "a".into()),
            (at(2), 30, "b".into()),
        ];
        assert_eq!(too_much(folders.clone(), 120), Vec::<PathBuf>::new());
        assert_eq!(too_much(folders.clone(), 100), [PathBuf::from("a")]);
        assert_eq!(
            too_much(folders, 60),
            [PathBuf::from("a"), PathBuf::from("b")]
        );
    }

    #[test]
    fn a_store_in_use_is_shared_and_stays() {
        let folder = TestFolder::new();
        let stores = Stores::default();
        let one = stores.open(&folder.0, "p").unwrap();
        assert!(Arc::ptr_eq(&one, &stores.open(&folder.0, "p").unwrap()));
        stores.forget(&folder.0, "p");
        assert!(folder.0.join("p").exists());
        drop(one);
        stores.forget(&folder.0, "p");
        assert!(!folder.0.join("p").exists());
    }
}
