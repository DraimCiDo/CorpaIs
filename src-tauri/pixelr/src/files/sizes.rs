// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! How large folders are, with all that is in them. Several threads look into
//! them side by side, and each folder is told as soon as it is known.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT};

use super::folder;

/// What a folder holds. Files whose content is only in the cloud take no room
/// here and don't count into `bytes`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Size {
    pub bytes: u64,
    pub files: u64,
    /// Files and folders whose content is only in the cloud.
    pub away: u64,
    /// Folders that couldn't be looked into.
    pub closed: u64,
}

impl Size {
    fn and(self, o: Size) -> Size {
        Size { bytes: self.bytes + o.bytes, files: self.files + o.files, away: self.away + o.away, closed: self.closed + o.closed }
    }
}

/// Smaller ones are told only when they were asked for: there are so many.
const WORTH_TELLING: u64 = 10 << 20;
const THREADS: usize = 12;

/// Whether what these attributes belong to is only in the cloud: opening it
/// would fetch it.
pub fn is_away(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS).0 != 0
}

/// A folder that is being measured.
struct Node {
    path: PathBuf,
    /// None: it was asked for.
    above: Option<Arc<Node>>,
    sum: [AtomicU64; 4],
    /// Folders in it that aren't done yet, and it itself.
    open: AtomicUsize,
}

impl Node {
    fn new(path: PathBuf, above: Option<Arc<Node>>) -> Arc<Node> {
        Arc::new(Node { path, above, sum: Default::default(), open: AtomicUsize::new(1) })
    }

    fn add(&self, s: Size) {
        for (sum, n) in self.sum.iter().zip([s.bytes, s.files, s.away, s.closed]) {
            sum.fetch_add(n, Ordering::Relaxed);
        }
    }

    fn size(&self) -> Size {
        let [bytes, files, away, closed] = [0, 1, 2, 3].map(|i| self.sum[i].load(Ordering::Relaxed));
        Size { bytes, files, away, closed }
    }
}

/// One part of it is done; when it was the last, so is the folder, and that is
/// a part of the one it is in.
fn part_done(node: &Arc<Node>, tell: &impl Fn(&Path, Size)) {
    let mut node = node.clone();
    // AcqRel: whoever comes last sees what all others have added.
    while node.open.fetch_sub(1, Ordering::AcqRel) == 1 {
        let size = node.size();
        if node.above.is_none() || size.bytes >= WORTH_TELLING {
            tell(&node.path, size);
        }
        let Some(above) = node.above.clone() else { return };
        above.add(size);
        node = above;
    }
}

struct Todo {
    folders: Vec<Arc<Node>>,
    /// Threads that may still find more.
    busy: usize,
}

