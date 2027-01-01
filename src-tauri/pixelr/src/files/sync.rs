// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Two folders that are kept the same, both ways. What both had when they were
//! last the same is written down (`Base`); what differs from that on one side is
//! news for the other. `plan` decides, and touches nothing; `carry_out` does it.
//!
//! Nothing is ever lost by it:
//! - what is deleted or written over goes to the Recycle Bin, or where a drive has
//!   none into a folder of its own there (`ASIDE`);
//! - what couldn't be looked at (`Found::closed`) is never taken for gone;
//! - a change beats a deletion, and when both sides have changed both stay;
//! - a file comes under another name first, and gets its own when it is whole.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::c_void;
use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::os::windows::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{FILETIME, HANDLE, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{
    COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, GetLogicalDrives,
    GetVolumeInformationW, GetVolumePathNameW, LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL, PROGRESS_CONTINUE,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::{HSTRING, PCWSTR};

use super::archive::Progress;
use super::bin;
use super::folder::{self, is_mistaken, long};
use super::sizes::is_away;
use super::side_by_side;
use crate::disks::is_quick;
use crate::kept;

/// Where a drive has no Recycle Bin, what is deleted waits in here.
pub const ASIDE: &str = "Удалено CorpaIs";
/// What a file is called until it is whole.
const PART: (&str, &str) = (".corpais-sync-", ".part");
/// Windows makes these by itself, in each folder its own.
const TRIFLES: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];
/// The top of a drive has these.
const LEFT_OUT_AT_TOP: [&str; 3] = [ASIDE, "$recycle.bin", "system volume information"];
/// In hundreds of nanoseconds, as Windows counts.
const SECOND: i64 = 10_000_000;
const DAY: i64 = 24 * 60 * 60 * SECOND;
/// Somebody may still be writing to what is as new as this.
const SETTLES: i64 = 3 * SECOND;
/// Some drives count in steps of two seconds.
const STEP: i64 = 2 * SECOND;
/// Besides its bytes each file costs about as much as so many.
const EACH: u64 = 64 << 10;
/// So many are copied before the ones they replace go aside together.
const TOGETHER: usize = 256;
const THREADS: usize = 8;

/// One of the two folders, and the drive it is on: another one that has its
/// letter today isn't meant.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Side {
    pub path: PathBuf,
    serial: u32,
}

/// Two folders that are kept the same.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pair {
    pub id: String,
    pub sides: [Side; 2],
    #[serde(default)]
    pub paused: bool,
    /// When they were last the same, in seconds since 1970; 0: never yet.
    #[serde(default)]
    pub last: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Pairs {
    all: Vec<Pair>,
}

fn pairs_file() -> PathBuf {
    kept::data_dir().join("folder-pairs.json")
}

fn base_file(id: &str) -> PathBuf {
    kept::data_dir().join("folder-pairs").join(format!("{id}.json"))
}

/// An error: they are there, and can't be read now. Then nothing may be kept in
/// their place.
pub fn pairs() -> std::io::Result<Vec<Pair>> {
    kept::load::<Pairs>(&pairs_file()).map(|p| p.all)
}

pub fn keep_pairs(all: &[Pair]) -> std::io::Result<()> {
    kept::save(&pairs_file(), &Pairs { all: all.to_vec() })
}

/// What both had. Where nothing is remembered all that is anywhere is brought to
/// both, and nothing goes. An error: as with `pairs`.
pub fn base_of(id: &str) -> std::io::Result<Base> {
    kept::load(&base_file(id))
}

pub fn keep_base(id: &str, base: &Base) -> std::io::Result<()> {
    kept::save(&base_file(id), base)
}

pub fn forget_base(id: &str) {
    let _ = std::fs::remove_file(base_file(id));
}

/// The number a drive was given when it was formatted.
fn serial_of(path: &Path) -> Option<u32> {
    let mut root = [0u16; 512];
    let mut serial = 0;
    // SAFETY: plain calls on texts and a number that live until the end.
    unsafe {
        GetVolumePathNameW(&HSTRING::from(path), &mut root).ok()?;
        GetVolumeInformationW(PCWSTR(root.as_ptr()), None, Some(&mut serial), None, None, None).ok()?;
    }
    Some(serial)
}

/// It leads elsewhere.
fn is_link(p: &Path) -> bool {
    // Not every mark leads away: OneDrive has one of its own on its folders.
    std::fs::symlink_metadata(long(p)).is_ok_and(|m| m.file_type().is_symlink())
}

/// As people write it, without what Windows puts before it.
fn plain(p: &Path) -> Option<PathBuf> {
    let text = p.to_str()?;
    Some(match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).into(),
    })
}

impl Side {
    /// The folder itself, also when a link on the way leads to it.
    fn new(path: &Path) -> Option<Side> {
        let real = if path.ancestors().any(is_link) {
            plain(&std::fs::canonicalize(path).ok()?)?
        } else {
            path.to_path_buf()
        };
        Some(Side { serial: serial_of(&real)?, path: real })
    }

    /// Where it is now: its drive may have another letter today. None: its drive
    /// isn't there, or the folder is gone.
    pub fn now(&self) -> Option<PathBuf> {
        // A link in its place leads to something else: that one was never meant.
        let is_it = |p: &Path| p.is_dir() && !p.ancestors().any(is_link) && serial_of(p) == Some(self.serial);
        if is_it(&self.path) {
            return Some(self.path.clone());
        }
        let text = self.path.to_str().filter(|t| t.as_bytes().get(1) == Some(&b':'))?;
        let there = unsafe { GetLogicalDrives() };
        (0..26u8).filter(|i| there >> i & 1 == 1).map(|i| PathBuf::from(format!("{}{}", (b'A' + i) as char, &text[1..]))).find(|p| is_it(p))
    }
}

impl Pair {
    pub fn new(a: &Path, b: &Path) -> Option<Pair> {
        Some(Pair { id: format!("{:016x}", by_chance()), sides: [Side::new(a)?, Side::new(b)?], paused: false, last: 0 })
    }
}

/// Why these two can't be kept the same; None: they can.
pub fn why_not(a: &Path, b: &Path) -> Option<&'static str> {
    let real = |p: &Path| std::fs::canonicalize(p).ok().filter(|r| r.is_dir()).map(|r| key(&r.display().to_string()));
    let (Some(one), Some(other)) = (real(a), real(b)) else { return Some(crate::i18n::tr("Одной из папок нет на месте", "One of the folders is missing")) };
    if one == other {
        return Some(crate::i18n::tr("Это одна и та же папка", "These are the same folder"));
    }
    if one.starts_with(&format!("{other}\\")) || other.starts_with(&format!("{one}\\")) {
        return Some(crate::i18n::tr("Одна папка лежит в другой", "One folder is inside the other"));
    }
    if [a, b].iter().any(|p| p.parent().is_none()) {
        return Some(crate::i18n::tr("Это целый диск, выберите папку на нём", "This is an entire drive; select a folder on it"));
    }
    if ![a, b].iter().all(|p| super::same::may_look(p)) {
        return Some(crate::i18n::tr("Папки Windows и программ не синхронизируются", "Windows and application folders cannot be synchronized"));
    }
    None
}

/// Why these two can't be a pair beside those there are: `others` are the
/// folders of those. One in the other would come into itself, without an end.
pub fn why_not_beside(a: &Path, b: &Path, others: &[[PathBuf; 2]]) -> Option<&'static str> {
    let real = |p: &Path| key(&std::fs::canonicalize(p).unwrap_or_else(|_| long(p)).display().to_string());
    let (a, b) = (real(a), real(b));
    let is_in = |x: &str, y: &str| x.starts_with(&format!("{y}\\"));
    for [c, d] in others.iter().map(|o| o.each_ref().map(|p| real(p))) {
        if [&a, &b].iter().all(|x| **x == c || **x == d) {
            return Some(crate::i18n::tr("Эти папки уже в паре", "These folders are already paired"));
        }
        if [&a, &b].iter().any(|x| [&c, &d].iter().any(|y| is_in(x, y) || is_in(y, x))) {
            return Some(crate::i18n::tr("Одна из папок лежит внутри другой пары или содержит её", "One folder is inside another pair or contains it"));
        }
    }
    None
}

/// By this it is told whether a file has changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Fact {
    size: u64,
    modified: i64,
}

impl Fact {
    /// Alike enough to be the same file without looking into it.
    fn is_like(self, o: Fact) -> bool {
        self.size == o.size && (self.modified - o.modified).abs() <= STEP
    }
}

