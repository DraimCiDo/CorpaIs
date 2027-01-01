// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Files that are there more than once. Those of the same size are read side by
//! side and compared to the last byte: what is called the same is the same.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM};

use super::archive::Progress;
use super::folder::{self, Listing};
use super::sizes::is_away;
use crate::disks::is_quick;

/// Smaller ones take hardly any room, and there are very many.
const LEAST: u64 = 100 << 10;
const THREADS: usize = 16;
const THREADS_TURNING: usize = 2;
/// So much of a file is looked at in a few places first.
const LOOK: usize = 32 << 10;
/// So much of each is read at a time, and of all that are read side by side.
const PIECE: usize = 1 << 20;
const PIECES: usize = 8 << 20;
/// Opening a file takes as long as reading so much of it.
const OPENING: u64 = 8 << 20;
/// How often it is told what was found.
const TELLS: Duration = Duration::from_millis(700);
/// With this in it a folder only keeps what can be made again.
const CACHE_TAG: &str = "CACHEDIR.TAG";
/// What Windows and programs need twice, they need twice.
const LEFT_OUT: [&str; 9] = ["windows", "windows.old", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "$windows.~bt", "recovery"];
const LEFT_OUT_BELOW: [&str; 3] = ["appdata", "node_modules", ".git"];

#[derive(Clone, Debug, PartialEq)]
struct One {
    path: PathBuf,
    size: u64,
    modified: i64,
    created: i64,
    attributes: u32,
    id: u64,
}

/// Whether it isn't looked into this folder: what lies there isn't the user's.
fn is_left_out(name: &str, at_top: bool) -> bool {
    let is = |all: &[&str]| all.iter().any(|l| l.eq_ignore_ascii_case(name));
    is(&LEFT_OUT_BELOW) || (at_top && is(&LEFT_OUT))
}

/// Whether duplicates can be looked for in here: Windows' own folders and those
/// of programs are left alone.
pub fn may_look(folder: &Path) -> bool {
    let mut names = folder.components().filter_map(|c| match c {
        std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
        _ => None,
    });
    !names.next().is_some_and(|n| is_left_out(&n, true)) && !names.any(|n| is_left_out(&n, false))
}

/// Whether what lies here can be made again at any time, as the program it is
/// for says itself: <https://bford.info/cachedir/>
fn is_made_again(folder: &Path) -> bool {
    const SAYS: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
    let mut begin = [0; SAYS.len()];
    File::open(folder::long(&folder.join(CACHE_TAG))).is_ok_and(|mut f| f.read_exact(&mut begin).is_ok() && begin == SAYS)
}

/// All files under `root` that may have a twin, by their size.
fn collect(root: &Path, progress: &Progress) -> Vec<Vec<One>> {
    let by_size = Mutex::new(HashMap::<u64, Vec<One>>::new());
    folder::walk(root, &progress.stop, |dir, room| {
        let (mut inside, mut files, mut has_tag) = (Vec::new(), Vec::new(), false);
        let at_top = dir.parent().is_none();
        // One that can't be read has nothing to compare.
        let _ = folder::each(dir, room, |e, name| {
            let has = |a: u32| e.FileAttributes & a != 0;
            if has(FILE_ATTRIBUTE_REPARSE_POINT.0) && has(FILE_ATTRIBUTE_DIRECTORY.0) || is_away(e.FileAttributes) {
                return;
            }
            let name = std::ffi::OsString::from_wide(name);
            has_tag |= name.eq_ignore_ascii_case(CACHE_TAG);
            let path = dir.join(&name);
            if has(FILE_ATTRIBUTE_DIRECTORY.0) {
                if !is_left_out(&name.to_string_lossy(), at_top) {
                    inside.push(path);
                }
            } else if e.EndOfFile as u64 >= LEAST && !(has(FILE_ATTRIBUTE_HIDDEN.0) && has(FILE_ATTRIBUTE_SYSTEM.0)) {
                files.push(One { path, size: e.EndOfFile as u64, modified: e.LastWriteTime, created: e.CreationTime, attributes: e.FileAttributes, id: e.FileId as u64 });
            }
        });
        // Who asks for such a folder itself wants to know.
        if has_tag && dir != root && is_made_again(dir) {
            return Vec::new();
        }
        if let Ok(mut by_size) = by_size.lock() {
            files.into_iter().for_each(|f| by_size.entry(f.size).or_default().push(f));
        }
        inside
    });
    if progress.stop.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let mut all: Vec<Vec<One>> = by_size.into_inner().unwrap_or_default().into_values().map(apart).filter(|g| g.len() > 1).collect();
    // What may win the most first: that is shown first, and there should it be stopped.
    all.sort_by_key(|g| std::cmp::Reverse(g[0].size * (g.len() as u64 - 1)));
    all
}

