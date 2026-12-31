// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! What takes the room, as a picture: every file and folder is as large as what
//! is in it. All of a folder is read; what would be too small to be seen is
//! only counted. A full drive has half a million folders and takes Windows ten
//! seconds and more, so the picture is there from the start and fills up; the
//! next time it begins with the last one.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

use super::archive::Progress;
use super::folder::{self, Listing};
use super::kinds::Genre;
use super::sizes::is_away;

const THREADS: usize = 12;
/// So many folders one thread takes at once, when there are enough.
const AT_ONCE: usize = 16;
/// A part of all that is smaller than one in so many isn't shown.
const PARTS: u64 = 10_000;
/// Smaller files are only counted while it is read: there are millions.
const WORTH_KEEPING: u64 = 256 << 10;
/// How often what is known by now is told.
const TOLD_EVERY: Duration = Duration::from_millis(500);

/// How much there is of each kind. Not to the last byte: only for the colours.
type Kinds = [f32; Genre::ALL.len()];

fn most(kinds: &Kinds) -> Genre {
    let largest = (0..kinds.len()).max_by(|a, b| kinds[*a].total_cmp(&kinds[*b])).filter(|i| kinds[*i] > 0.0);
    largest.map_or(Genre::Other, |i| Genre::ALL[i])
}

/// A folder. Of its path only the name: with half a million of them that counts.
struct Node {
    name: OsString,
    /// Its place among the folders.
    above: u32,
    /// The files right in it.
    size: u64,
    kinds: Kinds,
}

impl Node {
    fn new(name: OsString, above: u32) -> Node {
        Node { name, above, size: 0, kinds: Kinds::default() }
    }
}

struct Big {
    folder: u32,
    name: OsString,
    genre: Genre,
    size: u64,
    modified: i64,
    created: i64,
    attributes: u32,
}

/// What was found in one folder.
struct Seen {
    folder: u32,
    size: u64,
    kinds: Kinds,
    big: Vec<Big>,
    folders: Vec<OsString>,
    /// Some of Windows' own can't be opened by anybody.
    closed: bool,
}

#[derive(Default)]
struct Known {
    folders: Vec<Node>,
    big: Vec<Big>,
    /// The first folder nobody has taken yet, and how many are being read.
    next: usize,
    busy: usize,
    closed: usize,
}

impl Known {
    fn is_all(&self) -> bool {
        self.busy == 0 && self.next == self.folders.len()
    }

    fn take(&mut self) -> Vec<(u32, PathBuf)> {
        let n = ((self.folders.len() - self.next) / THREADS).clamp(1, AT_ONCE);
        let from = self.next;
        (self.next, self.busy) = (from + n, self.busy + n);
        (from..from + n).map(|i| (i as u32, path_of(&self.folders, i))).collect()
    }

    fn put(&mut self, seen: Seen) {
        let node = &mut self.folders[seen.folder as usize];
        (node.size, node.kinds) = (seen.size, seen.kinds);
        self.closed += usize::from(seen.closed);
        self.big.extend(seen.big);
        self.folders.extend(seen.folders.into_iter().map(|name| Node::new(name, seen.folder)));
    }
}

fn path_of(folders: &[Node], i: usize) -> PathBuf {
    let mut names: Vec<&OsStr> = Vec::new();
    let mut at = i;
    while at != 0 {
        names.push(&folders[at].name);
        at = folders[at].above as usize;
    }
    let mut path = PathBuf::from(&folders[0].name);
    path.extend(names.into_iter().rev());
    path
}

fn look_into(folder: u32, path: &Path, room: &mut [u64]) -> Seen {
    let mut seen = Seen { folder, size: 0, kinds: Kinds::default(), big: Vec::new(), folders: Vec::new(), closed: false };
    let read = folder::each(path, room, |e, name| {
        let has = |a: u32| e.FileAttributes & a != 0;
        if has(FILE_ATTRIBUTE_DIRECTORY.0) {
            // What a link leads to lies elsewhere.
            if !has(FILE_ATTRIBUTE_REPARSE_POINT.0) {
                seen.folders.push(OsString::from_wide(name));
            }
            return;
        }
        // Its content is only in the cloud.
        if is_away(e.FileAttributes) {
            return;
        }
        let (size, name) = (e.EndOfFile as u64, OsString::from_wide(name));
        let genre = Genre::of(&name.to_string_lossy(), false);
        seen.size += size;
        seen.kinds[genre as usize] += size as f32;
        if size >= WORTH_KEEPING {
            seen.big.push(Big { folder, name, genre, size, modified: e.LastWriteTime, created: e.CreationTime, attributes: e.FileAttributes });
        }
    });
    seen.closed = read.is_err();
    seen
}

