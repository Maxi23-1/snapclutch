//! The list of all clips. On disk it is one file that only grows: a line for every change. Now and then
//! it is written anew. So saving a clip costs one short line, and a crash can only take the last one.

use crate::util::Id;
use serde::{Deserialize, Serialize};
use snapclutch_core::Clip;
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// This many outdated lines are not worth writing everything anew.
const MOST_OUTDATED: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub id: Id,
    pub name: String,
}

/// A clip, and what only the library needs to know about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub clip: Clip,
    /// Where it was before it went to the trash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
}

impl From<Clip> for Entry {
    fn from(clip: Clip) -> Self {
        Self { clip, home: None }
    }
}

/// A line of the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Line {
    Put(Box<Entry>),
    Drop(Id),
    Albums(Vec<Album>),
}

impl Line {
    pub fn put(entry: &Entry) -> Self {
        Self::Put(Box::new(entry.clone()))
    }
}

#[derive(Debug, Default)]
pub struct Index {
    pub entries: HashMap<Id, Entry>,
    pub albums: Vec<Album>,
}

impl Index {
    pub fn apply(&mut self, line: Line) {
        match line {
            Line::Put(entry) => {
                self.entries.insert(entry.clip.id.clone(), *entry);
            }
            Line::Drop(id) => {
                self.entries.remove(&id);
            }
            Line::Albums(albums) => self.albums = albums,
        }
    }

    pub fn clips(&self) -> impl Iterator<Item = &Clip> {
        self.entries.values().map(|entry| &entry.clip)
    }
}

/// Reads all lines. A damaged one is skipped.
pub fn load(path: &Path) -> io::Result<Index> {
    let mut index = Index::default();
    let bytes = match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(index),
        bytes => bytes?,
    };
    let (mut lines, mut damaged) = (0, 0);
    for line in bytes.split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        lines += 1;
        match serde_json::from_slice(line) {
            Ok(line) => index.apply(line),
            Err(_) => damaged += 1,
        }
    }
    if damaged > 0 {
        eprintln!("library: {damaged} of {lines} lines were damaged");
    }
    if lines > index.entries.len() + index.albums.len().min(1) + MOST_OUTDATED {
        // Whatever is in damaged lines might still be of use to somebody.
        let kept = match damaged {
            0 => Ok(()),
            _ => fs::write(path.with_extension("damaged"), &bytes),
        };
        // On a full disk the long file still says everything.
        if let Err(error) = kept.and_then(|()| rewrite(path, &index)) {
            eprintln!("library: could not be written anew: {error}");
        }
    }
    Ok(index)
}

/// Adds lines without reading the rest: all of them, or none if that fails.
pub fn append(path: &Path, lines: &[Line]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut options = OpenOptions::new();
    let mut file = options.create(true).read(true).append(true).open(path)?;
    let before = file.metadata()?.len();
    let mut bytes = Vec::new();
    // The computer may have been switched off in the middle of a line.
    if before > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            bytes.push(b'\n');
        }
    }
    for line in lines {
        serde_json::to_writer(&mut bytes, line)?;
        bytes.push(b'\n');
    }
    let written = file.write_all(&bytes).and_then(|()| file.sync_data());
    drop(file);
    written.inspect_err(|_| cut_back(path, before))
}

/// Takes back what a full disk let through, or it would count after the next start.
fn cut_back(path: &Path, length: u64) {
    let file = OpenOptions::new().write(true).open(path);
    if let Err(error) = file.and_then(|file| file.set_len(length)) {
        eprintln!("library: a change that failed could not be taken back: {error}");
    }
}

