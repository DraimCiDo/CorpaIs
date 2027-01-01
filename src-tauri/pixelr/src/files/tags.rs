// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Colours the user gives files and folders (kept in `data/tags.json`). A file
//! is known by its path and by the number its drive has for it: so the colour
//! goes along when it is renamed or moved, wherever that is done, and stays when
//! a program writes the file anew under its old name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tag {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Tag {
    pub const ALL: [Tag; 6] = [Tag::Red, Tag::Orange, Tag::Yellow, Tag::Green, Tag::Blue, Tag::Purple];

    pub fn words(self) -> &'static str {
        match self {
            Tag::Red => crate::i18n::tr("Красная", "Red"),
            Tag::Orange => crate::i18n::tr("Оранжевая", "Orange"),
            Tag::Yellow => crate::i18n::tr("Жёлтая", "Yellow"),
            Tag::Green => crate::i18n::tr("Зелёная", "Green"),
            Tag::Blue => crate::i18n::tr("Синяя", "Blue"),
            Tag::Purple => crate::i18n::tr("Фиолетовая", "Purple"),
        }
    }

    /// What is typed for it.
    pub fn key(self) -> &'static str {
        match self {
            Tag::Red => "red",
            Tag::Orange => "orange",
            Tag::Yellow => "yellow",
            Tag::Green => "green",
            Tag::Blue => "blue",
            Tag::Purple => "purple",
        }
    }

    pub fn named(word: &str) -> Option<Tag> {
        Tag::ALL.into_iter().find(|t| t.key() == word)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Tagged {
    path: PathBuf,
    /// 0: its drive gives no numbers that stay.
    #[serde(default)]
    id: u64,
    tag: Tag,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(from = "Vec<Tagged>", into = "Vec<Tagged>")]
pub struct Tags {
    all: Vec<Tagged>,
    paths: HashMap<String, usize>,
    ids: HashMap<(u8, u64), usize>,
}

impl From<Vec<Tagged>> for Tags {
    fn from(all: Vec<Tagged>) -> Tags {
        let paths = all.iter().enumerate().map(|(i, t)| (key(&t.path), i)).collect();
        let ids = all.iter().enumerate().filter(|(_, t)| t.id != 0).map(|(i, t)| ((drive(&t.path), t.id), i)).collect();
        Tags { all, paths, ids }
    }
}

impl From<Tags> for Vec<Tagged> {
    fn from(t: Tags) -> Vec<Tagged> {
        t.all
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// The letter of its drive: numbers are only told apart on one.
fn drive(path: &Path) -> u8 {
    path.as_os_str().as_encoded_bytes().first().map_or(0, u8::to_ascii_uppercase)
}

impl Tags {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The colour of the file at `path`; `id`: its number, 0 where there is none.
    pub fn of(&self, path: &Path, id: u64) -> Option<Tag> {
        // Nearly nobody has any: then nothing is looked up.
        if self.all.is_empty() {
            return None;
        }
        // By its number first; else by its name, as many programs write a file
        // anew when they save it.
        let by_id = (id != 0).then(|| self.ids.get(&(drive(path), id))).flatten();
        by_id.or_else(|| self.paths.get(&key(path))).map(|i| self.all[*i].tag)
    }

    /// Those with this colour, by where they were last.
    pub fn with(&self, tag: Tag) -> impl Iterator<Item = &Path> {
        self.all.iter().filter(move |t| t.tag == tag).map(|t| t.path.as_path())
    }

    /// The same with another colour for these, or none.
    fn put(&self, files: &[(PathBuf, u64)], tag: Option<Tag>) -> Tags {
        let ours = |t: &Tagged| files.iter().any(|(p, id)| key(p) == key(&t.path) || (*id != 0 && *id == t.id && drive(p) == drive(&t.path)));
        let kept = self.all.iter().filter(|t| !ours(t)).cloned();
        let new = files.iter().filter_map(|(path, id)| Some(Tagged { path: path.clone(), id: *id, tag: tag? }));
        kept.chain(new).collect::<Vec<_>>().into()
    }

    /// The same with where these are now: they are known by their numbers, or
    /// have other ones since they were written anew. None: nothing has changed.
    pub fn moved(&self, there: impl Iterator<Item = (PathBuf, u64)>) -> Option<Tags> {
        let mut now: HashMap<usize, (PathBuf, u64)> = HashMap::new();
        let mut named = Vec::new();
        for (path, id) in there {
            match self.ids.get(&(drive(&path), id)).filter(|_| id != 0) {
                Some(i) => drop(now.insert(*i, (path, id))),
                None => named.extend(self.paths.get(&key(&path)).map(|i| (*i, (path, id)))),
            }
        }
        // A new file under the old name of one that went on isn't that one.
        for (i, file) in named {
            now.entry(i).or_insert(file);
        }
        now.retain(|i, (path, id)| self.all[*i].path != *path || self.all[*i].id != *id);
        if now.is_empty() {
            return None;
        }
        let all = self.all.iter().enumerate().map(|(i, t)| now.remove(&i).map_or_else(|| t.clone(), |(path, id)| Tagged { path, id, tag: t.tag }));
        Some(all.collect::<Vec<_>>().into())
    }
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("file-tags.json")
}

pub fn load() -> Tags {
    crate::kept::load(&file()).unwrap_or_default()
}

/// Gives these a colour, or takes it away; answers with all there are then.
/// What another window has done meanwhile stays.
pub fn set(files: &[PathBuf], tag: Option<Tag>) -> std::io::Result<Tags> {
    set_in(&file(), files, tag)
}

fn set_in(file: &Path, files: &[PathBuf], tag: Option<Tag>) -> std::io::Result<Tags> {
    let with_ids: Vec<(PathBuf, u64)> = files.iter().map(|f| (f.clone(), super::journal::id_of(f).unwrap_or(0))).collect();
    // One that can't be read now isn't written over.
    let new = crate::kept::load::<Tags>(file)?.put(&with_ids, tag);
    crate::kept::save(file, &new)?;
    Ok(new)
}

/// Keeps where these are now, when that has changed. None: it hasn't.
pub fn follow(there: Vec<(PathBuf, u64)>) -> std::io::Result<Option<Tags>> {
    follow_in(&file(), there)
}

fn follow_in(file: &Path, there: Vec<(PathBuf, u64)>) -> std::io::Result<Option<Tags>> {
    let Some(new) = crate::kept::load::<Tags>(file)?.moved(there.into_iter()) else { return Ok(None) };
    crate::kept::save(file, &new)?;
    Ok(Some(new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::folder;
    use crate::kept::TestDir;

    #[test]
    fn a_colour_goes_along_when_the_file_is_renamed_and_stays_when_it_is_written_anew() {
        let dir = TestDir::new("tags");
        let kept = dir.0.join("file-tags.json");
        let at = |n: &str| dir.0.join(n);
        for n in ["ছবি.txt", "b.txt", "c.txt"] {
            std::fs::write(at(n), n).unwrap();
        }
        assert!(load_in(&kept).is_empty());
        set_in(&kept, &[at("ছবি.txt"), at("b.txt")], Some(Tag::Red)).unwrap();
        let tags = set_in(&kept, &[at("b.txt")], Some(Tag::Blue)).unwrap();
        let of = |tags: &Tags, n: &str| tags.of(&at(n), crate::files::journal::id_of(&at(n)).unwrap_or(0));
        assert_eq!((of(&tags, "ছবি.txt"), of(&tags, "b.txt"), of(&tags, "c.txt")), (Some(Tag::Red), Some(Tag::Blue), None));
        // Renamed by anybody.
        std::fs::rename(at("ছবি.txt"), at("new.txt")).unwrap();
        // Written anew, as many programs do it: under another name first.
        std::fs::write(at("b.tmp"), "2").unwrap();
        std::fs::rename(at("b.tmp"), at("b.txt")).unwrap();
        assert_eq!((of(&tags, "new.txt"), of(&tags, "b.txt")), (Some(Tag::Red), Some(Tag::Blue)));
        // Seen in its folder, it is known where it is from then on.
        let list = folder::read(&dir.0).unwrap();
        let there = || list.entries.iter().map(|e| (at(list.name(e)), e.id)).collect::<Vec<_>>();
        let tags = follow_in(&kept, there()).unwrap().expect("two have changed");
        assert_eq!(tags.with(Tag::Red).collect::<Vec<_>>(), [at("new.txt")]);
        assert_eq!(follow_in(&kept, there()).unwrap(), None, "nothing is written for nothing");
        assert_eq!(load_in(&kept), tags);
        let tags = set_in(&kept, &[at("new.txt"), at("b.txt"), at("c.txt")], None).unwrap();
        assert!(tags.is_empty());
    }

    fn load_in(file: &Path) -> Tags {
        crate::kept::load(file).unwrap()
    }

    #[test]
    fn a_new_file_under_the_old_name_is_not_taken_for_the_one_that_moved() {
        let tags = Tags::default().put(&[(r"C:\a".into(), 7)], Some(Tag::Green));
        for there in [[(r"C:\a", 8), (r"C:\b", 7)], [(r"C:\b", 7), (r"C:\a", 8)]] {
            let now = tags.moved(there.into_iter().map(|(p, id)| (p.into(), id))).unwrap();
            assert_eq!((now.of(Path::new(r"C:\b"), 7), now.of(Path::new(r"C:\a"), 8)), (Some(Tag::Green), None));
        }
    }

    #[test]
    fn a_number_counts_only_on_its_own_drive() {
        let tags = Tags::default().put(&[(r"C:\a".into(), 7)], Some(Tag::Green));
        assert_eq!((tags.of(Path::new(r"C:\b"), 7), tags.of(Path::new(r"D:\b"), 7), tags.of(Path::new(r"c:\A"), 0)), (Some(Tag::Green), None, Some(Tag::Green)));
        assert!(Tag::ALL.iter().all(|t| Tag::named(t.key()) == Some(*t)) && Tag::named("reddish").is_none());
    }
}