/// Without second names of the same file: those take no room of their own.
fn apart(mut group: Vec<One>) -> Vec<One> {
    let mut seen = std::collections::HashSet::new();
    group.retain(|f| f.id == 0 || seen.insert(f.id));
    group
}

/// Splits files of one size into those that are the same to the last byte.
fn alike(group: Vec<One>, progress: &Progress) -> Vec<Vec<One>> {
    // As many are open at a time as that takes little memory.
    const AT_ONCE: usize = 32;
    let mut done = Vec::new();
    let mut classes = vec![group];
    while let Some(mut class) = classes.pop() {
        // Of very many only the first ones are read at once; each of the others
        // is compared with those later.
        let later = if class.len() > AT_ONCE { class.split_off(AT_ONCE) } else { Vec::new() };
        let mut found = read_apart(class, progress);
        // None of the first ones could be read.
        found.retain(|c| !c.is_empty());
        if progress.stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        for part in later.chunks(AT_ONCE - 1) {
            let mut rest = part.to_vec();
            for class in &mut found {
                if rest.is_empty() {
                    break;
                }
                let first = class[0].clone();
                let mut with = vec![first.clone()];
                with.append(&mut rest);
                for c in read_apart(with, progress) {
                    if c.iter().any(|f| f.path == first.path) { class.extend(c.into_iter().filter(|f| f.path != first.path)) } else { rest.extend(c) }
                }
            }
            if !rest.is_empty() {
                found.extend(read_apart(rest, progress));
            }
        }
        done.extend(found);
    }
    done.into_iter().filter(|c| c.len() > 1).collect()
}

type Opened = Vec<(File, One)>;

/// Reads the same piece of each of these, and puts those together where it is
/// the same; with how much that was. One that can't be read is left out.
fn part(class: Opened, at: u64, len: usize, bufs: &mut Vec<Vec<u8>>) -> Vec<(usize, Opened)> {
    bufs.resize_with(bufs.len().max(class.len()), Vec::new);
    let mut parts: Vec<(usize, Opened)> = Vec::new();
    // Where the first one's piece of each part lies.
    let mut firsts: Vec<usize> = Vec::new();
    let mut n = 0;
    for f in class {
        let buf = &mut bufs[n];
        buf.resize(len, 0);
        let Ok(read) = fill(&f.0, at, buf) else { continue };
        buf.truncate(read);
        match firsts.iter().position(|first| bufs[*first] == bufs[n]) {
            Some(p) => parts[p].1.push(f),
            None => {
                firsts.push(n);
                parts.push((read, vec![f]));
            }
        }
        n += 1;
    }
    parts
}

/// Fills `buf` from there on, as far as the file goes.
fn fill(file: &File, at: u64, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match file.seek_read(&mut buf[n..], at + n as u64)? {
            0 => break,
            more => n += more,
        }
    }
    Ok(n)
}

