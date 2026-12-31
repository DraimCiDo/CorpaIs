// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Every file and folder name on the drives, to search all of them at once.
//! The names lie in one text in small letters, one after the other; a bit for
//! each letter says whether it was a capital. What changes on the drives is
//! put in as it happens, told by the journal Windows keeps (`journal.rs`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::core::HSTRING;

use super::folder::{self, Entry, Listing};
use super::journal::{self, Gap, Mark};
use super::query::{Facts, Query};
use super::shell::{day_with, offset_ms, today};

/// Between two names: no file can have it.
const GAP: u8 = b'\n';
const DIR: u32 = 1 << 31;
/// No folder: a drive itself.
const NONE: u32 = DIR - 1;
/// Not looked into: Windows' own stores, and what programs make by the thousand.
const LEFT_OUT: [&str; 6] = ["$recycle.bin", "system volume information", "winsxs", "node_modules", ".git", "$windows.~bt"];

#[derive(Default)]
pub struct Index {
    /// Each name behind a gap.
    names: Vec<u8>,
    capitals: Vec<u64>,
    /// Where each name begins.
    starts: Vec<u32>,
    /// The place of the folder it is in; the top bit says that it is one itself.
    parents: Vec<u32>,
    /// About how large each is (`about`), and the day it came or was changed
    /// last, since 1970. The files themselves are asked before they are shown.
    sizes: Vec<u16>,
    days: Vec<u16>,
    /// The places of all folders, and what the journal calls each.
    folders: Vec<u32>,
    ids: Vec<u64>,
    /// A bit for each name that is no longer there, and how many those are.
    gone: Vec<u64>,
    lost: usize,
    /// The drives, and up to which moment of its journal each is known. None:
    /// it keeps none.
    roots: Vec<(u32, Option<Mark>)>,
}

/// The journal's number for a folder, told apart from the other drives': that
/// many bits of it are never used.
fn key(folder: &Path, id: u64) -> u64 {
    id ^ u64::from(folder.as_os_str().as_encoded_bytes().first().map_or(0, u8::to_ascii_uppercase)) << 40
}

/// The small letter, where it takes as much room and leads back to the large one:
/// so Cyrillic is found whatever its capitals.
fn small(c: char) -> char {
    let (mut l, mut back) = (c.to_lowercase(), c.to_lowercase().next().unwrap_or(c).to_uppercase());
    match (l.next(), l.next(), back.next(), back.next()) {
        (Some(s), None, Some(b), None) if b == c && s.len_utf8() == c.len_utf8() => s,
        _ => c,
    }
}

fn is_left_out(name: &str) -> bool {
    LEFT_OUT.iter().any(|l| l.eq_ignore_ascii_case(name))
}

/// A size in two bytes: small ones as they are, others with twelve digits of
/// theirs (base 2). A larger file never has a smaller one.
fn about(size: u64) -> u16 {
    const DIGITS: u32 = 11;
    let above = (u64::BITS - size.leading_zeros()).saturating_sub(DIGITS + 1);
    let rounded = (u64::from(above) << DIGITS) + (size >> above);
    rounded.min(u16::MAX.into()) as u16
}

fn short_day(day: i64) -> u16 {
    day.clamp(0, u16::MAX.into()) as u16
}

/// What the index keeps of a file beside its name.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Gist {
    size: u16,
    day: u16,
}

impl Gist {
    /// `offset_ms`: of the clock on the wall.
    fn of(e: &Entry, offset_ms: i64) -> Gist {
        Gist { size: if e.is_dir() { 0 } else { about(e.size) }, day: short_day(day_with(e.recent(), offset_ms)) }
    }
}

/// One that was found.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub is_dir: bool,
}

impl Index {
    pub fn len(&self) -> usize {
        self.starts.len() - self.lost
    }

