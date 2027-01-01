// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Into the Recycle Bin in one step for each thing, however much is in it.
//! Windows' own engine looks at every file on the way, which takes minutes for
//! a large folder. But the bin of a drive is a folder of that drive: what is
//! deleted is moved there as `$R` and six letters, beside a small `$I` file
//! that says where it was. Then it is the bin's like all the rest: Windows
//! shows it, puts it back, and empties it. (Learned from RustyFiles, MIT.)
//!
//! Only where nothing can go otherwise than with Windows' engine: all that
//! isn't as simple as that is handed back, for that engine to do.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, GetDriveTypeW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, MOVE_FILE_FLAGS, MoveFileExW,
};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::UI::Shell::{SHELLSTATEA, SHGetSetSettings, SSF_NOCONFIRMRECYCLE};
use windows::core::HSTRING;

use super::archive::Progress;
use super::{folder, sizes};

const THREADS: usize = 8;
/// More folders than this in the bin take too long to add up.
const MOST: usize = 20_000;

/// What was moved into the bin: where it is there, and where it was.
pub type Binned = Vec<(PathBuf, PathBuf)>;

/// Moves these into the Recycle Bin. Answers with what was moved, and with the
/// rest, which is still where it was.
pub fn recycle(files: &[PathBuf], progress: &Progress) -> (Binned, Vec<PathBuf>) {
    match Bin::of(files) {
        Some(bin) => bin.take(files, progress),
        None => (Vec::new(), files.to_vec()),
    }
}

/// Puts things back where they were. Answers with what is wrong, when one isn't,
/// and with those that are.
pub fn put_back(all: &Binned) -> (Option<String>, Vec<PathBuf>) {
    // A folder before what was in it.
    let mut all: Vec<_> = all.iter().collect();
    all.sort_by_key(|(_, was)| was.components().count());
    let (mut back, mut failed) = (Vec::new(), Vec::new());
    for (now, was) in all {
        match move_there(now, was) {
            Ok(()) => {
                // What was said about it goes with it.
                let _ = info_of(now).map(std::fs::remove_file);
                back.push(was.clone());
            }
            Err(e) => failed.push((was, e.message())),
        }
    }
    refresh_icon();
    let why = failed.first().map(|(was, why)| {
        let name = was.file_name().unwrap_or_default().to_string_lossy();
        if failed.len() == 1 { crate::trf!("«{name}» остался в корзине: {why}", "“{name}” remains in the recycle bin: {why}") } else { crate::trf!("Осталось в корзине: {}. Первый — «{name}»: {why}", "Remaining in recycle bin: {}. First: “{name}”: {why}", failed.len()) }
    });
    (why, back)
}

/// Never over something, and never to another drive.
pub fn move_there(from: &Path, to: &Path) -> windows::core::Result<()> {
    let name = |p: &Path| HSTRING::from(folder::long(p).as_path());
    unsafe { MoveFileExW(&name(from), &name(to), MOVE_FILE_FLAGS(0)) }
}

/// The `$I` file of a `$R`.
fn info_of(item: &Path) -> Option<PathBuf> {
    Some(item.with_file_name(format!("$I{}", item.file_name()?.to_str()?.strip_prefix("$R")?)))
}

fn refresh_icon() {
    windows_core::link!("shell32.dll" "system" fn SHUpdateRecycleBinIcon());
    unsafe { SHUpdateRecycleBinIcon() };
}

/// This user's Recycle Bin on one drive.
struct Bin {
    dir: PathBuf,
    /// How much more it takes before Windows would throw older things out.
    room: u64,
}

