// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What somebody far away sends, and where it lies until it is whole: in a
//! folder of its own beside the place it goes to. Whatever ends it in the middle,
//! that folder stays, and later only what is missing has to come. What lies there
//! is never taken on trust then: when the power fails, Windows may leave a file of
//! the right size with nothing in it. So it is compared with what the other PC
//! has; and so is a file that was changed over there meanwhile.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use super::archive::{self, Fail};
use super::away::{FILES_AT_ONCE, Item, MOST_FILES, not_right as not_right_text, PIECE, Part, millis, read_at};
use super::folder::long;

/// What tells some bytes from others.
pub type Mark = [u8; 16];

pub fn mark(bytes: &[u8]) -> Mark {
    let mut out = Mark::default();
    out.copy_from_slice(&blake3::hash(bytes).as_bytes()[..size_of::<Mark>()]);
    out
}

/// So much is compared with one question.
pub const COMPARED_AT_ONCE: usize = 64 * PIECE;

pub struct Plan {
    pub items: Vec<Item>,
    /// Of the list it was made from.
    pub mark: Mark,
    pub half: PathBuf,
    paths: Vec<PathBuf>,
    /// The number of each one's first part among all parts.
    first: Vec<usize>,
    /// Which parts are here.
    here: Vec<AtomicBool>,
    /// How many parts of each are still to come.
    missing: Vec<AtomicU32>,
    /// What isn't in `here` really isn't there. Else it has to be looked at.
    sure: AtomicBool,
    /// New since the last time, or changed: may change again, so it comes last.
    late: HashSet<usize>,
}

fn other(e: io::Error) -> Fail {
    Fail::Other(e.to_string())
}

fn not_right() -> Fail {
    Fail::Other(not_right_text().into())
}

/// How many parts a file comes in. An empty one has one, too.
fn parts_in(size: u64) -> u64 {
    size.div_ceil(PIECE as u64).max(1)
}

/// It comes in more than one part.
fn is_large(i: &Item) -> bool {
    i.size > PIECE as u64
}

/// As Windows tells names apart.
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Where each of them goes. The names come from somebody else: none leads out of
/// the folder.
fn places(items: &[Item], half: &Path) -> Result<Vec<PathBuf>, Fail> {
    if items.is_empty() || items.len() > MOST_FILES {
        return Err(not_right());
    }
    items.iter().map(|i| archive::inside(&i.name).filter(|p| !p.as_os_str().is_empty()).map(|p| half.join(p))).collect::<Option<_>>().ok_or(Fail::Escapes)
}

/// How much all of it is.
fn size_of_all(items: &[Item]) -> Result<u64, Fail> {
    items.iter().try_fold(0u64, |n, i| n.checked_add(i.size)).ok_or_else(not_right)
}

/// A link in the place of one of our folders leads somewhere else: nothing may be
/// written or deleted there.
fn leads_away<'a>(half: &Path, paths: impl Iterator<Item = (&'a PathBuf, &'a Item)>) -> bool {
    let folders: HashSet<&Path> = paths.flat_map(|(p, i)| p.ancestors().skip(usize::from(!i.is_dir)).take_while(|a| *a != half)).collect();
    std::iter::once(half).chain(folders).any(|d| std::fs::symlink_metadata(long(d)).is_ok_and(|m| m.is_symlink()))
}

/// Something else lies there than what had come.
fn strange() -> Fail {
    Fail::Other(crate::i18n::tr("То, что уже пришло, тем временем изменили: продолжить нельзя", "The downloaded data has since been changed: cannot resume").into())
}