    /// The memory it takes.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.names.capacity() + self.capitals.capacity() * 8 + (self.starts.capacity() + self.parents.capacity() + self.folders.capacity()) * 4 + (self.sizes.capacity() + self.days.capacity()) * 2 + (self.ids.capacity() + self.gone.capacity()) * 8
    }

    /// `key`: of a folder.
    fn push(&mut self, name: &str, parent: u32, is_dir: bool, key: u64, gist: Gist) -> u32 {
        self.names.push(GAP);
        let start = self.names.len();
        let mut letter = [0; 4];
        name.chars().for_each(|c| self.names.extend_from_slice(small(c).encode_utf8(&mut letter).as_bytes()));
        self.capitals.resize(self.names.len().div_ceil(64), 0);
        for (i, _) in name.char_indices().filter(|(_, c)| small(*c) != *c) {
            self.capitals[(start + i) / 64] |= 1 << ((start + i) % 64);
        }
        self.starts.push(start as u32);
        self.parents.push(parent | if is_dir { DIR } else { 0 });
        self.sizes.push(gist.size);
        self.days.push(gist.day);
        let i = self.starts.len() as u32 - 1;
        self.gone.resize(self.starts.len().div_ceil(64), 0);
        if is_dir {
            self.folders.push(i);
            self.ids.push(key);
        }
        i
    }

    fn is_gone(&self, i: usize) -> bool {
        self.gone[i / 64] >> (i % 64) & 1 == 1
    }

    fn lose(&mut self, i: usize) {
        self.lost += usize::from(!self.is_gone(i));
        self.gone[i / 64] |= 1 << (i % 64);
    }

    /// The places and ways of the folders with these numbers.
    fn folders_of(&self, keys: &HashSet<u64>) -> Vec<(u32, PathBuf)> {
        // What isn't looked into isn't when something changes there either.
        let left_out = |i: u32| self.parents[i as usize] & !DIR != NONE && is_left_out(&self.name(i));
        let all = self.folders.iter().zip(&self.ids).filter(|(i, id)| keys.contains(id) && !self.is_gone(**i as usize) && !left_out(**i));
        all.map(|(i, _)| (*i, self.path(*i))).collect()
    }

    /// What is in these folders now: what is new in them is put in, and what
    /// isn't there any more is lost, with all that was in it. Answers with
    /// what changed, and with the folders that are to be read too.
    fn take_in(&mut self, lists: &[(u32, PathBuf, Listing)]) -> (Caught, Vec<(PathBuf, u32)>) {
        let (offset, mut rewritten) = (offset_ms(), false);
        let of: HashMap<u32, usize> = lists.iter().enumerate().map(|(n, l)| (l.0, n)).collect();
        // Asked for every name there is, so it has to be quick.
        let mut asked = vec![0u64; self.starts.len().div_ceil(64)];
        of.keys().for_each(|i| asked[*i as usize / 64] |= 1 << (i % 64));
        let mut known: Vec<Vec<u32>> = vec![Vec::new(); lists.len()];
        for (i, p) in self.parents.iter().map(|p| p & !DIR).enumerate() {
            if p != NONE && asked[p as usize / 64] >> (p % 64) & 1 == 1 && !self.is_gone(i) {
                known[of[&p]].push(i as u32);
            }
        }
        let (before, mut folder_lost, mut new) = (self.lost, false, Vec::new());
        let had = self.starts.len();
        for ((place, path, list), known) in lists.iter().zip(known) {
            let mut there: HashMap<&str, usize> = list.entries.iter().enumerate().map(|(n, e)| (list.name(e), n)).collect();
            for i in known {
                let same = |n: &usize| {
                    let e = &list.entries[*n];
                    e.is_dir() == (self.parents[i as usize] & DIR != 0) && (!e.is_dir() || self.folders.binary_search(&i).is_ok_and(|f| self.ids[f] == key(path, e.id)))
                };
                let name = self.name(i);
                if let Some(n) = there.get(name.as_str()).copied().filter(|n| same(n)) {
                    there.remove(name.as_str());
                    let gist = Gist::of(&list.entries[n], offset);
                    let i = i as usize;
                    if (Gist { size: self.sizes[i], day: self.days[i] }) != gist {
                        (self.sizes[i], self.days[i], rewritten) = (gist.size, gist.day, true);
                    }
                } else {
                    folder_lost |= self.parents[i as usize] & DIR != 0;
                    self.lose(i as usize);
                }
            }
            // In the order they were listed in.
            let mut came: Vec<usize> = there.into_values().collect();
            came.sort_unstable();
            for e in came.into_iter().map(|n| &list.entries[n]) {
                let i = self.push(list.name(e), *place, e.is_dir(), key(path, e.id), Gist::of(e, offset));
                if e.is_dir() && !e.is_link() && !is_left_out(list.name(e)) {
                    new.push((path.join(list.name(e)), i));
                }
            }
        }
        if folder_lost {
            // A folder comes before all that is in it.
            for i in 0..self.starts.len() {
                let p = self.parents[i] & !DIR;
                if p != NONE && self.is_gone(p as usize) {
                    self.lose(i);
                }
            }
        }
        // One may have been lost again just now, with the folder it is in.
        new.retain(|(_, i)| !self.is_gone(*i as usize));
        let caught = if self.lost > before || self.starts.len() > had { Caught::Something } else if rewritten { Caught::Sizes } else { Caught::Nothing };
        (caught, new)
    }

    /// The same without what is gone.
    fn compact(&self) -> Index {
        let mut new = Index::default();
        let mut places = vec![NONE; self.starts.len()];
        let mut folder = self.ids.iter();
        for i in 0..self.starts.len() {
            let (p, is_dir) = (self.parents[i] & !DIR, self.parents[i] & DIR != 0);
            let id = if is_dir { folder.next().copied().unwrap_or(0) } else { 0 };
            if !self.is_gone(i) && (p == NONE || places[p as usize] != NONE) {
                places[i] = new.push(&self.name(i as u32), if p == NONE { NONE } else { places[p as usize] }, is_dir, id, Gist { size: self.sizes[i], day: self.days[i] });
            }
        }
        new.roots = self.roots.iter().map(|(i, mark)| (places[*i as usize], *mark)).collect();
        new
    }

    fn name(&self, i: u32) -> String {
        let start = self.starts[i as usize] as usize;
        let end = self.starts.get(i as usize + 1).map_or(self.names.len(), |s| *s as usize - 1);
        let is_large = |at: usize| self.capitals.get(at / 64).is_some_and(|c| c >> (at % 64) & 1 == 1);
        let letter = |(i, c): (usize, char)| if is_large(start + i) { c.to_uppercase().next().unwrap_or(c) } else { c };
        String::from_utf8_lossy(&self.names[start..end]).char_indices().map(letter).collect()
    }

    fn path(&self, mut i: u32) -> PathBuf {
        let mut parts = vec![self.name(i)];
        loop {
            i = self.parents[i as usize] & !DIR;
            if i == NONE {
                break;
            }
            parts.push(self.name(i));
        }
        parts.iter().rev().collect()
    }

    /// The best `most` names with every typed word in them: those that begin
    /// with it first, then the shorter ones. Where sizes or days are asked for,
    /// the largest or the latest come first.
    pub fn find(&self, asked: &Query, most: usize) -> Vec<Found> {
        if asked.is_empty() {
            return Vec::new();
        }
        let wanted = Wanted::of(asked);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(12);
        let part = self.starts.len().div_ceil(threads).max(1);
        let next = AtomicUsize::new(0);
        let mut hits: Vec<(u64, u32)> = std::thread::scope(|s| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut best = Vec::new();
                        loop {
                            let from = next.fetch_add(1, Ordering::Relaxed) * part;
                            if from >= self.starts.len() {
                                return best;
                            }
                            self.scan(from, (from + part).min(self.starts.len()), &wanted, &mut best);
                            best.sort_unstable();
                            best.truncate(most);
                        }
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
        });
        hits.sort_unstable();
        hits.iter().take(most).map(|(_, i)| Found { path: self.path(*i), is_dir: self.parents[*i as usize] & DIR != 0 }).collect()
    }
}

/// What is asked for, in the index's own measures.
struct Wanted<'a> {
    asked: &'a Query,
    words: Vec<String>,
    sizes: Option<(u16, u16)>,
    /// One day more on each side: clocks may have been set since.
    days: Option<(u16, u16)>,
}

impl Wanted<'_> {
    fn of(asked: &Query) -> Wanted<'_> {
        let mut words: Vec<String> = asked.words.iter().map(|w| w.chars().map(small).collect()).collect();
        // The longest is the rarest: the others are only looked for where it is.
        words.sort_by_key(|w| std::cmp::Reverse(w.len()));
        let days = asked.days.map(|(from, to)| (short_day(from.saturating_sub(1)), short_day(to.saturating_add(1))));
        Wanted { asked, words, sizes: asked.size.map(|(from, to)| (about(from), about(to))), days }
    }

    fn main(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }
}