impl Bin {
    /// None: these are for Windows' own engine.
    fn of(files: &[PathBuf]) -> Option<Bin> {
        const FIXED: u32 = 3;
        let root = drive_of(files.first()?)?;
        let top = root.join("$Recycle.Bin");
        let inside = |p: &Path| p.components().nth(2).is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
        if !files.iter().all(|f| drive_of(f).as_ref() == Some(&root) && f.file_name().is_some() && !inside(f)) {
            return None;
        }
        let drive = HSTRING::from(root.as_path());
        let mut system = [0u16; 16];
        unsafe { GetVolumeInformationW(&drive, None, None, None, None, Some(&mut system)) }.ok()?;
        if unsafe { GetDriveTypeW(&drive) } != FIXED || !system.starts_with(&[0x4E, 0x54, 0x46, 0x53, 0]) || asks_first() {
            return None;
        }
        let user = super::shell::user_sid()?;
        let dir = top.join(&user);
        // The one Windows made for this user, and not something in its place:
        // others may write into the drive too.
        let plain = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0);
        const WINDOWS: [&str; 2] = ["S-1-5-18", "S-1-5-32-544"];
        if !plain(&top) || !plain(&dir) || !owner_of(&dir).is_some_and(|o| o == user || WINDOWS.contains(&o.as_str())) {
            return None;
        }
        let room = most_in(&root)?.checked_sub(held_in(&dir)?)?;
        Some(Bin { dir, room })
    }

    fn take(&self, files: &[PathBuf], progress: &Progress) -> (Binned, Vec<PathBuf>) {
        progress.total.store(files.len() as u64, Ordering::Relaxed);
        let measured: Vec<Option<u64>> = files.iter().map(|f| simple(f, &progress.stop)).collect();
        if progress.stop.load(Ordering::Relaxed) {
            return (Vec::new(), files.to_vec());
        }
        if measured.iter().flatten().sum::<u64>() > self.room {
            return (Vec::new(), files.to_vec());
        }
        let next = AtomicUsize::new(0);
        let all = Mutex::new((Vec::new(), Vec::new()));
        let work = || {
            while let Some((file, size)) = files.iter().zip(&measured).nth(next.fetch_add(1, Ordering::Relaxed)) {
                let moved = size.filter(|_| !progress.stop.load(Ordering::Relaxed)).and_then(|size| self.put(file, size));
                progress.done.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut all) = all.lock() {
                    match moved {
                        Some(now) => all.0.push((now, file.clone())),
                        None => all.1.push(file.clone()),
                    }
                }
            }
        };
        // A few are done before the threads are there.
        let threads = if files.len() < 32 { 1 } else { THREADS };
        std::thread::scope(|s| (0..threads).for_each(|_| drop(s.spawn(work))));
        refresh_icon();
        all.into_inner().unwrap_or_default()
    }

    /// Moves one. None: it is where it was.
    fn put(&self, file: &Path, size: u64) -> Option<PathBuf> {
        const TRIES: usize = 8;
        let end = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let end = end.trim_end_matches(['.', ' ']);
        for _ in 0..TRIES {
            let six = six_letters();
            let (item, info) = (self.dir.join(format!("$R{six}{end}")), self.dir.join(format!("$I{six}{end}")));
            // First what is said about it: a file in the bin without that is lost.
            let Ok(mut about) = std::fs::File::create_new(&info) else { continue };
            let written = about.write_all(&info_bytes(size, now(), file));
            drop(about);
            if written.is_ok() && move_there(file, &item).is_ok() {
                return Some(item);
            }
            let _ = std::fs::remove_file(&info);
            // Taken by another one, or can it not be moved at all?
            if std::fs::symlink_metadata(&item).is_err() {
                return None;
            }
        }
        None
    }
}

/// `C:\`, of a plain path on a drive.
fn drive_of(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    let (Component::Prefix(p), Component::RootDir) = (parts.next()?, parts.next()?) else { return None };
    match p.kind() {
        // No way that leads up again on the way.
        Prefix::Disk(letter) if parts.all(|c| matches!(c, Component::Normal(_))) => Some(format!("{}:\\", letter.to_ascii_uppercase() as char).into()),
        _ => None,
    }
}

/// How large it is, if it can simply be moved. What Windows guards or marks,
/// links, and what is only in the cloud are for its own engine.
fn simple(file: &Path, stop: &AtomicBool) -> Option<u64> {
    let marks = (FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT).0;
    let about = std::fs::symlink_metadata(folder::long(file)).ok()?;
    if about.file_attributes() & marks != 0 {
        return None;
    }
    let size = sizes::of(file, stop).ok()?;
    (size.away == 0 && size.closed == 0).then_some(size.bytes)
}

