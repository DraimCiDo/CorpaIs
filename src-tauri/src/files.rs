//! Файлы и программы для полки и командной строки.

#[cfg(any(windows, test))]
mod epic;
#[cfg(any(windows, test))]
mod steam_catalog;
#[cfg(any(windows, test))]
mod game_links;
#[cfg(any(windows, test))]
pub(crate) mod game_icons;

use crate::patience::aside;
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
#[path = "search_index.rs"]
mod search_index;
use search_index::Cache;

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
    aside(|| {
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
    })
}

#[derive(Clone, Serialize)]
pub struct Found {
    pub name: String,
    /// Что передать Windows для открытия.
    pub target: String,
    /// A proven alias for launch identity. The Shell target still supplies its icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_url: Option<String>,
}

#[derive(Default)]
pub struct Index {
    apps: Cache,
    files: Cache,
}

#[derive(Serialize)]
pub struct Match {
    #[serde(flatten)]
    entry: Found,
    rank: u8,
}

fn matches(rows: &search_index::Catalog, query: &str, limit: Option<usize>) -> Vec<Match> {
    rows.matching(query, limit.unwrap_or(14).clamp(1, 32))
        .into_iter()
        .map(|(rank, row)| Match {
            rank,
            entry: Found { game_url: row.game_url(), ..row.item.clone() },
        })
        .collect()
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
    let games = steam_catalog::installed();
    let mut art = std::collections::HashMap::new();
    let names: std::collections::HashSet<_> = games.values().map(|name| name.to_lowercase()).collect();
    let mut matched = std::collections::HashSet::new();
    let mut list = || -> windows::core::Result<Vec<Found>> {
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
                    // Name only shortlists property reads. It never establishes identity.
                    let game_url = names.contains(&name.to_lowercase()).then(|| game_links::win::app(&item, &id)).flatten()
                        .and_then(|url| steam_catalog::launch_id(&url)).filter(|n| games.contains_key(n)).map(steam_catalog::uri);
                    if let Some(ref url) = game_url {
                        if !matched.insert(url.clone()) { continue; }
                    }
                    found.push(Found {
                        name,
                        game_url,
                        target: format!(r"shell:AppsFolder\{id}"),
                    });
                }
            }
            Ok(found)
        }
    };
    let mut found = list().unwrap_or_default();
    for (id, name) in games {
        let target = steam_catalog::uri(id);
        art.insert(target.clone(), game_icons::Source::Steam(id));
        if !matched.contains(&target) { found.push(Found { name, target, game_url: None }); }
    }
    for (target, (name, exe)) in epic::installed() {
        art.insert(target.clone(), game_icons::Source::Epic(exe));
        found.push(Found {name, target, game_url: None});
    }
    game_icons::replace(art);
    found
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
            game_url: None,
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

#[tauri::command(async)]
pub fn find_apps(query: String, limit: Option<usize>, index: State<'_, Index>) -> Vec<Match> {
    aside(|| {
        if query.trim().is_empty() {
            return Vec::new();
        }
        matches(&index.apps.get(&[], true, installed_apps), &query, limit)
    })
}

/// Все программы для своего Пуска, по алфавиту.
#[tauri::command(async)]
pub fn all_apps(index: State<'_, Index>) -> Vec<Found> {
    aside(|| {
        let catalog = index.apps.get(&[], true, installed_apps);
        let mut apps: Vec<_> = catalog.apps().cloned().collect();
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps
    })
}

#[tauri::command(async)]
pub fn find_files(
    query: String,
    limit: Option<usize>,
    index: State<'_, Index>,
    settings: State<'_, Current>,
) -> Vec<Match> {
    aside(|| {
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }
        let folders = settings
            .0
            .lock()
            .map(|s| s.search_folders.clone())
            .unwrap_or_default();
        matches(&index.files.get(&folders, false, || user_files(&folders)), &query, limit)
    })
}

#[tauri::command(async)]
pub fn open_target(target: String, admin: bool) -> Result<(), String> {
    aside(|| {
        launcher::open_as(&target, admin)
    })
}

#[cfg(windows)]
/// Показывает файл в Проводнике.
#[tauri::command(async)]
pub fn reveal(path: String) -> Result<(), String> {
    aside(|| {
        // Кавычка в имени файла в Windows невозможна, значит это не путь.
        if path.contains('"') {
            return Err(crate::i18n::tr("Неверный путь", "Invalid path").into());
        }
        Command::new("explorer")
            .raw_arg(format!("/select,\"{path}\""))
            .spawn()
            .map(drop)
            .map_err(|e| e.to_string())
    })
}

#[cfg(windows)]
/// Строка после «>» в командной строке: человек набрал её сам.
#[tauri::command(async)]
pub fn run_console(line: String) -> Result<(), String> {
    aside(|| {
        Command::new("cmd")
            .raw_arg(format!("/k {line}"))
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map(drop)
            .map_err(|e| e.to_string())
    })
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn power_action(action: String, seconds: u32) -> Result<(), String> {
    aside(|| {
        let delay = seconds.min(7 * 86400).to_string();
        let (program, args): (&str, Vec<&str>) = match action.as_str() {
            "shutdown" => ("shutdown", vec!["/s", "/t", &delay]),
            "restart" => ("shutdown", vec!["/r", "/t", &delay]),
            "cancel" => ("shutdown", vec!["/a"]),
            "hibernate" => ("shutdown", vec!["/h"]),
            "signout" => ("shutdown", vec!["/l"]),
            "lock" => ("rundll32", vec!["user32.dll,LockWorkStation"]),
            _ => return Err(crate::i18n::tr("Неизвестная команда", "Unknown command").into()),
        };
        let status = Command::new(program)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(crate::i18n::tr("Windows отклонила команду", "Windows rejected the command").into());
        }
        Ok(())
    })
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
        .map(|(name, target)| Found { name, target, game_url: None })
        .collect()
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn reveal(path: String) -> Result<(), String> {
    aside(|| {
        os::reveal(&path)
    })
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn run_console(line: String) -> Result<(), String> {
    aside(|| {
        os::run_console(&line)
    })
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn power_action(action: String, seconds: u32) -> Result<(), String> {
    aside(|| {
        os::power_action(&action, seconds)
    })
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub fn beep(sound: String) {
    os::beep(&sound);
}
