// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! The archive types PixelR has no engine of its own for: disk images, CAB,
//! ISO, LZH, WIM, MSI, DMG, RPM, and what else there is. The 7-Zip on this PC
//! opens them, or else Windows' own `tar`. Both run as a process of their own,
//! so a harmful archive never gets at PixelR.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

use super::archive::{Fail, Item, Progress};

/// What 7-Zip opens beside what PixelR does itself.
const ENDS: [&str; 46] = [
    "001", "a", "apfs", "ar", "arj", "cab", "chm", "cpio", "cramfs", "deb", "dmg", "esd", "ext", "ext2", "ext3", "ext4", "fat", "gpt", "hfs", "hfsx", "img", "iso", "lha", "lz4", "lzh", "lzma", "mbr", "msi",
    "msp", "ntfs", "pkg", "qcow", "qcow2", "rpm", "scap", "squashfs", "swm", "taz", "udeb", "udf", "vdi", "vhd", "vhdx", "vmdk", "wim", "xar",
];
/// What Windows' tar opens of them.
const TAR_ENDS: [&str; 15] = ["a", "ar", "cab", "cpio", "deb", "iso", "lha", "lz4", "lzh", "lzma", "pkg", "rpm", "udeb", "xar", "z"];

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_known(end: &str) -> bool {
    ENDS.contains(&end) || end == "z"
}

enum Helper {
    SevenZip(PathBuf),
    Tar(PathBuf),
}

/// The 7-Zip that is installed for everybody on this PC. One only this user
/// named isn't taken: any program could have written that.
pub fn seven_zip() -> Option<PathBuf> {
    let mut buf = [0u16; 512];
    let mut len = size_of_val(&buf) as u32;
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\7-Zip"), w!("Path64"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let named = read.is_ok().then(|| PathBuf::from(String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default())));
    let usual = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("7-Zip"));
    [named, usual].into_iter().flatten().map(|dir| dir.join("7z.exe")).find(|exe| exe.is_file())
}

/// Ends a helper when we end, however that happens: it must not go on writing
/// into a folder nobody checks any more.
pub struct Leash(HANDLE);

impl Leash {
    fn on(child: &std::process::Child) -> Option<Leash> {
        Leash::with(child, None)
    }

    /// `memory`: it may take no more than that, and start nothing itself.
    pub fn with(child: &std::process::Child, memory: Option<usize>) -> Option<Leash> {
        // SAFETY: plain calls; the job is closed when it is dropped.
        unsafe {
            let job = Leash(CreateJobObjectW(None, None).ok()?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if let Some(memory) = memory {
                limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
                limits.BasicLimitInformation.ActiveProcessLimit = 1;
                limits.ProcessMemoryLimit = memory;
            }
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }
}

impl Drop for Leash {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The tar that comes with Windows.
pub fn windows_tar() -> Option<PathBuf> {
    Some(PathBuf::from(crate::sys::windows_dir()).join(r"System32\tar.exe")).filter(|t| t.is_file())
}

/// Unpacks an archive into `root` with it, which is new and ours, and counts the
/// files as they come.
pub fn tar_out(archive: &Path, root: &Path, progress: &Progress) -> Result<(), Fail> {
    let tar = windows_tar().ok_or_else(|| Fail::Other(crate::i18n::tr("В Windows нет программы tar", "Windows has no tar program").into()))?;
    // It names each file on its error output, so one can count along.
    let mut child = Command::new(tar).arg("-xvkf").arg(archive).arg("-C").arg(root).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
    let _with_us = Leash::on(&child);
    let mut out = BufReader::new(child.stderr.take().ok_or_else(|| Fail::Other(String::new()))?);
    let mut line = Vec::new();
    while out.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        if progress.stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::Cancelled);
        }
        if !line.trim_ascii_end().ends_with(b"/") {
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
        line.clear();
    }
    if child.wait()?.success() { Ok(()) } else { Err(Fail::Other(crate::i18n::tr("tar из Windows распаковал не всё", "Windows tar did not extract everything").into())) }
}

fn helper(archive: &Path) -> Result<Helper, Fail> {
    if let Some(exe) = seven_zip() {
        return Ok(Helper::SevenZip(exe));
    }
    let end = archive.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if TAR_ENDS.contains(&end.as_str())
        && let Some(tar) = windows_tar()
    {
        return Ok(Helper::Tar(tar));
    }
    Err(Fail::Other(crate::trf!("Файлы .{end} открываются с помощью 7-Zip, а он не установлен", ".{end} files require 7-Zip, which is not installed")))
}

/// What is in it.
pub fn list(archive: &Path, password: Option<&str>) -> Result<Vec<Item>, Fail> {
    match helper(archive)? {
        Helper::SevenZip(exe) => {
            let out = run(Command::new(exe).args(["l", "-slt", "-sccUTF-8", "--"]).arg(archive), password, None)?;
            Ok(items(&out))
        }
        Helper::Tar(exe) => {
            let out = run(Command::new(exe).arg("-tf").arg(archive), None, None)?;
            Ok(out.lines().filter(|l| !l.trim_matches(['.', '/']).is_empty()).map(|l| Item { name: l.trim_start_matches("./").trim_end_matches('/').into(), is_dir: l.ends_with('/'), size: 0, modified: None }).collect())
        }
    }
}

/// Reads what `7z l -slt` says: a block of `Name = value` for each thing, after
/// a line of dashes.
fn items(out: &str) -> Vec<Item> {
    let Some((_, all)) = out.split_once("----------") else { return Vec::new() };
    all.replace('\r', "")
        .split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| block.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(" = ").map(str::to_string));
            let name = value("Path")?.replace('\\', "/");
            let is_dir = value("Folder").is_some_and(|f| f == "+") || value("Attributes").is_some_and(|a| a.starts_with('D'));
            Some(Item { is_dir, size: value("Size").and_then(|s| s.parse().ok()).unwrap_or(0), modified: None::<SystemTime>, name })
        })
        .collect()
}