/// What the `$I` file says: the second version of it, since Windows 10.
fn info_bytes(size: u64, when: u64, was: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = was.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).chain([0]).collect();
    let head = [2, size, when].into_iter().flat_map(u64::to_le_bytes);
    head.chain((path.len() as u32).to_le_bytes()).chain(path.iter().flat_map(|c| c.to_le_bytes())).collect()
}

fn now() -> u64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
}

/// Six letters by chance, of those Windows takes.
fn six_letters() -> String {
    const LETTERS: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut n = RandomState::new().build_hasher().finish();
    std::iter::repeat_with(|| {
        let c = LETTERS[(n % 36) as usize] as char;
        n /= 36;
        c
    })
    .take(6)
    .collect()
}

/// How much is in a bin now.
fn held_in(dir: &Path) -> Option<u64> {
    let list = folder::read(dir).ok()?;
    let mut sum = 0u64;
    let mut folders: HashMap<&str, bool> = HashMap::new();
    for e in &list.entries {
        let name = list.name(e);
        match (name.get(..2), e.is_dir()) {
            (Some("$R"), true) => *folders.entry(&name[2..]).or_default() = true,
            (Some("$R"), false) => sum += e.size,
            _ => {}
        }
    }
    if folders.len() > MOST {
        return None;
    }
    for name in folders.keys() {
        sum = sum.saturating_add(said_of(dir, name)?);
    }
    Some(sum)
}

/// How large a folder in the bin is, as was written down when it came. One that
/// was taken out meanwhile counts nothing; None: it is there and nothing says how
/// large it is, so Windows has to count.
fn said_of(dir: &Path, name: &str) -> Option<u64> {
    let mut head = [0u8; 16];
    match std::fs::File::open(dir.join(format!("$I{name}"))) {
        Ok(mut about) => about.read_exact(&mut head).ok()?,
        Err(_) if std::fs::symlink_metadata(dir.join(format!("$R{name}"))).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) => return Some(0),
        Err(_) => return None,
    }
    Some(u64::from_le_bytes(head[8..].try_into().ok()?))
}

/// Whether deleting these would be for good: the user has switched the bin off,
/// the drive has none, or they are more than it holds. Windows itself asks only
/// when it is told to ask before every delete.
pub fn loses(files: &[PathBuf], stop: &AtomicBool) -> bool {
    const FIXED: u32 = 3;
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|root| number(*root, RULES, "NoRecycleFiles").is_some_and(|v| v != 0)) {
        return true;
    }
    let mut by_drive: HashMap<PathBuf, Vec<&PathBuf>> = HashMap::new();
    for f in files {
        let Some(root) = drive_of(f) else { return true };
        by_drive.entry(root).or_default().push(f);
    }
    by_drive.iter().any(|(root, files)| {
        if unsafe { GetDriveTypeW(&HSTRING::from(root.as_path())) } != FIXED {
            return true;
        }
        let Some(key) = key_of(root) else { return false };
        // Nothing is said of a drive whose bin was never changed: then it is on.
        if is_off(&key) {
            return true;
        }
        let Some(most) = number(HKEY_CURRENT_USER, &key, "MaxCapacity") else { return false };
        let mut sum = 0u64;
        files.iter().any(|f| {
            sum = sum.saturating_add(sizes::of(f, stop).map_or(0, |s| s.bytes));
            sum > u64::from(most) << 20
        })
    })
}

/// Tests may use the bin's folder also where the user has switched it off.
fn is_off(key: &str) -> bool {
    let off = number(HKEY_CURRENT_USER, key, "NukeOnDelete").is_some_and(|v| v != 0);
    off && !(cfg!(test) && std::env::var_os("CORPAIS_TEST_BIN").is_some())
}

