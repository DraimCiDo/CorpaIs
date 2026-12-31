// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What holds what: which processes have a file or a folder open, and which
//! files a process has open. Windows is asked directly, so both are quick.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HMODULE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_STANDARD_INFO, FileStandardInfo, GetFileInformationByHandleEx, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_DISK,
    GetFileType, GetFinalPathNameByHandleW, OPEN_EXISTING,
};
use windows::Win32::System::ProcessStatus::{K32EnumProcessModulesEx, K32GetModuleFileNameExW, LIST_MODULES_ALL};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
use windows::core::HSTRING;

use super::calc::ProcId;
use super::sys::{ProcReader, exe_path};

/// Windows is asked about this many files one by one, at most, and this long.
const MOST_ASKED: usize = 2_000;
const LONGEST: Duration = Duration::from_millis(1500);
/// So many are asked about even when the PC is so busy that it takes longer.
const ALWAYS_ASKED: usize = 8;
/// A handle that doesn't answer in this time belongs to a pipe that waits.
const ANSWER: Duration = Duration::from_millis(300);

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQueryInformationFile(file: HANDLE, status: *mut [usize; 2], info: *mut c_void, len: u32, class: i32) -> i32;
    fn NtQueryInformationProcess(process: HANDLE, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

/// Closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Opens a file or folder only to ask about it: that is in nobody's way.
fn to_ask(path: &Path) -> Option<Owned> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    unsafe { CreateFileW(&HSTRING::from(path), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, how, None) }.map(Owned).ok()
}

/// How Windows itself spells it, as the handles of others do.
fn whole_name(path: &Path) -> Option<String> {
    name_behind(to_ask(path)?.0)
}

/// The libraries a process has loaded. They can't be deleted meanwhile.
fn libraries_of(pid: u32) -> Vec<String> {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }).map(Owned) else { return Vec::new() };
    let mut all = vec![HMODULE::default(); 1024];
    let mut needed = 0u32;
    if unsafe { K32EnumProcessModulesEx(process.0, all.as_mut_ptr(), size_of_val(&all[..]) as u32, &mut needed, LIST_MODULES_ALL.0) }.0 == 0 {
        return Vec::new();
    }
    all.truncate(needed as usize / size_of::<HMODULE>());
    let mut buf = [0u16; 1024];
    all.iter()
        .filter_map(|m| {
            let n = unsafe { K32GetModuleFileNameExW(Some(process.0), Some(*m), &mut buf) } as usize;
            (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
        })
        .collect()
}

/// The numbers of the processes that have this very file or folder open.
fn users_of(path: &Path) -> Vec<u32> {
    /// FileProcessIdsUsingFileInformation
    const WHO: i32 = 47;
    let Some(file) = to_ask(path) else { return Vec::new() };
    // How many there are, then their numbers.
    let mut buf = [0usize; 1024];
    let mut status = [0usize; 2];
    let asked = unsafe { NtQueryInformationFile(file.0, &mut status, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, WHO) };
    if asked < 0 {
        return Vec::new();
    }
    let n = (buf[0] as u32 as usize).min(buf.len() - 1);
    let me = std::process::id();
    buf[1..=n].iter().map(|p| *p as u32).filter(|p| *p != me).collect()
}

/// Who holds something, by number, with the files each one has.
pub type Holders = BTreeMap<u32, Vec<PathBuf>>;

/// How far the looking has come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Looked {
    /// All apps are known; Windows' own services are still being asked about.
    Apps,
    All,
    /// There was more in the folder than could be asked about.
    Most,
}

/// Who has `path` open, or something in it. `tell` hears first what the apps
/// say, which takes a moment, and then the rest. `stop` ends it early.
///
/// Windows walks through all handles there are for each file it is asked about,
/// which takes 20 ms and more. So the processes are asked instead, and only for
/// those that can't be looked into it is done file by file, for a while.
pub fn who_holds(path: &Path, stop: &AtomicBool, tell: impl FnMut(&Holders, Looked)) {
    who_hold(&[path.to_path_buf()], stop, tell);
}

/// The same for several at once, when only the whole answer is of use.
pub fn all_who_hold(paths: &[PathBuf]) -> Holders {
    let mut all = Holders::new();
    who_hold(paths, &AtomicBool::new(false), |found, _| all = found.clone());
    all
}

fn who_hold(paths: &[PathBuf], stop: &AtomicBool, mut tell: impl FnMut(&Holders, Looked)) {
    let mut found = by_apps(paths);
    if stop.load(Ordering::Relaxed) {
        return;
    }
    tell(&found, Looked::Apps);
    let (all, listed) = some_in(paths, stop);
    let (asked, more) = one_by_one(&all, Instant::now() + LONGEST, stop);
    more.into_iter().for_each(|(pid, file)| add(&mut found, pid, file));
    if !stop.load(Ordering::Relaxed) {
        tell(&found, if listed && asked { Looked::All } else { Looked::Most });
    }
}

