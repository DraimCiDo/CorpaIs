// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Deletes for good, many files side by side: Windows' own engine takes them
//! one after the other. The user was asked before. A link goes, never what it
//! leads to, and what can't be deleted is left for Windows' engine, which says
//! why or asks for an administrator.

use std::ffi::OsString;
use std::ops::Range;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

use super::archive::Progress;
use super::{folder, journal};

/// As with copying: more of them only wait for each other.
const THREADS: usize = 8;
/// So many files of one folder are one piece of work.
const PIECE: usize = 256;

/// All that is to go.
#[derive(Default)]
pub struct Plan {
    tops: Vec<PathBuf>,
    /// Files that were chosen themselves.
    files: Vec<PathBuf>,
    /// Each comes before what is in it.
    folders: Vec<Folder>,
}

struct Folder {
    path: PathBuf,
    /// What the drive calls it. None: a link, which goes like an empty folder.
    id: Option<u64>,
    files: Vec<OsString>,
}

impl Plan {
    pub fn count(&self) -> usize {
        self.files.len() + self.folders.iter().map(|f| f.files.len() + 1).sum::<usize>()
    }
}

/// Looks up all there is in these.
pub fn plan(files: &[PathBuf], stop: &AtomicBool) -> Plan {
    let mut plan = Plan { tops: files.to_vec(), ..Plan::default() };
    let is = |attributes: u32, what: u32| attributes & what != 0;
    let link = |attributes: u32| is(attributes, FILE_ATTRIBUTE_REPARSE_POINT.0);
    for top in files {
        let path = folder::long(top);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if !is(m.file_attributes(), FILE_ATTRIBUTE_DIRECTORY.0) => plan.files.push(path),
            Ok(m) => plan.folders.push(Folder { id: if link(m.file_attributes()) { None } else { journal::id_of(&path) }, path, files: Vec::new() }),
            Err(_) => {}
        }
    }
    let mut room = folder::room();
    let mut at = 0;
    while at < plan.folders.len() && !stop.load(Ordering::Relaxed) {
        let (mut files, mut inside) = (Vec::new(), Vec::new());
        let dir = &plan.folders[at];
        if dir.id.is_some() {
            // What can't be read isn't empty, and stays.
            let _ = folder::each(&dir.path, &mut room, |e, name| {
                let name = OsString::from_wide(name);
                if is(e.FileAttributes, FILE_ATTRIBUTE_DIRECTORY.0) {
                    inside.push(Folder { path: dir.path.join(name), id: (!link(e.FileAttributes)).then_some(e.FileId as u64), files: Vec::new() });
                } else {
                    files.push(name);
                }
            });
        }
        plan.folders[at].files = files;
        plan.folders.append(&mut inside);
        at += 1;
    }
    plan
}

