//! Что диспетчер меняет: завершает, приостанавливает, включает и выключает.
//! Сначала пробует сам. Если Windows требует прав администратора, запускает
//! CorpaIs ещё раз с одним этим действием, и Windows спрашивает разрешения.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use pixelr::calc::{self, ProcId};
use pixelr::details::{self, Priority};
use pixelr::services::{self, Start};
use pixelr::{endtask, instead, sockets, startup, sys, tasks};
use serde::{Deserialize, Serialize};
use windows::core::{w, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, E_ACCESSDENIED, E_FAIL};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

use super::look::{id_from, place_from};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Act {
    /// Без `force` сначала просит окна закрыться: программа успеет спросить о несохранённом.
    End { ids: Vec<String>, force: bool },
    Pause { ids: Vec<String>, on: bool },
    Priority { id: String, priority: Priority },
    Efficient { id: String, on: bool },
    /// Маска ядер, строкой.
    Cores { id: String, cores: String },
    Startup { place: String, name: String, on: bool },
    /// «start», «stop» или «restart».
    Service { name: String, run: String },
    /// «automatic», «late», «byHand» или «off».
    ServiceStart { name: String, start: String },
    Task { path: String, on: bool },
    RunTask { path: String },
    Cut { local: String, remote: String },
    /// Наш диспетчер вместо диспетчера Windows.
    Instead { on: bool },
}

#[derive(Debug, PartialEq)]
pub enum Fault {
    /// Нужны права администратора.
    Denied,
    Text(String),
}

impl From<String> for Fault {
    fn from(text: String) -> Self {
        Fault::Text(text)
    }
}

fn fault(code: i32, text: String) -> Fault {
    if code == E_ACCESSDENIED.0 { Fault::Denied } else { Fault::Text(text) }
}

macro_rules! done {
    ($result:expr) => {
        $result.map_err(|e| fault(e.code().0, e.message()))
    };
}

/// Планировщик заданий и сведения о сети без этого не отвечают.
pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// Те же самые процессы: номер мог достаться другому. Нужные Windows и сам CorpaIs не трогаем.
fn meant(ids: &[String]) -> Result<Vec<ProcId>, Fault> {
    let ids = ids.iter().map(|id| id_from(id)).collect::<Result<Vec<_>, _>>()?;
    let windows = sys::windows_dir();
    let running: Vec<_> = sys::ProcReader::default().read().into_iter().filter(|p| ids.contains(&p.id)).collect();
    for p in &running {
        if p.id.pid == std::process::id() {
            return Err(Fault::Text(crate::i18n::tr("Это сам CorpaIs. Выйти из него можно в настройках", "This is CorpaIs itself. You can exit it in settings").into()));
        }
        if p.id.pid <= 4 || calc::is_protected(&p.image, sys::exe_path(p.id.pid).as_deref(), &windows) {
            return Err(Fault::Text(crate::trf!("Без «{}» Windows не проживёт", "Windows requires “{}”", p.image)));
        }
    }
    Ok(running.into_iter().map(|p| p.id).collect())
}

fn end(ids: &[ProcId], force: bool) -> Result<(), Fault> {
    if !force && endtask::close(ids) > 0 {
        return Ok(());
    }
    let kept: Vec<ProcId> = ids.iter().copied().filter(|id| endtask::force(&[*id]) == 0).collect();
    if kept.is_empty() {
        return Ok(());
    }
    // Помощники часто завершаются сами вслед за главным.
    std::thread::sleep(std::time::Duration::from_millis(100));
    let still = sys::ProcReader::default().read().iter().any(|p| kept.contains(&p.id));
    if still { Err(Fault::Denied) } else { Ok(()) }
}

pub fn perform(act: &Act) -> Result<(), Fault> {
    match act {
        Act::End { ids, force } => end(&meant(ids)?, *force),
        Act::Pause { ids, on } => {
            let ids = meant(ids)?;
            if endtask::pause(&ids, *on) == ids.len() { Ok(()) } else { Err(Fault::Denied) }
        }
        Act::Priority { id, priority } => done!(details::set_priority(id_from(id)?, *priority)),
        Act::Efficient { id, on } => done!(details::set_efficient(id_from(id)?, *on)),
        Act::Cores { id, cores } => {
            let mask: usize = cores.parse().ok().filter(|m| *m != 0).ok_or_else(|| Fault::Text(crate::i18n::tr("Нужно хотя бы одно ядро", "At least one CPU core is required").into()))?;
            done!(details::set_cores(id_from(id)?, mask))
        }
        Act::Startup { place, name, on } => done!(startup::set(place_from(place)?, name, *on)),
        Act::Service { name, run } => {
            if run != "start" && services::is_needed(name) {
                return Err(Fault::Text(crate::i18n::tr("Без этой службы Windows не проживёт", "Windows requires this service").into()));
            }
            match run.as_str() {
                "start" => done!(services::set_running(name, true)),
                "stop" => done!(services::set_running(name, false)),
                "restart" => done!(services::restart(name)),
                _ => Err(Fault::Text(crate::i18n::tr("Неизвестное действие", "Unknown action").into())),
            }
        }
        Act::ServiceStart { name, start } => {
            let start = match start.as_str() {
                "automatic" => Start::Automatic,
                "late" => Start::Late,
                "byHand" => Start::ByHand,
                "off" => Start::Off,
                _ => return Err(Fault::Text(crate::i18n::tr("Неизвестный вид запуска", "Unknown startup type").into())),
            };
            if services::is_needed(name) && start != Start::Automatic {
                return Err(Fault::Text(crate::i18n::tr("Без этой службы Windows не запустится", "Windows cannot start without this service").into()));
            }
            done!(services::set_start(name, start))
        }
        Act::Task { path, on } => {
            com();
            done!(tasks::set_on(path, *on))
        }
        Act::RunTask { path } => {
            com();
            done!(tasks::run_now(path))
        }
        Act::Cut { local, remote } => {
            let read = |text: &str| text.parse().map_err(|_| Fault::Text(crate::i18n::tr("Неверный адрес", "Invalid address").into()));
            done!(sockets::cut(read(local)?, read(remote)?))
        }
        Act::Instead { on } => instead::switch_tasks(*on).map_err(|e| match e {
            instead::Fail::Denied => Fault::Denied,
            instead::Fail::Other(text) => Fault::Text(text),
        }),
    }
}