impl Index {
    /// The place in the order this one has among what was found; None: it isn't
    /// what is asked for. `name`: in small letters.
    fn rank(&self, i: usize, name: &[u8], w: &Wanted) -> Option<u64> {
        let is_dir = self.parents[i] & DIR != 0;
        let within = |all: Option<(u16, u16)>, v: u16| all.is_none_or(|(from, to)| (from..=to).contains(&v));
        let there = self.parents[i] & !DIR != NONE && !self.is_gone(i);
        if !there || !(w.sizes.is_none() || !is_dir) || !within(w.sizes, self.sizes[i]) || !within(w.days, self.days[i]) || !w.words.iter().all(|w| memchr::memmem::find(name, w.as_bytes()).is_some()) || !w.asked.takes_name(name, is_dir) {
            return None;
        }
        let first = match (w.sizes, w.days) {
            (Some(_), _) => u64::from(u16::MAX - self.sizes[i]),
            (_, Some(_)) => u64::from(u16::MAX - self.days[i]),
            _ => w.main().map_or(0, |m| score(name, m.as_bytes()).into()),
        };
        Some(first << 32 | name.len() as u64)
    }

    /// Looks through all from `from` to `to`.
    fn scan(&self, from: usize, to: usize, wanted: &Wanted, best: &mut Vec<(u64, u32)>) {
        let Some(main) = wanted.main() else {
            for i in from..to {
                let end = self.starts.get(i + 1).map_or(self.names.len(), |s| *s as usize - 1);
                let name = &self.names[self.starts[i] as usize..end];
                best.extend(self.rank(i, name, wanted).map(|r| (r, i as u32)));
            }
            return;
        };
        let begin = self.starts[from] as usize;
        let end = self.starts.get(to).map_or(self.names.len(), |s| *s as usize - 1);
        let text = &self.names[begin..end];
        let finder = memchr::memmem::Finder::new(main.as_bytes());
        let mut at = 0;
        while let Some(hit) = finder.find(&text[at..]) {
            let place = (begin + at + hit) as u32;
            let i = from + self.starts[from..to].partition_point(|s| *s <= place) - 1;
            let name_end = self.starts.get(i + 1).map_or(self.names.len(), |s| *s as usize - 1);
            let name = &self.names[self.starts[i] as usize..name_end];
            best.extend(self.rank(i, name, wanted).map(|r| (r, i as u32)));
            // Always onwards, also when a damaged file has a wrong gap.
            at = (name_end - begin).max(at + hit + 1);
            if at >= text.len() {
                break;
            }
        }
    }
}

/// The drives that are part of this PC, as `C:\`.
pub fn drives() -> Vec<PathBuf> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask >> i & 1 == 1)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } == FIXED)
        .map(PathBuf::from)
        .collect()
}

/// Whose turn it is: the user's own folders, everything else, and last what
/// Windows and programs keep for themselves.
const OWN: usize = 0;
const OTHERS: usize = 1;
const LAST: usize = 2;
const PROGRAMS: [&str; 5] = ["windows", "windows.old", "program files", "program files (x86)", "programdata"];

/// When `path` is read, the folder it is in being read at `above`.
fn turn_of(path: &Path, above: usize, own: &Path) -> usize {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let is_top = path.parent().is_some_and(|p| p.parent().is_none());
    match above {
        LAST => LAST,
        _ if path == own || own.parent() == Some(path) => OWN,
        _ if is_top && PROGRAMS.contains(&name.as_str()) => LAST,
        _ if path.parent() == Some(own) && name == "appdata" => LAST,
        // Of the folder all users are in, only the user's own.
        OWN if own.parent() == path.parent() => OTHERS,
        above => above,
    }
}

struct Todo {
    /// The folders still to be read, for each turn, with their places.
    folders: [VecDeque<(PathBuf, u32)>; 3],
    /// Threads that may still find more folders.
    busy: usize,
}

impl Todo {
    fn next(&mut self) -> Option<(PathBuf, u32, usize)> {
        self.folders.iter_mut().enumerate().find_map(|(turn, all)| all.pop_front().map(|(path, place)| (path, place, turn)))
    }
}

/// Walks through `roots` with several threads and puts all it finds into
/// `index`, which can be searched meanwhile: first what is in `own`, and what
/// lies near the top before what is deep below. False: it was stopped.
pub fn walk(roots: &[PathBuf], own: &Path, index: &Mutex<Index>, stop: &AtomicBool) -> bool {
    // What changes from now on is in the journal, wherever the walk is then.
    let marks: Vec<(u64, Option<Mark>)> = roots.iter().map(|r| (journal::id_of(r).unwrap_or(0), journal::now(r))).collect();
    let Ok(mut all) = index.lock() else { return false };
    let mut first = VecDeque::new();
    for (root, (id, mark)) in roots.iter().zip(marks) {
        let i = all.push(&root.to_string_lossy(), NONE, true, key(root, id), Gist::default());
        all.roots.push((i, mark));
        first.push_back((root.clone(), i));
    }
    drop(all);
    walk_from(first, own, index, stop)
}

/// The same for folders that are in the index, but not what is in them.
fn walk_from(first: VecDeque<(PathBuf, u32)>, own: &Path, index: &Mutex<Index>, stop: &AtomicBool) -> bool {
    if first.is_empty() {
        return true;
    }
    let (todo, more) = (Mutex::new(Todo { folders: [VecDeque::new(), first, VecDeque::new()], busy: 0 }), Condvar::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(12);
    let offset = offset_ms();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut room = folder::room();
                loop {
                    let (path, place, turn) = {
                        let Ok(mut t) = todo.lock() else { return };
                        loop {
                            if stop.load(Ordering::Relaxed) || (t.busy == 0 && t.folders.iter().all(VecDeque::is_empty)) {
                                more.notify_all();
                                return;
                            }
                            if let Some(next) = t.next() {
                                t.busy += 1;
                                break next;
                            }
                            let Ok(woken) = more.wait(t) else { return };
                            t = woken;
                        }
                    };
                    // One that can't be read has nothing to show.
                    let list = folder::read_with(&path, &mut room).unwrap_or_default();
                    let mut inside = Vec::new();
                    if let Ok(mut index) = index.lock() {
                        for e in &list.entries {
                            let name = list.name(e);
                            let i = index.push(name, place, e.is_dir(), key(&path, e.id), Gist::of(e, offset));
                            if e.is_dir() && !e.is_link() && !is_left_out(name) {
                                let path = path.join(name);
                                inside.push((turn_of(&path, turn, own), path, i));
                            }
                        }
                    }
                    if let Ok(mut t) = todo.lock() {
                        for (turn, path, i) in inside {
                            t.folders[turn].push_back((path, i));
                        }
                        t.busy -= 1;
                    }
                    more.notify_all();
                }
            });
        }
    });
    !stop.load(Ordering::Relaxed)
}

