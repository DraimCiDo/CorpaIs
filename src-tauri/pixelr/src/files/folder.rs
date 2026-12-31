// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Reads a folder. Names lie one after the other in one text instead of a
//! small one each, so a folder of 100,000 files opens in an instant.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Condvar, Mutex};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileIdBothDirectoryInfo, GetFileInformationByHandleEx, OPEN_EXISTING,
};
use windows::core::{HSTRING, Result};

use super::kinds::Genre;
use super::order::{natural, sort_large};

/// One file or folder in a listing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    name: (u32, u32),
    folded: (u32, u32),
    pub size: u64,
    /// In 100 ns since 1601.
    pub modified: i64,
    /// When it came into being on this drive: a download, however old it is.
    created: i64,
    /// What the drive itself calls it; 0 where that isn't known.
    pub id: u64,
    /// Its size is known. A folder's is only when it was asked for.
    pub measured: bool,
    attributes: u32,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }

    /// When it came or was changed last.
    pub fn recent(&self) -> i64 {
        self.modified.max(self.created)
    }

    pub fn attributes(&self) -> u32 {
        self.attributes
    }

    pub fn created(&self) -> i64 {
        self.created
    }

    /// It leads somewhere else.
    pub fn is_link(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }

    /// Windows keeps it out of sight.
    pub fn is_hidden(&self) -> bool {
        self.attributes & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum By {
    #[default]
    Name,
    Modified,
    /// What came or was changed last, files and folders alike.
    Recent,
    /// As they were put in: what fits a search best comes first.
    Best,
    Kind,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Sort {
    pub by: By,
    pub down: bool,
}

/// What is in a folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    names: String,
    /// The same in small letters, for sorting and searching.
    folded: String,
    pub entries: Vec<Entry>,
    /// The folders' own sizes are in it too, as far as they are known: then
    /// folders and files are put in order together.
    pub sized: bool,
    /// What the shell calls each entry, in a place that is on no drive.
    pub far: Vec<String>,
    /// `far` holds the whole paths instead: these lie in many folders.
    pub whole: bool,
    /// Headings that belong to it: before which entry, and the words.
    pub heads: Vec<(u32, String)>,
    /// For a map: the place of the folder each entry is in; none for the first.
    pub above: Vec<u32>,
    /// And what kind each is: of a folder, what most of that is which isn't in
    /// the list itself.
    pub kinds: Vec<Genre>,
    /// It was stopped before everything was looked at.
    pub part: bool,
    /// It is how all was the last time, not how it is now.
    pub before: bool,
}

impl Listing {
    pub fn name(&self, e: &Entry) -> &str {
        &self.names[e.name.0 as usize..e.name.1 as usize]
    }

    /// What tells the entry with this number from the others: its name, or
    /// where two can have the same, what the shell calls it.
    pub fn key(&self, i: usize) -> Option<&str> {
        self.far.get(i).map(String::as_str).or_else(|| self.entries.get(i).map(|e| self.name(e)))
    }

    fn folded(&self, e: &Entry) -> &str {
        &self.folded[e.folded.0 as usize..e.folded.1 as usize]
    }

    pub fn push(&mut self, name: &str, size: u64, modified: i64, attributes: u32) {
        let (from, folded) = (self.names.len() as u32, self.folded.len() as u32);
        self.names.push_str(name);
        if name.is_ascii() {
            self.folded.extend(name.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            self.folded.extend(name.chars().flat_map(char::to_lowercase));
        }
        self.entries.push(Entry { name: (from, self.names.len() as u32), folded: (folded, self.folded.len() as u32), size, modified, created: modified, id: 0, measured: attributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0, attributes });
    }

    /// An empty one for files from many folders; `sized`: folders have their
    /// sizes too.
    pub fn scattered(sized: bool) -> Listing {
        Listing { whole: true, sized, ..Listing::default() }
    }

    pub fn only_a_part(self, part: bool) -> Listing {
        Listing { part, ..self }
    }

    /// One that lies in a folder of its own.
    pub fn push_whole(&mut self, path: &Path, size: u64, modified: i64, created: i64, attributes: u32) {
        let name = path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy());
        self.push(&name, size, modified, attributes);
        self.came(created, 0);
        self.far.push(path.display().to_string());
        self.whole = true;
    }

    /// The same entry as in another list of that kind.
    pub fn push_like(&mut self, other: &Listing, i: usize) {
        let (e, path) = (other.entries[i], Path::new(&other.far[i]));
        self.push_whole(path, e.size, e.modified, e.created, e.attributes);
    }

    /// How large the folders are, of those `size_of` knows.
    pub fn set_sizes(&mut self, size_of: impl Fn(&str) -> Option<u64>) {
        for i in 0..self.entries.len() {
            let e = self.entries[i];
            if e.is_dir() && let Some(size) = size_of(self.name(&e)) {
                (self.entries[i].size, self.entries[i].measured) = (size, true);
            }
        }
        self.sized = true;
    }

    /// When the last one that was added came, and its number.
    pub fn came(&mut self, created: i64, id: u64) {
        if let Some(e) = self.entries.last_mut() {
            (e.created, e.id) = (created, id);
        }
    }

    /// The places of the entries to show, in order: folders first, then by
    /// the column; only those with all `words` in their name, and that `also`
    /// takes: it is told the name in small letters.
    pub fn shown(&self, sort: Sort, words: &[String], hidden: bool, also: impl Fn(usize, &Entry, &str) -> bool) -> Vec<u32> {
        let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
        let finders: Vec<memchr::memmem::Finder> = words.iter().map(|w| memchr::memmem::Finder::new(w.as_bytes())).collect();
        let fits = |e: &Entry| (hidden || !e.is_hidden()) && finders.iter().all(|f| f.find(self.folded(e).as_bytes()).is_some());
        let mut all: Vec<u32> = (0..self.entries.len()).filter(|i| fits(&self.entries[*i]) && also(*i, &self.entries[*i], self.folded(&self.entries[*i]))).map(|i| i as u32).collect();
        if sort.by == By::Best {
            return all;
        }
        let names = |a: &Entry, b: &Entry| natural(self.folded(a).as_bytes(), self.folded(b).as_bytes());
        sort_large(&mut all, |a, b| {
            let (a, b) = (&self.entries[*a as usize], &self.entries[*b as usize]);
            let by = match sort.by {
                By::Name => names(a, b),
                By::Modified => a.modified.cmp(&b.modified),
                By::Recent => a.recent().cmp(&b.recent()),
                By::Best => Ordering::Equal,
                // A folder itself has none.
                By::Size if a.is_dir() && b.is_dir() && !self.sized => Ordering::Equal,
                By::Size => a.size.cmp(&b.size),
                By::Kind => ending(self.folded(a)).cmp(ending(self.folded(b))),
            };
            let folders = if sort.by == By::Recent || (sort.by == By::Size && self.sized) { Ordering::Equal } else { b.is_dir().cmp(&a.is_dir()) };
            folders.then(if sort.down { by.reverse() } else { by }).then_with(|| names(a, b))
        });
        all
    }
}

/// The ending of a name without its dot: "jpg".
pub fn ending(name: &str) -> &str {
    name.rfind('.').filter(|i| *i > 0).map_or("", |i| &name[i + 1..])
}

/// The path in the form that may be longer than 260 letters. Windows takes it
/// letter by letter then, so its strokes have to lean the right way.
pub fn long(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().replace('/', r"\");
    match text.strip_prefix(r"\\") {
        _ if text.starts_with(r"\\?\") => text.into(),
        Some(server) => format!(r"\\?\UNC\{server}").into(),
        None => format!(r"\\?\{text}").into(),
    }
}

/// Whether most of Windows takes this path for another one: it leaves out dots
/// and spaces at the end of a name, so `a.` becomes its neighbour `a`.
pub fn is_mistaken(path: &Path) -> bool {
    path.components().any(|c| matches!(c, std::path::Component::Normal(n) if n.to_string_lossy().ends_with(['.', ' '])))
}

/// Closed when dropped.
struct Dir(HANDLE);

impl Drop for Dir {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Room for what Windows tells about a folder at a time. Large, so there are
/// few calls; u64 keeps the entries where they belong.
pub fn room() -> Vec<u64> {
    vec![0; 64 * 1024]
}

/// Reads all of a folder.
pub fn read(path: &Path) -> Result<Listing> {
    read_with(path, &mut room())
}

/// The same with room that is used again: for one folder after the other.
pub fn read_with(path: &Path, buf: &mut [u64]) -> Result<Listing> {
    let mut list = Listing::default();
    let mut name = String::new();
    each(path, buf, |e, wide| {
        name.clear();
        name.extend(char::decode_utf16(wide.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
        list.push(&name, e.EndOfFile as u64, e.LastWriteTime, e.FileAttributes);
        list.came(e.CreationTime, e.FileId as u64);
    })?;
    Ok(list)
}

/// Goes through `root` and what is below it, many folders side by side. `look`
/// is given each folder and room to read it with, and answers with the folders
/// in it that are to be looked into as well.
pub fn walk(root: &Path, stop: &AtomicBool, look: impl Fn(&Path, &mut [u64]) -> Vec<PathBuf> + Sync) {
    const THREADS: usize = 12;
    // The folders that wait, and how many threads may still find more.
    let todo = Mutex::new((vec![root.to_path_buf()], 0usize));
    let more = Condvar::new();
    let work = || {
        // Most folders are small.
        let mut room = vec![0u64; 8 * 1024];
        loop {
            let dir = {
                let Ok(mut t) = todo.lock() else { return };
                loop {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) || (t.1 == 0 && t.0.is_empty()) {
                        more.notify_all();
                        return;
                    }
                    if let Some(next) = t.0.pop() {
                        t.1 += 1;
                        break next;
                    }
                    let Ok(woken) = more.wait(t) else { return };
                    t = woken;
                }
            };
            let inside = look(&dir, &mut room);
            let Ok(mut t) = todo.lock() else { return };
            t.1 -= 1;
            if !inside.is_empty() || t.1 == 0 {
                more.notify_all();
            }
            t.0.extend(inside);
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(THREADS);
    std::thread::scope(|s| (0..threads).for_each(|_| drop(s.spawn(work))));
}

/// Hands over all that is in a folder, one after the other, as Windows tells it.
pub fn each(path: &Path, buf: &mut [u64], mut take: impl FnMut(&FILE_ID_BOTH_DIR_INFO, &[u16])) -> Result<()> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let dir = Dir(unsafe { CreateFileW(&HSTRING::from(long(path).as_path()), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None)? });
    loop {
        let bytes = (buf.len() * 8) as u32;
        if let Err(e) = unsafe { GetFileInformationByHandleEx(dir.0, FileIdBothDirectoryInfo, buf.as_mut_ptr().cast(), bytes) } {
            return if e.code() == ERROR_NO_MORE_FILES.to_hresult() { Ok(()) } else { Err(e) };
        }
        let mut at = 0usize;
        loop {
            // SAFETY: Windows filled `buf` with entries, each telling how far the next one is.
            let e = unsafe { &*buf.as_ptr().cast::<u8>().add(at).cast::<FILE_ID_BOTH_DIR_INFO>() };
            let wide = unsafe { std::slice::from_raw_parts((&raw const e.FileName).cast::<u16>(), e.FileNameLength as usize / 2) };
            if !matches!(wide, [0x2E] | [0x2E, 0x2E]) {
                take(e, wide);
            }
            if e.NextEntryOffset == 0 {
                break;
            }
            at += e.NextEntryOffset as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY.0;

    fn words(typed: &str) -> Vec<String> {
        typed.split_whitespace().map(str::to_string).collect()
    }

    fn some() -> Listing {
        let mut l = Listing::default();
        l.push("photo10.JPG", 300, 5, 0);
        l.push("Photo9.jpg", 200, 9, 0);
        l.push("notes.txt", 100, 7, 0);
        l.push("Work", 0, 1, DIR);
        l.push("archive", 0, 8, DIR);
        l.push("desktop.ini", 1, 1, FILE_ATTRIBUTE_HIDDEN.0);
        l.push("Über.txt", 50, 2, 0);
        l
    }

    fn names(l: &Listing, by: By, down: bool, typed: &str) -> Vec<String> {
        l.shown(Sort { by, down }, &words(typed), false, |_, _, _| true).iter().map(|i| l.name(&l.entries[*i as usize]).to_string()).collect()
    }

    #[test]
    fn folders_come_first_whatever_the_order() {
        let l = some();
        assert_eq!(names(&l, By::Name, false, ""), ["archive", "Work", "notes.txt", "Photo9.jpg", "photo10.JPG", "Über.txt"]);
        assert_eq!(names(&l, By::Name, true, ""), ["Work", "archive", "Über.txt", "photo10.JPG", "Photo9.jpg", "notes.txt"]);
        assert_eq!(names(&l, By::Size, true, "")[2..4], ["photo10.JPG", "Photo9.jpg"]);
        assert_eq!(names(&l, By::Modified, true, ""), ["archive", "Work", "Photo9.jpg", "notes.txt", "photo10.JPG", "Über.txt"]);
        assert_eq!(names(&l, By::Kind, false, "")[2..], ["Photo9.jpg", "photo10.JPG", "notes.txt", "Über.txt"], "by ending, then by name");
    }

    #[test]
    fn what_came_last_is_first_whether_file_or_folder() {
        let mut l = Listing::default();
        l.push("old folder", 0, 10, DIR);
        l.push("paper.pdf", 9, 50, 0);
        l.push("new folder", 0, 70, DIR);
        // Made long ago, and downloaded just now.
        l.push("song.mp3", 9, 5, 0);
        l.came(90, 0);
        assert_eq!(names(&l, By::Recent, true, ""), ["song.mp3", "new folder", "paper.pdf", "old folder"]);
        assert_eq!(names(&l, By::Recent, false, "")[0], "old folder");
        assert_eq!((l.entries[3].recent(), l.entries[3].modified, l.entries[0].recent()), (90, 5, 10));
    }

    #[test]
    fn typing_finds_names_without_regard_to_capitals() {
        let l = some();
        assert_eq!(names(&l, By::Name, false, "PHOTO"), ["Photo9.jpg", "photo10.JPG"]);
        assert_eq!(names(&l, By::Name, false, "über"), ["Über.txt"]);
        assert_eq!(names(&l, By::Name, false, "o t"), ["notes.txt", "Photo9.jpg", "photo10.JPG"], "every word, anywhere");
        assert!(names(&l, By::Name, false, "zzz").is_empty());
    }

    #[test]
    fn hidden_files_show_only_when_wanted() {
        let l = some();
        assert_eq!((l.shown(Sort::default(), &words(""), false, |_, _, _| true).len(), l.shown(Sort::default(), &words(""), true, |_, _, _| true).len()), (6, 7));
    }

    #[test]
    fn an_ending_is_what_follows_the_last_dot() {
        assert_eq!((ending("a.tar.gz"), ending("README"), ending(".gitignore"), ending("x.")), ("gz", "", "", ""));
    }

    #[test]
    fn a_real_folder_is_read_whole() {
        let dir = TestDir::new("folder");
        std::fs::create_dir(dir.0.join("sub")).unwrap();
        for i in 0..5000 {
            std::fs::write(dir.0.join(format!("চিঠি {i}.txt")), "abc").unwrap();
        }
        let l = read(&dir.0).unwrap();
        assert_eq!(l.entries.len(), 5001);
        let shown = l.shown(Sort::default(), &words(""), false, |_, _, _| true);
        let first: Vec<&str> = shown.iter().take(3).map(|i| l.name(&l.entries[*i as usize])).collect();
        assert_eq!(first, ["sub", "চিঠি 0.txt", "চিঠি 1.txt"]);
        let file = &l.entries[shown[1] as usize];
        assert!(file.size == 3 && !file.is_dir() && file.modified > 0);
        assert!(read(&dir.0.join("not there")).is_err());
    }

    /// The target: a folder of 100,000 files in a tenth of a second. It is made
    /// once and kept in .tmp:
    /// cargo test --release live_large_folder -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_large_folder() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join("100k");
        if !dir.exists() {
            std::fs::create_dir_all(&dir).unwrap();
            std::thread::scope(|s| {
                for t in 0..10 {
                    let dir = &dir;
                    s.spawn(move || (0..10_000).for_each(|i| drop(std::fs::File::create(dir.join(format!("IMG_2026 ({}) copy.jpg", t * 10_000 + i))).unwrap())));
                }
            });
        }
        for _ in 0..4 {
            let t = std::time::Instant::now();
            let l = read(&dir).unwrap();
            let read = t.elapsed();
            let n = l.shown(Sort::default(), &words(""), false, |_, _, _| true).len();
            let sorted = t.elapsed();
            let found = l.shown(Sort::default(), &words("99"), false, |_, _, _| true).len();
            let mut calls = 0;
            let raw = std::time::Instant::now();
            {
                let d = Dir(unsafe { CreateFileW(&HSTRING::from(dir.as_path()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }.unwrap());
                let mut buf = vec![0u64; 64 * 1024];
                while unsafe { GetFileInformationByHandleEx(d.0, FileIdBothDirectoryInfo, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32) }.is_ok() {
                    calls += 1;
                }
            }
            println!("Windows alone: {:.1} ms in {calls} calls", ms(raw.elapsed()));
            println!("{n} files: read {:.1} ms, sorted {:.1} ms, together {:.1} ms; search found {found} in {:.1} ms", ms(read), ms(sorted - read), ms(sorted), ms(t.elapsed() - sorted));
        }
        fn ms(d: std::time::Duration) -> f64 {
            d.as_secs_f64() * 1000.0
        }
    }
}