/// Measures these folders, and tells each when it is known; large ones in them
/// too. Links lead elsewhere and aren't followed.
pub fn measure(folders: &[PathBuf], stop: &AtomicBool, tell: impl Fn(&Path, Size) + Sync) {
    // The last is taken first: a folder is finished before the next is begun,
    // so few wait at a time. The first one asked for is to be the first.
    let todo = Mutex::new(Todo { folders: folders.iter().rev().map(|f| Node::new(f.clone(), None)).collect(), busy: 0 });
    let more = Condvar::new();
    let work = || {
        // Most folders are small; many threads with much room each would take long to make it.
        let mut room = vec![0u64; 8 * 1024];
        loop {
            let node = {
                let Ok(mut t) = todo.lock() else { return };
                loop {
                    if stop.load(Ordering::Relaxed) || (t.busy == 0 && t.folders.is_empty()) {
                        more.notify_all();
                        return;
                    }
                    if let Some(next) = t.folders.pop() {
                        t.busy += 1;
                        break next;
                    }
                    let Ok(woken) = more.wait(t) else { return };
                    t = woken;
                }
            };
            let (own, inside) = look_into(&node.path, &mut room);
            node.add(own);
            node.open.fetch_add(inside.len(), Ordering::Relaxed);
            let found = !inside.is_empty();
            if let Ok(mut t) = todo.lock() {
                t.folders.extend(inside.into_iter().map(|path| Node::new(path, Some(node.clone()))));
                t.busy -= 1;
                if found || t.busy == 0 {
                    more.notify_all();
                }
            }
            part_done(&node, &tell);
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(THREADS);
    std::thread::scope(|s| (0..threads).for_each(|_| drop(s.spawn(work))));
}

/// What lies in a folder itself, and the folders in it.
fn look_into(path: &Path, room: &mut [u64]) -> (Size, Vec<PathBuf>) {
    let (mut own, mut inside) = (Size::default(), Vec::new());
    let read = folder::each(path, room, |e, name| {
        let has = |a: u32| e.FileAttributes & a != 0;
        if is_away(e.FileAttributes) {
            own.away += 1;
        } else if !has(FILE_ATTRIBUTE_DIRECTORY.0) {
            own.files += 1;
            own.bytes += e.EndOfFile as u64;
        } else if !has(FILE_ATTRIBUTE_REPARSE_POINT.0) {
            inside.push(path.join(OsString::from_wide(name)));
        }
    });
    own.closed += u64::from(read.is_err());
    (own, inside)
}

/// One file or folder, all of it, unless it is stopped.
pub fn of(path: &Path, stop: &AtomicBool) -> std::io::Result<Size> {
    use std::os::windows::fs::MetadataExt;
    let about = std::fs::symlink_metadata(folder::long(path))?;
    if is_away(about.file_attributes()) {
        return Ok(Size { away: 1, ..Size::default() });
    }
    if !about.is_dir() || about.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Ok(Size { bytes: if about.is_dir() { 0 } else { about.len() }, files: 1, ..Size::default() });
    }
    let all = Mutex::new(Size::default());
    measure(&[path.to_path_buf()], stop, |p, size| {
        if p == path && let Ok(mut all) = all.lock() {
            *all = all.and(size);
        }
    });
    Ok(all.into_inner().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::collections::BTreeMap;

    #[test]
    fn a_folder_is_as_large_as_all_that_is_in_it() {
        let dir = TestDir::new("sizes");
        for d in ["a/b/c", "a/empty", "d"] {
            std::fs::create_dir_all(dir.0.join(d)).unwrap();
        }
        for (f, n) in [("a/1", 10), ("a/b/2", 200), ("a/b/c/ছবি", 3000), ("a/b/c/4", 40_000), ("d/n5", 7), ("6", 9)] {
            std::fs::write(dir.0.join(f), vec![1u8; n]).unwrap();
        }
        // More threads than folders, and more folders than threads.
        for i in 0..100 {
            std::fs::create_dir_all(dir.0.join(format!("d/{i}/x/y"))).unwrap();
            std::fs::write(dir.0.join(format!("d/{i}/x/y/z")), "ab").unwrap();
        }
        let told = Mutex::new(BTreeMap::new());
        measure(&[dir.0.join("a"), dir.0.join("d"), dir.0.join("none")], &AtomicBool::new(false), |p, s| {
            assert!(told.lock().unwrap().insert(p.to_path_buf(), s).is_none(), "each only once");
        });
        let told = told.into_inner().unwrap();
        assert_eq!(told.len(), 3);
        assert_eq!(told[&dir.0.join("a")], Size { bytes: 43_210, files: 4, ..Size::default() });
        assert_eq!(told[&dir.0.join("d")], Size { bytes: 207, files: 101, ..Size::default() });
        assert_eq!(told[&dir.0.join("none")].closed, 1);
        let go = AtomicBool::new(false);
        assert_eq!(of(&dir.0, &go).unwrap(), Size { bytes: 43_426, files: 106, ..Size::default() });
        assert_eq!((of(&dir.0.join("6"), &go).unwrap().bytes, of(&dir.0.join("none"), &go).is_err()), (9, true));
        // Names Windows would take for their neighbours, and very long ones.
        let deep = dir.0.join("d.").join("x".repeat(200)).join("y".repeat(200));
        std::fs::create_dir_all(folder::long(&deep)).unwrap();
        std::fs::write(folder::long(&deep.join("z")), "12345").unwrap();
        assert_eq!(of(&dir.0.join("d."), &go).unwrap(), Size { bytes: 5, files: 1, ..Size::default() });
        std::fs::remove_dir_all(folder::long(&dir.0.join("d."))).unwrap();
    }

    #[test]
    fn large_folders_further_in_are_told_on_the_way_and_stopping_stops() {
        let dir = TestDir::new("sizes-large");
        std::fs::create_dir_all(dir.0.join("a/b")).unwrap();
        let file = std::fs::File::create(dir.0.join("a/b/film")).unwrap();
        file.set_len(WORTH_TELLING).unwrap();
        let told = Mutex::new(Vec::new());
        let go = AtomicBool::new(false);
        measure(&[dir.0.clone()], &go, |p, _| told.lock().unwrap().push(p.to_path_buf()));
        assert_eq!(told.lock().unwrap()[..], [dir.0.join("a/b").as_path(), &dir.0.join("a"), &dir.0].map(|p| PathBuf::from(p.to_string_lossy().replace('/', r"\"))));
        go.store(true, Ordering::Relaxed);
        measure(&[dir.0.clone()], &go, |_, _| panic!("it was stopped"));
    }

    /// This PC's drives; prints only numbers:
    /// cargo test --release live_sizes -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_sizes() {
        for root in super::super::index::drives() {
            let t = std::time::Instant::now();
            let told = AtomicUsize::new(0);
            let all = Mutex::new(Size::default());
            measure(&[root.clone()], &AtomicBool::new(false), |p, s| {
                told.fetch_add(1, Ordering::Relaxed);
                if p == root {
                    *all.lock().unwrap() = s;
                }
            });
            let s = all.into_inner().unwrap();
            println!("{} GB in {} files, {} folders closed, {} told, in {:.1} s", s.bytes >> 30, s.files, s.closed, told.into_inner(), t.elapsed().as_secs_f32());
        }
    }
}