const FLAG: &str = "--taskmgr-act";

fn packed(act: &Act) -> Result<String, String> {
    Ok(URL_SAFE_NO_PAD.encode(serde_json::to_vec(act).map_err(|e| e.to_string())?))
}

fn unpacked(text: &str) -> Option<Act> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text).ok()?).ok()
}

/// Запуск ради одного действия: выполнить и выйти, не открывая окон.
pub fn handle_call() -> bool {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    if args.get(1).is_none_or(|a| a != FLAG) {
        return false;
    }
    // Уже с правами: вторая попытка попросить окно закрыться не нужна.
    let act = args.get(2).and_then(|a| unpacked(a)).map(|act| match act {
        Act::End { ids, .. } => Act::End { ids, force: true },
        other => other,
    });
    let code = match act.as_ref().map(perform) {
        Some(Ok(())) => 0,
        Some(Err(Fault::Denied)) => E_ACCESSDENIED.0,
        _ => E_FAIL.0,
    };
    std::process::exit(code);
}

/// Дольше служба не останавливается: дальше ждать нечего.
const PATIENCE: u32 = 40_000;

fn as_admin(act: &Act) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let (file, line) = (HSTRING::from(program.as_path()), HSTRING::from(format!("{FLAG} {}", packed(act)?)));
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(line.as_ptr()),
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() { crate::i18n::tr("Без прав администратора это не изменить", "Administrator privileges are required to change this").into() } else { e.message() });
        }
        let mut code = 0;
        WaitForSingleObject(info.hProcess, PATIENCE);
        let known = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        known.map_err(|e| e.message())?;
        const STILL_ACTIVE: u32 = 259;
        match code {
            0 => Ok(()),
            STILL_ACTIVE => Err(crate::i18n::tr("Windows ещё выполняет это. Обновите список позже", "Windows is still performing this action. Refresh the list later").into()),
            _ if HRESULT(code as i32) == E_ACCESSDENIED => Err(crate::i18n::tr("Windows не разрешает это даже администратору", "Windows does not permit this even for an administrator").into()),
            _ => Err(crate::i18n::tr("Не получилось: Windows отказала", "The operation failed: Windows refused it").into()),
        }
    }
}

#[tauri::command(async)]
pub fn tm_act(act: Act) -> Result<(), String> {
    match perform(&act) {
        Err(Fault::Denied) if pixelr::is_admin() => Err(crate::i18n::tr("Windows не разрешает это даже администратору", "Windows does not permit this even for an administrator").into()),
        Err(Fault::Denied) => as_admin(&act),
        Err(Fault::Text(text)) => Err(text),
        Ok(()) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::look::id_text;

    fn id_of(pid: u32) -> String {
        id_text(sys::ProcReader::default().read().into_iter().find(|p| p.id.pid == pid).unwrap().id)
    }

    #[test]
    fn an_action_survives_the_command_line() {
        let act = Act::Startup { place: "all".into(), name: "Имя с \"кавычкой\" и пробелом".into(), on: false };
        let text = packed(&act).unwrap();
        assert!(!text.contains([' ', '"', '=']));
        assert_eq!(unpacked(&text), Some(act));
        assert_eq!((unpacked("!"), unpacked("e30")), (None, None));
    }

    #[test]
    fn a_process_of_ours_is_ended_and_the_vital_ones_never() {
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).creation_flags(0x0800_0000).stdout(std::process::Stdio::null()).spawn().unwrap();
        let ids = vec![id_of(child.id())];
        assert_eq!(perform(&Act::Pause { ids: ids.clone(), on: true }), Ok(()));
        assert_eq!(perform(&Act::End { ids: ids.clone(), force: false }), Ok(()));
        child.wait().unwrap();
        assert_eq!(perform(&Act::End { ids, force: true }), Ok(()), "уже завершён");
        let me = perform(&Act::End { ids: vec![id_of(std::process::id())], force: true });
        let system = perform(&Act::Pause { ids: vec![id_of(4)], on: true });
        assert!(matches!((me, system), (Err(Fault::Text(_)), Err(Fault::Text(_)))));
    }

    #[test]
    fn needed_services_are_left_alone() {
        for act in [Act::Service { name: "RpcSs".into(), run: "stop".into() }, Act::ServiceStart { name: "RpcSs".into(), start: "off".into() }] {
            assert!(matches!(perform(&act), Err(Fault::Text(_))));
        }
    }
}