/// One more file somebody holds. Windows spells the same one in several ways.
fn add(found: &mut Holders, pid: u32, file: PathBuf) {
    let files = found.entry(pid).or_default();
    if !files.iter().any(|f| f.as_os_str().eq_ignore_ascii_case(&file)) {
        files.push(file);
    }
}

/// What the processes that can be looked into say themselves: their files and
/// folders, the program they run and the libraries it has loaded.
fn by_apps(paths: &[PathBuf]) -> Holders {
    let asked: HashMap<String, (String, &PathBuf)> = paths.iter().filter_map(|p| whole_name(p).map(|w| (w.trim_end_matches('\\').to_lowercase(), (w, p)))).collect();
    if asked.is_empty() {
        return Holders::new();
    }
    let me = std::process::id();
    let all: Vec<_> = ProcReader::default().read().into_iter().filter(|p| p.id.pid != me).collect();
    let procs: Vec<(ProcId, Option<String>)> = all.iter().map(|p| (p.id, exe_path(p.id.pid))).collect();
    // Nobody but Windows looks into the one that keeps the passwords.
    let open: Vec<u32> = all.iter().filter(|p| !p.image.eq_ignore_ascii_case("lsass.exe")).map(|p| p.id.pid).collect();
    let libraries = in_threads(&open, |pid| libraries_of(*pid).into_iter().map(|l| (*pid, l)).collect());
    let held = everything(&procs).0.into_iter().map(|h| (h.id.pid, h.path)).chain(libraries);
    let mut found = Holders::new();
    for (pid, name) in held {
        // It is one that was asked about, or lies in one.
        let low = name.to_lowercase();
        let above = low.match_indices('\\').map(|(i, _)| &low[..i]).chain([low.as_str()]);
        for (whole, path) in above.filter_map(|dir| asked.get(dir)) {
            // As it was asked for, however Windows spells it.
            let Some(rest) = inside(&name, whole) else { continue };
            add(&mut found, pid, if rest.is_empty() { path.to_path_buf() } else { path.join(rest) });
        }
    }
    found
}

/// What comes after `dir` in `name`; None: it lies elsewhere.
fn inside<'a>(name: &'a str, dir: &str) -> Option<&'a str> {
    let dir = dir.trim_end_matches('\\');
    let start = name.get(..dir.len()).filter(|s| s.to_lowercase() == dir.to_lowercase())?;
    let rest = &name[start.len()..];
    if rest.is_empty() { Some("") } else { rest.strip_prefix('\\') }
}

/// Does `job` for all of them on several threads.
fn in_threads<T: Sync, R: Send>(all: &[T], job: impl Fn(&T) -> Vec<R> + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(all.len());
    std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            while let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                done.extend(job(one));
            }
            done
        };
        let workers: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    })
}

/// Asks Windows about each file, until it is `late`; and whether that was enough.
fn one_by_one(all: &[PathBuf], late: Instant, stop: &AtomicBool) -> (bool, Vec<(u32, PathBuf)>) {
    let (left_out, asked) = (AtomicBool::new(false), AtomicUsize::new(0));
    let found = in_threads(all, |file| {
        let is_first = asked.fetch_add(1, Ordering::Relaxed) < ALWAYS_ASKED;
        if stop.load(Ordering::Relaxed) || (!is_first && Instant::now() > late) {
            left_out.store(true, Ordering::Relaxed);
            return Vec::new();
        }
        users_of(file).into_iter().map(|pid| (pid, file.clone())).collect()
    });
    (!left_out.into_inner(), found)
}

/// These themselves and what is in them, the nearest first; and whether that is
/// all. Links aren't followed.
fn some_in(paths: &[PathBuf], stop: &AtomicBool) -> (Vec<PathBuf>, bool) {
    let mut all = paths.to_vec();
    let mut at = 0;
    while at < all.len() && all.len() < MOST_ASKED && !stop.load(Ordering::Relaxed) {
        let is_dir = std::fs::symlink_metadata(&all[at]).is_ok_and(|m| m.is_dir());
        if is_dir && let Ok(inside) = std::fs::read_dir(&all[at]) {
            all.extend(inside.flatten().map(|e| e.path()).take(MOST_ASKED));
        }
        at += 1;
    }
    let whole = at == all.len();
    (all, whole)
}