/// What something was when both sides had it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Known {
    Folder,
    /// As it was on each side: drives round the time in their own way.
    File([Fact; 2]),
}

/// What both sides had when they were last the same, by the path in small letters.
pub type Base = BTreeMap<String, Known>;

#[derive(Clone, PartialEq, Debug)]
struct Here {
    /// The path below the folder, as it is written there.
    name: String,
    /// None: a folder.
    fact: Option<Fact>,
}

/// What lies in one of the folders now.
#[derive(Default, Debug)]
pub struct Found {
    all: BTreeMap<String, Here>,
    /// Nothing is known of these and what is in them: they are left alone.
    closed: BTreeSet<String>,
    /// Something was written a moment ago: it is worth looking again soon.
    is_fresh: bool,
    /// Half files of an earlier time that was cut off.
    parts: Vec<PathBuf>,
}

fn key(name: &str) -> String {
    name.to_lowercase()
}

/// The folders something is in, the nearest first.
fn above(key: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(key.rfind('\\').map(|i| &key[..i]), |k| k.rfind('\\').map(|i| &k[..i]))
}

/// All that is below a folder.
fn below<'a, T>(all: &'a BTreeMap<String, T>, folder: &str) -> impl Iterator<Item = (&'a String, &'a T)> {
    // ']' comes right after '\'.
    all.range(format!("{folder}\\")..format!("{folder}]"))
}

fn is_part(name: &str) -> bool {
    name.starts_with(PART.0) && name.ends_with(PART.1)
}

/// Nobody misses these: they go along with their folder, and don't come.
fn is_trifle(name: &str) -> bool {
    name.starts_with("~$") || TRIFLES.iter().any(|t| t.eq_ignore_ascii_case(name))
}

impl Found {
    fn is_closed(&self, key: &str) -> bool {
        !self.closed.is_empty() && (self.closed.contains(key) || above(key).any(|k| self.closed.contains(k)))
    }

}

/// Looks through one of the folders. `now`: what time it is, as Windows counts.
pub fn scan(root: &Path, now: i64, stop: &AtomicBool) -> Result<Found, String> {
    scan_all(root, now, stop, &LEFT_OUT_AT_TOP)
}

/// The same, without what is called like one of `left_out` in the folder itself.
fn scan_all(root: &Path, now: i64, stop: &AtomicBool, left_out: &[&str]) -> Result<Found, String> {
    let found = Mutex::new(Found::default());
    let failed = Mutex::new(None);
    // What CorpaIs keeps changes all the time, also by this.
    let ours = kept::data_dir();
    folder::walk(root, stop, |dir, room| {
        let within = dir.strip_prefix(root).map(|p| p.display().to_string()).unwrap_or_default();
        let named = |name: &str| if within.is_empty() { name.to_string() } else { format!("{within}\\{name}") };
        let (mut here, mut inside, mut closed, mut parts, mut is_fresh) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), false);
        let read = folder::each(dir, room, |e, wide| {
            let has = |a: u32| e.FileAttributes & a != 0;
            let Ok(name) = String::from_utf16(wide) else {
                closed.push(named(&String::from_utf16_lossy(wide)));
                return;
            };
            if is_part(&name) {
                // One that is young may be another PC's, which is at it now.
                if now.saturating_sub(e.CreationTime) > DAY {
                    parts.push(dir.join(&name));
                }
            } else if is_trifle(&name) || (within.is_empty() && left_out.iter().any(|l| l.eq_ignore_ascii_case(&name))) {
                // Not even spoken of.
            } else if has(FILE_ATTRIBUTE_REPARSE_POINT.0) || is_away(e.FileAttributes) || is_mistaken(Path::new(&name)) || (has(FILE_ATTRIBUTE_DIRECTORY.0) && dir.join(&name).as_os_str().eq_ignore_ascii_case(ours.as_os_str())) {
                closed.push(named(&name));
            } else if has(FILE_ATTRIBUTE_DIRECTORY.0) {
                here.push(Here { name: named(&name), fact: None });
                inside.push(dir.join(&name));
            } else if has(FILE_ATTRIBUTE_HIDDEN.0) && has(FILE_ATTRIBUTE_SYSTEM.0) {
                closed.push(named(&name));
            } else if (0..SETTLES).contains(&(now - e.LastWriteTime)) {
                is_fresh = true;
                closed.push(named(&name));
            } else {
                here.push(Here { name: named(&name), fact: Some(Fact { size: e.EndOfFile as u64, modified: e.LastWriteTime }) });
            }
        });
        let Ok(mut found) = found.lock() else { return Vec::new() };
        if let Err(e) = read {
            // What couldn't be read isn't empty.
            found.closed.insert(key(&within));
            if within.is_empty()
                && let Ok(mut failed) = failed.lock()
            {
                *failed = Some(e.message());
            }
            return Vec::new();
        }
        found.is_fresh |= is_fresh;
        found.parts.extend(parts);
        found.closed.extend(closed.iter().map(|c| key(c)));
        for h in here {
            let k = key(&h.name);
            // Two that differ only in how they are written: one can't tell which is meant.
            if found.all.contains_key(&k) {
                found.closed.insert(k);
            } else {
                found.all.insert(k, h);
            }
        }
        inside
    });
    if stop.load(Ordering::Relaxed) {
        return Err(crate::i18n::tr("Остановлено", "Stopped").into());
    }
    match failed.into_inner() {
        Ok(None) => found.into_inner().map_err(|e| e.to_string()),
        Ok(Some(why)) => Err(why),
        Err(e) => Err(e.to_string()),
    }
}

/// Something to be done with one file.
#[derive(Clone, PartialEq, Debug)]
enum Work {
    /// It goes to the other side. `over`: what is there now, and goes aside.
    Copy { from: usize, name: String, fact: Fact, over: Option<Fact> },
    /// Both have changed: the older one gets another name, and both go to both.
    Both { name: String, facts: [Fact; 2] },
    /// As large as each other, but not of the same time: only when they aren't the
    /// same there is something to do.
    Look { name: String, facts: [Fact; 2], then: Box<Work> },
}

/// Something goes aside, a folder with all that is in it.
#[derive(Clone, PartialEq, Debug)]
struct Remove {
    on: usize,
    name: String,
    /// What it was when that was decided: the files, and None for folders.
    all: Vec<(String, Option<Fact>)>,
}

/// What would make both the same.
#[derive(Default, PartialEq, Debug)]
pub struct Plan {
    /// To be made, on this side.
    folders: Vec<(usize, String)>,
    works: Vec<Work>,
    removes: Vec<Remove>,
    /// Is the same already, and only has to be written down.
    same: Vec<(String, Known)>,
    /// Is gone from both.
    forget: Vec<String>,
    /// A folder here and a file there: nobody can say which is right.
    odd: Vec<String>,
}

/// What a plan comes to, by the side it happens on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sum {
    pub come: [usize; 2],
    pub bytes: [u64; 2],
    pub go: [usize; 2],
    pub both: usize,
}

/// One thing a plan would do, for people to look at.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Row {
    pub name: String,
    /// On which side something happens; for `both` and `odd` it says nothing.
    pub on: usize,
    pub what: &'static str,
    pub size: u64,
}

impl Row {
    /// The two sides the other way round.
    pub fn turn(&mut self) {
        self.on = 1 - self.on;
    }
}

