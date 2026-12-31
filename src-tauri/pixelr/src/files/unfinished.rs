// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What is on its way to or from somebody far away, written down: when the PC
//! crashes, or CorpaIs ends in the middle of it, it goes on the next time with the
//! same code. Kept in `data/unfinished.json`, with the code so that only this
//! user can read it; beside it the list of what comes. Gone again as soon as
//! everything has arrived, or when nobody wants it any more.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

use super::archive::Progress;
use super::away::Code;
use super::half::Plan;
use super::journal::id_of;
use crate::kept;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Tells it from the others, and is never given twice.
    pub id: u64,
    /// It goes to somebody; else it comes from there.
    pub sends: bool,
    /// The code, sealed.
    code: String,
    /// What was chosen to be sent.
    pub files: Vec<PathBuf>,
    /// The folder it goes into, and the one it lies in until it is whole.
    pub into: PathBuf,
    pub half: PathBuf,
    /// The drive's number for that one: another folder of its name isn't meant.
    number: u64,
    /// What it is: the first of it, and how many more there are.
    pub name: String,
    pub more: usize,
    /// So much of it has arrived.
    pub done: u64,
    pub size: u64,
}

fn new_id() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

pub fn percent(done: u64, size: u64) -> u64 {
    if size == 0 { 0 } else { (u128::from(done) * 100 / u128::from(size)).min(100) as u64 }
}

impl Note {
    /// None: Windows can't seal the code, so it isn't written down at all.
    pub fn to_send(code: &Code, files: &[PathBuf]) -> Option<Note> {
        let name = files.first()?;
        // A whole drive has no name but its letter.
        let name = name.file_name().map_or_else(|| name.display().to_string(), |n| n.to_string_lossy().into_owned());
        Some(Note { id: new_id(), sends: true, code: kept::sealed(&code.text())?, files: files.to_vec(), name, more: files.len() - 1, ..Note::default() })
    }

    /// `tops`: the names of what comes, as they lie beside each other.
    pub fn to_get(code: &Code, into: &Path, half: &Path, tops: &[String], size: u64) -> Option<Note> {
        Some(Note {
            id: new_id(),
            code: kept::sealed(&code.text())?,
            into: into.to_path_buf(),
            half: half.to_path_buf(),
            number: id_of(half)?,
            name: tops.first()?.clone(),
            more: tops.len() - 1,
            size,
            ..Note::default()
        })
    }

    /// None: it isn't this user's.
    pub fn code(&self) -> Option<Code> {
        kept::unsealed(&self.code).as_deref().and_then(Code::read)
    }

    /// What has come so far still lies where it was put.
    pub fn is_here(&self) -> bool {
        !self.half.as_os_str().is_empty() && id_of(&self.half) == Some(self.number)
    }

    /// Nothing is left of it that could go on; not when its drive is only away.
    fn is_lost(&self) -> bool {
        !self.sends && !self.is_here() && self.into.is_dir()
    }

    pub fn percent(&self) -> u64 {
        percent(self.done, self.size)
    }

    #[cfg(test)]
    pub fn made_up(sends: bool, name: &str, more: usize, percent: u64) -> Note {
        Note { id: 7 + u64::from(sends) + 10 * more as u64, sends, name: name.into(), more, done: percent, size: 100, ..Note::default() }
    }
}

/// The one that is meant when the same files are sent once more after it was cut off:
/// so they get the code they had.
pub fn sent_before<'a>(all: &'a [Note], files: &[PathBuf]) -> Option<&'a Note> {
    all.iter().find(|n| n.sends && n.files == files)
}

/// The same for a code that is typed once more, for the same folder.
pub fn begun_before<'a>(all: &'a [Note], code: &Code, into: &Path) -> Option<&'a Note> {
    all.iter().find(|n| !n.sends && n.into == into && n.code().as_ref() == Some(code))
}

/// Where the notes are kept.
#[derive(Clone, Debug)]
pub struct Book(PathBuf);

/// One after the other: each reads all of them, changes one and writes.
static TURN: Mutex<()> = Mutex::new(());