/// Whether tests can put things into the bin here.
#[cfg(test)]
pub fn is_there_for_tests() -> bool {
    let there = !loses(&[std::env::temp_dir()], &AtomicBool::new(true));
    if !there {
        println!("корзина выключена: не проверено");
    }
    there
}

const RULES: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

fn number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (mut value, mut len) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut len)) }.ok().ok()?;
    Some(value)
}

/// How much the bin of a drive may hold. None: nothing goes there, or nobody
/// has said.
fn most_in(root: &Path) -> Option<u64> {
    let key = key_of(root)?;
    // Windows writes both down together.
    number(HKEY_CURRENT_USER, &key, "NukeOnDelete")?;
    if is_off(&key) {
        return None;
    }
    Some(u64::from(number(HKEY_CURRENT_USER, &key, "MaxCapacity")?) << 20)
}

/// Where Windows keeps what the user has set for the bin of a drive.
fn key_of(root: &Path) -> Option<String> {
    let mut name = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(root), &mut name) }.ok()?;
    let name = String::from_utf16_lossy(&name);
    let id = &name[name.find('{')?..=name.find('}')?];
    Some(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}"))
}

/// Whether the user, or whoever looks after this PC, wants to be asked before
/// something goes into the bin, or wants nothing in it.
fn asks_first() -> bool {
    let ruled = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|root| ["NoRecycleFiles", "ConfirmFileDelete"].iter().any(|n| number(*root, RULES, n).is_some_and(|v| v != 0)));
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_NOCONFIRMRECYCLE, false) };
    // The third of its bits: fNoConfirmRecycle.
    ruled || state._bitfield1 & 4 == 0
}