/// Deletes one file of what came.
fn throw_away(path: &Path) -> Result<(), Fail> {
    match std::fs::remove_file(long(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(other(e)),
        _ => Ok(()),
    }
}

impl Plan {
    fn with(items: Vec<Item>, mark: Mark, half: PathBuf, paths: Vec<PathBuf>) -> Plan {
        let mut all = 0;
        let first = items
            .iter()
            .map(|i| {
                all += parts_in(i.size) as usize;
                all - parts_in(i.size) as usize
            })
            .collect();
        let missing = items.iter().map(|i| AtomicU32::new(u32::try_from(parts_in(i.size)).unwrap_or(u32::MAX))).collect();
        Plan { items, mark, half, paths, first, here: (0..all).map(|_| AtomicBool::new(false)).collect(), missing, sure: true.into(), late: HashSet::new() }
    }

    /// Looks through what the other PC says it has, and makes a folder for it in
    /// `dir`. It is written down before `fill` puts anything into that.
    pub fn begin(items: Vec<Item>, mark: Mark, dir: &Path) -> Result<Plan, Fail> {
        let size = size_of_all(&items)?;
        if archive::free_room(dir).is_some_and(|free| size > free) {
            return Err(Fail::NoRoom);
        }
        let half = archive::unused(dir, "CorpaIs", ".part");
        let paths = places(&items, &half)?;
        // Not one that is there already: whatever is in that isn't ours.
        std::fs::create_dir(long(&half)).map_err(other)?;
        Ok(Plan::with(items, mark, half, paths))
    }

    /// Makes the folders in it, and room for the large files.
    pub fn fill(&self) -> Result<(), Fail> {
        self.make(&HashMap::new())
    }

    /// What there was the last time, of which nobody knows how far it came.
    pub fn of_last_time(items: Vec<Item>, mark: Mark, half: &Path) -> Result<Plan, Fail> {
        let paths = places(&items, half)?;
        let plan = Plan { sure: false.into(), ..Plan::with(items, mark, half.to_path_buf(), paths) };
        Ok(plan)
    }

    /// The same folder for what is offered now. What is here and as it was stays,
    /// and what isn't offered any more goes: only what this plan had put there.
    /// `noted` is called before anything new is made. Answers also with the parts
    /// that lie there and may or may not be as they are over there.
    pub fn again(&self, items: Vec<Item>, mark: Mark, noted: impl FnOnce()) -> Result<(Plan, Vec<Part>), Fail> {
        size_of_all(&items)?;
        let paths = places(&items, &self.half)?;
        if leads_away(&self.half, self.paths.iter().zip(&self.items).chain(paths.iter().zip(&items))) {
            return Err(strange());
        }
        // Each with the one of the last time that lies in the same place.
        let was: HashMap<String, usize> = self.files().map(|i| (key(&self.paths[i]), i)).collect();
        let pairs: Vec<Option<usize>> = items.iter().zip(&paths).map(|(item, path)| was.get(&key(path)).copied().filter(|_| !item.is_dir)).collect();
        let mut there = HashMap::new();
        for i in (0..items.len()).filter(|i| pairs[*i].is_some()) {
            match std::fs::symlink_metadata(long(&paths[i])) {
                Ok(m) if m.is_file() => drop(there.insert(i, m.len())),
                Ok(_) => return Err(strange()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(other(e)),
            }
        }
        let needed: u64 = items.iter().enumerate().map(|(i, item)| item.size.saturating_sub(there.get(&i).copied().unwrap_or(0))).sum();
        if archive::free_room(&self.half).is_some_and(|free| needed > free) {
            return Err(Fail::NoRoom);
        }
        let stays: HashSet<usize> = pairs.iter().flatten().copied().collect();
        for o in self.files().filter(|o| !stays.contains(o)) {
            throw_away(&self.paths[o])?;
        }
        // A small one is written at once: one of another size isn't whole.
        for i in (0..items.len()).filter(|i| !is_large(&items[*i]) && there.get(i).is_some_and(|len| *len != items[*i].size)).collect::<Vec<_>>() {
            throw_away(&paths[i])?;
            there.remove(&i);
        }
        self.leave_folders(&items, &paths);
        noted();
        let mut new = Plan::with(items, mark, self.half.clone(), paths);
        new.make(&there)?;
        let mut looks = Vec::new();
        for i in new.files().collect::<Vec<_>>() {
            let old = pairs[i].map(|o| (o, (self.items[o].size, self.items[o].modified) == (new.items[i].size, new.items[i].modified)));
            for (n, p) in new.parts_of(i).enumerate() {
                let Some(((o, is_same), len)) = old.zip(there.get(&i).copied()) else { break };
                if is_same && self.here[self.first[o] + n].load(Ordering::Relaxed) {
                    new.here[new.first[i] + n].store(true, Ordering::Relaxed);
                    new.missing[i].fetch_sub(1, Ordering::Relaxed);
                } else if !(is_same && self.is_sure()) && p.from + u64::from(p.len.min(1)) <= len {
                    looks.push(p);
                }
            }
            if old.is_none_or(|(_, is_same)| !is_same) {
                new.late.insert(i);
            }
        }
        new.sure = looks.is_empty().into();
        Ok((new, looks))
    }

    /// Nobody wants it any more: all that was put there goes, and nothing else. With
    /// a file of the user's own in it the folder stays.
    pub fn give_up(&self) -> Result<(), Fail> {
        if leads_away(&self.half, self.paths.iter().zip(&self.items)) {
            return Err(strange());
        }
        for i in self.files() {
            throw_away(&self.paths[i])?;
        }
        // Also folders that only stand in the names of files.
        let folders: HashSet<&Path> = self.paths.iter().zip(&self.items).flat_map(|(p, i)| p.ancestors().skip(usize::from(!i.is_dir)).take_while(|a| *a != self.half)).collect();
        let mut folders: Vec<&Path> = folders.into_iter().collect();
        folders.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        for d in folders.into_iter().chain([self.half.as_path()]) {
            // Only when it is empty.
            let _ = std::fs::remove_dir(long(d));
        }
        Ok(())
    }

    /// Folders that aren't there any more over there: only empty ones go.
    fn leave_folders(&self, items: &[Item], paths: &[PathBuf]) {
        let stay: HashSet<String> = paths.iter().zip(items).filter(|(_, i)| i.is_dir).map(|(p, _)| key(p)).collect();
        let mut gone: Vec<&PathBuf> = self.paths.iter().zip(&self.items).filter(|(p, i)| i.is_dir && !stay.contains(&key(p))).map(|(p, _)| p).collect();
        // The deepest first.
        gone.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        for d in gone {
            let _ = std::fs::remove_dir(long(d));
        }
    }

    /// Makes the folders, and those files that come in several parts. `there`: how
    /// large those are that lie there already.
    fn make(&self, there: &HashMap<usize, u64>) -> Result<(), Fail> {
        for (i, (item, path)) in self.items.iter().zip(&self.paths).enumerate() {
            let folder = if item.is_dir { Some(path.as_path()) } else { path.parent() };
            if let Some(folder) = folder {
                std::fs::create_dir_all(long(folder)).map_err(other)?;
            }
            if !is_large(item) || there.get(&i) == Some(&item.size) {
                continue;
            }
            let file = if there.contains_key(&i) { OpenOptions::new().write(true).open(long(path)) } else { File::create_new(long(path)) };
            file.and_then(|f| f.set_len(item.size)).map_err(other)?;
        }
        Ok(())
    }

    fn files(&self) -> impl Iterator<Item = usize> {
        (0..self.items.len()).filter(|i| !self.items[*i].is_dir)
    }

    fn parts_of(&self, i: usize) -> impl Iterator<Item = Part> + use<> {
        let (file, size) = (i as u32, self.items[i].size);
        (0..parts_in(size)).map(move |n| {
            let from = n * PIECE as u64;
            Part { file, from, len: (size - from).min(PIECE as u64) as u32 }
        })
    }

    fn number(&self, p: &Part) -> usize {
        self.first[p.file as usize] + (p.from / PIECE as u64) as usize
    }

    pub fn has(&self, p: &Part) -> bool {
        self.here[self.number(p)].load(Ordering::Relaxed)
    }

    /// How much of it is here.
    pub fn have(&self) -> u64 {
        self.files().flat_map(|i| self.parts_of(i)).filter(|p| self.has(p)).map(|p| u64::from(p.len)).sum()
    }

    pub fn size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }

    pub fn count(&self) -> usize {
        self.files().count()
    }

    pub fn is_sure(&self) -> bool {
        self.sure.load(Ordering::Relaxed)
    }

    /// All that lay there was looked at.
    pub fn now_sure(&self) {
        self.sure.store(true, Ordering::Relaxed);
    }

    /// What is asked for, one after the other: small files together.
    pub fn batches(&self) -> VecDeque<Vec<Part>> {
        let (soon, late): (Vec<usize>, Vec<usize>) = self.files().partition(|i| !self.late.contains(i));
        let left = |some: Vec<usize>| some.into_iter().flat_map(|i| self.parts_of(i)).filter(|p| !self.has(p));
        let mut out = VecDeque::new();
        for some in [soon, late] {
            let (large, small) = some.into_iter().partition(|i| is_large(&self.items[*i]));
            out.extend(left(large).map(|p| vec![p]));
            out.extend(together(left(small), PIECE));
        }
        out
    }

    /// What tells these parts from others, as they lie here. None: nothing has
    /// come there.
    pub fn marks(&self, parts: &[Part]) -> Vec<Option<Mark>> {
        let mut room = vec![0; PIECE];
        let mut one = |p: &Part| {
            let some = &mut room[..p.len as usize];
            File::open(long(&self.paths[p.file as usize])).and_then(|f| read_at(&f, some, p.from)).ok()?;
            (some.is_empty() || some.iter().any(|b| *b != 0)).then(|| mark(some))
        };
        parts.iter().map(&mut one).collect()
    }

    /// Says of a part that lay there whether it is as it is over there. If not it
    /// has to come, and a small file has to find its place free. True: one more is
    /// here.
    pub fn looked(&self, p: &Part, is_same: bool) -> Result<bool, Fail> {
        let i = p.file as usize;
        if is_same {
            return self.came(p, true);
        }
        if !is_large(&self.items[i]) && !self.has(p) {
            throw_away(&self.paths[i])?;
        }
        Ok(false)
    }

    /// One more part is here. False: it was already.
    fn came(&self, p: &Part, from_before: bool) -> Result<bool, Fail> {
        let i = p.file as usize;
        if self.here[self.number(p)].swap(true, Ordering::Relaxed) {
            return Ok(false);
        }
        if self.missing[i].fetch_sub(1, Ordering::Relaxed) == 1 {
            let (item, path) = (&self.items[i], &self.paths[i]);
            if !from_before || !is_finished(item, path) {
                finish(item, path).map_err(other)?;
            }
        }
        Ok(true)
    }

    pub fn write(&self, batch: &[Part], data: &[u8]) -> Result<(), Fail> {
        let mut at = 0;
        for p in batch {
            let (i, len) = (p.file as usize, p.len as usize);
            let (item, path) = (&self.items[i], &self.paths[i]);
            let some = &data[at..at + len];
            at += len;
            let written = if is_large(item) {
                OpenOptions::new().write(true).open(long(path)).and_then(|f| write_at(&f, some, p.from))
            } else {
                File::create_new(long(path)).and_then(|mut f| f.write_all(some))
            };
            written.map_err(other)?;
            self.came(p, false)?;
        }
        Ok(())
    }

    /// All of it is there: into the folder itself, under names that are free.
    /// What can't be moved is whole too, and stays where it is.
    pub fn settle(&self, dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stays = false;
        let Ok(tops) = std::fs::read_dir(long(&self.half)) else { return vec![self.half.clone()] };
        let mut tops: Vec<PathBuf> = tops.filter_map(|e| Some(self.half.join(e.ok()?.file_name()))).collect();
        tops.sort();
        for top in tops {
            let name = top.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (stem, end) = if top.is_dir() { (name.as_str(), "") } else { name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i)) };
            let to = archive::unused(dir, stem, end);
            if archive::renamed(&long(&top), &long(&to), archive::PATIENCE) {
                out.push(to);
            } else {
                stays = true;
            }
        }
        if stays {
            out.push(self.half.clone());
        } else {
            // Only when it is empty.
            let _ = std::fs::remove_dir(long(&self.half));
        }
        out
    }
}