/// What the files themselves say, without those that were deleted since, and
/// without those that aren't what is asked for any more. Asking takes a moment
/// for each, so several threads do it.
fn still_there(found: &[PathBuf], asked: &Query) -> Listing {
    const EACH: usize = 256;
    let offset = offset_ms();
    let look = |path: &PathBuf| {
        let m = std::fs::symlink_metadata(folder::long(path)).ok()?;
        let (size, modified, created) = (if m.is_dir() { 0 } else { m.len() }, m.last_write_time() as i64, m.creation_time() as i64);
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let facts = Facts { is_dir: m.is_dir(), size, day: day_with(modified.max(created), offset) };
        asked.takes(&name, facts).then(|| (path.clone(), size, modified, created, m.file_attributes()))
    };
    let looked: Vec<_> = std::thread::scope(|s| {
        let parts: Vec<_> = found.chunks(EACH).map(|part| s.spawn(move || part.iter().filter_map(look).collect::<Vec<_>>())).collect();
        parts.into_iter().map(|p| p.join().unwrap_or_default()).collect()
    });
    let mut list = Listing::default();
    looked.into_iter().flatten().for_each(|(path, size, modified, created, attributes)| list.push_whole(&path, size, modified, created, attributes));
    list
}

/// What catching up with the drives came to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Caught {
    Nothing,
    /// The same names, but some of the files were written.
    Sizes,
    Something,
    /// Everything has to be read again.
    Lost,
}

/// Looks into the folders that changed since the index was made or this was
/// done last.
fn catch_up(index: &Mutex<Index>, own: &Path, stop: &AtomicBool) -> Caught {
    let Ok(i) = index.lock() else { return Caught::Nothing };
    let roots: Vec<(PathBuf, Option<Mark>)> = i.roots.iter().map(|(place, mark)| (i.path(*place), *mark)).collect();
    drop(i);
    let (mut keys, mut marks) = (HashSet::new(), Vec::new());
    for (root, mark) in &roots {
        marks.push(match mark.map(|m| journal::changed(root, m)) {
            Some(Ok((ids, next))) => {
                keys.extend(ids.into_iter().map(|id| key(root, id)));
                Some(next)
            }
            Some(Err(Gap::Lost)) => return Caught::Lost,
            // It may only be so now.
            Some(Err(Gap::None)) => *mark,
            None => None,
        });
    }
    let Ok(i) = index.lock() else { return Caught::Nothing };
    let folders = i.folders_of(&keys);
    drop(i);
    let lists = read_all(&folders);
    let Ok(mut i) = index.lock() else { return Caught::Nothing };
    let (caught, new) = i.take_in(&lists);
    i.roots.iter_mut().zip(marks).for_each(|(root, mark)| root.1 = mark);
    drop(i);
    walk_from(new.into(), own, index, stop);
    caught
}