impl Book {
    pub fn own() -> Book {
        Book(kept::data_dir())
    }

    #[cfg(test)]
    pub fn at(dir: &Path) -> Book {
        Book(dir.to_path_buf())
    }

    fn file(&self) -> PathBuf {
        self.0.join("unfinished.json")
    }

    fn list_file(&self, id: u64) -> PathBuf {
        self.0.join(format!("unfinished-{id}.list"))
    }

    /// By this whoever sends knows this PC again. It is made once, and stays here.
    pub fn secret(&self) -> [u8; 32] {
        let file = self.0.join("unfinished.key");
        let hex = |t: String| (0..32).map(|i| u8::from_str_radix(t.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?.try_into().ok();
        if let Some(kept) = std::fs::read_to_string(&file).ok().and_then(|t| kept::unsealed(&t)).and_then(hex) {
            return kept;
        }
        let mut new = [0u8; 32];
        // SAFETY: fills the bytes it is given. Without chance it is only not known again.
        let _ = unsafe { BCryptGenRandom(None, &mut new, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        let text: String = new.iter().map(|b| format!("{b:02x}")).collect();
        if let Some(Err(e)) = kept::sealed(&text).map(|t| kept::save_bytes(&file, t.as_bytes())) {
            crate::log::debug(&format!("this PC won't be known again: {e}"));
        }
        new
    }

    /// Whether anything is written down at all.
    pub fn has_some(&self) -> bool {
        self.file().exists()
    }

    /// All that this user can go on with, the latest first. Looks where they
    /// lie, and that may take long: nobody else waits for it.
    pub fn all(&self) -> Vec<Note> {
        let all: Vec<Note> = {
            let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
            kept::load(&self.file()).unwrap_or_default()
        };
        all.into_iter().rev().filter(|n| n.code().is_some() && !n.is_lost()).collect()
    }

    fn change(&self, how: impl FnOnce(&mut Vec<Note>)) -> io::Result<()> {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let was: Vec<Note> = kept::load(&self.file())?;
        let mut all = was.clone();
        how(&mut all);
        if all == was {
            return Ok(());
        }
        if all.is_empty() { std::fs::remove_file(self.file()) } else { kept::save(&self.file(), &all) }
    }

    /// `list`: what comes, as the other one told it.
    pub fn add(&self, note: Note, list: Option<&[u8]>) -> io::Result<()> {
        if let Some(list) = list {
            self.keep_list(note.id, list)?;
        }
        self.change(|all| all.push(note))
    }

    pub fn keep_list(&self, id: u64, list: &[u8]) -> io::Result<()> {
        kept::save_bytes(&self.list_file(id), list)
    }

    pub fn list(&self, id: u64) -> Option<Vec<u8>> {
        std::fs::read(self.list_file(id)).ok()
    }

    /// How far it is. One that was forgotten meanwhile stays forgotten.
    pub fn see(&self, id: u64, done: u64, size: u64) {
        let done = self.change(|all| all.iter_mut().filter(|n| n.id == id).for_each(|n| (n.done, n.size) = (done, size)));
        if let Err(e) = done {
            crate::log::debug(&format!("how far it is wasn't written down: {e}"));
        }
    }

    pub fn forget(&self, id: u64) {
        if let Err(e) = self.change(|all| all.retain(|n| n.id != id)) {
            crate::log::debug(&format!("a note stays: {e}"));
        }
        let _ = std::fs::remove_file(self.list_file(id));
    }
}

/// What is written down about the one that goes on now.
pub struct Noted {
    pub book: Book,
    pub note: OnceLock<Note>,
    /// How far it was when it was last written down.
    last: AtomicU64,
    /// What comes, and whether something has.
    plan: Mutex<Option<Arc<Plan>>>,
    has_come: AtomicBool,
}

impl Noted {
    pub fn new(book: Book, note: Option<Note>) -> Noted {
        let last = note.as_ref().map_or(0, Note::percent);
        Noted { book, note: note.map(OnceLock::from).unwrap_or_default(), last: last.into(), plan: Mutex::default(), has_come: AtomicBool::new(false) }
    }

    pub fn plan_is(&self, plan: &Arc<Plan>) {
        *self.plan.lock().unwrap_or_else(PoisonError::into_inner) = Some(plan.clone());
    }

    pub fn plan(&self) -> Option<Arc<Plan>> {
        self.plan.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn comes(&self) {
        self.has_come.store(true, Ordering::Relaxed);
    }

    pub fn has_come(&self) -> bool {
        self.has_come.load(Ordering::Relaxed)
    }

    /// Something begins to come, into the folder `half`. `list`: what that is.
    pub fn begins(&self, code: &Code, into: &Path, half: &Path, tops: &[String], size: u64, list: &[u8]) {
        let done = match Note::to_get(code, into, half, tops, size) {
            Some(note) => self.book.add(note.clone(), Some(list)).map(|()| drop(self.note.set(note))),
            None => Err(io::Error::other("no note")),
        };
        if let Err(e) = done {
            crate::log::debug(&format!("it can't go on after a crash: {e}"));
        }
    }

    /// Something else comes than was written down.
    pub fn list_is(&self, list: &[u8]) {
        if let Some(note) = self.note.get()
            && let Err(e) = self.book.keep_list(note.id, list)
        {
            crate::log::debug(&format!("the list of what comes isn't written down: {e}"));
        }
    }

    /// It isn't wanted any more, or has arrived: nothing is written down about it.
    pub fn over(&self) {
        if let Some(note) = self.note.get() {
            self.book.forget(note.id);
        }
    }

    /// Written down again once one sees a difference. Takes a moment.
    pub fn see(&self, progress: &Progress) {
        let Some(note) = self.note.get() else { return };
        let (done, size) = (progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
        let now = percent(done, size);
        if self.last.swap(now, Ordering::Relaxed) != now {
            self.book.see(note.id, done, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    const CODE: &str = "7K2M-9QXD-4TRB-HW3E";

    #[test]
    fn a_note_comes_back_with_its_code_and_the_code_stands_nowhere() {
        let dir = TestDir::new("unfinished");
        let book = Book::at(&dir.0.join("data"));
        assert!(book.all().is_empty() && !dir.0.join("data").exists());
        let code = Code::read(CODE).unwrap();
        let sent = Note::to_send(&code, &[r"C:\Games\Game".into(), r"C:\a.txt".into()]).unwrap();
        assert_eq!((sent.name.as_str(), sent.more, sent.percent()), ("Game", 1, 0));
        assert_eq!(Note::to_send(&code, &[r"D:\".into()]).unwrap().name, r"D:\");
        book.add(sent.clone(), None).unwrap();
        let half = dir.0.join("CorpaIs.part");
        std::fs::create_dir(&half).unwrap();
        let got = Note::to_get(&code, &dir.0, &half, &["Trip".into()], 200).unwrap();
        book.add(got.clone(), Some(b"list")).unwrap();
        book.see(got.id, 150, 200);
        let all = book.all();
        assert_eq!(all.iter().map(|n| (n.id, n.percent())).collect::<Vec<_>>(), [(got.id, 75), (sent.id, 0)], "the latest first");
        assert!(all.iter().all(|n| n.code() == Some(code.clone())) && all[0].is_here());
        assert!(!std::fs::read_to_string(book.file()).unwrap().contains("7K2M"));
        assert_eq!(book.list(got.id).as_deref(), Some(&b"list"[..]));
        book.forget(sent.id);
        book.see(sent.id, 1, 2);
        assert_eq!(book.all().len(), 1, "one that is forgotten doesn't come back");
        book.forget(got.id);
        assert!(book.all().is_empty() && !book.has_some() && std::fs::read_dir(dir.0.join("data")).unwrap().count() == 0, "nothing is left");
    }

    #[test]
    fn the_same_once_more_means_the_one_that_was_cut_off() {
        let dir = TestDir::new("unfinished habit");
        let (code, other) = (Code::read(CODE).unwrap(), Code::read("0123-4567-89AB-CDEF").unwrap());
        let files: Vec<PathBuf> = vec![r"C:\Game".into(), r"C:\a.txt".into()];
        let all = [Note::to_send(&code, &files).unwrap(), Note::to_get(&code, &dir.0, &dir.0, &["Game".into()], 9).unwrap()];
        assert_eq!(sent_before(&all, &files).map(|n| n.id), Some(all[0].id));
        assert!(sent_before(&all, &files[..1]).is_none() && sent_before(&all[1..], &files).is_none());
        assert_eq!(begun_before(&all, &code, &dir.0).map(|n| n.id), Some(all[1].id));
        assert!(begun_before(&all, &other, &dir.0).is_none() && begun_before(&all, &code, Path::new(r"D:\")).is_none() && begun_before(&all[..1], &code, &dir.0).is_none());
    }

    #[test]
    fn this_pc_is_known_again_and_nobody_reads_by_what() {
        let dir = TestDir::new("unfinished secret");
        let (one, two) = (Book::at(&dir.0.join("one")), Book::at(&dir.0.join("two")));
        let secret = one.secret();
        assert!(secret == one.secret() && secret != two.secret() && secret != [0; 32]);
        let hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();
        let file = dir.0.join("one/unfinished.key");
        assert!(!std::fs::read_to_string(&file).unwrap().contains(&hex));
        std::fs::write(&file, "damaged").unwrap();
        assert!(one.secret() != secret && one.secret() == one.secret(), "then it is a new one");
    }

    #[test]
    fn another_folder_of_that_name_is_left_alone() {
        let dir = TestDir::new("unfinished other");
        let book = Book::at(&dir.0.join("data"));
        let half = dir.0.join("CorpaIs.part");
        std::fs::create_dir(&half).unwrap();
        let note = Note::to_get(&Code::read(CODE).unwrap(), &dir.0, &half, &["a".into()], 9).unwrap();
        book.add(note.clone(), None).unwrap();
        // It is moved away, and somebody makes one that is called the same.
        std::fs::rename(&half, dir.0.join("mine")).unwrap();
        std::fs::create_dir(&half).unwrap();
        std::fs::write(half.join("letter.txt"), "mine").unwrap();
        assert!(!note.is_here() && book.all().is_empty(), "there is nothing to go on with");
        crate::files::away::give_up(&book, &note).map_err(|e| e.words()).unwrap();
        assert!(half.join("letter.txt").exists() && dir.0.join("mine").exists());
        // Its drive is only away: it may come back.
        let away = Note { into: dir.0.join("no such drive"), ..note };
        book.add(away, None).unwrap();
        assert_eq!(book.all().len(), 1);
    }

    #[test]
    fn what_somebody_else_wrote_down_is_not_shown() {
        let dir = TestDir::new("unfinished strange");
        let book = Book::at(&dir.0);
        let mut note = Note::to_send(&Code::read(CODE).unwrap(), &[r"C:\a".into()]).unwrap();
        note.code = "00".repeat(100);
        book.add(note.clone(), None).unwrap();
        assert!(book.all().is_empty() && dir.0.join("unfinished.json").exists(), "and it isn't thrown away either");
        assert_eq!((percent(0, 0), percent(1, 3), percent(5, 3), percent(u64::MAX, u64::MAX)), (0, 33, 100, 100));
    }

    #[test]
    fn it_is_written_down_only_when_one_sees_a_difference() {
        let dir = TestDir::new("unfinished see");
        let book = Book::at(&dir.0);
        let note = Note::to_send(&Code::read(CODE).unwrap(), &[r"C:\a".into()]).unwrap();
        book.add(note.clone(), None).unwrap();
        let noted = Noted::new(book.clone(), Some(note));
        let progress = Progress::default();
        progress.total.store(1000, Ordering::Relaxed);
        for (done, kept) in [(4, 0), (17, 17), (19, 17), (20, 20)] {
            progress.done.store(done, Ordering::Relaxed);
            noted.see(&progress);
            assert_eq!(book.all()[0].done, kept, "{done}");
        }
        // Nothing is known of one that has no note yet.
        Noted::new(book.clone(), None).see(&progress);
        assert_eq!(book.all().len(), 1);
    }
}
