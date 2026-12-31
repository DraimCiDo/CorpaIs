// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Carrying out what the user decided about an app: asking its windows to
//! close, and ending its processes.

use std::collections::HashSet;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible, PostMessageW, WM_CLOSE};
use windows::core::BOOL;

use super::calc::ProcId;
use super::sys::owner_pid;

/// Opens a process only if it is still the one that was meant: its number
/// may belong to another by now.
pub(super) fn open_same(id: ProcId, access: PROCESS_ACCESS_RIGHTS) -> Option<HANDLE> {
    let h = unsafe { OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, false, id.pid) }.ok()?;
    let mut t = [FILETIME::default(); 4];
    let [created, ended, kernel, user] = &mut t;
    let read = unsafe { GetProcessTimes(h, created, ended, kernel, user) }.is_ok();
    if read && (u64::from(t[0].dwHighDateTime) << 32 | u64::from(t[0].dwLowDateTime)) == id.create_time {
        return Some(h);
    }
    unsafe {
        let _ = CloseHandle(h);
    }
    None
}

/// Asks every visible window of these processes to close; the app can still
/// show its own "Save changes?". Returns how many were asked.
pub fn close(procs: &[ProcId]) -> usize {
    struct Search {
        pids: HashSet<u32>,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: the `Search` below, which outlives EnumWindows.
        let s = unsafe { &mut *(lp.0 as *mut Search) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() && s.pids.contains(&owner_pid(hwnd)) {
            s.found.push(hwnd);
        }
        BOOL(1)
    }
    let pids = procs.iter().filter(|id| open_same(**id, PROCESS_ACCESS_RIGHTS(0)).is_some_and(|h| unsafe { CloseHandle(h) }.is_ok())).map(|p| p.pid).collect();
    let mut s = Search { pids, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut s as isize));
    }
    s.found.iter().filter(|h| unsafe { PostMessageW(Some(**h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()).count()
}

/// Ends the processes that are still the ones that were meant. Returns how
/// many Windows let us end.
pub fn force(procs: &[ProcId]) -> usize {
    procs
        .iter()
        .filter(|id| {
            open_same(**id, PROCESS_TERMINATE).is_some_and(|h| unsafe {
                let ended = TerminateProcess(h, 1).is_ok();
                let _ = CloseHandle(h);
                ended
            })
        })
        .count()
}

/// Whether any of these processes is still running.
pub fn any_alive(procs: &[ProcId]) -> bool {
    procs.iter().any(|id| {
        open_same(*id, PROCESS_SYNCHRONIZE).is_some_and(|h| unsafe {
            let runs = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
            let _ = CloseHandle(h);
            runs
        })
    })
}

/// Has these stand still, or go on. Returns how many did.
pub fn pause(procs: &[ProcId], on: bool) -> usize {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }
    let me = std::process::id();
    let one = |id: &&ProcId| {
        let Some(h) = open_same(**id, PROCESS_SUSPEND_RESUME) else { return false };
        // SAFETY: the handle is open, and was opened for this.
        let done = unsafe { if on { NtSuspendProcess(h) } else { NtResumeProcess(h) } } >= 0;
        unsafe {
            let _ = CloseHandle(h);
        }
        done
    };
    // Who would let it go on again?
    procs.iter().filter(|id| id.pid != me).filter(one).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::ProcReader;
    use std::os::windows::process::CommandExt;

    /// A console program without a window, of our own.
    fn child() -> std::process::Child {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(std::process::Stdio::null()).spawn().unwrap()
    }

    #[test]
    fn a_process_stands_still_until_it_may_go_on() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(std::process::Stdio::null()).spawn().unwrap();
        let mut reader = crate::sys::ProcReader::default();
        let mut now = || reader.read().into_iter().find(|p| p.id.pid == c.id()).unwrap();
        let id = now().id;
        let running = now().paused;
        // One that waits stands still only once Windows has come by.
        let mut until = |paused: bool| (0..100).any(|_| { std::thread::sleep(std::time::Duration::from_millis(20)); now().paused == paused });
        let paused = (pause(&[id], true), until(true));
        let other = pause(&[ProcId { create_time: id.create_time + 1, ..id }], false);
        let gone_on = (pause(&[id], false), until(false));
        let (threads, handles) = (now().threads, now().handles);
        c.kill().unwrap();
        c.wait().unwrap();
        assert_eq!((running, paused, other, gone_on), (false, (1, true), 0, (1, true)));
        assert!(threads > 0 && handles > 0);
        let me = crate::sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == std::process::id()).unwrap().id;
        assert_eq!(pause(&[me], true), 0, "nobody would be there to undo it");
    }

    #[test]
    fn only_the_process_that_was_meant_is_ended() {
        let mut c = child();
        let id = ProcReader::default().read().into_iter().find(|p| p.id.pid == c.id()).expect("it runs").id;
        let other = ProcId { create_time: id.create_time + 1, ..id };
        assert_eq!((close(&[other]), force(&[other])), (0, 0), "the number was used again");
        assert!(c.try_wait().unwrap().is_none(), "still running");
        assert_eq!(close(&[id]), 0, "it has no window to ask");
        assert!(any_alive(&[id]) && !any_alive(&[other]));
        assert_eq!(force(&[id]), 1);
        assert_eq!(c.wait().unwrap().code(), Some(1));
        assert_eq!((force(&[id]), any_alive(&[id])), (0, false), "gone already");
    }
}
