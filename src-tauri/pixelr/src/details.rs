// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! More about one process than the list says, and changing how much of the PC
//! it may take.

use std::ffi::c_void;

use serde::{Deserialize, Serialize};

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::Security::{GetTokenInformation, LookupAccountSidW, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, GetProcessAffinityMask, GetProcessInformation, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
    OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, ProcessPowerThrottling, SetPriorityClass, SetProcessAffinityMask, SetProcessInformation,
};
use windows::core::{PWSTR, Result};

use super::calc::ProcId;
use super::endtask::open_same;

/// How early a process gets its turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Idle,
    Below,
    Normal,
    Above,
    High,
}

pub const PRIORITIES: [(Priority, &str); 5] =
    [(Priority::Idle, "Lowest"), (Priority::Below, "Low"), (Priority::Normal, "Normal"), (Priority::Above, "Raised"), (Priority::High, "High")];

impl Priority {
    fn class(self) -> PROCESS_CREATION_FLAGS {
        match self {
            Priority::Idle => IDLE_PRIORITY_CLASS,
            Priority::Below => BELOW_NORMAL_PRIORITY_CLASS,
            Priority::Normal => NORMAL_PRIORITY_CLASS,
            Priority::Above => ABOVE_NORMAL_PRIORITY_CLASS,
            Priority::High => HIGH_PRIORITY_CLASS,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Details {
    pub command: Option<String>,
    pub user: Option<String>,
    pub priority: Option<Priority>,
    /// Windows' Efficiency mode: it runs slower and saves power.
    pub efficient: bool,
    /// The processors it may run on, and those there are: a bit for each.
    pub cores: Option<(usize, usize)>,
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

pub fn read(pid: u32) -> Details {
    let Ok(process) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.map(Owned) else { return Details::default() };
    let class = unsafe { GetPriorityClass(process.0) };
    Details {
        command: command_of(&process),
        user: user_of(&process),
        priority: PRIORITIES.iter().map(|p| p.0).find(|p| p.class().0 == class),
        efficient: is_efficient(&process),
        cores: cores_of(&process),
    }
}

/// The command it was started with.
fn command_of(process: &Owned) -> Option<String> {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(process: HANDLE, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    }
    /// ProcessCommandLineInformation: a UNICODE_STRING, then its text.
    const COMMAND: i32 = 60;
    let mut buf = vec![0u64; 8 * 1024 + 2];
    let mut needed = 0;
    if unsafe { NtQueryInformationProcess(process.0, COMMAND, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut needed) } < 0 {
        return None;
    }
    // SAFETY: the text lies in `buf`, which Windows filled.
    let s = unsafe { &*buf.as_ptr().cast::<windows::Win32::Foundation::UNICODE_STRING>() };
    if s.Buffer.is_null() {
        return None;
    }
    let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s.Buffer.0, s.Length as usize / 2) });
    (!text.trim().is_empty()).then_some(text)
}

fn user_of(process: &Owned) -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process.0, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned(token);
        let mut buf = [0u64; 64];
        let mut len = 0;
        GetTokenInformation(token.0, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len).ok()?;
        let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
        let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
        LookupAccountSidW(None, sid, Some(PWSTR(name.as_mut_ptr())), &mut n, Some(PWSTR(domain.as_mut_ptr())), &mut d, &mut SID_NAME_USE::default()).ok()?;
        Some(String::from_utf16_lossy(&name[..n as usize]))
    }
}

fn is_efficient(process: &Owned) -> bool {
    let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
    let read = unsafe { GetProcessInformation(process.0, ProcessPowerThrottling, (&raw mut s).cast(), size_of_val(&s) as u32) };
    read.is_ok() && s.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0
}

fn cores_of(process: &Owned) -> Option<(usize, usize)> {
    let (mut own, mut all) = (0, 0);
    unsafe { GetProcessAffinityMask(process.0, &mut own, &mut all) }.ok()?;
    // Both are nothing for one that runs on more than 64 processors.
    (own != 0).then_some((own, all))
}

/// Lets a process run only on the processors whose bit is set.
pub fn set_cores(id: ProcId, cores: usize) -> Result<()> {
    let process = to_change(id)?;
    unsafe { SetProcessAffinityMask(process.0, cores) }
}

/// Opens the very process that was meant: its number may be another's by now.
fn to_change(id: ProcId) -> Result<Owned> {
    open_same(id, PROCESS_SET_INFORMATION).map(Owned).ok_or_else(|| windows::core::Error::from_hresult(ERROR_ACCESS_DENIED.to_hresult()))
}

pub fn set_priority(id: ProcId, p: Priority) -> Result<()> {
    let process = to_change(id)?;
    unsafe { SetPriorityClass(process.0, p.class()) }
}

/// Efficiency mode, as Windows' own Task Manager sets it: slow, and last in turn.
pub fn set_efficient(id: ProcId, on: bool) -> Result<()> {
    let process = to_change(id)?;
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: if on { speed } else { 0 }, StateMask: if on { speed } else { 0 } };
    unsafe {
        SetProcessInformation(process.0, ProcessPowerThrottling, (&raw const s).cast(), size_of_val(&s) as u32)?;
        SetPriorityClass(process.0, if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn a_process_of_ours_is_known_and_can_be_slowed_down() {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW).stdout(std::process::Stdio::null()).spawn().unwrap();
        let d = read(c.id());
        let after = {
            let id = crate::sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == c.id()).unwrap().id;
            set_priority(id, Priority::Below).unwrap();
            let low = read(c.id());
            set_efficient(id, true).unwrap();
            let slow = read(c.id());
            set_efficient(id, false).unwrap();
            (low.priority, slow.efficient, slow.priority, read(c.id()))
        };
        c.kill().unwrap();
        c.wait().unwrap();
        assert!(d.command.as_deref().is_some_and(|c| c.contains("-n 60 127.0.0.1")), "{d:?}");
        assert_eq!(d.user.map(|u| u.to_lowercase()), std::env::var("USERNAME").ok().map(|u| u.to_lowercase()));
        assert!(!d.efficient);
        assert_eq!((after.0, after.1, after.2), (Some(Priority::Below), true, Some(Priority::Idle)));
        assert_eq!((after.3.efficient, after.3.priority), (false, Some(Priority::Normal)));
    }

    #[test]
    fn a_number_that_was_used_again_is_left_alone() {
        let mine = crate::sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == std::process::id()).unwrap().id;
        let other = ProcId { create_time: mine.create_time + 1, ..mine };
        assert!(set_priority(other, Priority::Normal).is_err() && set_efficient(other, false).is_err());
        assert!(set_priority(mine, Priority::Normal).is_ok());
    }

    #[test]
    fn one_that_cant_be_opened_is_simply_unknown() {
        assert_eq!(read(u32::MAX - 3), Details::default());
        assert!(set_priority(ProcId { pid: 4, create_time: 0 }, Priority::High).is_err(), "Windows' own");
    }
}
