// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! The threads of a process, and the libraries it has loaded.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows::Win32::System::ProcessStatus::{K32EnumProcessModulesEx, K32GetModuleFileNameExW, K32GetModuleInformation, LIST_MODULES_ALL, MODULEINFO};
use windows::Win32::System::Threading::{OpenProcess, OpenThread, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ, THREAD_QUERY_INFORMATION};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Thread {
    pub id: u32,
    /// What it has computed since it started, in 100 ns.
    pub cpu: u64,
    pub priority: i32,
    pub state: &'static str,
    /// The library its work begins in. None: Windows doesn't let us see.
    pub from: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Module {
    pub path: String,
    pub base: usize,
    pub size: usize,
}

/// One thread as Windows lists it, behind the process it belongs to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Raw {
    pub id: u32,
    pub cpu: u64,
    pub priority: i32,
    pub state: u32,
    pub waits_for: u32,
}

/// KTHREAD_STATE and KWAIT_REASON, as far as they mean something to somebody.
pub const PAUSED: &str = "Остановлен";

pub fn state_of(state: u32, waits_for: u32) -> &'static str {
    const RUNNING: u32 = 2;
    const WAITING: u32 = 5;
    match (state, waits_for) {
        (RUNNING, _) => "Работает",
        (WAITING, 5 | 12) => PAUSED,
        (WAITING, _) => "Ждёт",
        (4, _) => "Завершён",
        _ => "Готов",
    }
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The libraries of a process, with where they lie in its memory. None: Windows
/// doesn't let us look.
pub fn modules(pid: u32) -> Option<Vec<Module>> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }.map(Owned).ok()?;
    let mut all = vec![HMODULE::default(); 2048];
    let mut needed = 0u32;
    if !unsafe { K32EnumProcessModulesEx(process.0, all.as_mut_ptr(), size_of_val(&all[..]) as u32, &mut needed, LIST_MODULES_ALL.0) }.as_bool() {
        return None;
    }
    all.truncate(needed as usize / size_of::<HMODULE>());
    let mut buf = [0u16; 1024];
    let found = all.iter().filter_map(|m| {
        let n = unsafe { K32GetModuleFileNameExW(Some(process.0), Some(*m), &mut buf) } as usize;
        let mut info = MODULEINFO::default();
        let known = unsafe { K32GetModuleInformation(process.0, *m, &mut info, size_of::<MODULEINFO>() as u32) }.as_bool();
        (n > 0 && n < buf.len() && known).then(|| Module { path: String::from_utf16_lossy(&buf[..n]), base: info.lpBaseOfDll as usize, size: info.SizeOfImage as usize })
    });
    Some(found.collect())
}

/// Where a thread's own work begins.
fn start_of(thread: u32) -> Option<usize> {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtQueryInformationThread(thread: HANDLE, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    }
    /// ThreadQuerySetWin32StartAddress
    const START: i32 = 9;
    let thread = unsafe { OpenThread(THREAD_QUERY_INFORMATION, false, thread) }.map(Owned).ok()?;
    let (mut at, mut needed) = (0usize, 0u32);
    let read = unsafe { NtQueryInformationThread(thread.0, START, (&raw mut at).cast(), size_of::<usize>() as u32, &mut needed) };
    (read >= 0 && at != 0).then_some(at)
}

/// The name of the library an address lies in.
fn library_at(modules: &[Module], at: usize) -> Option<String> {
    let m = modules.iter().find(|m| (m.base..m.base + m.size).contains(&at))?;
    Some(m.path.rsplit('\\').next().unwrap_or(&m.path).to_string())
}

/// The threads of a process, the busiest first.
pub fn threads(pid: u32, modules: &[Module]) -> Vec<Thread> {
    let mut all: Vec<Thread> = super::sys::ProcReader::default()
        .threads_of(pid)
        .into_iter()
        .map(|r| Thread { id: r.id, cpu: r.cpu, priority: r.priority, state: state_of(r.state, r.waits_for), from: start_of(r.id).and_then(|at| library_at(modules, at)) })
        .collect();
    all.sort_by_key(|t| (std::cmp::Reverse(t.cpu), t.id));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_threads_and_libraries_are_found() {
        let (tell, told) = std::sync::mpsc::channel::<()>();
        let waits = std::thread::spawn(move || { let _ = told.recv(); });
        let pid = std::process::id();
        let modules = modules(pid).unwrap();
        assert!(modules.iter().any(|m| m.path.to_lowercase().ends_with(r"\ntdll.dll")));
        let me = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let threads = threads(pid, &modules);
        assert!(threads.len() >= 2 && threads.iter().any(|t| t.id == me), "{threads:?}");
        assert!(threads.iter().any(|t| t.state == "Ждёт") && threads.iter().any(|t| t.from.is_some()));
        drop(tell);
        waits.join().unwrap();
        assert!(super::threads(u32::MAX - 3, &[]).is_empty() && super::modules(4).is_none());
    }

    #[test]
    fn an_address_belongs_to_the_library_around_it() {
        let m = |path: &str, base, size| Module { path: path.into(), base, size };
        let all = [m(r"C:\a\one.dll", 100, 50), m("two.dll", 200, 10)];
        assert_eq!([99, 100, 149, 150, 209].map(|at| library_at(&all, at)), [None, Some("one.dll".into()), Some("one.dll".into()), None, Some("two.dll".into())]);
        assert_eq!([state_of(2, 0), state_of(5, 5), state_of(5, 13), state_of(1, 0)], ["Работает", "Остановлен", "Ждёт", "Готов"]);
    }
}
