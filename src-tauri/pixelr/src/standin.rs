// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What Windows starts in Task Manager's place, for everybody on this PC and
//! sometimes as administrator. So it has to lie where only an administrator can
//! write, in Program Files: any program could put something else in the place of
//! a file in the user's own folders. It is a copy of CorpaIs that only leads on
//! to the user's own one, and that never with more rights than the user has. When
//! there is nobody to lead on to, Windows' own Task Manager comes.

use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ELEVATION_TYPE, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull, TokenPrimary};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::Debug::{DebugActiveProcessStop, DebugSetProcessKillOnExit};
use windows::Win32::System::Threading::{
    CREATE_PROCESS_LOGON_FLAGS, CreateProcessWithTokenW, GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::instead::same;

/// Started by Windows instead of Task Manager; its own arguments follow.
pub const STAND_IN: &str = "--stand-in";

/// Where the copy lies.
pub fn guarded() -> Option<&'static Path> {
    static AT: OnceLock<Option<PathBuf>> = OnceLock::new();
    AT.get_or_init(|| {
        // SAFETY: the text is given back once it was read.
        unsafe {
            let text = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
            let path = text.to_string().ok().map(|t| PathBuf::from(t).join(r"CorpaIs\corpais-taskmgr.exe"));
            CoTaskMemFree(Some(text.0.cast()));
            path
        }
    })
    .as_deref()
}

/// Whether this is that copy.
pub fn is_it(exe: &Path) -> bool {
    guarded().is_some_and(|g| same(g, exe))
}

/// This very program's file, held so that nobody can change or move it. Windows
/// says where the file that runs is now, also when it was renamed meanwhile and
/// another one lies in its place.
fn own_file() -> io::Result<(File, PathBuf)> {
    let runs = || crate::sys::exe_path(std::process::id()).map(PathBuf::from).ok_or(io::ErrorKind::NotFound);
    let at = runs()?;
    let file = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(&at)?;
    if runs()? == at { Ok((file, at)) } else { Err(io::Error::other("the program was moved meanwhile")) }
}

