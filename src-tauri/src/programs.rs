//! Имена программ для людей и список запущенного: общее для экранного времени
//! и диспетчера задач.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::State;

/// Что делал процесс к моменту снимка.
struct Process {
    pid: u32,
    /// Имя файла или команды.
    name: String,
    path: String,
    /// Занятое время процессора, секунды.
    busy: f64,
    memory: u64,
}

#[derive(Default)]
pub struct Tasks(Mutex<Option<(Instant, HashMap<u32, f64>)>>);

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Member {
    pid: u32,
    name: String,
}

/// Программа со всеми своими процессами.
#[derive(Serialize, Debug)]
pub struct Task {
    name: String,
    path: String,
    cpu: f64,
    memory: u64,
    members: Vec<Member>,
    /// Без него Windows не проживёт: завершить нельзя.
    vital: bool,
}

const VITAL: [&str; 14] = [
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe",
    "svchost.exe", "dwm.exe", "fontdrvhost.exe", "systemd", "init", "kwin_wayland",
];

fn is_vital(name: &str) -> bool {
    VITAL.contains(&name.to_lowercase().as_str())
}

fn gather(list: Vec<Process>, before: Option<(f64, &HashMap<u32, f64>)>, cores: f64, title: impl Fn(&Process) -> String) -> Vec<Task> {
    let mut tasks: HashMap<String, Task> = HashMap::new();
    for process in list {
        // Нового процесса в прошлом снимке нет: его время считается с этого.
        let cpu = before
            .and_then(|(seconds, old)| Some((process.busy - old.get(&process.pid)?).max(0.0) / seconds / cores * 100.0))
            .unwrap_or(0.0);
        let key = if process.path.is_empty() { &process.name } else { &process.path }.to_lowercase();
        let task = tasks.entry(key).or_insert_with(|| Task {
            name: title(&process),
            path: process.path.clone(),
            cpu: 0.0,
            memory: 0,
            members: Vec::new(),
            vital: is_vital(&process.name),
        });
        task.cpu += cpu;
        task.memory += process.memory;
        task.members.push(Member { pid: process.pid, name: process.name });
    }
    let mut tasks: Vec<Task> = tasks.into_values().collect();
    tasks.sort_by_key(|t| std::cmp::Reverse(t.memory));
    tasks
}

fn stem(name: &str) -> String {
    Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Имя программы: из описания файла, а без него — из имени файла.
pub fn title(path: &str) -> String {
    static KNOWN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if let Some(found) = KNOWN.lock().ok().and_then(|k| k.as_ref()?.get(path).cloned()) {
        return found;
    }
    let found = system::description(path).unwrap_or_else(|| {
        let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
        stem(file)
    });
    if let Ok(mut known) = KNOWN.lock() {
        known.get_or_insert_default().insert(path.into(), found.clone());
    }
    found
}

#[tauri::command(async)]
pub fn task_list(tasks: State<'_, Tasks>) -> Result<Vec<Task>, String> {
    let list = system::processes()?;
    let mut last = tasks.0.lock().map_err(|e| e.to_string())?;
    let now = Instant::now();
    let busy: HashMap<u32, f64> = list.iter().map(|p| (p.pid, p.busy)).collect();
    let before = last.as_ref().map(|(at, old)| (now.duration_since(*at).as_secs_f64().max(0.001), old));
    let cores = std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64);
    let found = gather(list, before, cores, |p| if p.path.is_empty() { stem(&p.name) } else { title(&p.path) });
    *last = Some((now, busy));
    Ok(found)
}