/// Does it. Answers with those of the chosen that are still there.
pub fn run(plan: &Plan, progress: &Progress) -> Vec<PathBuf> {
    progress.total.store(plan.count() as u64, Ordering::Relaxed);
    let stopped = || progress.stop.load(Ordering::Relaxed);
    let done = || {
        progress.done.fetch_add(1, Ordering::Relaxed);
    };
    for file in plan.files.iter().take_while(|_| plan.files.len() <= PIECE && !stopped()) {
        let _ = std::fs::remove_file(file);
        done();
    }
    enum Piece<'a> {
        Chosen(&'a [PathBuf]),
        Of(&'a Folder, Range<usize>),
    }
    let chosen = if plan.files.len() > PIECE { &plan.files[..] } else { &[] };
    let of = |f: &'_ Folder| (0..f.files.len()).step_by(PIECE).map(|from| from..(from + PIECE).min(f.files.len())).collect::<Vec<_>>();
    let pieces: Vec<Piece> = chosen.chunks(PIECE).map(Piece::Chosen).chain(plan.folders.iter().flat_map(|f| of(f).into_iter().map(move |r| Piece::Of(f, r)))).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(piece) = pieces.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !stopped()) {
            match piece {
                Piece::Chosen(files) => files.iter().take_while(|_| !stopped()).for_each(|f| {
                    let _ = std::fs::remove_file(f);
                    done();
                }),
                Piece::Of(dir, range) => {
                    // While it is held it stays where it is, and nobody can put
                    // another one, or a link to elsewhere, in its place.
                    let held = dir.id.and_then(|id| journal::hold(&dir.path, id));
                    for name in dir.files[range.clone()].iter().take_while(|_| !stopped()) {
                        if held.is_some() {
                            let _ = std::fs::remove_file(dir.path.join(name));
                        }
                        done();
                    }
                }
            }
        }
    };
    std::thread::scope(|s| (0..THREADS.min(pieces.len())).for_each(|_| drop(s.spawn(work))));
    // From the innermost out. One that isn't empty stays.
    for dir in plan.folders.iter().rev().take_while(|_| !stopped()) {
        let _ = std::fs::remove_dir(&dir.path);
        done();
    }
    plan.tops.iter().filter(|t| std::fs::symlink_metadata(folder::long(t)).is_ok()).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::process::CommandExt;

    #[test]
    fn all_of_it_goes_but_never_what_a_link_leads_to() {
        let dir = TestDir::new("erase");
        let (top, kept) = (dir.0.join("top"), dir.0.join("kept"));
        for d in ["top/a/b", "top/empty", "kept"] {
            std::fs::create_dir_all(dir.0.join(d)).unwrap();
        }
        for i in 0..100 {
            std::fs::write(top.join(if i % 2 == 0 { "a" } else { "a/b" }).join(format!("ফাইল {i}")), "x").unwrap();
        }
        std::fs::write(kept.join("mine.txt"), "mine").unwrap();
        // Read-only files belong to it like the others: Git's are.
        let guarded = top.join("a/guarded");
        std::fs::write(&guarded, "x").unwrap();
        let mut marks = std::fs::metadata(&guarded).unwrap().permissions();
        marks.set_readonly(true);
        std::fs::set_permissions(&guarded, marks).unwrap();
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let link = |at: &str| assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dir.0.join(at)).arg(&kept).stdout(std::process::Stdio::null()).creation_flags(CREATE_NO_WINDOW).status().unwrap().success());
        link(r"top\a\link");
        link("alone");
        let one = dir.0.join("one.txt");
        std::fs::write(&one, "1").unwrap();
        let plan = plan(&[top.clone(), one.clone(), dir.0.join("alone"), dir.0.join("none")], &AtomicBool::new(false));
        assert_eq!(plan.count(), 102 + 5 + 1, "files, folders, and the link in them");
        let progress = Progress::default();
        assert_eq!(run(&plan, &progress), Vec::<PathBuf>::new());
        assert!(!top.exists() && !one.exists() && !dir.0.join("alone").exists());
        assert_eq!((std::fs::read_to_string(kept.join("mine.txt")).unwrap().as_str(), progress.part()), ("mine", 1.0));
    }

    /// How fast deleting is on this PC; prints only numbers:
    /// cargo test --release live_delete -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_delete() {
        const MANY: usize = 10_000;
        let dir = TestDir::new("live-delete");
        let top = dir.0.join("top");
        let files: Vec<PathBuf> = (0..MANY).map(|i| top.join(format!("{}", i % 20)).join(format!("{i}.txt"))).collect();
        (0..20).for_each(|i| std::fs::create_dir_all(top.join(i.to_string())).unwrap());
        std::thread::scope(|s| files.chunks(MANY / 16).for_each(|part| drop(s.spawn(move || part.iter().for_each(|f| std::fs::write(f, "some words").unwrap())))));
        let timed = |what: &str, job: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            job();
            println!("{what}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        };
        let mut binned = Vec::new();
        timed("a folder with 10,000 files into the bin", &mut || binned = super::super::bin::recycle(&[top.clone()], &Progress::default()).0);
        assert_eq!(binned.len(), 1);
        timed("and back", &mut || assert_eq!(super::super::bin::put_back(&binned).0, None));
        timed("1,000 single files into the bin", &mut || binned = super::super::bin::recycle(&files[..1000], &Progress::default()).0);
        assert_eq!(binned.len(), 1000);
        timed("and back", &mut || assert_eq!(super::super::bin::put_back(&binned).0, None));
        timed("10,000 files for good", &mut || assert!(run(&plan(&[top.clone()], &AtomicBool::new(false)), &Progress::default()).is_empty()));
    }

    #[test]
    fn a_folder_that_is_another_one_by_now_is_left_alone() {
        let dir = TestDir::new("erase-other");
        let inner = dir.0.join("top/in");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("a"), "old").unwrap();
        let plan = plan(&[dir.0.join("top")], &AtomicBool::new(false));
        std::fs::rename(&inner, dir.0.join("moved")).unwrap();
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(inner.join("a"), "new").unwrap();
        assert_eq!(run(&plan, &Progress::default()), [dir.0.join("top")]);
        assert_eq!((std::fs::read_to_string(inner.join("a")).unwrap().as_str(), std::fs::read_to_string(dir.0.join("moved/a")).unwrap().as_str()), ("new", "old"));
    }

    #[test]
    fn what_is_in_use_stays_and_is_told_and_stopping_stops() {
        let dir = TestDir::new("erase-held");
        let top = dir.0.join("top");
        std::fs::create_dir_all(top.join("a")).unwrap();
        std::fs::write(top.join("a/held"), "x").unwrap();
        std::fs::write(top.join("free"), "x").unwrap();
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::File::options().read(true).share_mode(1).open(top.join("a/held")).unwrap();
        assert_eq!(run(&plan(&[top.clone()], &AtomicBool::new(false)), &Progress::default()), [top.clone()]);
        assert!(top.join("a/held").exists() && !top.join("free").exists());
        drop(held);
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(run(&plan(&[top.clone()], &AtomicBool::new(false)), &stopped), [top.clone()]);
        assert!(top.join("a/held").exists());
    }
}
