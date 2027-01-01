// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Copies many files side by side: Windows' own engine takes them one after the
//! other, which for small files is 25 times slower. This only ever makes new
//! files. Nothing is written over, changed or deleted, and all that isn't as
//! simple as that is left to Windows' engine.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, CreateDirectoryExW, LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL, PROGRESS_CONTINUE,
};
use windows::core::HSTRING;

use super::archive::{Progress, free_room};
use super::is_far;
use super::folder::{self, long};
use super::ops::{Done, Undo};
use crate::words::count_local;

/// Fewer than this Windows' own engine does as well, and shows more.
const MANY: usize = 64;
/// As many at a time on a drive without moving parts; on others two copies
/// would only get into each other's way.
const THREADS: usize = 16;
/// These begin: small ones fill the gaps.
const BIG: u64 = 8 << 20;
/// A file counts as this much more than what is in it: making one takes time.
const EACH: u64 = 16 * 1024;

/// All that is to be made.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// What was asked for, where it will be.
    tops: Vec<PathBuf>,
    /// From where to where; each folder before what is in it.
    folders: Vec<(PathBuf, PathBuf)>,
    files: Vec<(PathBuf, PathBuf, u64)>,
}

impl Plan {
    /// What it does, in words.
    pub fn title(&self) -> String {
        crate::trf!("Копирую {}", "Copying {}", count_local(self.files.len() as u64, "файл", "файла", "файлов", "file", "files"))
    }
}

/// What copying `files` into `to` takes. None: Windows' own engine is to do it.
pub fn plan(files: &[PathBuf], to: &Path) -> Option<Plan> {
    if is_far(to) || files.iter().any(|f| is_far(f)) {
        return None;
    }
    let mut names = HashSet::new();
    let mut plan = Plan::default();
    let mut room = folder::room();
    for from in files {
        let name = from.file_name()?;
        let top = to.join(name);
        // One that is there already is a question for the user.
        if !names.insert(name.to_string_lossy().to_lowercase()) || std::fs::symlink_metadata(long(&top)).is_ok() || to.starts_with(from) {
            return None;
        }
        let about = std::fs::symlink_metadata(long(from)).ok()?;
        if about.is_symlink() {
            return None;
        }
        if about.is_dir() {
            plan.folders.push((long(from), long(&top)));
        } else {
            plan.files.push((long(from), long(&top), about.len()));
        }
        plan.tops.push(top);
    }
    let mut at = 0;
    while let Some((from, to)) = plan.folders.get(at).cloned() {
        let list = folder::read_with(&from, &mut room).ok()?;
        for e in &list.entries {
            let name = list.name(e);
            match (e.is_dir(), e.is_link()) {
                (true, true) => return None,
                (true, false) => plan.folders.push((from.join(name), to.join(name))),
                (false, _) => plan.files.push((from.join(name), to.join(name), e.size)),
            }
        }
        at += 1;
    }
    plan.files = spread(plan.files);
    let size: u64 = plan.files.iter().map(|f| f.2).sum();
    (plan.files.len() >= MANY && free_room(to).is_none_or(|free| free > size)).then_some(plan)
}

/// In the order they are copied: large ones first, then one of each folder in
/// turn, as threads that write into the same folder wait for each other. (The
/// idea is RustyFiles', MIT.)
fn spread(files: Vec<(PathBuf, PathBuf, u64)>) -> Vec<(PathBuf, PathBuf, u64)> {
    let mut in_folder: HashMap<PathBuf, usize> = HashMap::new();
    let mut all: Vec<_> = files
        .into_iter()
        .map(|f| {
            let nth = in_folder.entry(f.1.parent().map(Path::to_path_buf).unwrap_or_default()).or_insert(0);
            *nth += 1;
            (f.2 <= BIG, if f.2 > BIG { 0 } else { *nth }, f)
        })
        .collect();
    all.sort_by_key(|(small, nth, _)| (*small, *nth));
    all.into_iter().map(|(.., f)| f).collect()
}