/// Reads all under `root`. `done` counts bytes on the way; `total` is what the
/// drive has in use. The entries are the files and folders that can be seen,
/// each after the folder it is in, with their whole paths; `Listing::above` says
/// which that is. `so_far` is told now and then what is known by then. Stopped:
/// that is what comes back.
pub fn read(root: &Path, progress: &Progress, so_far: impl Fn(Listing)) -> Listing {
    read_telling(root, progress, TOLD_EVERY, so_far)
}

fn read_telling(root: &Path, progress: &Progress, every: Duration, so_far: impl Fn(Listing)) -> Listing {
    let known = Mutex::new(Known { folders: vec![Node::new(root.into(), 0)], ..Known::default() });
    let more = Condvar::new();
    let is_over = |k: &Known| k.is_all() || progress.stop.load(Ordering::Relaxed);
    // What is still to be read keeps its room, where it is known how much that is.
    let whole = if root.parent().is_none() { progress.total.load(Ordering::Relaxed) } else { 0 };
    std::thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| work(&known, &more, progress));
        }
        loop {
            let Ok(k) = known.lock() else { return };
            let Ok((k, _)) = more.wait_timeout_while(k, every, |k| !is_over(k)) else { return };
            if is_over(&k) {
                more.notify_all();
                return;
            }
            let list = listed(&k, whole);
            drop(k);
            if !list.entries.is_empty() {
                so_far(list);
            }
        }
    });
    let mut known = known.into_inner().unwrap_or_default();
    if known.closed > 0 {
        crate::log::debug(&format!("the map leaves out {} folders that can't be opened", known.closed));
    }
    known.big.sort_by_key(|b| b.folder);
    if known.is_all() { listed(&known, 0) } else { listed(&known, whole).only_a_part(true) }
}

fn work(known: &Mutex<Known>, more: &Condvar, progress: &Progress) {
    let is_stopped = || progress.stop.load(Ordering::Relaxed);
    let next = || -> Option<MutexGuard<Known>> { more.wait_while(known.lock().ok()?, |k| k.next == k.folders.len() && k.busy > 0 && !is_stopped()).ok() };
    let mut room = vec![0u64; 8 * 1024];
    while let Some(mut k) = next().filter(|k| k.next < k.folders.len() && !is_stopped()) {
        let folders = k.take();
        drop(k);
        let mut seen = Vec::with_capacity(folders.len());
        for (i, path) in &folders {
            if is_stopped() {
                break;
            }
            seen.push(look_into(*i, path, &mut room));
        }
        progress.done.fetch_add(seen.iter().map(|s| s.size).sum(), Ordering::Relaxed);
        let Ok(mut k) = known.lock() else { return };
        // One that wasn't looked into stays busy: then it isn't all.
        k.busy -= seen.len();
        seen.into_iter().for_each(|s| k.put(s));
        drop(k);
        more.notify_all();
    }
    more.notify_all();
}