/// Завершает процессы. Имя сверяется: номер мог достаться уже другой программе.
#[tauri::command(async)]
pub fn task_end(members: Vec<Member>) -> Result<(), String> {
    let running = system::processes()?;
    let mut refused = None;
    for member in members {
        if member.pid == std::process::id() || is_vital(&member.name) {
            return Err("Этот процесс нужен системе или самому CorpaIs".into());
        }
        if running.iter().any(|p| p.pid == member.pid && p.name == member.name) {
            // Помощники часто завершаются сами вслед за главным.
            if let Err(e) = system::end(member.pid) {
                refused = Some(e);
            }
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    refused.map_or(Ok(()), Err)
}

/// Где лежит запущенная программа с одним из этих имён.
#[cfg(windows)]
pub fn running(names: &[&str]) -> Option<String> {
    let list = system::processes().ok()?;
    list.into_iter().find(|p| names.iter().any(|n| p.name.eq_ignore_ascii_case(n))).map(|p| p.path)
}

#[cfg(windows)]
mod system {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    use windows::core::PWSTR;

    use super::Process;

    fn seconds(time: FILETIME) -> f64 {
        ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 1e7
    }

    pub fn processes() -> Result<Vec<Process>, String> {
        let mut found = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.message())?;
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                let pid = entry.th32ProcessID;
                // Простой системы — не программа.
                if pid != 0 {
                    found.push(look(pid, name));
                }
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        Ok(found)
    }

    unsafe fn look(pid: u32, name: String) -> Process {
        let mut process = Process { pid, name, path: String::new(), busy: 0.0, memory: 0 };
        // Часть системных процессов Windows не показывает никому.
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return process;
        };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).is_ok() {
            process.path = String::from_utf16_lossy(&path[..length as usize]);
        }
        let (mut from, mut to, mut kernel, mut user) = Default::default();
        if GetProcessTimes(handle, &mut from, &mut to, &mut kernel, &mut user).is_ok() {
            process.busy = seconds(kernel) + seconds(user);
        }
        let mut memory = PROCESS_MEMORY_COUNTERS::default();
        if K32GetProcessMemoryInfo(handle, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).as_bool() {
            process.memory = memory.WorkingSetSize as u64;
        }
        let _ = CloseHandle(handle);
        process
    }

    pub fn end(pid: u32) -> Result<(), String> {
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
                .map_err(|_| "Windows не даёт завершить эту программу: она запущена с правами администратора".to_string())?;
            let done = TerminateProcess(handle, 1).map_err(|e| e.message());
            let _ = CloseHandle(handle);
            done
        }
    }

    /// Описание из свойств файла, например «Visual Studio Code».
    pub fn description(path: &str) -> Option<String> {
        unsafe {
            let file = HSTRING::from(path);
            let size = GetFileVersionInfoSizeW(&file, None);
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
            let (mut value, mut length) = (std::ptr::null_mut(), 0u32);
            if !VerQueryValueW(data.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut value, &mut length).as_bool()
                || length < 4
            {
                return None;
            }
            let codes = value.cast::<u16>();
            let query = HSTRING::from(format!(
                "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
                codes.read_unaligned(),
                codes.add(1).read_unaligned()
            ));
            if !VerQueryValueW(data.as_ptr().cast(), PCWSTR(query.as_ptr()), &mut value, &mut length).as_bool() || length < 2 {
                return None;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(value.cast::<u16>(), length as usize - 1));
            let text = text.trim_matches(['\0', ' ']).to_string();
            (!text.is_empty() && text.chars().count() < 60).then_some(text)
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::fs;

    use super::Process;

    /// Тактов в секунде и байт в странице: в Linux на обычных компьютерах они такие всегда.
    const TICKS: f64 = 100.0;
    const PAGE: u64 = 4096;

    /// Имя и занятое время из `/proc/<pid>/stat`. В имени бывают пробелы и скобки.
    pub fn parse(stat: &str) -> Option<(String, f64)> {
        let (head, rest) = stat.rsplit_once(')')?;
        let name = head.split_once('(')?.1;
        let mut fields = rest.split_whitespace().skip(11);
        let user: f64 = fields.next()?.parse().ok()?;
        let kernel: f64 = fields.next()?.parse().ok()?;
        Some((name.into(), (user + kernel) / TICKS))
    }

    pub fn processes() -> Result<Vec<Process>, String> {
        let list = fs::read_dir("/proc").map_err(|e| e.to_string())?;
        Ok(list
            .flatten()
            .filter_map(|entry| {
                let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
                let (name, busy) = parse(&fs::read_to_string(entry.path().join("stat")).ok()?)?;
                let statm = fs::read_to_string(entry.path().join("statm")).ok()?;
                let memory = statm.split(' ').nth(1)?.parse::<u64>().ok()? * PAGE;
                // Потоки ядра памяти не занимают.
                (memory > 0).then_some(Process { pid, name, path: String::new(), busy, memory })
            })
            .collect())
    }

    pub fn end(pid: u32) -> Result<(), String> {
        crate::linux::run("kill", &[&pid.to_string()])
    }

    pub fn description(_: &str) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, busy: f64) -> Process {
        Process { pid, name: name.into(), path: String::new(), busy, memory: 10 }
    }

    #[test]
    fn processes_of_one_program_are_summed() {
        let before = HashMap::from([(1, 1.0), (2, 0.0)]);
        let list = vec![process(1, "a.exe", 2.0), process(2, "a.exe", 1.0), process(3, "a.exe", 50.0), process(4, "csrss.exe", 0.0)];
        let tasks = gather(list, Some((2.0, &before)), 4.0, |p| p.name.clone());
        let a = tasks.iter().find(|t| t.name == "a.exe").unwrap();
        // Две секунды работы за две секунды на четырёх ядрах; новичок не в счёт.
        assert_eq!((a.cpu, a.memory, a.members.len(), a.vital), (25.0, 30, 3, false));
        assert!(tasks.iter().any(|t| t.vital));
    }

    #[test]
    fn the_list_has_this_very_process() {
        assert!(system::processes().unwrap().iter().any(|p| p.pid == std::process::id() && p.memory > 0));
    }

    #[test]
    fn vital_processes_are_never_ended() {
        assert!(task_end(vec![Member { pid: 4, name: "System".into() }]).is_err());
        assert!(task_end(vec![Member { pid: std::process::id(), name: "x".into() }]).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_a_name_with_brackets() {
        let stat = "42 (a (b) c) S 1 2 3 4 5 6 7 8 9 10 150 50 0 0";
        assert_eq!(system::parse(stat), Some(("a (b) c".into(), 2.0)));
    }
}