/// What is in these now, read by several threads. One that can't be read is
/// left as it was: when it is gone, the folder it was in says so.
fn read_all(folders: &[(u32, PathBuf)]) -> Vec<(u32, PathBuf, Listing)> {
    const THREADS: usize = 8;
    let next = AtomicUsize::new(0);
    let read = || {
        let mut room = folder::room();
        let mut lists = Vec::new();
        while let Some((i, path)) = folders.get(next.fetch_add(1, Ordering::Relaxed)) {
            if let Ok(list) = folder::read_with(path, &mut room) {
                lists.push((*i, path.clone(), list));
            }
        }
        lists
    };
    std::thread::scope(|s| {
        let all: Vec<_> = (0..THREADS.min(folders.len())).map(|_| s.spawn(read)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
}

/// Searches all drives on a thread of its own, and keeps up with them on
/// another.
pub struct Finder {
    ask: Sender<Ask>,
    wake: Sender<()>,
    stop: Arc<AtomicBool>,
}

enum Ask {
    Find(String),
    /// There are other names now.
    Changed,
    /// Or other sizes and days.
    Written,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Answer {
    pub typed: String,
    /// The best first, with their whole paths.
    pub found: Listing,
    /// How many names are known so far, while the drives are read for the first time.
    pub reading: Option<usize>,
}

/// What the two threads share.
struct Names {
    index: Mutex<Index>,
    /// All drives were read.
    ready: AtomicBool,
    stop: Arc<AtomicBool>,
    file: PathBuf,
    roots: Vec<PathBuf>,
    own: PathBuf,
}

/// Where there is no journal, names older than this are read again, while the
/// old ones already answer. And so often the names are saved.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// As many as are shown.
const MOST: usize = 5000;
/// How often it is looked for changes: while somebody searches, and otherwise.
const SOON: Duration = Duration::from_secs(2);
const SELDOM: Duration = Duration::from_secs(60);
/// And never more often than this, however fast somebody types.
const LEAST: Duration = Duration::from_millis(500);

impl Finder {
    /// `file` keeps the names from one start to the next.
    pub fn start(file: PathBuf, roots: Vec<PathBuf>, own: PathBuf, answer: impl Fn(Answer) + Send + 'static) -> std::io::Result<Finder> {
        let ((ask, asked), (wake, woken)) = (channel::<Ask>(), channel::<()>());
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, tell) = (stop.clone(), ask.clone());
        std::thread::Builder::new().name("finder".into()).spawn(move || {
            let kept = Index::load(&file);
            let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            let names = Names { ready: AtomicBool::new(kept.is_some()), index: Mutex::new(kept.unwrap_or_default()), stop: stopped, file, roots, own };
            std::thread::scope(|s| {
                let names = &names;
                s.spawn(move || names.keep_up(age, &woken, &tell));
                names.answer_all(&asked, answer);
            });
        })?;
        Ok(Finder { ask, wake, stop })
    }

    pub fn find(&self, typed: String) {
        let _ = self.ask.send(Ask::Find(typed));
        let _ = self.wake.send(());
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Names {
    /// Answers what is asked, and again when the answer has changed.
    fn answer_all(&self, asked: &Receiver<Ask>, answer: impl Fn(Answer)) {
        let mut typed: Option<String> = None;
        let mut told: Option<(bool, Listing)> = None;
        while !self.stop.load(Ordering::Relaxed) {
            // While the drives are read, more may be known in a second.
            let wait = if typed.is_some() && !self.ready.load(Ordering::Relaxed) { Duration::from_secs(1) } else { SELDOM };
            let first = match asked.recv_timeout(wait) {
                Ok(ask) => ask,
                Err(RecvTimeoutError::Timeout) if wait == SELDOM => continue,
                Err(RecvTimeoutError::Timeout) => Ask::Changed,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut only_written = true;
            for ask in std::iter::once(first).chain(asked.try_iter()) {
                only_written &= matches!(ask, Ask::Written);
                if let Ask::Find(t) = ask {
                    // Only the latest question counts.
                    (typed, told) = (Some(t), None);
                }
            }
            let Some(typed) = typed.clone() else { continue };
            let query = Query::read(&typed, today());
            // Sizes change all the time; only who asks for them is told.
            if only_written && !query.is_picky() {
                continue;
            }
            let all = self.ready.load(Ordering::Relaxed);
            let (found, names) = self.index.lock().map(|i| (i.find(&query, MOST), i.len())).unwrap_or_default();
            let found: Vec<PathBuf> = found.into_iter().map(|f| f.path).collect();
            let now = (all, still_there(&found, &query));
            if told.as_ref() != Some(&now) || !all {
                answer(Answer { typed, found: now.1.clone(), reading: (!all).then_some(names) });
                told = Some(now);
            }
        }
    }

    /// Reads the drives when that is needed, and then only what changes.
    /// `age`: of the names that were kept.
    fn keep_up(&self, age: Option<Duration>, woken: &Receiver<()>, tell: &Sender<Ask>) {
        let old = age.is_none_or(|a| a > FRESH);
        let fits = self.index.lock().is_ok_and(|i| {
            let same = i.roots.len() == self.roots.len() && i.roots.iter().zip(&self.roots).all(|(r, root)| i.path(r.0) == *root);
            same && (!old || i.roots.iter().all(|r| r.1.is_some()))
        });
        let mut saved = Instant::now().checked_sub(age.unwrap_or_default());
        let (mut all, mut unsaved, mut walked) = (!fits, false, None);
        let mut asked = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            if all {
                // That took long: it is kept at once, also when the window has
                // been closed meanwhile.
                if self.read_all_drives() {
                    self.save();
                }
                (all, unsaved, walked) = (false, false, Some(Instant::now()));
                saved = Some(Instant::now());
                let _ = tell.send(Ask::Changed);
            }
            match catch_up(&self.index, &self.own, &self.stop) {
                Caught::Nothing => {}
                Caught::Sizes => {
                    unsaved = true;
                    let _ = tell.send(Ask::Written);
                }
                Caught::Something => {
                    unsaved = true;
                    let _ = tell.send(Ask::Changed);
                }
                Caught::Lost => {
                    // So much changes that the journal is short: not all of it
                    // again and again.
                    if walked.is_some_and(|w: Instant| w.elapsed() < FRESH) {
                        std::thread::sleep(SELDOM);
                    }
                    all = true;
                    continue;
                }
            }
            if unsaved && saved.is_none_or(|s| s.elapsed() > FRESH) && !self.stop.load(Ordering::Relaxed) {
                self.save();
                (saved, unsaved) = (Some(Instant::now()), false);
            }
            std::thread::sleep(LEAST);
            let wait = if asked.elapsed() < SELDOM { SOON } else { SELDOM };
            match woken.recv_timeout(wait) {
                Ok(()) => asked = Instant::now(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            woken.try_iter().for_each(drop);
        }
    }

    /// Reads all drives. The first time what is found is searched at once;
    /// later the old names answer until the new ones are complete. False: it
    /// was stopped.
    fn read_all_drives(&self) -> bool {
        let known = self.ready.load(Ordering::Relaxed);
        let fresh = Mutex::new(Index::default());
        if !walk(&self.roots, &self.own, if known { &fresh } else { &self.index }, &self.stop) {
            return false;
        }
        if known && let (Ok(mut index), Ok(fresh)) = (self.index.lock(), fresh.into_inner()) {
            *index = fresh;
        }
        self.ready.store(true, Ordering::Relaxed);
        true
    }

    fn save(&self) {
        let Ok(mut index) = self.index.lock() else { return };
        // Without what is gone, when that is worth it.
        if index.lost > index.starts.len() / 10 {
            *index = index.compact();
        }
        index.tighten();
        if let Err(e) = index.save(&self.file) {
            crate::log::debug(&format!("the names weren't saved: {e}"));
        }
    }
}

/// What a kept file begins with; another number for another layout.
const MARK: &[u8; 8] = b"CorpaIs1";

impl Index {
    fn tighten(&mut self) {
        self.names.shrink_to_fit();
        self.capitals.shrink_to_fit();
        self.starts.shrink_to_fit();
        self.parents.shrink_to_fit();
        self.sizes.shrink_to_fit();
        self.days.shrink_to_fit();
        self.folders.shrink_to_fit();
        self.ids.shrink_to_fit();
    }

    fn save(&self, file: &Path) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let new = file.with_extension("tmp");
        let mut w = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&new)?);
        w.write_all(MARK)?;
        for n in [self.names.len(), self.starts.len(), self.folders.len(), self.roots.len()] {
            w.write_all(&(n as u64).to_le_bytes())?;
        }
        for (place, mark) in &self.roots {
            // No journal has the number 0.
            let mark = mark.unwrap_or_default();
            [u64::from(*place), mark.journal, mark.next as u64].iter().try_for_each(|v| w.write_all(&v.to_le_bytes()))?;
        }
        w.write_all(&self.names)?;
        self.capitals.iter().chain(&self.gone).chain(&self.ids).try_for_each(|v| w.write_all(&v.to_le_bytes()))?;
        self.starts.iter().chain(&self.parents).chain(&self.folders).try_for_each(|v| w.write_all(&v.to_le_bytes()))?;
        self.sizes.iter().chain(&self.days).try_for_each(|v| w.write_all(&v.to_le_bytes()))?;
        w.into_inner().map_err(std::io::IntoInnerError::into_error)?.sync_all()?;
        std::fs::rename(&new, file)
    }

    /// None: there is no such file, or it isn't whole.
    fn load(file: &Path) -> Option<Index> {
        let all = std::fs::read(file).ok()?;
        let mut rest = all.strip_prefix(MARK)?;
        let mut take = |bytes: usize| {
            let (part, after) = rest.split_at_checked(bytes)?;
            rest = after;
            Some(part)
        };
        let eight = |b: &[u8]| b.chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default())).collect::<Vec<u64>>();
        let four = |b: &[u8]| b.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default())).collect::<Vec<u32>>();
        let two = |b: &[u8]| b.chunks_exact(2).map(|b| u16::from_le_bytes(b.try_into().unwrap_or_default())).collect::<Vec<u16>>();
        let [names, n, folders, roots] = eight(take(32)?).try_into().ok()?;
        // No part can be longer than the whole.
        if [names, n, folders, roots].iter().any(|n| *n > all.len() as u64) {
            return None;
        }
        let (names, n, folders, roots) = (names as usize, n as usize, folders as usize, roots as usize);
        let root = |r: &[u64]| (r[0] as u32, (r[1] != 0).then_some(Mark { journal: r[1], next: r[2] as i64 }));
        let index = Index {
            roots: eight(take(roots * 24)?).chunks_exact(3).map(root).collect(),
            names: take(names)?.to_vec(),
            capitals: eight(take(names.div_ceil(64) * 8)?),
            gone: eight(take(n.div_ceil(64) * 8)?),
            ids: eight(take(folders * 8)?),
            starts: four(take(n * 4)?),
            parents: four(take(n * 4)?),
            folders: four(take(folders * 4)?),
            sizes: two(take(n * 2)?),
            days: two(take(n * 2)?),
            lost: 0,
        };
        let lost = (0..n).filter(|i| index.is_gone(*i)).count();
        (rest.is_empty() && index.is_sound()).then_some(Index { lost, ..index })
    }

    /// A damaged file must not lead anywhere outside: every name begins after
    /// the one before, and every folder comes before what is in it.
    fn is_sound(&self) -> bool {
        let n = self.starts.len();
        let rising = |all: &[u32]| all.windows(2).all(|w| w[0] < w[1]);
        let names = rising(&self.starts) && self.starts.last().is_none_or(|s| *s as usize <= self.names.len()) && self.starts.first().is_none_or(|s| *s > 0);
        let above = self.parents.iter().enumerate().all(|(i, p)| p & !DIR == NONE || ((p & !DIR) as usize) < i);
        let folders = rising(&self.folders) && self.folders.last().is_none_or(|f| (*f as usize) < n) && self.roots.iter().all(|r| (r.0 as usize) < n);
        names && above && folders
    }
}