/// `whole`: what all of it will be at least; 0 where nobody knows.
fn listed(known: &Known, whole: u64) -> Listing {
    let folders = &known.folders;
    let (mut sizes, mut kinds): (Vec<u64>, Vec<Kinds>) = folders.iter().map(|f| (f.size, f.kinds)).unzip();
    // A folder comes after the one it is in: from the back, each is complete.
    for i in (1..folders.len()).rev() {
        let (above, size, own) = (folders[i].above as usize, sizes[i], kinds[i]);
        sizes[above] += size;
        kinds[above].iter_mut().zip(own).for_each(|(sum, k)| *sum += k);
    }
    let mut list = Listing::scattered(true);
    let Some(all) = sizes.first().map(|s| (*s).max(whole)).filter(|_| sizes[0] > 0) else { return list };
    let least = (all / PARTS).max(1);
    // Where each folder is among the entries, and what of it isn't.
    let mut places = vec![u32::MAX; folders.len()];
    let mut rest: Vec<Kinds> = Vec::new();
    for (i, f) in folders.iter().enumerate() {
        let above = if i == 0 { u32::MAX } else { places[f.above as usize] };
        if i > 0 && (sizes[i] < least || above == u32::MAX) {
            if let Some(r) = rest.get_mut(above as usize) {
                r.iter_mut().zip(kinds[i]).for_each(|(sum, k)| *sum += k);
            }
            continue;
        }
        places[i] = list.entries.len() as u32;
        rest.push(f.kinds);
        list.push_whole(&path_of(folders, i), if i == 0 { all } else { sizes[i] }, 0, 0, FILE_ATTRIBUTE_DIRECTORY.0);
        if let Some(e) = list.entries.last_mut() {
            e.measured = true;
        }
        list.above.push(above);
    }
    let mut of_files = Vec::new();
    for b in known.big.iter().filter(|b| b.size >= least) {
        let above = places[b.folder as usize];
        let Some(r) = rest.get_mut(above as usize) else { continue };
        r[b.genre as usize] -= b.size as f32;
        list.push_whole(&path_of(folders, b.folder as usize).join(&b.name), b.size, b.modified, b.created, b.attributes);
        list.above.push(above);
        of_files.push(b.genre);
    }
    list.kinds = rest.iter().map(most).chain(of_files).collect();
    if all > sizes[0] {
        // Most of that isn't read yet.
        list.kinds[0] = Genre::Other;
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn everything_large_is_there_under_its_folder_and_the_rest_is_counted() {
        let dir = TestDir::new("map");
        for (name, kb) in [("a/film.mkv", 3000), ("a/deep/song.mp3", 1000), ("b.zip", 2000), ("a/deep/tiny.txt", 1)] {
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; kb << 10]).unwrap();
        }
        std::fs::create_dir(dir.0.join("empty")).unwrap();
        let list = read(&dir.0, &Progress::default(), |_| ());
        let of = |l: &Listing, n: &str| l.entries.iter().position(|e| l.name(e) == n);
        let up = |l: &Listing, n: &str| l.name(&l.entries[l.above[of(l, n).unwrap()] as usize]).to_string();
        assert_eq!((list.entries[0].size, list.entries.len()), (6001 << 10, 6));
        assert_eq!((up(&list, "film.mkv"), up(&list, "song.mp3"), up(&list, "deep"), list.above[0]), ("a".into(), "deep".into(), "a".into(), u32::MAX));
        assert_eq!((list.entries[of(&list, "deep").unwrap()].size, of(&list, "tiny.txt"), of(&list, "empty")), (1001 << 10, None, None));
        assert_eq!(list.key(of(&list, "song.mp3").unwrap()), Some(dir.0.join("a").join("deep").join("song.mp3").to_str().unwrap()));
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert!(read(&dir.0, &stopped, |_| ()).entries.is_empty());
    }

    /// Half a million folders take a while: nobody waits before an empty page.
    #[test]
    fn it_is_told_what_is_known_while_it_is_read_and_that_stays_when_it_is_stopped() {
        let dir = TestDir::new("map-by-and-by");
        for i in 0..400 {
            let folder = dir.0.join(format!("{i}")).join("in");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("a.rs"), [0; 100]).unwrap();
        }
        let progress = Progress::default();
        let told = std::cell::RefCell::new(Vec::new());
        let list = read_telling(&dir.0, &progress, Duration::ZERO, |l| {
            told.borrow_mut().push(l);
            progress.stop.store(true, Ordering::Relaxed);
        });
        let told = told.into_inner();
        assert_eq!(told.len(), 1);
        assert!(list.part && !told[0].part && list.entries[0].size >= told[0].entries[0].size, "what was found by then");
        assert!(list.entries[0].size < 40_000);
        let all = read(&dir.0, &Progress::default(), |_| ());
        assert!(!all.part && all.entries[0].size == 40_000);
        let mut known = Known { folders: vec![Node::new("D:\\".into(), 0)], ..Known::default() };
        known.put(Seen { folder: 0, size: 100, kinds: { let mut k = Kinds::default(); k[Genre::Video as usize] = 100.0; k }, big: Vec::new(), folders: Vec::new(), closed: false });
        let (part, whole) = (listed(&known, 1000), listed(&known, 0));
        assert_eq!((part.entries[0].size, part.kinds[0]), (1000, Genre::Other), "what isn't read yet keeps its room, and has no colour");
        assert_eq!((whole.entries[0].size, whole.kinds[0]), (100, Genre::Video));
    }

    #[test]
    fn what_is_too_small_to_be_shown_has_the_colour_of_what_most_of_it_is() {
        let dir = TestDir::new("map-kinds");
        for (name, kb) in [("game/film.mkv", 9000), ("game/a.pak", 300), ("game/b.rs", 1), ("code/src/a.rs", 200), ("code/src/b.rs", 200), ("code/src/c.dll", 100)] {
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; kb << 10]).unwrap();
        }
        let list = read(&dir.0, &Progress::default(), |_| ());
        let kind = |n: &str| list.kinds[list.entries.iter().position(|e| list.name(e) == n).unwrap()];
        assert_eq!(list.kinds.len(), list.entries.len());
        assert_eq!((kind("film.mkv"), kind("a.pak"), kind("src")), (Genre::Video, Genre::Data, Genre::Code));
        assert_eq!(kind("game"), Genre::Code, "the film and the data are there themselves");
    }

}