/// Unpacks into `root`, which is new and ours.
pub fn unpack(archive: &Path, root: &Path, only: Option<&BTreeSet<String>>, password: Option<&str>, progress: &Progress) -> Result<(), Fail> {
    progress.total.store(100, Ordering::Relaxed);
    match helper(archive)? {
        Helper::SevenZip(exe) => {
            let mut c = Command::new(exe);
            // No links: they could lead out of the folder. Two of one name: both stay.
            c.args(["x", "-y", "-aou", "-snl-", "-snh-", "-bsp1", "-bso0", "-sccUTF-8", "-scsUTF-8"]).arg(out_arg(root));
            let names = only.map(|_| std::env::temp_dir().join(format!("pixelr-names-{}", std::process::id())));
            if let (Some(file), Some(only)) = (&names, only) {
                std::fs::write(file, only.iter().map(|n| n.replace('/', "\\")).collect::<Vec<_>>().join("\n"))?;
                let mut list = std::ffi::OsString::from("-i@");
                list.push(file);
                c.arg(list);
            }
            let done = run(c.arg("--").arg(archive), password, Some(progress));
            if let Some(file) = names {
                let _ = std::fs::remove_file(file);
            }
            done?;
        }
        Helper::Tar(exe) => {
            let mut c = Command::new(exe);
            c.arg("-xkf").arg(archive).arg("-C").arg(root);
            if let Some(only) = only {
                // Names come after this, whatever they begin with.
                c.arg("--").args(only);
            }
            run(&mut c, None, Some(progress))?;
        }
    }
    drop_links(root)?;
    Ok(())
}

fn out_arg(root: &Path) -> std::ffi::OsString {
    let mut out = std::ffi::OsString::from("-o");
    out.push(root);
    out
}

/// Takes away links that came out of an archive all the same.
fn drop_links(dir: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_symlink() {
            std::fs::remove_file(e.path()).or_else(|_| std::fs::remove_dir(e.path()))?;
        } else if kind.is_dir() {
            drop_links(&e.path())?;
        }
    }
    Ok(())
}

/// Runs a helper and gives back what it says. The password goes through its
/// input, where no other program can see it.
fn run(c: &mut Command, password: Option<&str>, progress: Option<&Progress>) -> Result<String, Fail> {
    let mut child = c.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let _with_us = Leash::on(&child);
    if let Some(mut input) = child.stdin.take() {
        // An empty line where none is known: it goes on and says what is wrong.
        let _ = writeln!(input, "{}", password.unwrap_or_default());
    }
    let mut errors = child.stderr.take();
    let said = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(e) = &mut errors {
            let _ = e.read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).into_owned()
    });
    let (tell, told) = std::sync::mpsc::channel();
    let out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        let Some(out) = out else { return all };
        let mut out = BufReader::new(out);
        let mut part = Vec::new();
        // How far it is comes as "12%", with backspaces to write over it.
        while out.read_until(b'%', &mut part).is_ok_and(|n| n > 0) {
            let digits: String = part.iter().rev().skip(1).take_while(|b| b.is_ascii_digit()).map(|b| *b as char).collect();
            if let Ok(n) = digits.chars().rev().collect::<String>().parse::<u64>() {
                let _ = tell.send(n);
            }
            all.append(&mut part);
        }
        all
    });
    let status = loop {
        if let Some(p) = progress {
            if let Some(n) = told.try_iter().last() {
                p.done.store(n.min(100), Ordering::Relaxed);
            }
            if p.stop.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fail::Cancelled);
            }
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let out = reader.join().unwrap_or_default();
    let said = said.join().unwrap_or_default();
    if status.success() {
        return Ok(String::from_utf8_lossy(&out).into_owned());
    }
    Err(why(&said, password.is_some()))
}

fn why(said: &str, had_password: bool) -> Fail {
    if said.contains("password") || said.contains("encrypted") {
        return if had_password { Fail::WrongPassword } else { Fail::NeedsPassword };
    }
    if said.contains("Cannot open the file as archive") || said.contains("Can't open as archive") {
        return Fail::Other(crate::i18n::tr("Это не архив, или он повреждён", "This is not an archive, or it is damaged").into());
    }
    let first = said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(crate::i18n::tr("Не открывается", "Cannot open"));
    Fail::Other(first.trim_start_matches("ERROR: ").to_string())
}