/// How well a name fits: smaller is better.
fn score(name: &[u8], word: &[u8]) -> u8 {
    let begins = name.starts_with(word);
    let stem = name.iter().rposition(|b| *b == b'.').unwrap_or(name.len());
    if name == word || begins && stem == word.len() {
        0
    } else if begins {
        1
    } else if name.windows(word.len() + 1).any(|w| w[0].is_ascii() && !w[0].is_ascii_alphanumeric() && &w[1..] == word) {
        2
    } else {
        3
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn home() -> PathBuf {
        std::env::var_os("USERPROFILE").unwrap_or_default().into()
    }

    fn some() -> Index {
        let mut i = Index::default();
        let c = i.push("C:\\", NONE, true, 0, Gist::default());
        let work = i.push("Work", c, true, 0, Gist::default());
        i.push("My Report.docx", work, false, 0, Gist::default());
        i.push("report.pdf", work, false, 0, Gist::default());
        i.push("Old Reports", c, true, 0, Gist::default());
        i.push("unreported.txt", c, false, 0, Gist::default());
        i.push("ছবি.PNG", c, false, 0, Gist::default());
        i
    }

    fn asked(typed: &str) -> Query {
        Query::read(typed, today())
    }

    fn found(i: &Index, typed: &str) -> Vec<String> {
        i.find(&asked(typed), 10).iter().map(|f| f.path.display().to_string()).collect()
    }

    #[test]
    fn the_best_match_comes_first_with_its_whole_path() {
        assert_eq!(found(&some(), "report"), [r"C:\Work\report.pdf", r"C:\Old Reports", r"C:\Work\My Report.docx", r"C:\unreported.txt"]);
        assert_eq!(some().find(&asked("report"), 2).len(), 2);
    }

    #[test]
    fn every_word_counts_and_capitals_dont() {
        let i = some();
        assert_eq!(found(&i, "REPORT my"), [r"C:\Work\My Report.docx"]);
        assert_eq!(found(&i, "ছবি"), [r"C:\ছবি.PNG"]);
        assert!(found(&i, "").is_empty() && found(&i, "zzz").is_empty());
        assert!(found(&i, "docx\nreport").len() == 1, "a line break is only a space");
    }

    #[test]
    fn a_match_never_runs_over_into_the_next_name() {
        assert!(found(&some(), "pdfold").is_empty());
    }

    #[test]
    fn a_larger_file_never_has_a_smaller_number() {
        let sizes: Vec<u64> = (0..64).flat_map(|b| [(1u64 << b) - 1, 1 << b, (1 << b) + 1, (1 << b) + (1 << b >> 3)]).collect();
        let mut sorted = sizes.clone();
        sorted.sort_unstable();
        assert!(sorted.windows(2).all(|w| about(w[0]) <= about(w[1])));
        assert_eq!((about(0), about(1), about(4095), about(4096)), (0, 1, 4095, 4096));
        assert!(about(100 << 20) < about(101 << 20) && about(4 << 30) < about(5 << 30), "near enough to tell them apart");
    }

    #[test]
    fn sizes_days_and_kinds_are_searched_with_and_without_words() {
        let dir = TestDir::new("picky");
        let root = dir.0.join("root");
        std::fs::create_dir_all(root.join("films")).unwrap();
        for (name, size) in [("films/large.mp4", 3 << 20), ("films/small.mp4", 10), ("films/old.mkv", 2 << 20), ("notes large.txt", 5000)] {
            std::fs::write(root.join(name), vec![0; size]).unwrap();
        }
        // A year and more ago, both when it came and when it was changed.
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(400 * 86_400);
        let old = std::fs::File::options().write(true).open(root.join("films/old.mkv")).unwrap();
        old.set_times(std::os::windows::fs::FileTimesExt::set_created(std::fs::FileTimes::new().set_modified(long_ago), long_ago)).unwrap();
        drop(old);
        let index = Mutex::new(Index::default());
        assert!(walk(&[root.clone()], Path::new("none"), &index, &AtomicBool::new(false)));
        let names = |typed: &str| -> Vec<String> {
            let found = index.lock().unwrap().find(&asked(typed), 50);
            let list = still_there(&found.into_iter().map(|f| f.path).collect::<Vec<_>>(), &asked(typed));
            list.entries.iter().map(|e| list.name(e).to_string()).collect()
        };
        assert_eq!(names("size:>1mb"), ["large.mp4", "old.mkv"], "the largest first");
        assert_eq!(names("large size:>1mb"), ["large.mp4"]);
        assert_eq!(names("type:videos size:<1kb"), ["small.mp4"]);
        assert_eq!(names("date:old"), ["old.mkv"]);
        assert_eq!(names("*.mp4 date:today").len(), 2);
        assert_eq!(names("type:folders"), ["films"]);
        assert_eq!(names("large").len(), 2);
        // Written to, it is known by its new size without a new name.
        std::fs::write(root.join("films/small.mp4"), vec![0; 4 << 20]).unwrap();
        let go = AtomicBool::new(false);
        assert_eq!(catch_up(&index, Path::new("none"), &go), Caught::Sizes);
        assert_eq!(names("size:>1mb"), ["small.mp4", "large.mp4", "old.mkv"]);
        let file = dir.0.join("names.bin");
        index.lock().unwrap().save(&file).unwrap();
        assert_eq!(Index::load(&file).unwrap().find(&asked("size:>1mb"), 9).len(), 3);
    }

    #[test]
    fn russian_names_are_found_whatever_their_capitals() {
        let mut i = some();
        let work = 0;
        i.push("Отчёт ЁЖ ß İ.PDF", work, false, 0, Gist::default());
        for typed in ["отчёт", "ОТЧЁТ ёж", "ß"] {
            assert_eq!(found(&i, typed), [r"C:\Отчёт ЁЖ ß İ.PDF"], "{typed}");
        }
    }

    #[test]
    fn a_folder_tree_is_walked_and_what_is_left_out_is_not() {
        let dir = TestDir::new("walk");
        for d in ["a/b/c", "node_modules/x", "d"] {
            std::fs::create_dir_all(dir.0.join(d)).unwrap();
        }
        for f in ["a/b/c/deep.txt", "node_modules/x/many.js", "d/Top.txt"] {
            std::fs::write(dir.0.join(f), "").unwrap();
        }
        let index = Mutex::new(Index::default());
        assert!(walk(&[dir.0.clone()], Path::new("none"), &index, &AtomicBool::new(false)));
        let i = index.into_inner().unwrap();
        assert_eq!(i.find(&asked("deep"), 5), [Found { path: dir.0.join("a").join("b").join("c").join("deep.txt"), is_dir: false }]);
        assert_eq!(i.find(&asked("top"), 5)[0].path, dir.0.join("d").join("Top.txt"));
        assert!(i.find(&asked("many"), 5).is_empty());
        assert_eq!(i.find(&asked("node"), 5).len(), 1, "the folder itself is there");
        assert!(!walk(&[dir.0.clone()], Path::new("none"), &Mutex::default(), &AtomicBool::new(true)));
    }

    /// All that is under `dir`, as the index knows it and as it is.
    fn both(index: &Mutex<Index>, dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let i = index.lock().unwrap();
        let mut known: Vec<PathBuf> = (0..i.starts.len()).filter(|n| !i.is_gone(*n) && i.parents[*n] & !DIR != NONE).map(|n| i.path(n as u32)).collect();
        let (mut there, mut todo) = (Vec::new(), vec![dir.to_path_buf()]);
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(folder::long(&d)).unwrap().map(|e| d.join(e.unwrap().file_name())) {
                todo.extend(folder::long(&e).is_dir().then(|| e.clone()));
                there.push(e);
            }
        }
        known.sort();
        there.sort();
        assert_eq!(i.len(), known.len() + 1, "with the drive itself");
        (known, there)
    }

    #[test]
    fn what_changes_on_the_drive_is_put_in_without_reading_all_of_it() {
        let dir = TestDir::new("catch-up");
        let (root, away) = (dir.0.join("root"), dir.0.join("away"));
        for d in ["root/a/b", "root/c", "root/old/deep/deeper", "away/in/side"] {
            std::fs::create_dir_all(dir.0.join(d)).unwrap();
        }
        for f in ["a/b/1.txt", "a/2.txt", "old/deep/3.txt", "old/deep/deeper/4.txt", "c/5.txt"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        std::fs::write(away.join("in/side/6.txt"), "").unwrap();
        let (index, go, own) = (Mutex::new(Index::default()), AtomicBool::new(false), Path::new("none"));
        assert!(walk(&[root.clone()], own, &index, &go));
        assert_eq!(catch_up(&index, own, &go), Caught::Nothing);
        type Change<'a> = (&'a str, Box<dyn Fn() + 'a>);
        let changes: [Change; 9] = [
            ("a new file", Box::new(|| std::fs::write(root.join("a/new.txt"), "").unwrap())),
            ("one is gone", Box::new(|| std::fs::remove_file(root.join("a/2.txt")).unwrap())),
            ("other capitals", Box::new(|| std::fs::rename(root.join("c/5.txt"), root.join("c/5.TXT")).unwrap())),
            ("a folder with another name", Box::new(|| std::fs::rename(root.join("old"), root.join("new")).unwrap())),
            ("a folder from elsewhere", Box::new(|| std::fs::rename(&away, root.join("c/away")).unwrap())),
            ("a folder further in", Box::new(|| std::fs::rename(root.join("new"), root.join("c/away/in/new")).unwrap())),
            ("folders with names that others are taken for", Box::new(|| {
                std::fs::create_dir_all(folder::long(&root.join("c/dot."))).unwrap();
                std::fs::write(folder::long(&root.join("c/dot./8.txt")), "").unwrap();
            })),
            ("a folder is gone", Box::new(|| std::fs::remove_dir_all(root.join("a")).unwrap())),
            ("a folder in place of another", Box::new(|| {
                std::fs::remove_dir_all(root.join("c/away/in/side")).unwrap();
                std::fs::create_dir_all(root.join("c/away/in/side/x")).unwrap();
                std::fs::write(root.join("c/away/in/side/x/7.txt"), "").unwrap();
            })),
        ];
        for (what, change) in &changes {
            change();
            assert_eq!(catch_up(&index, own, &go), Caught::Something, "{what}");
            let (known, there) = both(&index, &root);
            assert_eq!(known, there, "{what}");
        }
        // Kept, and without what is gone, it is still the same.
        let i = index.lock().unwrap();
        assert!(i.lost > 0);
        let file = dir.0.join("names.bin");
        for i in [&*i, &i.compact()] {
            i.save(&file).unwrap();
            let back = Mutex::new(Index::load(&file).unwrap());
            std::fs::write(root.join("c/again.txt"), "").unwrap();
            assert_eq!(catch_up(&back, own, &go), Caught::Something);
            let (known, there) = both(&back, &root);
            assert_eq!(known, there);
            std::fs::remove_file(root.join("c/again.txt")).unwrap();
        }
        assert_eq!(i.compact().lost, 0);
        drop(i);
        index.lock().unwrap().roots[0].1 = Some(Mark { journal: 7, next: 0 });
        assert_eq!(catch_up(&index, own, &go), Caught::Lost, "another journal");
        index.lock().unwrap().roots[0].1 = None;
        assert_eq!(catch_up(&index, own, &go), Caught::Nothing, "none at all");
    }

    #[test]
    fn what_is_left_out_stays_so_when_it_changes() {
        let dir = TestDir::new("left-out");
        let git = dir.0.join(".git");
        std::fs::create_dir_all(git.join("objects")).unwrap();
        let (index, go, own) = (Mutex::new(Index::default()), AtomicBool::new(false), Path::new("none"));
        assert!(walk(&[dir.0.clone()], own, &index, &go));
        std::fs::create_dir_all(git.join("hooks/deep")).unwrap();
        std::fs::write(git.join("HEAD"), "").unwrap();
        assert_eq!((catch_up(&index, own, &go), index.lock().unwrap().len()), (Caught::Nothing, 2));
    }

    #[test]
    fn a_file_that_comes_while_one_searches_is_found() {
        let dir = TestDir::new("finder-live");
        let root = dir.0.join("root");
        std::fs::create_dir_all(root.join("a")).unwrap();
        let (tell, told) = channel();
        let finder = Finder::start(dir.0.join("names.bin"), vec![root.clone()], dir.0.clone(), move |a| drop(tell.send(a))).unwrap();
        finder.find("needle".into());
        let wait = |n: usize| std::iter::from_fn(|| told.recv_timeout(Duration::from_secs(10)).ok()).find(|a| a.reading.is_none() && a.found.entries.len() == n).is_some();
        assert!(wait(0));
        std::fs::write(root.join("a/needle.txt"), "").unwrap();
        assert!(wait(1), "nobody asked again");
        std::fs::remove_dir_all(root.join("a")).unwrap();
        assert!(wait(0));
    }

    #[test]
    fn the_users_own_folders_are_read_before_windows_own() {
        let me = Path::new(r"C:\Users\Me");
        let turn = |p: &str, above: usize| turn_of(Path::new(p), above, me);
        assert_eq!((turn(r"C:\Users", OTHERS), turn(r"C:\Users\Me", OWN), turn(r"C:\Users\Me\Pictures", OWN)), (OWN, OWN, OWN));
        assert_eq!((turn(r"C:\Users\Me\AppData", OWN), turn(r"C:\Windows", OTHERS), turn(r"C:\Program Files (x86)", OTHERS)), (LAST, LAST, LAST));
        assert_eq!((turn(r"C:\Users\Other", OWN), turn(r"D:\Films", OTHERS), turn(r"C:\Windows\System32", LAST)), (OTHERS, OTHERS, LAST));
        assert_eq!(turn(r"D:\Windows", OTHERS), LAST, "an old one");
    }

    #[test]
    fn what_lies_near_the_top_is_read_first() {
        let mut todo = Todo { folders: Default::default(), busy: 0 };
        let mut add = |turn: usize, name: &str| todo.folders[turn].push_back((name.into(), 0));
        add(LAST, "Windows");
        add(OTHERS, "a");
        add(OTHERS, "z");
        add(OWN, "me");
        // What is in `a` is found while the others wait.
        add(OTHERS, "a/deep");
        let order: Vec<PathBuf> = std::iter::from_fn(|| todo.next().map(|n| n.0)).collect();
        assert_eq!(order, ["me", "a", "z", "a/deep", "Windows"].map(PathBuf::from));
    }

    #[test]
    fn names_are_kept_and_a_damaged_file_is_not_believed() {
        let dir = TestDir::new("names");
        let file = dir.0.join("names.bin");
        some().save(&file).unwrap();
        let back = Index::load(&file).unwrap();
        assert_eq!(found(&back, "report"), found(&some(), "report"));
        assert_eq!(found(&back, "ছবি"), [r"C:\ছবি.PNG"]);
        let whole = std::fs::read(&file).unwrap();
        std::fs::write(&file, &whole[..whole.len() - 1]).unwrap();
        assert!(Index::load(&file).is_none(), "cut off");
        for at in 8..whole.len() {
            let mut bad = whole.clone();
            bad[at] ^= 0xFF;
            std::fs::write(&file, bad).unwrap();
            // Whatever it says now, looking through it never fails.
            if let Some(i) = Index::load(&file) {
                let _ = (i.find(&asked("report"), 9), i.find(&asked("e"), 9));
            }
        }
        assert!(Index::load(&dir.0.join("none")).is_none());
    }

    #[test]
    fn the_first_search_answers_while_the_drives_are_read_and_the_next_start_at_once() {
        let dir = TestDir::new("finder");
        let (root, file) = (dir.0.join("root"), dir.0.join("names.bin"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Needle.txt"), "").unwrap();
        std::fs::write(root.join("needle gone.txt"), "").unwrap();
        for start in 0..2 {
            let (tell, told) = channel();
            let finder = Finder::start(file.clone(), vec![root.clone()], dir.0.clone(), move |a| drop(tell.send(a))).unwrap();
            if start == 1 {
                assert!(file.exists(), "kept from the first time");
                std::fs::remove_file(root.join("needle gone.txt")).unwrap();
            }
            finder.find("needle".into());
            let last = std::iter::from_fn(|| told.recv_timeout(Duration::from_secs(20)).ok()).find(|a| a.reading.is_none()).expect("a complete answer");
            assert_eq!((last.typed.as_str(), last.found.entries.len()), ("needle", 2 - start), "what is gone isn't shown");
            drop(finder);
            // It saves before it ends.
            let end = Instant::now() + Duration::from_secs(20);
            while start == 0 && !file.exists() {
                assert!(Instant::now() < end, "it was never saved");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    /// This PC's own drives; prints only numbers:
    /// cargo test --release live_index -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_index() {
        let t = std::time::Instant::now();
        let index = Mutex::new(Index::default());
        assert!(walk(&drives(), &home(), &index, &AtomicBool::new(false)));
        let mut i = index.into_inner().unwrap();
        i.tighten();
        println!("{} names on {} drives in {:.1} s, {} MB", i.len(), drives().len(), t.elapsed().as_secs_f32(), i.bytes() >> 20);
        for typed in ["report", "e", "zzqqxx", "setup exe"] {
            let t = std::time::Instant::now();
            let n = i.find(&asked(typed), 500).len();
            println!("\"{typed}\": {n} shown in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        }
        let index = Mutex::new(i);
        for _ in 0..4 {
            let t = std::time::Instant::now();
            let caught = catch_up(&index, &home(), &AtomicBool::new(false));
            println!("catching up: {caught:?} in {:.1} ms, {} names", t.elapsed().as_secs_f64() * 1000.0, index.lock().unwrap().len());
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}