/// One of a process's handles.
#[repr(C)]
#[derive(Clone, Copy)]
struct HandleEntry {
    value: usize,
    handles: usize,
    pointers: usize,
    access: u32,
    kind: u32,
    attributes: u32,
    reserved: u32,
}

fn handles_of(process: HANDLE) -> Vec<HandleEntry> {
    /// ProcessHandleInformation
    const HANDLES: i32 = 51;
    const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;
    let mut buf = vec![0usize; 32 * 1024];
    loop {
        let mut needed = 0u32;
        let bytes = (buf.len() * size_of::<usize>()) as u32;
        let asked = unsafe { NtQueryInformationProcess(process, HANDLES, buf.as_mut_ptr().cast(), bytes, &mut needed) };
        if asked == TOO_SMALL && buf.len() < 64 << 20 {
            buf = vec![0; (needed as usize / size_of::<usize>()).max(buf.len()) * 2];
            continue;
        }
        if asked < 0 {
            return Vec::new();
        }
        let room = (buf.len() - 2) * size_of::<usize>() / size_of::<HandleEntry>();
        // SAFETY: Windows wrote buf[0] entries after two numbers.
        return unsafe { std::slice::from_raw_parts(buf.as_ptr().add(2).cast::<HandleEntry>(), buf[0].min(room)) }.to_vec();
    }
}

/// What kind of handle a file has: the number differs between Windows
/// versions, so a file of our own is looked up.
fn file_kind() -> Option<u32> {
    let exe = std::env::current_exe().ok()?;
    let file = unsafe { CreateFileW(&HSTRING::from(exe.as_path()), FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ, None, OPEN_EXISTING, Default::default(), None) }.map(Owned).ok()?;
    handles_of(unsafe { GetCurrentProcess() }).iter().find(|h| h.value == file.0.0 as usize).map(|h| h.kind)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum What {
    Folder,
    File,
    /// It runs from this file.
    Program,
}

/// One thing a process has hold of.
#[derive(Clone, PartialEq, Debug)]
pub struct Held {
    pub id: ProcId,
    pub path: String,
    pub what: What,
}

/// All that these processes hold, each given with its program, and how many of
/// them Windows doesn't let us look into.
pub fn everything(procs: &[(ProcId, Option<String>)]) -> (Vec<Held>, usize) {
    let Some(kind) = file_kind() else { return (Vec::new(), procs.len()) };
    let (next, unseen) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let held = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut held = Vec::new();
                    while let Some((id, program)) = procs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        held.extend(program.iter().map(|p| Held { id: *id, path: p.clone(), what: What::Program }));
                        match open_in(id.pid, kind) {
                            Some(all) => held.extend(all.into_iter().map(|(path, is_dir)| Held { id: *id, path, what: if is_dir { What::Folder } else { What::File } })),
                            None => drop(unseen.fetch_add(1, Ordering::Relaxed)),
                        }
                    }
                    held
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    (held, unseen.into_inner())
}

/// The files and folders a process has open. None: Windows doesn't let us look.
pub fn files_of(pid: u32) -> Option<Vec<String>> {
    Some(open_in(pid, file_kind()?)?.into_iter().map(|(name, _)| name).collect())
}

/// The same, each with whether it is a folder; `kind` is what `file_kind` says.
fn open_in(pid: u32, kind: u32) -> Option<Vec<(String, bool)>> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_DUP_HANDLE, false, pid) }.map(Owned).ok()?;
    let mut values: Vec<usize> = handles_of(process.0).iter().filter(|h| h.kind == kind).map(|h| h.value).collect();
    let mut names = HashSet::new();
    // A pipe that waits for its other end answers never: then its thread is
    // left behind, and a new one goes on after it.
    while !values.is_empty() {
        let (tell, told) = channel();
        // The thread may outlive this function, so it gets a handle of its own.
        let mut own = HANDLE::default();
        let us = unsafe { GetCurrentProcess() };
        unsafe { DuplicateHandle(us, process.0, us, &mut own, 0, false, DUPLICATE_SAME_ACCESS) }.ok()?;
        let (todo, own) = (values.clone(), own.0 as usize);
        std::thread::spawn(move || {
            let process = Owned(HANDLE(own as *mut _));
            for value in todo {
                if tell.send(name_of(process.0, HANDLE(value as *mut _))).is_err() {
                    break;
                }
            }
        });
        let mut done = 0;
        let stuck = loop {
            match told.recv_timeout(ANSWER) {
                Ok(name) => {
                    names.extend(name);
                    done += 1;
                }
                Err(RecvTimeoutError::Disconnected) => break false,
                Err(RecvTimeoutError::Timeout) => break true,
            }
        };
        values = if stuck { values.split_off((done + 1).min(values.len())) } else { Vec::new() };
    }
    let mut names: Vec<(String, bool)> = names.into_iter().collect();
    names.sort_by_key(|n| n.0.to_lowercase());
    Some(names)
}