/// Reads these side by side, and puts those that are the same together. One
/// that can't be read is left out.
fn read_apart(group: Vec<One>, progress: &Progress) -> Vec<Vec<One>> {
    let size = group.first().map_or(0, |f| f.size);
    let count = |bytes: u64| {
        progress.done.fetch_add(bytes, Ordering::Relaxed);
    };
    let stopped = || progress.stop.load(Ordering::Relaxed);
    let mut opened = Opened::new();
    for f in group {
        // Opening is what takes long where there are many: Windows Defender looks at each.
        if stopped() {
            return Vec::new();
        }
        count(OPENING);
        match File::open(folder::long(&f.path)) {
            Ok(file) => opened.push((file, f)),
            Err(_) => count(size),
        }
    }
    let mut bufs: Vec<Vec<u8>> = Vec::new();
    // Most that aren't the same differ in one of these places; then the rest
    // of them needn't be read.
    let mut classes = vec![opened];
    for at in [0, size / 2, size.saturating_sub(LOOK as u64)] {
        classes = classes.into_iter().flat_map(|c| if c.len() < 2 { vec![c] } else { part(c, at, LOOK, &mut bufs).into_iter().map(|p| p.1).collect() }).collect();
    }
    let mut classes: Vec<(u64, Opened)> = classes.into_iter().map(|c| (0, c)).collect();
    let mut whole = Vec::new();
    while let Some((at, class)) = classes.pop() {
        if stopped() {
            return Vec::new();
        }
        if class.len() < 2 {
            // Alone it needn't be read any further.
            count(size.saturating_sub(at) * class.len() as u64);
            whole.push(class.into_iter().map(|c| c.1).collect());
            continue;
        }
        let piece = (PIECES / class.len()).clamp(PIECE / 4, PIECE);
        let mut parts = part(class, at, piece, &mut bufs);
        if parts.len() == 1 && parts[0].0 == 0 {
            whole.push(parts.remove(0).1.into_iter().map(|c| c.1).collect());
            continue;
        }
        count(parts.iter().map(|(read, p)| (*read * p.len()) as u64).sum());
        // Those that go on with the same go on together.
        classes.extend(parts.into_iter().map(|(read, p)| (at + read as u64, p)));
    }
    whole
}

/// Looks through `root`. What is there more than once stands together, in each
/// group the oldest first. `so_far` is told now and then what was found by then:
/// more comes only below it. In the end what wins the most stands first.
pub fn find(root: &Path, progress: &Progress, so_far: impl Fn(Listing)) -> Listing {
    let groups = collect(root, progress);
    progress.total.store(groups.iter().flatten().map(|f| f.size + OPENING).sum(), Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let groups: Vec<Mutex<Option<Vec<One>>>> = groups.into_iter().map(|g| Mutex::new(Some(g))).collect();
    let found = Mutex::new(Vec::new());
    // A drive that turns is slower the more is asked of it at once.
    let threads = if is_quick(root) { THREADS } else { THREADS_TURNING };
    let (here, busy) = (std::thread::current(), AtomicUsize::new(threads));
    std::thread::scope(|s| {
        let work = || {
            while let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
                let Some(group) = group.lock().ok().and_then(|mut g| g.take()) else { continue };
                let mut same = alike(group, progress);
                same.iter_mut().for_each(|g| oldest_first(g));
                if let Ok(mut found) = found.lock() {
                    found.extend(same);
                }
            }
            busy.fetch_sub(1, Ordering::Release);
            here.unpark();
        };
        (0..threads).for_each(|_| drop(s.spawn(work)));
        let (mut told, mut when) = (0, Instant::now());
        while busy.load(Ordering::Acquire) > 0 {
            std::thread::park_timeout(TELLS.saturating_sub(when.elapsed()).max(Duration::from_millis(5)));
            if when.elapsed() < TELLS {
                continue;
            }
            when = Instant::now();
            let list = found.lock().ok().filter(|f| f.len() > told).map(|f| (f.len(), listed(&f)));
            if let Some((n, list)) = list {
                told = n;
                so_far(list);
            }
        }
    });
    let mut found = found.into_inner().unwrap_or_default();
    let waste = |g: &Vec<One>| g[0].size * (g.len() as u64 - 1);
    found.sort_by(|a, b| waste(b).cmp(&waste(a)).then_with(|| a[0].path.cmp(&b[0].path)));
    listed(&found).only_a_part(progress.stop.load(Ordering::Relaxed))
}

fn oldest_first(group: &mut [One]) {
    group.sort_by(|a, b| a.modified.min(a.created).cmp(&b.modified.min(b.created)).then_with(|| a.path.cmp(&b.path)));
}

/// The groups as rows, each under a heading.
fn listed(groups: &[Vec<One>]) -> Listing {
    let mut list = Listing::scattered(false);
    for g in groups {
        list.heads.push((list.entries.len() as u32, head(g.len(), g[0].size)));
        g.iter().for_each(|f| list.push_whole(&f.path, f.size, f.modified, f.created, f.attributes));
    }
    list
}

