//! Вместо Проводника и Диспетчера Windows: папки открываются в «Файлах», а
//! Ctrl+Shift+Esc — в нашем диспетчере. Включается только в настройках,
//! выключается без следа. Записи в реестре — в части PixelR (`pixelr::instead`).

use pixelr::{instead, standin};
use serde_json::{json, Value};
use tauri::AppHandle;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

use crate::taskmgr::act::{self, Act};

/// Перед удалением программы: вернуть Windows её место.
const STEP_BACK: &str = "--step-back";

/// Вызовы, ради которых окна не нужны. `true` — всё уже сделано.
pub fn handle_call() -> bool {
    let first = std::env::args_os().nth(1).unwrap_or_default();
    if first.is_empty() {
        return false;
    }
    // Нас запустили щелчком, и окно откроет уже работающая копия: пусть Windows
    // позволит ей выйти вперёд.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    if first == standin::STAND_IN {
        standin::lead_on();
    } else if first == STEP_BACK {
        if let Err(e) = instead::switch_folders(false) {
            eprintln!("папки остались за CorpaIs: {e}");
        }
        if instead::now().tasks {
            if let Err(e) = act::tm_act(Act::Instead { on: false }) {
                eprintln!("диспетчер остался за CorpaIs: {e}");
            }
        }
    } else {
        return false;
    }
    true
}

/// Какую папку просят открыть. Пусто — «Начало».
fn asked(args: &[String]) -> Option<String> {
    let [_, what, rest @ ..] = args else { return None };
    match (what.as_str(), rest.first()) {
        (instead::FILES, _) => Some(String::new()),
        (instead::FOLDER, Some(folder)) => Some(instead::folder_in(folder).to_string_lossy().into_owned()),
        (instead::PLACE, Some(place)) if place == instead::OWN_FILES => Some(std::env::var("USERPROFILE").unwrap_or_default()),
        (instead::PLACE, _) => Some(String::new()),
        _ => None,
    }
}

/// Открывает то, с чем запустили программу. `false` — папок среди этого нет.
pub fn open(app: &AppHandle, args: &[String]) -> bool {
    let Some(folder) = asked(args) else { return false };
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = super::open_window(&app, Some(folder)) {
            eprintln!("«Файлы» не открылись: {e}");
        }
    });
    true
}

/// При запуске: программу могли переместить, а Проводник — вернуть себе значок.
pub fn start() {
    std::thread::spawn(|| {
        instead::settle();
        instead::look_after_the_icon();
    });
}

#[tauri::command(async)]
pub fn instead_now() -> Value {
    let now = instead::now();
    json!({ "folders": now.folders, "tasks": now.tasks })
}

#[tauri::command(async)]
pub fn instead_set(what: String, on: bool) -> Result<(), String> {
    match what.as_str() {
        "folders" => instead::switch_folders(on),
        "tasks" => {
            if on {
                // Чья это программа, знает только сам пользователь: администратор может быть другим.
                instead::note_own_program(&std::env::current_exe().map_err(|e| e.to_string())?);
            }
            act::tm_act(Act::Instead { on })
        }
        _ => Err(crate::i18n::tr("Неизвестная замена", "Unknown replacement").into()),
    }
}

/// Диспетчер самой Windows — и тогда, когда вместо него открывается наш.
#[tauri::command(async)]
pub fn tm_windows() -> Result<(), String> {
    if instead::tasks_ours() {
        return standin::windows_own().map(drop).map_err(|e| crate::trf!("Диспетчер Windows не открылся: {e}", "Windows Task Manager did not open: {e}"));
    }
    crate::launcher::open("taskmgr.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_says_which_folder() {
        let of = |args: &[&str]| asked(&["corpais.exe"].iter().chain(args).map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["--folder", r"C:\Мои файлы"]).as_deref(), Some(r"C:\Мои файлы"));
        assert_eq!(of(&["--folder", "D:\""]).as_deref(), Some(r"D:\"), "так Windows передаёт диск");
        assert_eq!((of(&["--files"]).as_deref(), of(&["--place", "this-pc"]).as_deref()), (Some(""), Some("")));
        assert_eq!(of(&["--place", "own-files"]), std::env::var("USERPROFILE").ok());
        assert_eq!((of(&[]), of(&["--action", "taskmgr"]), of(&["--folder"])), (None, None, None));
    }
}