/// Does it. None: it couldn't even begin, nothing was made, and Windows' own
/// engine is to try: it can ask what to do.
pub fn run(plan: &Plan, progress: &Progress) -> Option<Done> {
    let total = plan.files.iter().map(|f| f.2 + EACH).sum();
    progress.total.store(total, Ordering::Relaxed);
    for (i, (from, to)) in plan.folders.iter().enumerate() {
        if unsafe { CreateDirectoryExW(&HSTRING::from(from.as_path()), &HSTRING::from(to.as_path()), None) }.is_err() {
            // Only what was made here just now, and only while it is empty.
            plan.folders[..i].iter().rev().for_each(|(_, made)| drop(std::fs::remove_dir(made)));
            return None;
        }
    }
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    // What was asked for and is there now: the folders are.
    let tops: HashMap<PathBuf, &PathBuf> = plan.tops.iter().map(|t| (long(t), t)).collect();
    let made = Mutex::new(plan.folders.iter().filter_map(|(_, to)| tops.get(to).copied().cloned()).collect::<Vec<PathBuf>>());
    let quick = |path: &Path| crate::disks::is_quick(path);
    let threads = if plan.tops.iter().take(1).all(|t| quick(t)) && plan.files.first().is_none_or(|f| quick(&f.0)) { THREADS } else { 1 };
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(file) = plan.files.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !progress.stop.load(Ordering::Relaxed)) {
                    match copy_one(file, progress) {
                        Ok(()) => {
                            if let (Some(top), Ok(mut made)) = (tops.get(&file.1), made.lock()) {
                                made.push((*top).clone());
                            }
                        }
                        Err(_) if progress.stop.load(Ordering::Relaxed) => {}
                        Err(why) => {
                            if let Ok(mut failed) = failed.lock() {
                                failed.push((file.0.clone(), why));
                            }
                        }
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap_or_default();
    let trouble = failed.first().map(|(file, why)| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let n = failed.len();
        if n == 1 { crate::trf!("Не скопирован «{name}»: {}", "Could not copy “{name}”: {}", why.message()) } else { crate::trf!("Не скопировано: {n}. Первый — «{name}»: {}", "Not copied: {n}. First: “{name}”: {}", why.message()) }
    });
    let made = made.into_inner().unwrap_or_default();
    Some(Done { whole: !progress.stop.load(Ordering::Relaxed), undo: (!made.is_empty()).then_some(Undo::Remove(made)), trouble })
}

/// How far one file is, for Windows to tell us.
struct Told<'a> {
    progress: &'a Progress,
    bytes: u64,
}

fn copy_one((from, to, size): &(PathBuf, PathBuf, u64), progress: &Progress) -> windows::core::Result<()> {
    let mut told = Told { progress, bytes: 0 };
    let done = unsafe { CopyFileExW(&HSTRING::from(from.as_path()), &HSTRING::from(to.as_path()), Some(on_progress), Some((&raw mut told).cast()), None, COPY_FILE_FAIL_IF_EXISTS) };
    progress.done.fetch_add(size.saturating_sub(told.bytes) + EACH, Ordering::Relaxed);
    done
}