/// Where each group begins and ends.
pub fn groups_of(list: &Listing) -> impl Iterator<Item = std::ops::Range<usize>> {
    let ends = list.heads.iter().skip(1).map(|h| h.0 as usize).chain([list.entries.len()]);
    list.heads.iter().map(|h| h.0 as usize).zip(ends).map(|(from, to)| from..to)
}

/// The groups of `list` in the order they have in `shown`, and new ones below:
/// nothing moves away under the hand of who is choosing.
pub fn as_before(shown: &Listing, list: &Listing) -> Listing {
    let place: HashMap<&str, usize> = groups_of(shown).enumerate().flat_map(|(n, g)| g.map(move |i| (shown.far[i].as_str(), n))).collect();
    let mut all: Vec<_> = groups_of(list).enumerate().collect();
    all.sort_by_key(|(_, g)| g.clone().filter_map(|i| place.get(list.far[i].as_str())).min().copied().unwrap_or(usize::MAX));
    let mut out = Listing::scattered(false).only_a_part(list.part);
    for (n, g) in all {
        out.heads.push((out.entries.len() as u32, list.heads[n].1.clone()));
        g.for_each(|i| out.push_like(list, i));
    }
    out
}

fn head(n: usize, size: u64) -> String {
    crate::trf!("Одинаковых: {n}, каждый {}", "Duplicates: {n}, each {}", crate::words::size(size))
}

fn is_as_it_was(m: &std::fs::Metadata, size: u64, modified: i64) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.len() == size && m.last_write_time() as i64 == modified
}

/// A file as it was when it was compared.
#[derive(Clone, PartialEq, Debug)]
pub struct Fact {
    pub path: PathBuf,
    pub size: u64,
    pub modified: i64,
}

/// What has to be true still before these are deleted: that they are as they
/// were, and so are the ones that stay.
pub fn facts(list: &Listing, going: &[PathBuf]) -> Vec<Fact> {
    let going: std::collections::HashSet<&Path> = going.iter().map(PathBuf::as_path).collect();
    let fact = |i: usize| Fact { path: PathBuf::from(&list.far[i]), size: list.entries[i].size, modified: list.entries[i].modified };
    groups_of(list).filter(|g| g.clone().any(|i| going.contains(Path::new(&list.far[i])))).flatten().map(fact).collect()
}

/// Which of these is another one by now. None: all is as it was.
pub fn changed(facts: &[Fact]) -> Option<&Path> {
    facts.iter().find(|f| !std::fs::symlink_metadata(folder::long(&f.path)).is_ok_and(|m| is_as_it_was(&m, f.size, f.modified))).map(|f| f.path.as_path())
}

/// The same without what is gone or was written since; and without what is
/// alone then.
pub fn without_gone(list: &Listing) -> Listing {
    let mut left = Listing::scattered(false).only_a_part(list.part);
    for group in groups_of(list) {
        let from = group.start;
        let there: Vec<usize> = group.filter(|i| std::fs::symlink_metadata(folder::long(Path::new(&list.far[*i]))).is_ok_and(|m| is_as_it_was(&m, list.entries[*i].size, list.entries[*i].modified))).collect();
        if there.len() > 1 {
            left.heads.push((left.entries.len() as u32, head(there.len(), list.entries[from].size)));
            there.iter().for_each(|i| left.push_like(list, *i));
        }
    }
    left
}