/// As many parts as fit into `most` bytes, and never too many, in each.
pub fn together(parts: impl Iterator<Item = Part>, most: usize) -> VecDeque<Vec<Part>> {
    let (mut out, mut now, mut size) = (VecDeque::new(), Vec::new(), 0);
    for p in parts {
        if now.len() == FILES_AT_ONCE || (!now.is_empty() && size + p.len as usize > most) {
            out.push_back(std::mem::take(&mut now));
            size = 0;
        }
        size += p.len as usize;
        now.push(p);
    }
    out.extend((!now.is_empty()).then_some(now));
    out
}

/// Its time as it was there, and the note that it isn't from here: without that
/// Windows wouldn't warn of a program, so it is no small thing.
fn finish(item: &Item, path: &Path) -> io::Result<()> {
    archive::note(&long(path), archive::FROM_ELSEWHERE)?;
    let when = SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(item.modified)).filter(|_| item.modified > 0);
    if let Some(when) = when {
        let _ = OpenOptions::new().write(true).open(long(path)).and_then(|f| f.set_modified(when));
    }
    Ok(())
}

/// The last time it came as far as that.
fn is_finished(item: &Item, path: &Path) -> bool {
    let has_note = File::open(format!("{}:Zone.Identifier", long(path).display())).is_ok();
    has_note && std::fs::metadata(long(path)).and_then(|m| m.modified()).is_ok_and(|t| millis(t) == item.modified)
}