unsafe extern "system" fn on_progress(_: i64, copied: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, data: *const c_void) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: the `Told` in `copy_one`, which waits until the copy is done.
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
    use std::os::windows::process::CommandExt;

    /// No black window for whoever sits at the PC.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// A folder with `n` files, in two folders and with an empty one.
    fn some(name: &str, n: usize) -> (TestDir, PathBuf, PathBuf) {
        let dir = TestDir::new(name);
        let (from, to) = (dir.0.join("ছবি"), dir.0.join("to"));
        for d in ["a", "b/c", "empty"] {
            std::fs::create_dir_all(from.join(d)).unwrap();
        }
        std::fs::create_dir(&to).unwrap();
        for i in 0..n {
            std::fs::write(from.join(if i % 2 == 0 { "a" } else { "b/c" }).join(format!("ফাইল {i}.txt")), format!("line {i} ").repeat(i)).unwrap();
        }
        (dir, from, to)
    }

    fn all_in(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        let mut all = Vec::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let path = e.unwrap().path();
                let what = (!path.is_dir()).then(|| std::fs::read(&path).unwrap());
                if what.is_none() {
                    todo.push(path.clone());
                }
                all.push((path.strip_prefix(dir).unwrap().to_path_buf(), what));
            }
        }
        all.sort();
        all
    }

    #[test]
    fn a_folder_is_copied_whole_and_can_be_taken_back() {
        let (_dir, from, to) = some("copy", 100);
        let old = from.join("a/ফাইল 2.txt");
        let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(then).unwrap();
        let plan = plan(&[from.clone()], &to).unwrap();
        let progress = Progress::default();
        let done = run(&plan, &progress).unwrap();
        assert_eq!(done, Done { whole: true, undo: Some(Undo::Remove(vec![to.join("ছবি")])), trouble: None });
        assert!(all_in(&from) == all_in(&to.join("ছবি")));
        assert_eq!(std::fs::metadata(to.join("ছবি/a/ফাইল 2.txt")).unwrap().modified().unwrap(), then);
        assert_eq!(progress.part(), 1.0);
    }

    #[test]
    fn large_files_begin_and_small_ones_take_turns_by_folder() {
        let file = |name: &str, size| (PathBuf::from(name), PathBuf::from(name), size);
        let all = vec![file(r"a\1", 5), file(r"a\2", 5), file(r"a\3", 5), file(r"b\1", 5), file(r"b\film", BIG + 1), file(r"c\1", 5)];
        let names: Vec<String> = spread(all).iter().map(|f| f.0.display().to_string()).collect();
        assert_eq!(names, [r"b\film", r"a\1", r"b\1", r"c\1", r"a\2", r"a\3"]);
    }

    #[test]
    fn what_isnt_simple_is_left_to_windows() {
        let (dir, from, to) = some("simple", 100);
        let leaves = |files: &[PathBuf], to: &Path| plan(files, to).is_none();
        assert!(!leaves(&[from.clone()], &to));
        assert!(leaves(&[from.join("a/ফাইল 2.txt")], &to), "only one");
        assert!(leaves(&[from.clone()], &dir.0), "it is there already");
        assert!(leaves(&[from.clone()], &from.join("a")), "into itself");
        assert!(leaves(&[from.clone(), dir.0.join("not there")], &to));
        let twin = dir.0.join("other").join("ছবি");
        std::fs::create_dir_all(&twin).unwrap();
        assert!(leaves(&[from.clone(), twin], &to), "two of the same name");
        // A junction needs no rights, unlike a link.
        let made = std::process::Command::new("cmd").creation_flags(CREATE_NO_WINDOW).args(["/c", "mklink", "/J"]).arg(from.join("leads away")).arg(&to).output().unwrap();
        assert!(made.status.success());
        assert!(leaves(&[from.clone()], &to), "a folder that leads elsewhere");
        std::fs::remove_dir(from.join("leads away")).unwrap();
    }

    #[test]
    fn nothing_is_ever_written_over() {
        let (_dir, from, to) = some("over", 100);
        let plan = plan(&[from.clone()], &to).unwrap();
        // Somebody else makes the same folder in the last moment.
        std::fs::create_dir(to.join("ছবি")).unwrap();
        std::fs::write(to.join("ছবি/mine.txt"), "mine").unwrap();
        assert_eq!(run(&plan, &Progress::default()), None, "then Windows asks what to do");
        assert_eq!(all_in(&to.join("ছবি")), [(PathBuf::from("mine.txt"), Some(b"mine".to_vec()))]);
    }

    #[test]
    fn a_file_that_cant_be_read_is_named_and_the_others_are_copied() {
        use std::os::windows::fs::OpenOptionsExt;
        let (_dir, from, to) = some("locked", 100);
        let plan = plan(&[from.clone()], &to).unwrap();
        let locked = std::fs::File::options().read(true).share_mode(0).open(from.join("a/ফাইল 8.txt")).unwrap();
        let done = run(&plan, &Progress::default()).unwrap();
        drop(locked);
        let trouble = done.trouble.unwrap();
        assert!(trouble.contains("ফাইল 8.txt") && trouble.starts_with("Не скопирован "), "{trouble}");
        assert_eq!(all_in(&to.join("ছবি")).len(), all_in(&from).len() - 1);
        assert!(done.whole && done.undo.is_some());
    }

    #[test]
    fn a_path_is_written_so_that_it_may_be_long() {
        assert_eq!(long(Path::new("C:/Work/a b.txt")), Path::new(r"\\?\C:\Work\a b.txt"));
        assert_eq!(long(Path::new(r"\\server\share\x")), Path::new(r"\\?\UNC\server\share\x"));
        assert_eq!(long(Path::new(r"\\?\C:\x")), Path::new(r"\\?\C:\x"));
    }

    #[test]
    fn only_what_was_made_can_be_taken_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let (_dir, from, to) = some("made", 200);
        let files: Vec<PathBuf> = (0..100).map(|i| from.join(format!("a/ফাইল {}.txt", i * 2))).collect();
        let plan = plan(&files, &to).unwrap();
        let locked = std::fs::File::options().read(true).share_mode(0).open(&files[3]).unwrap();
        std::fs::write(to.join("ফাইল 8.txt"), "somebody else's").unwrap();
        let done = run(&plan, &Progress::default()).unwrap();
        drop(locked);
        let Some(Undo::Remove(made)) = done.undo else { panic!("{:?}", done.undo) };
        assert_eq!(made.len(), 98);
        assert!(!made.contains(&to.join("ফাইল 6.txt")) && !made.contains(&to.join("ফাইল 8.txt")));
        assert_eq!(std::fs::read_to_string(to.join("ফাইল 8.txt")).unwrap(), "somebody else's");
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(run(&plan, &stopped).unwrap().undo, None, "nothing was made");
    }

    #[test]
    fn it_can_be_stopped_and_leaves_no_half_file() {
        let (_dir, from, to) = some("stopped", 100);
        let plan = plan(&[from], &to).unwrap();
        let progress = Progress::default();
        progress.stop.store(true, Ordering::Relaxed);
        let done = run(&plan, &progress).unwrap();
        assert!(!done.whole && done.undo.is_some() && done.trouble.is_none());
        assert!(all_in(&to).iter().all(|(_, what)| what.is_none()), "only folders so far");
    }

    /// How long many files take; prints only numbers. MANY_FILES says how many:
    /// cargo test --release live_many -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_many_files() {
        use super::super::archive::{self, Kind};
        let n: usize = std::env::var("MANY_FILES").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000);
        let dir = TestDir::new("many");
        // FROM: a folder to take instead of making one.
        let ready = std::env::var_os("FROM").map(PathBuf::from);
        let (from, to) = (ready.clone().unwrap_or_else(|| dir.0.join("from")), dir.0.join("to"));
        std::fs::create_dir_all(&to).unwrap();
        // PACK: only this folder is packed.
        if let Some(folder) = std::env::var_os("PACK") {
            let t = std::time::Instant::now();
            archive::pack(&[PathBuf::from(folder)], &to, &archive::Plan::new("many", Kind::Zip), &Progress::default()).unwrap();
            return println!("packing it: {:.1} s", t.elapsed().as_secs_f32());
        }
        // ZIP: only this archive is unpacked.
        if let Some(zip) = std::env::var_os("ZIP") {
            let t = std::time::Instant::now();
            archive::unpack(Path::new(&zip), &to, None, None, &Progress::default()).unwrap();
            return println!("unpacking it: {:.1} s", t.elapsed().as_secs_f32());
        }
        let clock = |what: &str, job: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            job();
            println!("{what}, {n} files of 4 KB: {:.1} s", t.elapsed().as_secs_f32());
        };
        clock("making them, one by one", &mut || {
            for i in 0..if ready.is_some() { 0 } else { n } {
                if i % 1000 == 0 {
                    std::fs::create_dir_all(from.join(format!("{}", i / 1000))).unwrap();
                }
                let text = format!("line {i} ").repeat(600);
                std::fs::write(from.join(format!("{}/file {i}.txt", i / 1000)), &text.as_bytes()[..4096]).unwrap();
            }
        });
        clock("copying", &mut || assert!(run(&plan(&[from.clone()], &to).unwrap(), &Progress::default()).unwrap().trouble.is_none()));
        let mut zip = PathBuf::new();
        clock("packing", &mut || zip = archive::pack(&[from.clone()], &to, &archive::Plan::new("many", Kind::Zip), &Progress::default()).unwrap());
        clock("unpacking", &mut || drop(archive::unpack(&zip, &to, None, None, &Progress::default()).unwrap()));
    }
}