fn name_of(process: HANDLE, theirs: HANDLE) -> Option<(String, bool)> {
    let mut ours = HANDLE::default();
    unsafe { DuplicateHandle(process, theirs, GetCurrentProcess(), &mut ours, 0, false, DUPLICATE_SAME_ACCESS) }.ok()?;
    let ours = Owned(ours);
    if unsafe { GetFileType(ours.0) } != FILE_TYPE_DISK {
        return None;
    }
    let name = name_behind(ours.0)?;
    let mut about = FILE_STANDARD_INFO::default();
    let read = unsafe { GetFileInformationByHandleEx(ours.0, FileStandardInfo, (&raw mut about).cast(), size_of::<FILE_STANDARD_INFO>() as u32) };
    Some((name, read.is_ok() && about.Directory != 0))
}

/// The name of what a handle is for.
fn name_behind(file: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(file, &mut buf, FILE_NAME_NORMALIZED) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..n]);
    let name = path.strip_prefix(r"\\?\UNC\").map(|p| format!(r"\\{p}")).unwrap_or_else(|| path.trim_start_matches(r"\\?\").to_string());
    // A folder can end with a stroke, and then it would be there twice.
    Some(if name.len() > 3 { name.trim_end_matches('\\').to_string() } else { name })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::process::CommandExt;

    /// Another program that keeps `file` open until it is dropped.
    struct Holder(std::process::Child);

    impl Holder {
        fn of(file: &Path) -> Holder {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // Its output goes into the file, so it holds it as long as it runs.
            let out = std::fs::File::create(file).unwrap();
            Holder(std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(out).spawn().unwrap())
        }
    }

    impl Drop for Holder {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn who_holds_a_file_is_found_by_the_file_and_by_its_folder() {
        let dir = TestDir::new("holding");
        let deep = dir.0.join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(dir.0.join("free.txt"), "x").unwrap();
        let file = deep.join("held.txt");
        let holder = Holder::of(&file);
        let pid = holder.0.id();
        assert_eq!(all_who_hold(&[file.clone()]).get(&pid), Some(&vec![file.clone()]));
        // The apps' own answer has it, and comes first.
        let mut told = Vec::new();
        who_holds(&dir.0, &AtomicBool::new(false), |found, looked| told.push((found.get(&pid).cloned(), looked)));
        assert_eq!(told, [(Some(vec![file.clone()]), Looked::Apps), (Some(vec![file.clone()]), Looked::All)]);
        // However it is spelled.
        let loud = PathBuf::from(dir.0.display().to_string().to_uppercase());
        assert_eq!(by_apps(&[loud.clone()]).get(&pid), Some(&vec![loud.join("a").join("b").join("held.txt")]));
        assert!(all_who_hold(&[dir.0.join("free.txt")]).is_empty());
        assert!(all_who_hold(&[dir.0.join("not there")]).is_empty());
        drop(holder);
        assert!(!all_who_hold(&[file.clone()]).contains_key(&pid), "it has let go");
    }

    #[test]
    fn many_files_are_asked_about_with_one_look() {
        let dir = TestDir::new("holding many");
        let all: Vec<PathBuf> = (0..300).map(|i| dir.0.join(format!("{i}.txt"))).collect();
        all.iter().for_each(|f| std::fs::write(f, "").unwrap());
        let holder = Holder::of(&all[7]);
        let t = Instant::now();
        assert_eq!(all_who_hold(&all).get(&holder.0.id()), Some(&vec![all[7].clone()]));
        // One look for each of them would take a minute.
        assert!(t.elapsed() < Duration::from_secs(40), "{:?}", t.elapsed());
        // The same file under another name is the same one.
        let mut found = Holders::new();
        add(&mut found, 1, r"C:\A\b.dll".into());
        add(&mut found, 1, r"C:\a\B.DLL".into());
        assert_eq!(found[&1].len(), 1);
    }

    #[test]
    fn a_library_that_is_loaded_and_a_program_that_runs_are_held() {
        let dir = TestDir::new("holding library");
        let holder = Holder::of(&dir.0.join("out.txt"));
        let system = PathBuf::from(crate::sys::windows_dir()).join("System32");
        let has = |file: PathBuf| by_apps(&[file.clone()]).get(&holder.0.id()).is_some_and(|f| *f == [file]);
        // It takes a moment to start.
        assert!((0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            has(system.join("ntdll.dll"))
        }));
        assert!(has(system.join("ping.exe")));
    }

    #[test]
    fn only_what_is_really_inside_counts() {
        assert_eq!(inside(r"C:\Work\a\b.txt", r"c:\work"), Some(r"a\b.txt"));
        assert_eq!((inside(r"C:\Work", r"C:\Work"), inside(r"C:\Works\a", r"C:\Work"), inside(r"C:\Wo", r"C:\Work")), (Some(""), None, None));
        assert_eq!((inside(r"C:\a", r"C:\"), inside("C:\\ছবি\\ক", "C:\\ছবি"), inside("C:\\ছবি", "C:\\ছ")), (Some("a"), Some("ক"), None));
    }

    #[test]
    fn a_folder_with_very_much_in_it_is_only_asked_about_for_a_while() {
        let dir = TestDir::new("holding much");
        (0..30).for_each(|i| std::fs::write(dir.0.join(i.to_string()), "").unwrap());
        let go = AtomicBool::new(false);
        let (all, whole) = some_in(&[dir.0.clone()], &go);
        assert_eq!((all.len(), whole), (31, true));
        let late = Instant::now() - Duration::from_secs(1);
        assert!(!one_by_one(&all, late, &go).0, "it is late");
        assert!(one_by_one(&all[..5], late, &go).0, "a few are always asked about");
        assert!(!some_in(&[PathBuf::from(crate::sys::windows_dir())], &go).1);
    }

    #[test]
    fn a_process_tells_what_it_holds() {
        let dir = TestDir::new("held");
        let file = dir.0.join("mine.txt");
        let holder = Holder::of(&file);
        let held = files_of(holder.0.id()).expect("our own child can be looked into");
        assert!(held.iter().any(|f| f.to_lowercase().ends_with(r"\mine.txt")), "{held:?}");
        assert_eq!(files_of(4), None, "Windows' own can't");
    }

    #[test]
    fn everything_an_app_holds_is_seen_without_asking_for_a_file() {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let (dir, sits) = (TestDir::new("all held"), TestDir::new("all held sits"));
        let out = std::fs::File::create(dir.0.join("log.txt")).unwrap();
        // As a terminal does: it only sits in the folder.
        let holder = Holder(std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).current_dir(&sits.0).creation_flags(CREATE_NO_WINDOW).stdout(out).spawn().unwrap());
        let id = ProcId { pid: holder.0.id(), create_time: 1 };
        let program = crate::sys::exe_path(id.pid);
        let sits_there = |all: &[Held]| all.iter().any(|h| h.what == What::Folder && h.path.eq_ignore_ascii_case(&sits.0.display().to_string()));
        // It takes a moment to start.
        let (all, unseen) = (0..100)
            .map(|_| {
                std::thread::sleep(Duration::from_millis(50));
                everything(&[(id, program.clone()), (ProcId { pid: 4, create_time: 0 }, None)])
            })
            .find(|(all, _)| sits_there(all))
            .expect("the folder it sits in");
        let has = |what: What, path: &str| all.iter().any(|h| h.id == id && h.what == what && h.path.eq_ignore_ascii_case(path));
        assert!(has(What::Folder, &sits.0.display().to_string()), "{all:?}");
        assert!(has(What::File, &dir.0.join("log.txt").display().to_string()));
        assert!(has(What::Program, &program.unwrap()));
        assert_eq!(unseen, 1, "Windows' own can't be looked into");
    }

    /// This PC; prints only numbers.
    #[test]
    #[ignore]
    fn live_everything() {
        let all: Vec<(ProcId, Option<String>)> = crate::sys::ProcReader::default().read().iter().map(|p| (p.id, crate::sys::exe_path(p.id.pid))).collect();
        let t = std::time::Instant::now();
        let (held, unseen) = everything(&all);
        println!("{} things held by {} processes, {unseen} not seen, in {:.2} s", held.len(), all.len(), t.elapsed().as_secs_f32());
    }

    /// The folder in PIXELR_IN, or this project; prints only numbers.
    #[test]
    #[ignore]
    fn live_who_holds() {
        let path = std::env::var_os("PIXELR_IN").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
        let t = Instant::now();
        who_holds(&path, &AtomicBool::new(false), |found, looked| {
            println!("{looked:?} after {:.2} s: {} processes hold {} things", t.elapsed().as_secs_f32(), found.len(), found.values().map(Vec::len).sum::<usize>());
        });
    }

    #[test]
    fn it_can_be_stopped() {
        who_holds(Path::new(r"C:\Windows"), &AtomicBool::new(true), |_, _| panic!("nobody wants to know any more"));
    }
}