fn write_at(file: &File, mut from: &[u8], mut at: u64) -> io::Result<()> {
    while !from.is_empty() {
        let n = file.seek_write(from, at)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        from = &from[n..];
        at += n as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn item(name: &str, size: u64) -> Item {
        Item { name: name.into(), size, modified: 0, is_dir: false }
    }

    fn folder(name: &str) -> Item {
        Item { is_dir: true, ..item(name, 0) }
    }

    fn begun(items: Vec<Item>, dir: &TestDir) -> Plan {
        let plan = Plan::begin(items, [1; 16], &dir.0).map_err(|e| e.words()).unwrap();
        plan.fill().map_err(|e| e.words()).unwrap();
        plan
    }

    #[test]
    fn a_list_from_somebody_else_never_leads_out_of_the_folder() {
        let dir = TestDir::new("away names");
        let plan = |items: Vec<Item>| Plan::begin(items, Mark::default(), &dir.0);
        for bad in ["../out.txt", "a/../../out.txt", "C:/out.txt", "/out.txt", "", "\\\\pc\\share\\x"] {
            assert!(plan(vec![item("fine.txt", 1), item(bad, 1)]).is_err(), "{bad}");
        }
        assert!(plan(Vec::new()).is_err());
        assert!(matches!(plan(vec![item("a", 1 << 60)]), Err(Fail::NoRoom)));
        assert!(plan(vec![item("a", u64::MAX), item("b", 2)]).is_err());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0, "nothing was made for those");
        // A folder that is called like ours is somebody's: it stays.
        std::fs::create_dir(dir.0.join("CorpaIs.part")).unwrap();
        std::fs::write(dir.0.join("CorpaIs.part/mine.txt"), "mine").unwrap();
        // The same name twice, as nobody honest would send it.
        let plan = plan(vec![item("a.txt", 1), item("A.TXT", 1)]).unwrap();
        assert!(plan.half.ends_with("CorpaIs (2).part") && dir.0.join("CorpaIs.part/mine.txt").exists());
        assert!(plan.write(&plan.batches()[0], b"xy").is_err());
    }

    #[test]
    fn small_files_go_together_and_large_ones_in_pieces() {
        let dir = TestDir::new("half batches");
        let big = PIECE as u64 * 2 + 5;
        let mut items: Vec<Item> = (0..600).map(|i| item(&format!("s/{i}"), 10)).collect();
        items.insert(3, item("big", big));
        items.push(folder("empty"));
        let plan = begun(items, &dir);
        let sizes: Vec<(usize, u64)> = plan.batches().iter().map(|b| (b.len(), b.iter().map(|p| u64::from(p.len)).sum())).collect();
        assert_eq!(sizes, [(1, PIECE as u64), (1, PIECE as u64), (1, 5), (256, 2560), (256, 2560), (88, 880)]);
        assert!(dir.0.join("CorpaIs.part/empty").is_dir());
        assert_eq!((plan.count(), plan.size(), plan.have()), (601, big + 6000, 0));
        // Compared are many at once.
        let all = together(plan.files().flat_map(|i| plan.parts_of(i)), COMPARED_AT_ONCE);
        assert!(all.len() == 3 && all.iter().all(|b| b.len() <= FILES_AT_ONCE));
    }

    #[test]
    fn what_is_as_it_was_stays_and_the_rest_is_looked_at() {
        let dir = TestDir::new("half again");
        let big = 3 * PIECE as u64;
        let old = begun(vec![folder("Game"), folder("Game/old"), item("Game/big", big), item("Game/a", 3), item("Game/b", 3), item("Game/old/gone", 4)], &dir);
        let half = dir.0.join("CorpaIs.part");
        old.write(&[Part { file: 2, from: 0, len: PIECE as u32 }], &vec![7; PIECE]).unwrap();
        old.write(&[Part { file: 3, from: 0, len: 3 }, Part { file: 5, from: 0, len: 4 }], b"aaagone").unwrap();
        assert_eq!(old.have(), PIECE as u64 + 7);
        assert!(!old.write(&[Part { file: 3, from: 0, len: 3 }], b"aaa").is_ok(), "nothing is written over");
        // `a` was changed over there, `gone` isn't there any more, `c` is new, and
        // the numbers of all of them are others.
        let now = vec![folder("Game"), item("Game/c", 2), Item { modified: 9, ..item("Game/a", 3) }, item("Game/b", 3), item("Game/big", big)];
        let mut told = false;
        let (new, looks) = old.again(now, [2; 16], || told = true).map_err(|e| e.words()).unwrap();
        assert!(told && new.mark == [2; 16] && !half.join("Game/old").exists());
        assert_eq!(new.have(), PIECE as u64, "what is known isn't looked at again");
        assert_eq!(looks, [Part { file: 2, from: 0, len: 3 }]);
        assert!(!new.is_sure());
        let asked: Vec<u32> = new.batches().iter().flatten().map(|p| p.file).collect();
        assert_eq!(asked, [4, 4, 3, 1, 2], "what may change again comes last");
        // It is as it was after all, or it isn't.
        assert_eq!(new.marks(&looks), [Some(mark(b"aaa"))]);
        assert!(new.looked(&looks[0], true).unwrap() && !new.looked(&looks[0], true).unwrap());
        new.now_sure();
        assert_eq!((new.have(), new.is_sure(), std::fs::metadata(half.join("Game/a")).unwrap().modified().map(millis).unwrap()), (PIECE as u64 + 3, true, 9));
        // The next time nobody knows anything.
        let last = Plan::of_last_time(new.items.clone(), new.mark, &half).map_err(|e| e.words()).unwrap();
        let (again, looks) = last.again(new.items.clone(), new.mark, || {}).map_err(|e| e.words()).unwrap();
        assert_eq!((again.have(), looks.iter().map(|p| p.file).collect::<Vec<_>>()), (0, vec![2, 4, 4, 4]));
        assert_eq!(again.marks(&looks[1..]), [Some(mark(&vec![7; PIECE])), None, None], "what never came is empty");
        assert!(!again.looked(&looks[0], false).unwrap() && !half.join("Game/a").exists(), "it has to come again");
    }

    #[test]
    fn a_file_may_have_grown_or_become_a_folder() {
        let dir = TestDir::new("half grown");
        let old = begun(vec![item("x", 5), item("y", 2 * PIECE as u64), item("z", 5)], &dir);
        old.write(&[Part { file: 0, from: 0, len: 5 }, Part { file: 2, from: 0, len: 5 }], b"small11111").unwrap();
        let (new, looks) = old.again(vec![folder("z"), item("z/in", 1), item("x", PIECE as u64 + 1), item("y", 7)], [2; 16], || {}).map_err(|e| e.words()).unwrap();
        let half = dir.0.join("CorpaIs.part");
        assert_eq!(std::fs::metadata(half.join("x")).unwrap().len(), PIECE as u64 + 1);
        assert!(!half.join("y").exists() && half.join("z").is_dir());
        assert_eq!(looks, [Part { file: 2, from: 0, len: PIECE as u32 }]);
        assert_eq!(new.batches().iter().flatten().count(), 4);
    }

    #[test]
    fn a_link_in_the_place_of_a_folder_is_never_followed() {
        let dir = TestDir::new("half link");
        let items = vec![folder("Game"), item("Game/a", 1)];
        let old = begun(items.clone(), &dir);
        old.write(&[Part { file: 1, from: 0, len: 1 }], b"a").unwrap();
        let (half, mine) = (dir.0.join("CorpaIs.part"), dir.0.join("mine"));
        std::fs::rename(half.join("Game"), &mine).unwrap();
        crate::kept::link_folder(&half.join("Game"), &mine);
        // It would be deleted there, as it isn't offered any more.
        let why = old.again(vec![folder("Game"), item("Game/b", 1)], [2; 16], || {}).err().unwrap().words();
        assert!(why.contains("тем временем изменили") && mine.join("a").exists() && !mine.join("b").exists(), "{why}");
    }
}
