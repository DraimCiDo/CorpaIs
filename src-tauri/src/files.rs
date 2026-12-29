//! Файлы и программы для полки и командной строки.

use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
    KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

#[cfg(target_os = "linux")]
use crate::linux::files as os;
use crate::launcher;
use crate::settings::Current;

#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x10;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize)]
pub struct FileInfo {
    path: String,
    name: String,
    exists: bool,
    size: u64,
    /// Миниатюра для картинок, значок для остального.
    icon: Option<String>,
}

#[tauri::command(async)]
pub fn file_info(paths: Vec<String>) -> Vec<FileInfo> {
    paths
        .into_iter()
        .map(|path| {
            let meta = fs::metadata(&path).ok();
            FileInfo {
                name: Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone()),
                exists: meta.is_some(),
                size: meta.as_ref().map(|m| m.len()).unwrap_or_default(),
                icon: meta.and_then(|_| launcher::preview(&path)),
                path,
            }
        })
        .collect()
}

#[derive(Clone, Serialize)]
pub struct Found {
    pub name: String,
    /// Что передать Windows для открытия.
    pub target: String,
}

#[derive(Default)]
pub struct Index {
    apps: Mutex<Option<(Instant, Vec<Found>)>>,
    files: Mutex<Option<(Instant, Vec<Found>)>>,
}

fn cached(
    slot: &Mutex<Option<(Instant, Vec<Found>)>>,
    build: impl FnOnce() -> Vec<Found>,
    filter: impl FnOnce(&[Found]) -> Vec<Found>,
) -> Vec<Found> {
    let Ok(mut slot) = slot.lock() else {
        return Vec::new();
    };
    let fresh = slot
        .as_ref()
        .is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(300));
    if !fresh {
        *slot = Some((Instant::now(), build()));
    }
    slot.as_ref().map(|(_, items)| filter(items)).unwrap_or_default()
}

#[cfg(windows)]
unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let raw = item.GetDisplayName(kind).ok()?;
    let name = raw.to_string().ok();
    CoTaskMemFree(Some(raw.0 as *const _));
    name
}

#[cfg(windows)]
/// Всё из папки «Приложения»: и обычные программы, и приложения из Магазина.
fn installed_apps() -> Vec<Found> {
    let list = || -> windows::core::Result<Vec<Found>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let folder: IShellItem =
                SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            let mut found = Vec::new();
            loop {
                let mut next = [None];
                let mut count = 0;
                if items.Next(&mut next, Some(&mut count)).is_err() || count == 0 {
                    break;
                }
                let Some(item) = next[0].take() else { break };
                if let (Some(name), Some(id)) = (
                    display_name(&item, SIGDN_NORMALDISPLAY),
                    display_name(&item, SIGDN_PARENTRELATIVEPARSING),
                ) {
                    found.push(Found {
                        name,
                        target: format!(r"shell:AppsFolder\{id}"),
                    });
                }
            }
            Ok(found)
        }
    };
    list().unwrap_or_default()
}

fn walk(folder: &Path, depth: u8, found: &mut Vec<Found>) {
    const LIMIT: usize = 40_000;
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if found.len() >= LIMIT {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.starts_with('$') || name == "node_modules" || name == "target" {
            continue;
        }
        let path = entry.path();
        // Ссылки на папки не обходятся, чтобы не зациклиться.
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        found.push(Found {
            name,
            target: path.to_string_lossy().into_owned(),
        });
        if is_dir && depth > 0 {
            walk(&path, depth - 1, found);
        }
    }
}

fn user_files(folders: &[String]) -> Vec<Found> {
    if !folders.is_empty() {
        let mut found = Vec::new();
        for folder in folders {
            walk(Path::new(folder), 4, &mut found);
        }
        return found;
    }
    let mut found = Vec::new();
    for folder in default_folders() {
        walk(&folder, 4, &mut found);
    }
    found
}

#[cfg(windows)]
fn default_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return Vec::new();
    };
    ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"]
        .iter()
        .map(|folder| home.join(folder))
        .collect()
}

#[cfg(target_os = "linux")]
fn default_folders() -> Vec<PathBuf> {
    os::user_folders()
}