fn rewrite(path: &Path, index: &Index) -> io::Result<()> {
    let fresh = path.with_extension("new");
    let mut file = BufWriter::new(File::create(&fresh)?);
    let albums = Line::Albums(index.albums.clone());
    for line in std::iter::once(albums).chain(index.entries.values().map(Line::put)) {
        serde_json::to_writer(&mut file, &line)?;
        file.write_all(b"\n")?;
    }
    file.into_inner()
        .map_err(io::IntoInnerError::into_error)?
        .sync_all()?;
    fs::copy(path, path.with_extension("bak"))?;
    fs::rename(fresh, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;
    use std::time::Instant;

    fn clip(id: &str, title: &str) -> Entry {
        Clip {
            id: id.into(),
            title: title.into(),
            path: format!("C:/Videos/Snapclutch/Rocket League/{id}.mp4").into(),
            ..Clip::default()
        }
        .into()
    }

    #[test]
    fn changes_add_up() {
        let folder = TestFolder::new();
        let path = folder.0.join("library").join("clips.jsonl");
        assert!(load(&path).unwrap().entries.is_empty());
        append(
            &path,
            &[Line::put(&clip("a", "one")), Line::put(&clip("b", "two"))],
        )
        .unwrap();
        append(
            &path,
            &[Line::put(&clip("a", "new")), Line::Drop("b".into())],
        )
        .unwrap();
        let id = "x".to_owned();
        let albums = vec![Album {
            id,
            name: "Best".into(),
        }];
        append(&path, &[Line::Albums(albums.clone())]).unwrap();
        let index = load(&path).unwrap();
        assert_eq!(index.entries.len(), 1);
        assert_eq!(index.entries["a"], clip("a", "new"));
        assert_eq!(index.albums, albums);
    }

    #[test]
    fn a_torn_line_costs_only_itself() {
        let folder = TestFolder::new();
        let path = folder.0.join("clips.jsonl");
        append(
            &path,
            &[Line::put(&clip("a", "one")), Line::put(&clip("b", "two"))],
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() - 9]).unwrap();
        append(&path, &[Line::put(&clip("c", "three"))]).unwrap();
        let index = load(&path).unwrap();
        let mut ids: Vec<_> = index.entries.keys().collect();
        ids.sort();
        assert_eq!(ids, ["a", "c"]);
    }

    #[test]
    fn a_change_that_failed_leaves_no_trace() {
        let folder = TestFolder::new();
        let path = folder.0.join("clips.jsonl");
        append(&path, &[Line::put(&clip("a", "one"))]).unwrap();
        let before = fs::read(&path).unwrap();
        append(
            &path,
            &[Line::put(&clip("b", "two")), Line::Drop("a".into())],
        )
        .unwrap();
        cut_back(&path, before.len() as u64);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_list_that_cannot_be_written_anew_still_opens() {
        let folder = TestFolder::new();
        let path = folder.0.join("clips.jsonl");
        let lines: Vec<Line> = (0..MOST_OUTDATED + 10)
            .map(|n| Line::put(&clip("a", &n.to_string())))
            .collect();
        append(&path, &lines).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(b"{ torn\n"))
            .unwrap();
        // Something is in the way, as good as a full disk.
        let damaged = path.with_extension("damaged");
        fs::create_dir(&damaged).unwrap();
        let long = fs::metadata(&path).unwrap().len();
        assert_eq!(load(&path).unwrap().entries.len(), 1);
        assert_eq!(fs::metadata(&path).unwrap().len(), long);
        fs::remove_dir(&damaged).unwrap();
        assert_eq!(load(&path).unwrap().entries.len(), 1);
        assert!(fs::metadata(&path).unwrap().len() < long);
        assert!(damaged.is_file());
    }

    #[test]
    fn outdated_lines_go_away() {
        let folder = TestFolder::new();
        let path = folder.0.join("clips.jsonl");
        let lines: Vec<Line> = (0..MOST_OUTDATED + 10)
            .map(|n| Line::put(&clip("a", &n.to_string())))
            .collect();
        append(&path, &lines).unwrap();
        let before = fs::metadata(&path).unwrap().len();
        let newest = load(&path).unwrap().entries["a"].clip.title.clone();
        assert!(fs::metadata(&path).unwrap().len() < before / 100);
        assert_eq!(load(&path).unwrap().entries["a"].clip.title, newest);
    }

    /// Prints a number for the report, and fails only if something is badly wrong.
    #[test]
    fn ten_thousand_clips_open_fast() {
        let folder = TestFolder::new();
        let path = folder.0.join("clips.jsonl");
        let lines: Vec<Line> = (0..10_000)
            .map(|n| Line::put(&clip(&format!("clip{n}"), "Rocket League")))
            .collect();
        append(&path, &lines).unwrap();
        let start = Instant::now();
        assert_eq!(load(&path).unwrap().entries.len(), 10_000);
        let took = start.elapsed();
        println!("10,000 clips opened in {took:?}");
        assert!(took.as_secs() < 5);
    }
}