#[cfg(test)]
mod tests {
    use super::super::archive;
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_helper_ends_with_us() {
        let mut child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(Stdio::null()).spawn().unwrap();
        let leash = Leash::on(&child).expect("a job of its own");
        assert!(child.try_wait().unwrap().is_none(), "it runs");
        drop(leash);
        // As if we had ended: nobody has to tell it.
        assert!((0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            child.try_wait().unwrap().is_some()
        }));
    }

    #[test]
    fn what_seven_zip_says_is_read() {
        let out = "7-Zip 26\r\n\r\nPath = x.wim\r\nType = wim\r\n\r\n----------\r\nPath = Trip\r\nFolder = +\r\nSize = 0\r\n\r\nPath = Trip\\ছবি ১.txt\r\nFolder = -\r\nSize = 30000\r\nAttributes = A\r\n\r\n";
        let all = items(out);
        assert_eq!(all.iter().map(|i| (i.name.as_str(), i.is_dir, i.size)).collect::<Vec<_>>(), [("Trip", true, 0), ("Trip/ছবি ১.txt", false, 30_000)]);
        assert!(items("nothing").is_empty());
    }

    #[test]
    fn why_it_failed_is_said_in_plain_words() {
        assert_eq!(why("ERROR: Wrong password : a.txt", true), Fail::WrongPassword);
        assert_eq!(why("Cannot open encrypted archive. Wrong password?", false), Fail::NeedsPassword);
        assert_eq!(why("\r\nERROR: Data Error : a\r\n", false), Fail::Other("Data Error : a".into()));
    }

    #[test]
    fn a_cabinet_made_by_windows_is_opened() {
        let dir = TestDir::new("cab");
        std::fs::write(dir.0.join("hello.txt"), "hello ".repeat(100)).unwrap();
        let made = Command::new("makecab").current_dir(&dir.0).args(["hello.txt", "x.cab"]).creation_flags(CREATE_NO_WINDOW).stdout(Stdio::null()).status().unwrap();
        assert!(made.success());
        let cab = dir.0.join("x.cab");
        assert!(archive::is_archive(&cab));
        assert_eq!(archive::list(&cab, None).unwrap()[0].name, "hello.txt");
        let to = dir.0.join("to");
        std::fs::create_dir(&to).unwrap();
        let got = archive::unpack(&cab, &to, None, None, &Progress::default()).unwrap();
        assert_eq!((got.clone(), std::fs::read_to_string(got).unwrap()), (to.join("hello.txt"), "hello ".repeat(100)));
    }

    #[test]
    fn seven_zips_own_types_come_out_as_they_were() {
        let Some(exe) = seven_zip() else { return println!("no 7-Zip on this PC: not tried") };
        let dir = TestDir::new("wim");
        let trip = dir.0.join("Trip");
        std::fs::create_dir(&trip).unwrap();
        std::fs::write(trip.join("ছবি ১.txt"), "hello ".repeat(5000)).unwrap();
        std::fs::write(trip.join("b.txt"), "b").unwrap();
        let make = |name: &str, more: &[&str]| {
            let made = Command::new(&exe).current_dir(&dir.0).arg("a").args(more).args([name, "Trip"]).creation_flags(CREATE_NO_WINDOW).stdout(Stdio::null()).status().unwrap();
            assert!(made.success(), "{name}");
            dir.0.join(name)
        };
        let wim = make("x.wim", &[]);
        assert!(archive::list(&wim, None).unwrap().iter().any(|i| i.name == "Trip/ছবি ১.txt" && i.size == 30_000));
        let to = dir.0.join("to");
        std::fs::create_dir(&to).unwrap();
        let p = Progress::default();
        let got = archive::unpack(&wim, &to, None, None, &p).unwrap();
        assert_eq!(std::fs::read_to_string(got.join("ছবি ১.txt")).unwrap(), "hello ".repeat(5000));
        let one = archive::unpack(&wim, &to, Some(&["Trip/b.txt".to_string()].into()), None, &Progress::default()).unwrap();
        assert!(one.join("b.txt").exists() && !one.join("ছবি ১.txt").exists(), "{one:?}");
        // Straight to this helper, to see that passwords reach it.
        let secret = make("s.7z", &["-psecret", "-mhe=on"]);
        let root = |n: &str| {
            let r = dir.0.join(n);
            std::fs::create_dir(&r).unwrap();
            r
        };
        assert_eq!(unpack(&secret, &root("r1"), None, None, &Progress::default()), Err(Fail::NeedsPassword));
        assert_eq!(unpack(&secret, &root("r2"), None, Some("no"), &Progress::default()), Err(Fail::WrongPassword));
        assert_eq!(unpack(&secret, &root("r3"), None, Some("secret"), &Progress::default()), Ok(()));
        assert!(dir.0.join("r3/Trip/b.txt").exists());
        let stopped = Progress { stop: true.into(), ..Progress::default() };
        assert_eq!(unpack(&secret, &root("r4"), None, Some("secret"), &stopped), Err(Fail::Cancelled));
    }
}