/// Puts a copy of this program there, as administrator: all of it is there
/// before an older one is touched.
pub fn put() -> io::Result<PathBuf> {
    let to = guarded().ok_or(io::ErrorKind::NotFound)?.to_path_buf();
    let (mut file, at) = own_file()?;
    if same(&at, &to) {
        return Ok(to);
    }
    let dir = to.parent().ok_or(io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let new = dir.join("corpais-taskmgr.new");
    io::copy(&mut file, &mut File::create(&new)?)?;
    // One that runs can't be written over, but it can be renamed.
    let old = dir.join("corpais-taskmgr.old");
    let _ = std::fs::remove_file(&old);
    if to.exists() {
        std::fs::rename(&to, &old)?;
    }
    if let Err(e) = std::fs::rename(&new, &to) {
        // Windows starts what is called like this, for everybody: it has to be there.
        let _ = std::fs::rename(&old, &to);
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    Ok(to)
}

/// Takes it away again, by name, and the folder when nothing else is in it.
pub fn take_away() {
    let Some(at) = guarded() else { return };
    // One that was just told to end needs a moment for that.
    for _ in 0..50 {
        for name in ["corpais-taskmgr.exe", "corpais-taskmgr.new", "corpais-taskmgr.old"] {
            let _ = std::fs::remove_file(at.with_file_name(name));
        }
        if !at.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if let Some(dir) = at.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// What the user's own program is asked for.
const TASKS: &str = "--action taskmgr";

/// What Windows' call comes to.
pub fn lead_on() {
    let own = crate::instead::own_program().filter(|p| !is_it(p) && p.is_file());
    let begun = own.ok_or_else(|| io::ErrorKind::NotFound.into()).and_then(|own| {
        if is_raised().unwrap_or(true) {
            // Whatever the user's folders and settings say is only done with the user's rights.
            as_the_desktop(&own, TASKS)
        } else {
            std::process::Command::new(own).args(TASKS.split(' ')).spawn().map(drop)
        }
    });
    if let Err(e) = begun {
        crate::log::debug(&format!("Task Manager wasn't led on: {e}"));
        let _ = windows_own();
    }
}

/// Windows' own Task Manager, also while something stands in for it: a program
/// that begins under a debugger is taken as it is. It is let go at once.
pub fn windows_own() -> io::Result<u32> {
    const DEBUG_ONLY_THIS_PROCESS: u32 = 2;
    let mut own = std::process::Command::new(Path::new(&crate::sys::windows_dir()).join(r"System32\taskmgr.exe"));
    own.creation_flags(DEBUG_ONLY_THIS_PROCESS);
    if !is_raised().unwrap_or(false) {
        // It would ask to be administrator, and only a prompt can grant that.
        own.env("__COMPAT_LAYER", "RunAsInvoker");
    }
    let pid = own.spawn()?.id();
    unsafe { DebugSetProcessKillOnExit(false).and_then(|()| DebugActiveProcessStop(pid)) }.map_err(|e| io::Error::other(e.message()))?;
    Ok(pid)
}

/// Whether Windows has asked for this program to be an administrator.
fn is_raised() -> windows::core::Result<bool> {
    // SAFETY: the token is closed, and the answer has the size that is told.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let (mut kind, mut len) = (TOKEN_ELEVATION_TYPE::default(), 0);
        let done = GetTokenInformation(token, TokenElevationType, Some((&raw mut kind).cast()), size_of_val(&kind) as u32, &mut len);
        let _ = CloseHandle(token);
        done.map(|()| kind == TokenElevationTypeFull)
    }
}

/// Windows has started us as administrator; the user's own program doesn't get
/// that: it is started with the rights the desktop has, and `args` as they are.
pub fn as_the_desktop(exe: &Path, args: &str) -> io::Result<()> {
    struct Closed(HANDLE);
    impl Drop for Closed {
        fn drop(&mut self) {
            // SAFETY: ours, and closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let other = |e: windows::core::Error| io::Error::other(e.message());
    // SAFETY: every handle is closed by `Closed`, and the texts live until the end.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        if pid == 0 {
            return Err(io::Error::other("there is no desktop"));
        }
        let desktop = Closed(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(other)?);
        let mut theirs = HANDLE::default();
        OpenProcessToken(desktop.0, TOKEN_DUPLICATE | TOKEN_QUERY, &mut theirs).map_err(other)?;
        let theirs = Closed(theirs);
        // A desktop that is administrator itself has no fewer rights to give.
        let (mut kind, mut len) = (TOKEN_ELEVATION_TYPE::default(), 0);
        GetTokenInformation(theirs.0, TokenElevationType, Some((&raw mut kind).cast()), size_of_val(&kind) as u32, &mut len).map_err(other)?;
        if kind == TokenElevationTypeFull {
            return std::process::Command::new(exe).args(args.split(' ')).spawn().map(drop);
        }
        let mut same_rights = HANDLE::default();
        DuplicateTokenEx(theirs.0, TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID, None, SecurityImpersonation, TokenPrimary, &mut same_rights).map_err(other)?;
        let same_rights = Closed(same_rights);
        let program = HSTRING::from(exe);
        let mut line: Vec<u16> = format!("\"{}\" {args}", exe.display()).encode_utf16().chain([0]).collect();
        let begin = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessWithTokenW(same_rights.0, CREATE_PROCESS_LOGON_FLAGS(0), PCWSTR(program.as_ptr()), Some(PWSTR(line.as_mut_ptr())), PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &begin, &mut made).map_err(other)?;
        drop((Closed(made.hProcess), Closed(made.hThread)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_copied_is_the_program_that_runs() {
        let (mut file, at) = own_file().unwrap();
        assert!(same(&at, &std::env::current_exe().unwrap()));
        let mut begin = [0; 2];
        io::Read::read_exact(&mut file, &mut begin).unwrap();
        assert_eq!(&begin, b"MZ");
        assert!(File::options().write(true).open(&at).is_err(), "nobody can change it meanwhile");
    }

    #[test]
    fn it_lies_where_only_an_administrator_can_write() {
        let at = guarded().unwrap();
        assert!(at.is_absolute() && at.ends_with(r"CorpaIs\corpais-taskmgr.exe"));
        // Tests don't run as administrator: a file can't be made there.
        let folder = at.parent().unwrap().parent().unwrap();
        if !crate::is_admin() {
            assert!(std::fs::File::create_new(folder.join(format!("CorpaIs test {}", std::process::id()))).is_err());
        }
        assert!(is_it(at) && !is_it(&std::env::current_exe().unwrap()));
    }

    /// Opens Windows' own Task Manager for a moment: --ignored
    #[test]
    #[ignore]
    fn live_windows_own() {
        let pid = windows_own().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let path = crate::sys::exe_path(pid);
        println!("{path:?}");
        let _ = std::process::Command::new("taskkill").args(["/f", "/pid", &pid.to_string()]).output();
        assert!(path.is_some_and(|p| p.to_lowercase().ends_with("taskmgr.exe")));
    }
}