/// Совпадения по всем словам запроса; начинающиеся с запроса идут первыми.
fn matching(items: &[Found], query: &str, limit: usize) -> Vec<Found> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(u8, usize, &Found)> = items
        .iter()
        .filter_map(|item| {
            let name = item.name.to_lowercase();
            if !words.iter().all(|w| name.contains(w)) {
                return None;
            }
            let rank = if name.starts_with(&query) {
                0
            } else if name.split_whitespace().any(|part| part.starts_with(words[0])) {
                1
            } else {
                2
            };
            Some((rank, name.len(), item))
        })
        .collect();
    ranked.sort_by_key(|(rank, length, _)| (*rank, *length));
    ranked.into_iter().take(limit).map(|(_, _, item)| item.clone()).collect()
}

#[tauri::command(async)]
pub fn find_apps(query: String, index: State<'_, Index>) -> Vec<Found> {
    cached(&index.apps, installed_apps, |items| matching(items, &query, 5))
}

/// Все программы для своего Пуска, по алфавиту.
#[tauri::command(async)]
pub fn all_apps(index: State<'_, Index>) -> Vec<Found> {
    let mut apps = cached(&index.apps, installed_apps, <[Found]>::to_vec);
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

#[tauri::command(async)]
pub fn find_files(
    query: String,
    index: State<'_, Index>,
    settings: State<'_, Current>,
) -> Vec<Found> {
    if query.trim().chars().count() < 2 {
        return Vec::new();
    }
    let folders = settings
        .0
        .lock()
        .map(|s| s.search_folders.clone())
        .unwrap_or_default();
    cached(&index.files, || user_files(&folders), |items| matching(items, &query, 5))
}

#[tauri::command(async)]
pub fn open_target(target: String, admin: bool) -> Result<(), String> {
    launcher::open_as(&target, admin)
}

#[cfg(windows)]
/// Показывает файл в Проводнике.
#[tauri::command(async)]
pub fn reveal(path: String) -> Result<(), String> {
    // Кавычка в имени файла в Windows невозможна, значит это не путь.
    if path.contains('"') {
        return Err("Неверный путь".into());
    }
    Command::new("explorer")
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
/// Строка после «>» в командной строке: человек набрал её сам.
#[tauri::command(async)]
pub fn run_console(line: String) -> Result<(), String> {
    Command::new("cmd")
        .raw_arg(format!("/k {line}"))
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn power_action(action: String, seconds: u32) -> Result<(), String> {
    let delay = seconds.min(7 * 86400).to_string();
    let (program, args): (&str, Vec<&str>) = match action.as_str() {
        "shutdown" => ("shutdown", vec!["/s", "/t", &delay]),
        "restart" => ("shutdown", vec!["/r", "/t", &delay]),
        "cancel" => ("shutdown", vec!["/a"]),
        "hibernate" => ("shutdown", vec!["/h"]),
        "signout" => ("shutdown", vec!["/l"]),
        "lock" => ("rundll32", vec!["user32.dll,LockWorkStation"]),
        _ => return Err("Неизвестная команда".into()),
    };
    let status = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Windows отклонила команду".into());
    }
    Ok(())
}

#[cfg(windows)]
#[tauri::command]
pub fn beep(sound: String) {
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_ICONEXCLAMATION, MB_ICONHAND};
    let kind = match sound.as_str() {
        "none" => return,
        "exclamation" => MB_ICONEXCLAMATION,
        "hand" => MB_ICONHAND,
        _ => MB_ICONASTERISK,
    };
    unsafe {
        let _ = MessageBeep(kind);
    }
}

#[cfg(target_os = "linux")]
fn installed_apps() -> Vec<Found> {
    os::installed_apps()
        .into_iter()
        .map(|(name, target)| Found { name, target })
        .collect()
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn reveal(path: String) -> Result<(), String> {
    os::reveal(&path)
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn run_console(line: String) -> Result<(), String> {
    os::run_console(&line)
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn power_action(action: String, seconds: u32) -> Result<(), String> {
    os::power_action(&action, seconds)
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub fn beep(sound: String) {
    os::beep(&sound);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str]) -> Vec<Found> {
        names
            .iter()
            .map(|n| Found { name: n.to_string(), target: n.to_string() })
            .collect()
    }

    fn names(items: Vec<Found>) -> Vec<String> {
        items.into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn prefix_beats_middle_and_all_words_are_required() {
        let items = found(&["Мой блокнот", "Блокнот", "Заблокировать", "Paint"]);
        assert_eq!(
            names(matching(&items, "БЛОК", 5)),
            ["Блокнот", "Мой блокнот", "Заблокировать"]
        );
        assert_eq!(names(matching(&items, "мой блок", 5)), ["Мой блокнот"]);
        assert!(matching(&items, "  ", 5).is_empty());
    }
}