fn owner_of(path: &Path) -> Option<String> {
    unsafe {
        let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        GetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, &mut all).ok().ok()?;
        let text = super::shell::sid_text(owner);
        LocalFree(Some(HLOCAL(all.0)));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_folder_goes_into_the_bin_whole_and_comes_back() {
        if !is_there_for_tests() {
            return;
        }
        let dir = TestDir::new("bin");
        let (a, b) = (dir.0.join("ছবি.old"), dir.0.join("b.txt"));
        std::fs::create_dir_all(a.join("deep")).unwrap();
        std::fs::write(a.join("deep/1.txt"), "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        let (binned, rest) = recycle(&[a.clone(), b.clone(), dir.0.join("none")], &Progress::default());
        assert_eq!((binned.len(), rest), (2, vec![dir.0.join("none")]));
        assert!(!a.exists() && !b.exists());
        let of_b = binned.iter().find(|(_, was)| *was == b).unwrap();
        let name = of_b.0.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("$R") && name.ends_with(".txt") && name.len() == 12, "{name}");
        let info = std::fs::read(info_of(&of_b.0).unwrap()).unwrap();
        assert_eq!((info[0], info[8], info.len()), (2, 3, 28 + (b.as_os_str().len() + 1) * 2));
        // Something took its place meanwhile: it stays in the bin.
        std::fs::write(&b, "new").unwrap();
        let (why, back) = put_back(&binned);
        let why = why.unwrap();
        assert_eq!(back, [a.clone()], "only the one that is");
        assert!(why.contains("b.txt") && std::fs::read_to_string(&b).unwrap() == "new" && of_b.0.exists(), "{why}");
        assert_eq!(std::fs::read_to_string(a.join("deep/1.txt")).unwrap(), "one");
        std::fs::remove_file(&b).unwrap();
        assert_eq!(put_back(&vec![of_b.clone()]).0, None);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "two");
        assert!(binned.iter().all(|(now, _)| !now.exists() && !info_of(now).unwrap().exists()), "nothing of it is left there");
    }

    /// Windows itself knows what we put into its bin, and puts it back:
    /// cargo test live_windows_knows -- --ignored
    #[test]
    #[ignore]
    fn live_windows_knows_what_is_in_its_bin() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = TestDir::new("bin-windows");
        let (file, folder) = (dir.0.join("ছবি one.txt"), dir.0.join("two"));
        std::fs::write(&file, "one").unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("in it.txt"), "two").unwrap();
        assert_eq!(recycle(&[file.clone(), folder.clone()], &Progress::default()).0.len(), 2);
        let script = "$n = 0; foreach ($i in (New-Object -ComObject Shell.Application).NameSpace(10).Items()) { if ($i.ExtendedProperty('System.Recycle.DeletedFrom') -eq $env:CORPAIS_BIN) { $n++; $i.InvokeVerb('undelete') } }; exit $n";
        let status = std::process::Command::new("powershell").args(["-NoProfile", "-Command", script]).env("CORPAIS_BIN", &dir.0).creation_flags(CREATE_NO_WINDOW).status().unwrap();
        assert_eq!(status.code(), Some(2));
        assert_eq!((std::fs::read_to_string(&file).unwrap(), std::fs::read_to_string(folder.join("in it.txt")).unwrap()), ("one".into(), "two".into()));
    }

    #[test]
    fn what_was_taken_out_of_the_bin_meanwhile_counts_nothing() {
        let dir = TestDir::new("bin-said");
        assert_eq!(said_of(&dir.0, "GONE01"), Some(0));
        std::fs::create_dir(dir.0.join("$RTHERE1")).unwrap();
        assert_eq!((said_of(&dir.0, "THERE1"), held_in(&dir.0)), (None, None), "nobody knows how large it is");
        std::fs::write(dir.0.join("$ITHERE1"), info_bytes(77, 1, Path::new(r"C:\a"))).unwrap();
        assert_eq!((said_of(&dir.0, "THERE1"), held_in(&dir.0)), (Some(77), Some(77)));
        std::fs::write(dir.0.join("$ITHERE1"), "short").unwrap();
        assert_eq!(said_of(&dir.0, "THERE1"), None);
    }

    #[test]
    fn many_files_go_side_by_side() {
        if !is_there_for_tests() {
            return;
        }
        let dir = TestDir::new("bin-many");
        let files: Vec<PathBuf> = (0..200).map(|i| dir.0.join(format!("{i}.txt"))).collect();
        files.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        let (binned, rest) = recycle(&files, &Progress::default());
        assert_eq!((binned.len(), rest.len(), files.iter().filter(|f| f.exists()).count()), (200, 0, 0));
        assert_eq!((put_back(&binned).0, files.iter().filter(|f| f.exists()).count()), (None, 200));
    }

    #[test]
    fn what_isnt_simple_is_left_to_windows() {
        let dir = TestDir::new("bin-left");
        let (file, guarded) = (dir.0.join("a.txt"), dir.0.join("guarded.txt"));
        std::fs::write(&file, "a").unwrap();
        std::fs::write(&guarded, "b").unwrap();
        let mut marks = std::fs::metadata(&guarded).unwrap().permissions();
        marks.set_readonly(true);
        std::fs::set_permissions(&guarded, marks.clone()).unwrap();
        let left = |files: &[PathBuf]| recycle(files, &Progress::default()) == (Vec::new(), files.to_vec());
        assert!(left(&[guarded.clone()]));
        #[allow(clippy::permissions_set_readonly_false)]
        marks.set_readonly(false);
        std::fs::set_permissions(&guarded, marks).unwrap();
        let drive = drive_of(&file).unwrap();
        for other in [drive.clone(), PathBuf::from(r"\\server\share\a.txt"), "a.txt".into(), drive.join("$recycle.bin").join("x"), dir.0.join("..").join("a.txt")] {
            assert!(left(&[file.clone(), other.clone()]), "{}", other.display());
        }
        assert!(left(&[]) && file.exists());
        // One that is open can't be moved.
        let held = std::fs::File::open(&file).unwrap();
        use std::os::windows::fs::OpenOptionsExt;
        let tight = std::fs::File::options().read(true).share_mode(1).open(&file).unwrap();
        drop(held);
        assert!(left(&[file.clone()]) && file.exists());
        drop(tight);
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(recycle(&[file.clone()], &stopped), (Vec::new(), vec![file]));
    }
}