/// How much room is won when only one of each stays.
pub fn waste(list: &Listing) -> u64 {
    let all: u64 = list.entries.iter().map(|e| e.size).sum();
    all - list.heads.iter().map(|h| list.entries[h.0 as usize].size).sum::<u64>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::fs::OpenOptionsExt;

    fn told(l: &Listing) -> Vec<Vec<String>> {
        groups_of(l).map(|g| g.map(|i| l.name(&l.entries[i]).to_string()).collect()).collect()
    }

    fn find_all(root: &Path, progress: &Progress) -> Listing {
        find(root, progress, |_| ())
    }

    #[test]
    fn only_what_is_the_same_to_the_last_byte_is_called_the_same() {
        let dir = TestDir::new("same");
        let write = |name: &str, len: usize, change: Option<usize>| {
            let mut all: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            if let Some(at) = change {
                all[at] ^= 1;
            }
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, all).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        };
        let big = (2 << 20) + 77;
        write("film.bin", big, None);
        write("deep/er/ছবি film.bin", big, None);
        write("other film.bin", big, Some(big - 1));
        write("third.bin", big, Some(5));
        write("third again.bin", big, Some(5));
        write("a.bin", 200_000, None);
        write("b.bin", 200_000, None);
        write("c.bin", 200_000, None);
        write("small.txt", 500, None);
        write("small 2.txt", 500, None);
        write("AppData/a.bin", 200_000, None);
        // A second name for the same file takes no room.
        std::fs::hard_link(dir.0.join("film.bin"), dir.0.join("same file.bin")).unwrap();
        let progress = Progress::default();
        let list = find_all(&dir.0, &progress);
        let (done, total) = (progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
        assert!(done == total && total > 0, "how far it is ends at the end: {done} of {total}");
        let mut groups = told(&list);
        let first: Vec<&str> = groups.iter().map(|g| g[0].as_str()).collect();
        assert!(first[2] == "a.bin" && groups[2] == ["a.bin", "b.bin", "c.bin"], "what wins least comes last: {groups:?}");
        groups.truncate(2);
        // Either name of the first film may stand for it.
        assert!(groups.iter().any(|g| g[1] == "ছবি film.bin" && g.len() == 2) && groups.contains(&vec!["third.bin".into(), "third again.bin".into()]), "{groups:?}");
        assert_eq!(waste(&list), 2 * big as u64 + 400_000);
        assert!(list.heads[2].1.starts_with("Одинаковых: 3"));
        // One is written to, with the same size: it isn't the same any more.
        let all = facts(&list, &[dir.0.join("b.bin")]);
        assert_eq!((all.len(), changed(&all)), (3, None), "its whole group");
        std::fs::write(dir.0.join("c.bin"), vec![1; 200_000]).unwrap();
        assert_eq!(changed(&all), Some(dir.0.join("c.bin").as_path()));
        assert_eq!(told(&without_gone(&list)).last().unwrap(), &["a.bin", "b.bin"]);
        std::fs::remove_file(dir.0.join("c.bin")).unwrap();
        write("c.bin", 200_000, None);
        let list = find_all(&dir.0, &Progress::default());
        // One of two is deleted, and one of three.
        std::fs::remove_file(dir.0.join("third.bin")).unwrap();
        std::fs::remove_file(dir.0.join("b.bin")).unwrap();
        let left = without_gone(&list);
        assert_eq!((told(&left).len(), told(&left)[1].clone(), left.heads[1].1.starts_with("Одинаковых: 2")), (2, vec!["a.bin".to_string(), "c.bin".into()], true));
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        let none = find_all(&dir.0, &stopped);
        assert!(none.entries.is_empty() && none.part);
    }

    #[test]
    fn what_differs_only_between_the_places_looked_at_first_is_not_the_same() {
        let dir = TestDir::new("same between");
        let size = 3 << 20;
        for (name, at) in [("one", None), ("two", Some(size / 4)), ("three", Some(size - LOOK - 1)), ("four", None)] {
            let mut all = vec![7u8; size];
            if let Some(at) = at {
                all[at] = 8;
            }
            std::fs::write(dir.0.join(name), all).unwrap();
        }
        let groups = told(&find_all(&dir.0, &Progress::default()));
        assert_eq!(groups.len(), 1);
        assert!(groups[0].len() == 2 && groups[0].contains(&"one".into()) && groups[0].contains(&"four".into()), "{groups:?}");
    }

    #[test]
    fn what_a_program_can_make_again_is_left_alone() {
        let dir = TestDir::new("same cache");
        let (cache, liar) = (dir.0.join("target"), dir.0.join("mine"));
        for d in [&dir.0, &cache, &cache.join("deep"), &liar] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("a.bin"), vec![3; LEAST as usize]).unwrap();
        }
        std::fs::write(cache.join(CACHE_TAG), "Signature: 8a477f597d28d172789f06886806bc55\n# made by a test").unwrap();
        std::fs::write(liar.join(CACHE_TAG), "my own notes").unwrap();
        assert_eq!(told(&find_all(&dir.0, &Progress::default())).iter().map(Vec::len).collect::<Vec<_>>(), [2], "one above, one in the other folder");
        assert_eq!(told(&find_all(&cache, &Progress::default())).iter().map(Vec::len).collect::<Vec<_>>(), [2], "asked for itself");
    }

    #[test]
    fn many_that_cant_be_read_are_only_left_out() {
        let dir = TestDir::new("same closed");
        let path = |i: usize| dir.0.join(format!("{i:03}.bin"));
        (0..40).for_each(|i| std::fs::write(path(i), vec![5; LEAST as usize]).unwrap());
        // Somebody writes to these and lets nobody else in.
        let held: Vec<File> = (0..38).map(|i| File::options().write(true).share_mode(0).open(path(i)).unwrap()).collect();
        let group = |from: usize| -> Vec<One> { (from..40).map(|i| One { path: path(i), size: LEAST, modified: 0, created: 0, attributes: 0, id: 0 }).collect() };
        assert_eq!(alike(group(0), &Progress::default()).iter().map(Vec::len).collect::<Vec<_>>(), [2]);
        drop(held);
        assert_eq!(alike(group(0), &Progress::default()).iter().map(Vec::len).collect::<Vec<_>>(), [40]);
    }

    #[test]
    fn rows_stay_where_they_are_when_more_is_found() {
        let of = |groups: &[&[&str]]| {
            let mut l = Listing::scattered(false);
            for g in groups {
                l.heads.push((l.entries.len() as u32, g.concat()));
                g.iter().for_each(|p| l.push_whole(Path::new(p), 5, 0, 0, 0));
            }
            l
        };
        let shown = of(&[&["b1", "b2"], &["a1", "a2", "a3"]]);
        // The first of the second group is gone by now, and a larger one was found.
        let list = as_before(&shown, &of(&[&["c1", "c2"], &["a2", "a3"], &["b1", "b2"]]));
        assert_eq!(told(&list), [vec!["b1", "b2"], vec!["a2", "a3"], vec!["c1", "c2"]]);
        assert_eq!(list.heads[1], (2, "a2a3".to_string()));
    }

    #[test]
    fn very_many_of_one_size_are_told_apart_too() {
        let dir = TestDir::new("same many");
        // Three kinds, forty of each.
        for i in 0..120usize {
            std::fs::write(dir.0.join(format!("{i:03}.bin")), vec![(i % 3) as u8; LEAST as usize]).unwrap();
        }
        let list = find_all(&dir.0, &Progress::default());
        let groups = told(&list);
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [40, 40, 40]);
        assert!(groups.iter().all(|g| g.iter().map(|n| n[..3].parse::<usize>().unwrap() % 3).collect::<std::collections::HashSet<_>>().len() == 1));
    }

    #[test]
    fn what_windows_and_programs_need_twice_is_left_alone() {
        let may = |p: &str| may_look(Path::new(p));
        assert!(may(r"C:\") && may(r"C:\Users\Me\Pictures") && may(r"D:\Films\Windows"));
        assert!(!may(r"C:\Windows\System32") && !may(r"C:\Program Files\App") && !may(r"C:\Users\Me\AppData\Local"));
    }

    /// How long it takes on this PC, and when the first are there. Prints only numbers.
    #[test]
    #[ignore = "reads whole drives"]
    fn live_how_long_it_takes() {
        for root in std::env::var("PIXELR_LOOK").unwrap_or_else(|_| "D:\\".into()).split(';') {
            let (began, first) = (Instant::now(), Mutex::new(None));
            let progress = Progress::default();
            let list = std::thread::scope(|s| {
                s.spawn(|| {
                    while began.elapsed() < Duration::from_secs(50) && first.lock().unwrap().is_none_or(|f| f != Duration::ZERO) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    progress.stop.store(true, Ordering::Relaxed);
                });
                let list = find(Path::new(root), &progress, |l| {
                    first.lock().unwrap().get_or_insert_with(|| {
                        println!("  the first {} groups after {:.1} s", l.heads.len(), began.elapsed().as_secs_f32());
                        began.elapsed()
                    });
                });
                println!("{root} {} groups, {:.1} GB to win back, after {:.1} s; {:.0} % of {:.1} GB", list.heads.len(), waste(&list) as f64 / 1e9, began.elapsed().as_secs_f32(), progress.part() * 100.0, progress.total.load(Ordering::Relaxed) as f64 / 1e9);
                *first.lock().unwrap() = Some(Duration::ZERO);
                list
            });
            println!("  {}", if list.part { "stopped" } else { "all of it" });
        }
    }
}