impl Plan {
    pub fn rows(&self) -> Vec<Row> {
        let row = |name: &str, on: usize, what: &'static str, size: u64| Row { name: name.into(), on, what, size };
        let mut all: Vec<Row> = self.folders.iter().map(|(on, name)| row(name, *on, "folder", 0)).collect();
        for w in &self.works {
            all.push(match w {
                Work::Copy { from, name, fact, over } => row(name, 1 - from, if over.is_some() { "newer" } else { "new" }, fact.size),
                Work::Both { name, facts } => row(name, 0, "both", facts[0].size.max(facts[1].size)),
                Work::Look { name, facts, .. } => row(name, 0, "look", facts[0].size),
            });
        }
        for r in &self.removes {
            all.push(row(&r.name, r.on, "gone", r.all.iter().filter_map(|a| a.1).map(|f| f.size).sum()));
        }
        all.extend(self.odd.iter().map(|name| row(name, 0, "odd", 0)));
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    pub fn sum(&self) -> Sum {
        let mut s = Sum::default();
        for w in &self.works {
            // What is only looked at is most often the same.
            match w {
                Work::Copy { from, fact, .. } => {
                    s.come[1 - from] += 1;
                    s.bytes[1 - from] += fact.size;
                }
                Work::Both { .. } => s.both += 1,
                Work::Look { then, .. } if matches!(**then, Work::Both { .. }) => s.both += 1,
                Work::Look { .. } => {}
            }
        }
        for r in &self.removes {
            s.go[r.on] += r.all.iter().filter(|a| a.1.is_some()).count();
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.works.is_empty() && self.removes.is_empty()
    }
}

/// What would go on one side, by the side and its key.
pub type Going = BTreeSet<(usize, String)>;

/// So much is gone from one side that it may be a mistake: what would go on the
/// other one too, and how many files that is. Those in `sure` the user has agreed to. What was only moved to
/// another folder isn't gone.
pub fn is_much(plan: &Plan, base: &Base, sure: &Going) -> Option<(usize, usize, Going)> {
    const FEW: usize = 10;
    let had = base.values().filter(|k| matches!(k, Known::File(_))).count();
    let last = |k: &str| k[k.rfind('\\').map_or(0, |i| i + 1)..].to_string();
    (0..2).find_map(|on| {
        // Each new file explains one that is gone, if it is called the same.
        let mut new: HashMap<(Fact, String), usize> = HashMap::new();
        for w in &plan.works {
            if let Work::Copy { from, fact, over: None, name } = w
                && *from == 1 - on
            {
                *new.entry((*fact, last(&key(name)))).or_default() += 1;
            }
        }
        let mut is_moved = |k: &str| {
            let Some(Known::File(f)) = base.get(k) else { return false };
            new.get_mut(&(f[1 - on], last(k))).filter(|n| **n > 0).map(|n| *n -= 1).is_some()
        };
        let (mut going, mut files) = (Going::new(), 0);
        for r in plan.removes.iter().filter(|r| r.on == on) {
            let these: Vec<&String> = r.all.iter().filter(|(k, f)| f.is_some() && !is_moved(k)).map(|a| &a.0).filter(|k| !sure.contains(&(on, k.to_string()))).collect();
            if these.is_empty() {
                continue;
            }
            files += these.len();
            // The folders they are in go, or come back, with them.
            going.extend(these.into_iter().chain(r.all.iter().filter(|a| a.1.is_none()).map(|a| &a.0)).map(|k| (on, k.clone())));
        }
        (files == had && files > 1 || files > 3 && files * 2 > had || files > FEW && files * 4 >= had).then_some((on, files, going))
    })
}

/// These come back instead of going: nothing is remembered of them.
pub fn bring_back(going: &Going, base: &mut Base) {
    for (_, k) in going {
        base.remove(k);
    }
}

/// Decides what is to be done so that both are the same.
pub fn plan(base: &Base, now: [&Found; 2]) -> Plan {
    let mut plan = Plan::default();
    let mut blocked = BTreeSet::new();
    // Folders in which something stays, so they do too.
    let mut keeps: HashSet<String> = HashSet::new();
    let mut keep = |k: &str| {
        for a in above(k) {
            if !keeps.insert(a.to_string()) {
                break;
            }
        }
    };
    let keys: BTreeSet<&String> = base.keys().chain(now[0].all.keys()).chain(now[1].all.keys()).collect();
    now.iter().flat_map(|f| &f.closed).for_each(|k| keep(k));
    let mut folders = Vec::new();
    let mut gone: Vec<(usize, &String, Fact)> = Vec::new();
    for k in keys {
        if now.iter().any(|f| f.is_closed(k)) || above(k).any(|a| blocked.contains(a)) {
            keep(k);
            continue;
        }
        let here = [now[0].all.get(k), now[1].all.get(k)];
        let is_folder = here.map(|h| h.map(|h| h.fact.is_none()));
        if let [Some(a), Some(b)] = is_folder
            && a != b
        {
            plan.odd.push(here[0].map(|h| h.name.clone()).unwrap_or_default());
            blocked.insert(k.clone());
            keep(k);
            continue;
        }
        let Some(name) = here.iter().flatten().next().map(|h| h.name.clone()) else {
            plan.forget.push(k.clone());
            continue;
        };
        let is_folder = is_folder.contains(&Some(true));
        // A file that has become a folder is something new.
        let known = base.get(k).filter(|b| matches!(b, Known::Folder) == is_folder);
        if is_folder {
            if known.is_none() {
                keep(k);
            }
            folders.push((k, name, here.map(|h| h.is_some()), known.is_some()));
            continue;
        }
        let was = match known {
            Some(Known::File(facts)) => Some(*facts),
            _ => None,
        };
        let copy = |from: usize, fact: Fact, over: Option<Fact>| Work::Copy { from, name: name.clone(), fact, over };
        match (here.map(|h| h.and_then(|h| h.fact)), was) {
            ([Some(a), Some(b)], Some(was)) if [a, b] == was => keep(k),
            ([Some(a), Some(b)], _) if a.is_like(b) => {
                keep(k);
                plan.same.push((k.clone(), Known::File([a, b])));
            }
            ([Some(a), Some(b)], was) => {
                keep(k);
                let then = match was {
                    Some(was) if was[1] == b => copy(0, a, Some(b)),
                    Some(was) if was[0] == a => copy(1, b, Some(a)),
                    _ => Work::Both { name: name.clone(), facts: [a, b] },
                };
                plan.works.push(if a.size == b.size { Work::Look { name, facts: [a, b], then: Box::new(then) } } else { then });
            }
            ([a, b], was) => {
                let (from, fact) = if let Some(a) = a { (0, a) } else if let Some(b) = b { (1, b) } else { continue };
                // Unchanged since both had it: then it was deleted on the other side.
                if was.is_some_and(|w| w[from] == fact) {
                    gone.push((from, k, fact));
                } else {
                    keep(k);
                    plan.works.push(copy(from, fact, None));
                }
            }
        }
    }
    // Which folders go, on which side; then what is in them goes with them.
    let mut going: [BTreeSet<&String>; 2] = Default::default();
    for (k, name, here, is_known) in folders {
        match here {
            [true, true] => {
                if !is_known {
                    plan.same.push((k.clone(), Known::Folder));
                }
            }
            _ => {
                let on = usize::from(here[1]);
                if is_known && !keeps.contains(k) {
                    going[on].insert(k);
                } else {
                    plan.folders.push((1 - on, name))
                }
            }
        }
    }
    for on in 0..2 {
        for k in going[on].iter().filter(|k| !above(k).any(|a| going[on].contains(&a.to_string()))) {
            let all = std::iter::once((k.to_string(), None)).chain(below(&now[on].all, k).map(|(k, h)| (k.clone(), h.fact))).collect();
            plan.removes.push(Remove { on, name: now[on].all[*k].name.clone(), all });
        }
    }
    for (on, k, fact) in gone {
        if !above(k).any(|a| going[on].contains(&a.to_string())) {
            plan.removes.push(Remove { on, name: now[on].all[k].name.clone(), all: vec![(k.clone(), Some(fact))] });
        }
    }
    // A folder before what is in it.
    plan.folders.sort_by_key(|f| f.1.matches('\\').count());
    plan
}

/// What came of it.
#[derive(Default, Debug, PartialEq)]
pub struct Outcome {
    pub came: [usize; 2],
    pub went: [usize; 2],
    pub both: usize,
    /// What wasn't done, and why.
    pub troubles: Vec<(String, String)>,
    /// Something changed meanwhile: it is worth looking again soon.
    pub again: bool,
    pub stopped: bool,
}

/// A file that has come, under another name still.
struct Came {
    name: String,
    from: usize,
    /// What was copied, and what came of it here.
    fact: Fact,
    made: Fact,
    over: Option<Fact>,
    part: PathBuf,
}

/// Why something wasn't done.
enum Not {
    /// It isn't as it was: it is decided again.
    Changed,
    Stopped,
    Failed(String),
}

struct Doing<'a> {
    roots: [&'a Path; 2],
    progress: &'a Progress,
    threads: usize,
    out: Outcome,
}

/// Does what was planned. `base` says at the end what both have, and `save` is
/// called on the way, so that little is asked twice when it is cut off.
pub fn carry_out(roots: [&Path; 2], plan: Plan, found: &[Found; 2], base: &mut Base, progress: &Progress, mut save: impl FnMut(&Base)) -> Outcome {
    let s = plan.sum();
    progress.total.store(s.bytes.iter().sum::<u64>() + EACH * (plan.works.len() + plan.removes.len()) as u64, Ordering::Relaxed);
    let threads = if roots.iter().all(|r| is_quick(r)) { THREADS } else { 1 };
    let mut d = Doing { roots, progress, threads, out: Outcome { again: found.iter().any(|f| f.is_fresh), ..Outcome::default() } };
    // Nobody else writes these, and what they were to be is still on the other side.
    found.iter().flat_map(|f| &f.parts).for_each(|p| drop_part(p));
    base.extend(plan.same);
    plan.forget.iter().for_each(|k| drop(base.remove(k)));
    for (to, name) in &plan.folders {
        let dir = long(&roots[*to].join(name));
        match std::fs::create_dir(&dir) {
            Ok(()) => drop(base.insert(key(name), Known::Folder)),
            Err(_) if dir.is_dir() => drop(base.insert(key(name), Known::Folder)),
            Err(e) => d.fail(name, Not::Failed(e.to_string())),
        }
    }
    let copies = d.look(plan.works, base);
    let copies = d.keep_both(copies, base);
    // The large ones last, so that most are there soon.
    for some in copies.chunks(TOGETHER) {
        d.copy(some, base);
        save(base);
        if d.is_stopped() {
            break;
        }
    }
    // In the end: what was only moved to another folder is there by now.
    if !d.is_stopped() {
        d.remove(&plan.removes, base);
    }
    save(base);
    plan.odd.iter().for_each(|name| d.out.troubles.push((name.clone(), crate::i18n::tr("С одной стороны это папка, с другой — файл", "It is a folder on one side and a file on the other").into())));
    d.out.stopped = d.is_stopped();
    d.out
}

impl Doing<'_> {
    fn is_stopped(&self) -> bool {
        self.progress.stop.load(Ordering::Relaxed)
    }

    fn at(&self, side: usize, name: &str) -> PathBuf {
        self.roots[side].join(name)
    }

    fn is_as(&self, side: usize, name: &str, fact: Option<Fact>) -> bool {
        fact_of(&self.at(side, name)) == fact
    }

    fn fail(&mut self, name: &str, why: Not) {
        match why {
            Not::Changed => self.out.again = true,
            Not::Stopped => {}
            Not::Failed(why) => self.out.troubles.push((name.to_string(), why)),
        }
    }

    /// Looks into those that may be the same. What is left has to be done.
    fn look(&mut self, works: Vec<Work>, base: &mut Base) -> Vec<Work> {
        let same = side_by_side(&works, self.threads, |w| match w {
            Work::Look { name, facts, .. } => Some((0..2).all(|i| self.is_as(i, name, Some(facts[i]))) && are_same(&self.at(0, name), &self.at(1, name), &self.progress.stop)),
            _ => None,
        });
        let mut left = Vec::new();
        for (w, same) in works.into_iter().zip(same) {
            match (w, same) {
                (Work::Look { name, facts, .. }, Some(true)) => {
                    // Written to while it was read? Then it isn't what was compared.
                    if (0..2).all(|i| self.is_as(i, &name, Some(facts[i]))) { drop(base.insert(key(&name), Known::File(facts))) } else { self.out.again = true }
                }
                (Work::Look { then, .. }, _) => left.push(*then),
                (w, _) => left.push(w),
            }
        }
        left
    }

    /// Where both have changed the older one gets a name of its own, on its
    /// side. From then on they are two files, each new to the other side.
    fn keep_both(&mut self, works: Vec<Work>, base: &mut Base) -> Vec<Work> {
        let mut left = Vec::new();
        for w in works {
            let Work::Both { name, facts } = w else {
                left.push(w);
                continue;
            };
            if self.is_stopped() {
                break;
            }
            if !(0..2).all(|i| self.is_as(i, &name, Some(facts[i]))) {
                self.out.again = true;
                continue;
            }
            let newer = usize::from(facts[1].modified > facts[0].modified);
            let older = 1 - newer;
            let named = (0..100).map(|n| named_older(&name, facts[older].modified, n)).find(|n| (0..2).all(|i| std::fs::symlink_metadata(long(&self.at(i, n))).is_err()));
            let moved = named.ok_or_else(|| crate::i18n::tr("Слишком много файлов с таким именем", "Too many files with this name").to_string()).and_then(|n| bin::move_there(&self.at(older, &name), &self.at(older, &n)).map(|()| n).map_err(|e| e.message()));
            match moved {
                Ok(other) => {
                    base.remove(&key(&name));
                    self.out.both += 1;
                    left.push(Work::Copy { from: newer, name, fact: facts[newer], over: None });
                    left.push(Work::Copy { from: older, name: other, fact: facts[older], over: None });
                }
                Err(why) => self.fail(&name, Not::Failed(why)),
            }
        }
        left.sort_by_key(|w| if let Work::Copy { fact, .. } = w { fact.size } else { 0 });
        left
    }

    fn copy(&mut self, some: &[Work], base: &mut Base) {
        let came = side_by_side(some, self.threads, |w| match w {
            Work::Copy { from, name, fact, over } => Some((name.clone(), self.fetch(*from, name, *fact, *over))),
            _ => None,
        });
        let mut whole = Vec::new();
        for (name, came) in came.into_iter().flatten() {
            match came {
                Ok(c) => whole.push(c),
                Err(why) => self.fail(&name, why),
            }
        }
        self.install(whole, base);
    }

    /// Gives those that have come their own names. The first of them may have been
    /// waiting for the last for hours.
    fn install(&mut self, mut whole: Vec<Came>, base: &mut Base) {
        // Whoever has worked on one meanwhile has made a version of their own.
        whole.retain(|c| {
            let as_it_was = self.is_as(1 - c.from, &c.name, c.over);
            if !as_it_was {
                drop_part(&c.part);
                self.out.again = true;
            }
            as_it_was
        });
        // Those they replace go aside together: the bin is only counted once then.
        for to in 0..2 {
            let olds: Vec<String> = whole.iter().filter(|c| 1 - c.from == to && c.over.is_some()).map(|c| c.name.clone()).collect();
            let kept: HashSet<String> = self.aside(to, &olds).into_iter().map(|(name, why)| {
                self.out.troubles.push((name.clone(), why));
                name
            }).collect();
            whole.retain(|c| {
                let stays = 1 - c.from == to && kept.contains(&c.name);
                if stays {
                    drop_part(&c.part);
                }
                !stays
            });
        }
        for c in whole {
            let to = 1 - c.from;
            match bin::move_there(&c.part, &self.at(to, &c.name)) {
                Ok(()) => {
                    self.out.came[to] += 1;
                    // What was copied, not what is there by now: that may be newer.
                    base.insert(key(&c.name), Known::File(if c.from == 0 { [c.fact, c.made] } else { [c.made, c.fact] }));
                }
                Err(e) => {
                    drop_part(&c.part);
                    // Somebody has put something there in this moment.
                    let why = if std::fs::symlink_metadata(long(&self.at(to, &c.name))).is_ok() { Not::Changed } else { Not::Failed(e.message()) };
                    self.fail(&c.name, why);
                }
            }
        }
    }

    /// Brings a file over, under another name. It is still what was planned
    /// before and after that, and so is what it will replace.
    fn fetch(&self, from: usize, name: &str, fact: Fact, over: Option<Fact>) -> Result<Came, Not> {
        let to = 1 - from;
        let as_planned = || self.is_as(from, name, Some(fact)) && self.is_as(to, name, over);
        if self.is_stopped() {
            return Err(Not::Stopped);
        }
        if !as_planned() {
            return Err(Not::Changed);
        }
        let part = self.at(to, name).with_file_name(format!("{}{:016x}{}", PART.0, by_chance(), PART.1));
        let mut told = Told { progress: self.progress, bytes: 0 };
        let done = unsafe { CopyFileExW(&HSTRING::from(long(&self.at(from, name)).as_path()), &HSTRING::from(long(&part).as_path()), Some(on_progress), Some((&raw mut told).cast()), None, COPY_FILE_FAIL_IF_EXISTS) };
        self.progress.done.fetch_add(fact.size.saturating_sub(told.bytes) + EACH, Ordering::Relaxed);
        if let Err(e) = done {
            drop_part(&part);
            return Err(if self.is_stopped() { Not::Stopped } else { Not::Failed(e.message()) });
        }
        // On the drive itself, before it takes anybody's place: after a power cut
        // it would have the right size, and nothing in it.
        if let Err(e) = put_on_drive(&part) {
            drop_part(&part);
            return Err(Not::Failed(e.to_string()));
        }
        let made = fact_of(&part).filter(|p| p.is_like(fact));
        let Some(made) = made.filter(|_| as_planned()) else {
            drop_part(&part);
            return Err(Not::Changed);
        };
        Ok(Came { name: name.to_string(), from, fact, made, over, part })
    }

    fn remove(&mut self, all: &[Remove], base: &mut Base) {
        for on in 0..2 {
            let mut going = Vec::new();
            for r in all.iter().filter(|r| r.on == on) {
                if self.is_as_planned(r) { going.push(r) } else { self.out.again = true }
            }
            let names: Vec<String> = going.iter().map(|r| r.name.clone()).collect();
            let kept = self.aside(on, &names);
            for r in going {
                if kept.iter().any(|k| k.0 == r.name) {
                    continue;
                }
                self.out.went[on] += r.all.iter().filter(|a| a.1.is_some()).count();
                r.all.iter().for_each(|(k, _)| drop(base.remove(k)));
            }
            self.progress.done.fetch_add(EACH * names.len() as u64, Ordering::Relaxed);
            self.out.troubles.extend(kept);
        }
    }

    /// Nothing in it is new or was written to since.
    fn is_as_planned(&self, r: &Remove) -> bool {
        // It has to be gone from the other side still, and that side has to be there.
        let is_gone = std::fs::symlink_metadata(long(&self.at(1 - r.on, &r.name))).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        if !is_gone || !self.roots[1 - r.on].is_dir() {
            return false;
        }
        if let [(_, Some(fact))] = &r.all[..] {
            return self.is_as(r.on, &r.name, Some(*fact));
        }
        let Ok(now) = scan_all(&self.at(r.on, &r.name), 0, &self.progress.stop, &[]) else { return false };
        let top = key(&r.name);
        let planned: BTreeMap<&str, Option<Fact>> = r.all.iter().map(|(k, f)| (k.as_str(), *f)).collect();
        now.closed.is_empty() && now.all.iter().all(|(k, h)| planned.get(format!("{top}\\{k}").as_str()) == Some(&h.fact))
    }

    /// Takes these away on one side, so that they can be had back. Answers with
    /// those that are still there, and why.
    fn aside(&self, side: usize, names: &[String]) -> Vec<(String, String)> {
        if names.is_empty() {
            return Vec::new();
        }
        let files: Vec<PathBuf> = names.iter().map(|n| self.at(side, n)).collect();
        // Its own count of how far it is would be in the way of ours.
        // A test leaves nothing in the bin of whoever runs it.
        let (_, rest) = if cfg!(test) { (Vec::new(), files.clone()) } else { bin::recycle(&files, &Progress::default()) };
        let rest: HashSet<PathBuf> = rest.into_iter().collect();
        let place = self.roots[side].join(ASIDE).join(written(now(), "-", "."));
        let mut kept = Vec::new();
        for (name, file) in names.iter().zip(files).filter(|(_, f)| rest.contains(f)) {
            if let Err(why) = put_aside(&file, &place, name) {
                kept.push((name.clone(), why));
            }
        }
        kept
    }
}

/// Moves something into the folder for what was deleted, on the same drive.
fn put_aside(file: &Path, place: &Path, name: &str) -> Result<(), String> {
    for n in 0..100 {
        let place = if n == 0 { place.to_path_buf() } else { place.with_file_name(format!("{} ({n})", place.file_name().unwrap_or_default().to_string_lossy())) };
        let to = place.join(name);
        std::fs::create_dir_all(long(to.parent().unwrap_or(&place))).map_err(|e| e.to_string())?;
        match bin::move_there(file, &to) {
            Ok(()) => return Ok(()),
            Err(_) if std::fs::symlink_metadata(long(&to)).is_ok() => {}
            Err(e) => return Err(e.message()),
        }
    }
    Err(crate::i18n::tr("Слишком много файлов с таким именем", "Too many files with this name").into())
}

/// A half file of our own.
fn drop_part(part: &Path) {
    let part = long(part);
    let _ = set_readonly(&part, false);
    let _ = std::fs::remove_file(&part);
}

/// Answers with whether it was.
fn set_readonly(file: &Path, on: bool) -> std::io::Result<bool> {
    let mut p = std::fs::symlink_metadata(file)?.permissions();
    let was = p.readonly();
    if was != on {
        p.set_readonly(on);
        std::fs::set_permissions(file, p)?;
    }
    Ok(was)
}

/// Waits until a file is on the drive itself. One that can only be read has to
/// be opened to be written to for that.
fn put_on_drive(file: &Path) -> std::io::Result<()> {
    let file = long(file);
    let was = set_readonly(&file, false)?;
    let done = File::options().write(true).open(&file).and_then(|f| f.sync_all());
    set_readonly(&file, was)?;
    done
}

/// None: it isn't there, or it is no file.
fn fact_of(path: &Path) -> Option<Fact> {
    let m = std::fs::symlink_metadata(long(path)).ok()?;
    (m.file_attributes() & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT).0 == 0).then(|| Fact { size: m.len(), modified: m.last_write_time() as i64 })
}

