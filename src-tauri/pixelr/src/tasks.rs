// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What Windows starts by itself at a time or on an occasion: the tasks of its
//! scheduler, starting one now, and switching it off or on.

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_ENUM_HIDDEN, TASK_LOGON_INTERACTIVE_TOKEN, TASK_STATE_DISABLED, TASK_STATE_RUNNING, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface, Result};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Task {
    /// `\Folder\Name`: what tells it from the others.
    pub path: String,
    pub on: bool,
    pub runs: bool,
    /// Minutes since 1970, by the clock on the wall.
    pub last: Option<i64>,
    pub next: Option<i64>,
    /// What the program said when it ended; 0 is well.
    pub result: i32,
    pub program: Option<String>,
}

impl Task {
    pub fn name(&self) -> &str {
        self.path.rsplit('\\').next().unwrap_or_default()
    }

    /// It came with Windows.
    pub fn is_windows(&self) -> bool {
        self.path.starts_with(r"\Microsoft\Windows\")
    }
}

fn service() -> Result<ITaskService> {
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
        let none = VARIANT::default();
        s.Connect(&none, &none, &none, &none)?;
        Ok(s)
    }
}

/// Minutes since 1970, from days since the end of 1899.
fn minutes(days: f64) -> Option<i64> {
    const DAYS_TO_1970: f64 = 25569.0;
    /// One that never ran did so in 1999, says Windows.
    const NEVER: f64 = 36495.0;
    (days > NEVER).then(|| ((days - DAYS_TO_1970) * 1440.0).round() as i64)
}

fn task(t: &IRegisteredTask) -> Result<Task> {
    unsafe {
        let program = || {
            let first: IExecAction = t.Definition().ok()?.Actions().ok()?.get_Item(1).ok()?.cast().ok()?;
            let mut path = BSTR::new();
            first.Path(&mut path).ok()?;
            Some(crate::startup::unfolded(String::from_utf16_lossy(&path).trim_matches('"'))).filter(|p| !p.is_empty())
        };
        let state = t.State()?;
        Ok(Task {
            path: String::from_utf16_lossy(&t.Path()?),
            on: state != TASK_STATE_DISABLED,
            runs: state == TASK_STATE_RUNNING,
            last: t.LastRunTime().ok().and_then(minutes),
            next: t.NextRunTime().ok().and_then(minutes),
            result: t.LastTaskResult().unwrap_or(0),
            program: program(),
        })
    }
}

/// All that this user may see.
pub fn all() -> Vec<Task> {
    let root = service().and_then(|s| unsafe { s.GetFolder(&BSTR::from("\\")) });
    let mut todo: Vec<ITaskFolder> = match root {
        Ok(root) => vec![root],
        Err(e) => {
            crate::log::debug(&format!("the scheduler can't be read: {e}"));
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    while let Some(folder) = todo.pop() {
        unsafe {
            if let Ok(tasks) = folder.GetTasks(TASK_ENUM_HIDDEN.0) {
                found.extend((1..=tasks.Count().unwrap_or(0)).filter_map(|i| task(&tasks.get_Item(&VARIANT::from(i)).ok()?).ok()));
            }
            if let Ok(folders) = folder.GetFolders(0) {
                todo.extend((1..=folders.Count().unwrap_or(0)).filter_map(|i| folders.get_Item(&VARIANT::from(i)).ok()));
            }
        }
    }
    found
}

fn one(path: &str) -> Result<IRegisteredTask> {
    unsafe { service()?.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(path)) }
}

/// Makes a task, or changes the one of that name. `rights`: who may do what with
/// it; None: as Windows does it, which lets whoever made it change it.
pub fn register(name: &str, text: &str, rights: Option<&str>) -> Result<()> {
    let none = VARIANT::default();
    let rights = rights.map_or_else(VARIANT::default, |r| VARIANT::from(BSTR::from(r)));
    unsafe { service()?.GetFolder(&BSTR::from("\\"))?.RegisterTask(&BSTR::from(name), &BSTR::from(text), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &rights) }.map(drop)
}

/// Takes one away; it is no trouble if it isn't there.
pub fn delete(name: &str) -> Result<()> {
    match unsafe { service()?.GetFolder(&BSTR::from("\\"))?.DeleteTask(&BSTR::from(name), 0) } {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        done => done,
    }
}

/// Who may do what with one, and whose it is.
pub fn rights_of(name: &str) -> Result<String> {
    let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    unsafe { one(name)?.GetSecurityDescriptor(what.0 as i32) }.map(|t| String::from_utf16_lossy(&t))
}

pub fn set_rights(name: &str, rights: &str) -> Result<()> {
    unsafe { one(name)?.SetSecurityDescriptor(&BSTR::from(rights), 0) }
}

/// Starts one and hands it a text: `$(Arg0)` in what it is started with.
pub fn start_with(name: &str, text: &str) -> Result<()> {
    unsafe { one(name)?.Run(&VARIANT::from(BSTR::from(text))) }.map(drop)
}

pub fn run_now(path: &str) -> Result<()> {
    unsafe { one(path)?.Run(&VARIANT::default()) }.map(drop)
}

pub fn set_on(path: &str, on: bool) -> Result<()> {
    unsafe { one(path)?.SetEnabled(on.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn windows_own_tasks_are_read() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let all = all();
        assert!(all.len() > 20 && all.iter().any(Task::is_windows));
        assert!(all.iter().all(|t| t.path.starts_with('\\') && !t.name().is_empty()));
        assert!(all.iter().any(|t| t.last.is_some()) && all.iter().any(|t| t.program.is_some()));
        assert!(one(r"\no such task by PixelR").is_err());
    }

    #[test]
    fn windows_counts_days_from_1899() {
        // 29 December 2026, 15:30.
        assert_eq!(minutes(46385.0 + 15.5 / 24.0), Some(((46385 - 25569) * 1440) + 930));
        assert_eq!((minutes(0.0), minutes(36494.0)), (None, None), "never");
    }
}