/// To the last byte.
fn are_same(a: &Path, b: &Path, stop: &AtomicBool) -> bool {
    const PIECE: usize = 1 << 20;
    let (Ok(a), Ok(b)) = (File::open(long(a)), File::open(long(b))) else { return false };
    let mut bufs = [vec![0u8; PIECE], vec![0u8; PIECE]];
    let mut at = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let mut read = [0; 2];
        for (i, file) in [&a, &b].into_iter().enumerate() {
            while read[i] < PIECE {
                match file.seek_read(&mut bufs[i][read[i]..], at + read[i] as u64) {
                    Ok(0) => break,
                    Ok(n) => read[i] += n,
                    Err(_) => return false,
                }
            }
        }
        if read[0] != read[1] || bufs[0][..read[0]] != bufs[1][..read[1]] {
            return false;
        }
        if read[0] == 0 {
            return true;
        }
        at += read[0] as u64;
    }
    false
}

/// `Letter (старый, 2026-12-30 14.59).txt`
fn named_older(name: &str, modified: i64, n: usize) -> String {
    let (dir, file) = name.rfind('\\').map_or(("", name), |i| name.split_at(i + 1));
    let (stem, end) = file.rfind('.').filter(|i| *i > 0).map_or((file, ""), |i| file.split_at(i));
    let more = if n == 0 { String::new() } else { format!(", {}", n + 1) };
    format!("{dir}{stem} (старый, {}{more}){end}", written(modified, "-", "."))
}

/// A day and a time as they can stand in a file's name.
fn written(time: i64, day: &str, hour: &str) -> String {
    let t = FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: plain calls that fill in what is handed to them.
    let _ = unsafe { FileTimeToSystemTime(&t, &mut utc).and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut here)) };
    format!("{:04}{day}{:02}{day}{:02} {:02}{hour}{:02}", here.wYear, here.wMonth, here.wDay, here.wHour, here.wMinute)
}

/// The time now, as Windows counts it for files.
pub fn now() -> i64 {
    const TO_1970: i64 = 11_644_473_600;
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (since.as_secs() as i64 + TO_1970) * SECOND + i64::from(since.subsec_nanos() / 100)
}

fn by_chance() -> u64 {
    RandomState::new().build_hasher().finish()
}

struct Told<'a> {
    progress: &'a Progress,
    bytes: u64,
}

unsafe extern "system" fn on_progress(_: i64, copied: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, data: *const c_void) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: the `Told` in `fetch`, which waits until the copy is done.
    let told = unsafe { &mut *data.cast_mut().cast::<Told>() };
    let copied = copied.max(0) as u64;
    told.progress.done.fetch_add(copied.saturating_sub(told.bytes), Ordering::Relaxed);
    told.bytes = copied.max(told.bytes);
    // Windows takes a half copy away again.
    if told.progress.stop.load(Ordering::Relaxed) { PROGRESS_CANCEL } else { PROGRESS_CONTINUE }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::{Duration, UNIX_EPOCH};

    /// Two folders, and what is remembered of them.
    struct Two {
        _dir: TestDir,
        roots: [PathBuf; 2],
        base: Base,
        /// Each thing that is written is newer than the one before.
        clock: std::cell::Cell<u64>,
    }

    /// Later than anything a test writes: nothing is "a moment ago".
    const LATER: i64 = i64::MAX / 2;

    impl Two {
        fn new(name: &str) -> Two {
            let dir = TestDir::new(name);
            let roots = ["ছবি", "b"].map(|n| dir.0.join(n));
            roots.iter().for_each(|r| std::fs::create_dir_all(r).unwrap());
            Two { _dir: dir, roots, base: Base::new(), clock: std::cell::Cell::new(1_700_000_000) }
        }

        fn write(&self, side: usize, name: &str, text: &str) {
            self.clock.set(self.clock.get() + 100);
            self.write_at(side, name, text, self.clock.get());
        }

        fn write_at(&self, side: usize, name: &str, text: &str, at: u64) {
            let path = self.roots[side].join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
        }

        fn text(&self, side: usize, name: &str) -> Option<String> {
            std::fs::read_to_string(self.roots[side].join(name)).ok()
        }

        fn delete(&self, side: usize, name: &str) {
            let path = self.roots[side].join(name);
            if path.is_dir() { std::fs::remove_dir_all(path).unwrap() } else { std::fs::remove_file(path).unwrap() }
        }

        fn scan(&self) -> [Found; 2] {
            [0, 1].map(|i| scan(&self.roots[i], LATER, &AtomicBool::new(false)).unwrap())
        }

        fn plan(&self) -> Plan {
            let found = self.scan();
            plan(&self.base, [&found[0], &found[1]])
        }

        fn sync(&mut self) -> Outcome {
            let found = self.scan();
            let p = plan(&self.base, [&found[0], &found[1]]);
            let out = carry_out([&self.roots[0], &self.roots[1]], p, &found, &mut self.base, &Progress::default(), |_| ());
            assert!(self.plan() == Plan::default() || !out.troubles.is_empty() || out.again, "once is enough: {:?}", self.plan());
            out
        }

        /// What lies in one of them, without what was put aside.
        fn all(&self, side: usize) -> Vec<String> {
            let mut all: Vec<String> = self.scan()[side].all.values().map(|h| h.name.replace('\\', "/")).collect();
            all.sort();
            all
        }

        /// What was put aside, without the time in its way.
        fn aside(&self, side: usize) -> Vec<String> {
            let place = self.roots[side].join(ASIDE);
            let mut all = Vec::new();
            for time in std::fs::read_dir(place).into_iter().flatten().flatten() {
                all.extend(scan(&time.path(), LATER, &AtomicBool::new(false)).unwrap().all.values().filter(|h| h.fact.is_some()).map(|h| h.name.replace('\\', "/")));
            }
            all.sort();
            all
        }
    }

    #[test]
    fn at_first_everything_comes_to_both() {
        let mut t = Two::new("sync first");
        t.write(0, "a.txt", "a");
        t.write(0, "deep/er/ফাইল.txt", "in a");
        t.write(1, "b.txt", "b");
        std::fs::create_dir(t.roots[1].join("empty")).unwrap();
        // Copied by hand before: the same time, or only the same words.
        t.write_at(0, "copied.txt", "same", 1_600_000_000);
        t.write_at(1, "copied.txt", "same", 1_600_000_001);
        t.write_at(0, "again.txt", "same", 1_600_000_000);
        t.write_at(1, "again.txt", "same", 1_650_000_000);
        assert_eq!(t.plan().sum(), Sum { come: [1, 2], bytes: [1, 5], go: [0, 0], both: 1 });
        let out = t.sync();
        assert_eq!((out.came, out.went, out.both, out.troubles.len()), ([1, 2], [0, 0], 0, 0), "{out:?}");
        assert_eq!(t.all(0), ["a.txt", "again.txt", "b.txt", "copied.txt", "deep", "deep/er", "deep/er/ফাইল.txt", "empty"]);
        assert_eq!(t.all(0), t.all(1));
        assert_eq!((t.text(1, "deep/er/ফাইল.txt").as_deref(), t.text(0, "b.txt").as_deref()), (Some("in a"), Some("b")));
        assert!(t.aside(0).is_empty() && t.aside(1).is_empty(), "nothing had to go");
    }

    #[test]
    fn a_change_goes_over_and_the_old_one_aside() {
        let mut t = Two::new("sync change");
        t.write(0, "in/a.txt", "one");
        t.write(1, "b.txt", "one");
        t.sync();
        t.write(1, "in/a.txt", "two, longer");
        t.write(0, "b.txt", "two");
        assert_eq!(t.sync().came, [1, 1]);
        assert_eq!((t.text(0, "in/a.txt").as_deref(), t.text(1, "b.txt").as_deref()), (Some("two, longer"), Some("two")));
        assert_eq!((t.aside(0), t.aside(1)), (vec!["in/a.txt".to_string()], vec!["b.txt".to_string()]));
        // Only its time is another: nothing has to go anywhere.
        t.write(0, "b.txt", "two");
        assert_eq!((t.sync().came, t.aside(1).len()), ([0, 0], 1));
    }

    #[test]
    fn what_is_deleted_goes_aside_on_the_other_side_and_can_be_had_back() {
        let mut t = Two::new("sync delete");
        for n in ["a.txt", "gone.txt", "old/one.txt", "old/in/two.txt"] {
            t.write(0, n, n);
        }
        t.sync();
        t.delete(0, "gone.txt");
        t.delete(1, "old");
        assert_eq!(t.plan().sum().go, [2, 1]);
        let out = t.sync();
        assert_eq!((out.went, out.came), ([2, 1], [0, 0]), "{out:?}");
        assert_eq!((t.all(0), t.all(1)), (vec!["a.txt".to_string()], vec!["a.txt".to_string()]));
        assert_eq!((t.aside(0), t.aside(1)), (vec!["old/in/two.txt".to_string(), "old/one.txt".into()], vec!["gone.txt".to_string()]));
        // The same name once more in the same minute.
        t.write(0, "gone.txt", "again");
        t.sync();
        t.delete(0, "gone.txt");
        t.sync();
        assert_eq!(t.aside(1), ["gone.txt", "gone.txt"]);
    }

    #[test]
    fn a_change_beats_a_deletion() {
        let mut t = Two::new("sync beats");
        t.write(0, "old/one.txt", "1");
        t.write(0, "old/two.txt", "2");
        t.write(0, "a.txt", "1");
        t.sync();
        t.delete(0, "a.txt");
        t.write(1, "a.txt", "changed");
        t.delete(0, "old");
        t.write(1, "old/new.txt", "new");
        let out = t.sync();
        assert_eq!((out.came, out.went), ([2, 0], [0, 2]), "{out:?}");
        assert_eq!(t.all(0), ["a.txt", "old", "old/new.txt"]);
        assert_eq!((t.all(1), t.text(0, "a.txt").as_deref()), (t.all(0), Some("changed")));
    }

    #[test]
    fn when_both_have_changed_both_stay() {
        let mut t = Two::new("sync both");
        t.write(0, "in/letter.txt", "one");
        t.sync();
        t.write(0, "in/letter.txt", "mine");
        t.write(1, "in/letter.txt", "yours, later");
        // Never seen before, and not the same.
        t.write(1, "name", "b");
        t.write(0, "name", "a, later");
        let out = t.sync();
        assert_eq!((out.both, out.came, out.went), (2, [2, 2], [0, 0]), "{out:?}");
        assert_eq!(t.all(0), t.all(1));
        for side in [0, 1] {
            assert_eq!((t.text(side, "in/letter.txt").as_deref(), t.text(side, "name").as_deref()), (Some("yours, later"), Some("a, later")));
        }
        let older: Vec<String> = t.all(1).into_iter().filter(|n| n.contains("(старый, 2023-")).collect();
        assert!(older.len() == 2 && older[0].starts_with("in/letter (старый, ") && older[0].ends_with(").txt") && older[1].starts_with("name (старый, "), "{older:?}");
        assert_eq!((t.text(1, &older[0]).as_deref(), t.text(0, &older[1]).as_deref()), (Some("mine"), Some("b")));
        assert!(t.aside(0).is_empty() && t.aside(1).is_empty());
    }

    #[test]
    fn what_cant_be_looked_at_is_never_taken_for_gone() {
        let mut t = Two::new("sync closed");
        t.write(0, "a.txt", "a");
        t.write(0, "in/b.txt", "b");
        t.sync();
        let mut found = t.scan();
        // As when a folder can't be read.
        found[0].all.retain(|k, _| !k.starts_with("in\\"));
        found[0].closed.insert("in".into());
        assert_eq!(plan(&t.base, [&found[0], &found[1]]), Plan::default());
        found[0].all.clear();
        found[0].closed.insert("".into());
        found[0].closed.insert("a.txt".into());
        assert!(plan(&t.base, [&found[0], &found[1]]).removes.is_empty());
        // A link in the place of a folder leads elsewhere, and isn't followed.
        t.delete(0, "in");
        t.write(1, "elsewhere.txt", "x");
        kept::link_folder(&t.roots[0].join("in"), &t.roots[1]);
        assert_eq!((t.sync().went, t.text(1, "in/b.txt").as_deref()), ([0, 0], Some("b")));
        std::fs::remove_dir(t.roots[0].join("in")).unwrap();
        // The folder itself isn't there: that is no empty folder.
        assert!(scan(&t.roots[0].join("not there"), LATER, &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn when_much_is_gone_it_is_asked_first() {
        let mut t = Two::new("sync much");
        for i in 0..40 {
            t.write(0, &format!("in/{i}.txt"), "x");
        }
        t.sync();
        for i in 0..9 {
            t.delete(1, &format!("in/{i}.txt"));
        }
        let much = |t: &Two, sure: &Going| is_much(&t.plan(), &t.base, sure).map(|m| (m.0, m.1));
        let mut sure = Going::new();
        assert_eq!(much(&t, &sure), None);
        for i in 9..12 {
            t.delete(1, &format!("in/{i}.txt"));
        }
        assert_eq!(much(&t, &sure), Some((0, 12)));
        // The user agrees to those twelve; then many more go, and on the other side too.
        sure.extend(is_much(&t.plan(), &t.base, &sure).unwrap().2);
        assert_eq!(much(&t, &sure), None);
        for i in 12..25 {
            t.delete(1, &format!("in/{i}.txt"));
        }
        assert_eq!(much(&t, &sure), Some((0, 13)));
        for i in 25..39 {
            t.delete(0, &format!("in/{i}.txt"));
        }
        sure.extend(is_much(&t.plan(), &t.base, &sure).unwrap().2);
        assert_eq!(much(&t, &sure), Some((1, 14)), "each side is asked for by itself");
        // They can come back instead.
        let (.., going) = is_much(&t.plan(), &t.base, &sure).unwrap();
        bring_back(&going, &mut t.base);
        let out = t.sync();
        assert_eq!((out.came, out.went, t.all(1).len()), ([14, 0], [25, 0], 16), "{out:?}");
        // A folder that only got another name isn't gone.
        std::fs::rename(t.roots[0].join("in"), t.roots[0].join("elsewhere")).unwrap();
        assert_eq!(much(&t, &Going::new()), None);
        let out = t.sync();
        assert_eq!((out.came, out.went, t.all(0) == t.all(1)), ([0, 15], [0, 15], true), "{out:?}");
        // One new file explains one that is gone, not all that are like it.
        for i in 0..20 {
            t.write_at(0, &format!("pack/{i}/read me.txt"), "x", 1_600_000_000);
        }
        std::fs::create_dir(t.roots[0].join("pack/empty")).unwrap();
        t.sync();
        t.delete(0, "pack");
        t.write_at(0, "one/read me.txt", "x", 1_600_000_000);
        assert_eq!(much(&t, &Going::new()), Some((1, 19)));
        let (.., going) = is_much(&t.plan(), &t.base, &Going::new()).unwrap();
        bring_back(&going, &mut t.base);
        t.sync();
        assert!(t.roots.iter().all(|r| r.join("pack/empty").is_dir()), "empty folders come back too");
    }

    #[test]
    fn what_is_held_or_new_waits_for_the_next_time() {
        let mut t = Two::new("sync held");
        t.write(0, "a.txt", "one");
        t.write(0, "b.txt", "one");
        t.sync();
        t.write(0, "a.txt", "two");
        t.write(0, "b.txt", "two");
        let held = File::options().read(true).write(true).share_mode(0).open(t.roots[0].join("a.txt")).unwrap();
        let out = t.sync();
        assert!(out.troubles.len() == 1 && out.troubles[0].0 == "a.txt", "{out:?}");
        assert_eq!((t.text(1, "a.txt").as_deref(), t.text(1, "b.txt").as_deref()), (Some("one"), Some("two")));
        drop(held);
        assert_eq!(t.sync().came, [0, 1]);
        // One that can only be read comes over as it is, and goes again.
        t.write(0, "fixed.txt", "one");
        let fixed = [0, 1].map(|i| t.roots[i].join("fixed.txt"));
        set_readonly(&fixed[0], true).unwrap();
        assert_eq!(t.sync().came, [0, 1]);
        assert!(set_readonly(&fixed[1], true).unwrap(), "it was already");
        set_readonly(&fixed[0], false).unwrap();
        t.write(0, "fixed.txt", "two");
        assert_eq!((t.sync().came, t.text(1, "fixed.txt").as_deref(), t.aside(1).last().map(String::as_str)), ([0, 1], Some("two"), Some("fixed.txt")));
        // Written this very moment: somebody may be at it still.
        std::fs::write(t.roots[0].join("new.txt"), "half").unwrap();
        let found = [0, 1].map(|i| scan(&t.roots[i], now(), &AtomicBool::new(false)).unwrap());
        assert!(found[0].is_fresh && plan(&t.base, [&found[0], &found[1]]) == Plan::default());
    }

    #[test]
    fn what_changes_after_it_was_decided_is_decided_again() {
        let mut t = Two::new("sync late");
        for n in ["a.txt", "gone.txt", "old/one.txt", "both.txt"] {
            t.write(0, n, "one");
        }
        t.sync();
        t.write(0, "a.txt", "two");
        t.delete(0, "gone.txt");
        t.delete(0, "old");
        let found = t.scan();
        let p = plan(&t.base, [&found[0], &found[1]]);
        // And now somebody works on the other side.
        t.write(1, "a.txt", "mine!");
        t.write(1, "gone.txt", "mine!");
        t.write(1, "old/new.txt", "mine!");
        let out = carry_out([&t.roots[0], &t.roots[1]], p, &found, &mut t.base, &Progress::default(), |_| ());
        assert!(out.again && out.troubles.is_empty() && out.came == [0, 0] && out.went == [0, 0], "{out:?}");
        for n in ["a.txt", "gone.txt", "old/new.txt"] {
            assert_eq!(t.text(1, n).as_deref(), Some("mine!"), "{n}");
        }
        assert!(t.aside(1).is_empty() && !t.all(1).iter().any(|n| n.contains("corpais-sync")));
        let out = t.sync();
        assert_eq!((out.both, t.text(0, "gone.txt").as_deref(), t.text(0, "old/new.txt").as_deref()), (1, Some("mine!"), Some("mine!")), "{out:?}");
    }

    /// Between a file's copy and its own name hours can pass, when others are large.
    #[test]
    fn what_is_written_while_others_are_copied_is_never_taken_for_the_same() {
        let mut t = Two::new("sync between");
        for n in ["mine.txt", "yours.txt", "calm.txt"] {
            t.write(0, n, "one");
        }
        t.sync();
        for n in ["mine.txt", "yours.txt", "calm.txt"] {
            t.write(0, n, "two");
        }
        let found = t.scan();
        let p = plan(&t.base, [&found[0], &found[1]]);
        let (progress, roots) = (Progress::default(), t.roots.clone());
        let mut d = Doing { roots: [&roots[0], &roots[1]], progress: &progress, threads: 1, out: Outcome::default() };
        let came: Vec<Came> = p.works.iter().map(|w| match w {
            Work::Look { then, .. } => match &**then {
                Work::Copy { from, name, fact, over } => d.fetch(*from, name, *fact, *over).ok().unwrap(),
                w => panic!("{w:?}"),
            },
            Work::Copy { from, name, fact, over } => d.fetch(*from, name, *fact, *over).ok().unwrap(),
            w => panic!("{w:?}"),
        }).collect();
        assert_eq!(came.len(), 3);
        t.write(0, "mine.txt", "three, a moment ago");
        t.write(1, "yours.txt", "my own");
        d.install(came, &mut t.base);
        assert!(d.out.again && d.out.came == [0, 2], "{:?}", d.out);
        assert_eq!((t.text(1, "calm.txt").as_deref(), t.text(1, "yours.txt").as_deref()), (Some("two"), Some("my own")), "that one isn't touched");
        // What was written after the copy still comes over.
        let out = t.sync();
        assert_eq!((t.text(1, "mine.txt").as_deref(), out.both), (Some("three, a moment ago"), 1), "{out:?}");
        assert!((0..2).all(|i| t.text(i, "yours.txt").as_deref() == Some("my own") && t.all(i).iter().any(|n| n.starts_with("yours (старый"))));
        assert!(!t.all(1).iter().any(|n| n.contains(PART.0)));
    }

    #[test]
    fn pairs_dont_lie_in_each_other() {
        let dir = TestDir::new("sync nested");
        let at = |n: &str| dir.0.join(n);
        ["a", "b/sub", "c"].iter().for_each(|n| std::fs::create_dir_all(at(n)).unwrap());
        let there = [[at("a"), at("b")]];
        // A comes into b, and b into a: it would never end.
        assert!(why_not_beside(&at("a"), &at("b/sub"), &there).is_some());
        assert!(why_not_beside(&at("c"), &dir.0, &there).is_some());
        assert_eq!(why_not_beside(&at("B"), &at("a"), &there), Some("Эти папки уже в паре"));
        assert_eq!(why_not_beside(&at("b"), &at("c"), &there), None, "one after the other");
    }

    #[test]
    fn a_link_in_the_folders_place_isnt_the_folder() {
        let dir = TestDir::new("sync link");
        let at = |n: &str| dir.0.join(n);
        ["a", "b", "other"].iter().for_each(|n| std::fs::create_dir(at(n)).unwrap());
        kept::link_folder(&at("way"), &at("a"));
        // Chosen by way of a link the folder itself is meant.
        let pair = Pair::new(&at("way"), &at("b")).unwrap();
        assert!(key(&pair.sides[0].path.display().to_string()) == key(&at("a").display().to_string()), "{:?}", pair.sides[0].path);
        std::fs::remove_dir(at("b")).unwrap();
        kept::link_folder(&at("b"), &at("other"));
        assert_eq!(pair.sides[1].now(), None);
        std::fs::remove_dir(at("b")).unwrap();
        std::fs::remove_dir(at("way")).unwrap();
        let of = |p: &str| plain(Path::new(p)).unwrap();
        assert_eq!((of(r"\\?\UNC\server\share\x"), of(r"\\?\C:\x"), of(r"C:\x")), (PathBuf::from(r"\\server\share\x"), PathBuf::from(r"C:\x"), PathBuf::from(r"C:\x")));
    }

    #[test]
    fn another_pcs_half_files_are_left_alone_for_a_day() {
        let mut t = Two::new("sync halves");
        let half = t.roots[1].join(".corpais-sync-0123456789abcdef.part");
        std::fs::write(&half, "ha").unwrap();
        t.write(0, "a.txt", "a");
        let found = [0, 1].map(|i| scan(&t.roots[i], now(), &AtomicBool::new(false)).unwrap());
        assert!(found[1].parts.is_empty() && !found[1].all.keys().any(|k| k.contains("sync")));
        t.sync();
        assert!(!half.exists(), "much later nobody needs it");
    }

    #[test]
    fn one_that_was_stopped_goes_on_where_it_was() {
        let mut t = Two::new("sync stopped");
        t.write(0, "a.txt", "one");
        t.write(0, "deep/b.txt", "one");
        let found = t.scan();
        let p = plan(&t.base, [&found[0], &found[1]]);
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        let out = carry_out([&t.roots[0], &t.roots[1]], p, &found, &mut t.base, &stopped, |_| ());
        assert!(out.stopped && out.came == [0, 0] && out.troubles.is_empty(), "{out:?}");
        // A half file of a PC that lost its power.
        std::fs::write(t.roots[1].join(".corpais-sync-0123456789abcdef.part"), "ha").unwrap();
        assert_eq!(t.sync().came, [0, 2]);
        assert_eq!(std::fs::read_dir(&t.roots[1]).unwrap().count(), 2, "it is gone");
        // Nothing is remembered: then nothing goes, and all is found to be the same.
        t.base.clear();
        t.delete(0, "a.txt");
        let out = t.sync();
        assert_eq!((out.came, out.went, t.base.len()), ([1, 0], [0, 0], 3));
    }

    #[test]
    fn a_folder_here_and_a_file_there_is_told_and_left() {
        let mut t = Two::new("sync odd");
        t.write(0, "thing/in.txt", "x");
        t.write(1, "thing", "a file");
        t.write(0, "a.txt", "a");
        let out = t.sync();
        assert_eq!((out.came, out.troubles.len(), out.troubles[0].0.as_str()), ([0, 1], 1, "thing"));
        assert_eq!((t.text(0, "thing/in.txt").as_deref(), t.text(1, "thing").as_deref()), (Some("x"), Some("a file")));
        // A file that was replaced by a folder of its name on one side.
        t.delete(1, "thing");
        t.write(0, "was", "file");
        t.sync();
        t.delete(0, "was");
        t.write(0, "was/now.txt", "in");
        let out = t.sync();
        assert!(out.troubles.len() == 1 && t.text(1, "was").as_deref() == Some("file"), "{out:?}");
    }

    #[test]
    fn what_windows_makes_by_itself_goes_along_and_doesnt_come() {
        let mut t = Two::new("sync trifles");
        t.write(0, "in/a.txt", "a");
        t.write(0, "in/Thumbs.db", "small pictures");
        t.write(0, "~$letter.docx", "somebody has it open");
        t.sync();
        assert_eq!(t.all(1), ["in", "in/a.txt"]);
        t.write(1, "in/desktop.ini", "x");
        t.delete(0, "in");
        assert_eq!((t.sync().went, t.all(1).len(), t.roots[1].join("in").exists()), ([0, 1], 0, false));
    }

    #[test]
    fn many_files_come_over_whole_and_side_by_side() {
        let mut t = Two::new("sync many");
        for i in 0..600 {
            t.write(i % 2, &format!("{}/{i}.txt", i % 7), &"x".repeat(i));
        }
        let mut saved = 0;
        let found = t.scan();
        let p = plan(&t.base, [&found[0], &found[1]]);
        let progress = Progress::default();
        let out = carry_out([&t.roots[0], &t.roots[1]], p, &found, &mut t.base, &progress, |_| saved += 1);
        assert_eq!((out.came, saved, progress.part()), ([300, 300], 4, 1.0), "{out:?}");
        assert!(t.plan() == Plan::default() && t.all(0) == t.all(1) && (0..600).all(|i| t.text(0, &format!("{}/{i}.txt", i % 7)).unwrap().len() == i));
    }

    #[test]
    fn only_folders_that_can_be_kept_the_same_are_taken() {
        // Not in AppData, as the temporary folder is: that one is left alone.
        let dir = TestDir(Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("target").join("sync may"));
        let at = |n: &str| dir.0.join(n);
        ["a", "a/in", "ab"].iter().for_each(|n| std::fs::create_dir_all(at(n)).unwrap());
        assert_eq!(why_not(&at("a"), &at("ab")), None);
        assert_eq!(why_not(&at("a"), &at("A")), Some("Это одна и та же папка"));
        assert!([why_not(&at("a"), &at("a/in")), why_not(&at("a/in"), &at("a")), why_not(&at("a"), &at("none"))].iter().all(Option::is_some));
        assert!(why_not(&at("a"), Path::new(r"C:\Windows\System32")).is_some() && why_not(Path::new(r"C:\"), &at("a")).is_some());
        // Another way to the same folder.
        kept::link_folder(&at("link"), &at("a"));
        assert_eq!(why_not(&at("a"), &at("link")), Some("Это одна и та же папка"));
        std::fs::remove_dir(at("link")).unwrap();
        let pair = Pair::new(&at("a"), &at("ab")).unwrap();
        assert_eq!(pair.sides[0].now(), Some(at("a")));
        // Its drive has another letter today; or another drive has its letter.
        let moved = Side { path: format!("{}{}", "Q", &at("a").display().to_string()[1..]).into(), ..pair.sides[0].clone() };
        assert_eq!(moved.now(), Some(at("a")));
        assert_eq!(Side { serial: pair.sides[0].serial ^ 1, ..pair.sides[0].clone() }.now(), None);
        std::fs::remove_dir(at("ab")).unwrap();
        assert_eq!(pair.sides[1].now(), None);
    }
}
