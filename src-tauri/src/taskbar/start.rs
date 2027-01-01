//! Данные для своего Пуска: недавние файлы, учётная запись, закреплённое в
//! Windows, обои и недавно поставленные программы.

use crate::patience::aside;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use base64::Engine;
use serde::Serialize;
use tauri::State;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use super::icons;
use super::Pin;
use crate::files::{self, Found, Index};
use crate::{launcher, programs};

#[derive(Serialize)]
pub struct Recent {
    name: String,
    path: String,
    /// Миллисекунды с 1970 года.
    time: u64,
}

fn links(folder: &Path) -> Vec<(SystemTime, PathBuf)> {
    let mut found: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    found
}

fn roaming() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}

/// Последние открытые файлы, свежие сверху.
#[tauri::command(async)]
pub fn recent_files() -> Vec<Recent> {
    aside(|| {
        links(&roaming().join(r"Microsoft\Windows\Recent"))
            .into_iter()
            .take(60)
            .filter_map(|(time, link)| {
                let (_, path) = icons::identify(&link.to_string_lossy());
                let file = Path::new(&path);
                // Сетевые пути не проверяются: недоступный сервер задержал бы весь список.
                if path.starts_with(r"\\") || !file.is_file() {
                    return None;
                }
                Some(Recent {
                    name: file.file_name()?.to_string_lossy().into_owned(),
                    time: time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as u64,
                    path,
                })
            })
            .take(12)
            .collect()
    })
}

/// Закреплённое на панели задач Windows: с этого начинает и своя.
fn pins_from_links(mut links: Vec<(SystemTime, PathBuf)>) -> Vec<Pin> {
    links.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    links.reverse();
    links.into_iter().filter_map(|(_, link)| {
        let target = link.to_string_lossy().into_owned();
        let (app, exe) = icons::identify(&target);
        let name = link.file_stem()?.to_string_lossy().into_owned();
        // Ярлык в этой папке пропадёт вместе с закреплением: лучше сама программа.
        let target = if app.is_empty() { target } else { icons::apps_folder(&app) };
        Some(Pin { name, target, app, exe, game_url: None })
    }).collect()
}

/// A missing OS pin folder is legitimately empty; an unreadable folder is not.
/// Don't mark the one-time import complete on read failure.
pub fn windows_pins_checked() -> Result<Vec<Pin>, String> {
    let root = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or(crate::i18n::tr("Папка APPDATA недоступна", "APPDATA directory unavailable"))?;
    let folder = root.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            let time = entry.metadata().and_then(|meta| meta.modified()).map_err(|e| e.to_string())?;
            found.push((time, path));
        }
    }
    Ok(pins_from_links(found))
}

pub fn windows_pins() -> Vec<Pin> {
    // Keep the older read-only command available for existing clients.
    windows_pins_checked().unwrap_or_default()
}

#[derive(Serialize)]
pub struct Account {
    name: String,
    picture: Option<String>,
    /// Гибернация включена.
    hibernate: bool,
    folders: Vec<(String, String)>,
}

fn picture(profile: &str) -> Option<String> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let list = machine.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList").ok()?;
    let sid = list.enum_keys().flatten().find(|sid| {
        list.open_subkey(sid)
            .and_then(|k| k.get_value::<String, _>("ProfileImagePath"))
            .is_ok_and(|path| path.eq_ignore_ascii_case(profile))
    })?;
    let images = machine
        .open_subkey(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}"))
        .ok()?;
    let path: String = ["Image96", "Image192", "Image64"].iter().find_map(|n| images.get_value(n).ok())?;
    let data = fs::read(path).ok()?;
    let kind = if data.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

#[tauri::command(async)]
pub fn account() -> Account {
    aside(|| {
        let profile = std::env::var("USERPROFILE").unwrap_or_default();
        let folder = |name: &str, id: &str| (name.to_string(), format!("shell:{id}"));
        Account {
            name: std::env::var("USERNAME").unwrap_or_default(),
            picture: picture(&profile),
            hibernate: RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey(r"SYSTEM\CurrentControlSet\Control\Power")
                .and_then(|k| k.get_value::<u32, _>("HibernateEnabled"))
                .is_ok_and(|on| on == 1),
            folders: vec![
                folder(crate::i18n::tr("Документы", "Documents"), "Personal"),
                folder(crate::i18n::tr("Загрузки", "Downloads"), "Downloads"),
                folder(crate::i18n::tr("Изображения", "Pictures"), "My Pictures"),
                folder(crate::i18n::tr("Музыка", "Music"), "My Music"),
                folder(crate::i18n::tr("Видео", "Videos"), "My Video"),
            ],
        }
    })
}

#[derive(Serialize)]
pub struct Wallpaper {
    key: String,
    picture: String,
}

/// Из настроек Wallpaper Engine: файл, который стоит на первом мониторе.
fn engine_file(config: &str) -> Option<String> {
    let config: serde_json::Value = serde_json::from_str(config).ok()?;
    config.as_object()?.values().find_map(|user| {
        let shown = user.pointer("/general/wallpaperconfig/selectedwallpapers")?.as_object()?;
        let main = shown.get("Monitor0").or_else(|| shown.values().next())?;
        Some(main.get("file")?.as_str()?.to_string())
    })
}

/// Живые обои рисует Wallpaper Engine, и Windows о них не знает: берётся их
/// картинка из Мастерской.
fn engine_wallpaper() -> Option<String> {
    let engine = programs::running(&["wallpaper64.exe", "wallpaper32.exe"])?;
    let config = fs::read_to_string(Path::new(&engine).with_file_name("config.json")).ok()?;
    let file = engine_file(&config)?;
    let folder = Path::new(&file).parent()?;
    let project: serde_json::Value = serde_json::from_str(&fs::read_to_string(folder.join("project.json")).ok()?).ok()?;
    let picture = folder.join(project.get("preview")?.as_str()?);
    // Оболочке Windows нужны обратные косые черты.
    picture.is_file().then(|| picture.to_string_lossy().replace('/', r"\"))
}

/// Обои основного монитора: у каждого они бывают свои.
unsafe fn main_wallpaper() -> Option<String> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok()?;
    let text = |raw: PWSTR| {
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    };
    (0..desktop.GetMonitorDevicePathCount().ok()?).find_map(|i| {
        let id = HSTRING::from(text(desktop.GetMonitorDevicePathAt(i).ok()?)?);
        let area = desktop.GetMonitorRECT(&id).ok()?;
        // Основной монитор начинается в нуле; отключённый — пустой.
        (area.left == 0 && area.top == 0 && area.right > 0).then(|| text(desktop.GetWallpaper(&id).ok()?))?
    })
}

/// Обои рабочего стола, уменьшенные. `None` — те же, что у страницы уже есть
/// (`known`), или их нет вовсе.
#[tauri::command(async)]
pub fn wallpaper(known: String) -> Option<Wallpaper> {
    aside(|| {
        let path = engine_wallpaper()
            .or_else(|| unsafe { main_wallpaper() }.filter(|p| !p.is_empty()))
            .or_else(|| RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\Desktop").ok()?.get_value("WallPaper").ok())?;
        let changed = fs::metadata(&path).ok()?.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        let key = format!("{path}|{}", changed.as_secs());
        if key == known {
            return None;
        }
        Some(Wallpaper { picture: launcher::picture(&path, 800)?, key })
    })
}

const DAY: Duration = Duration::from_secs(86_400);

/// Когда поставили ярлыки программ: имя строчными буквами и время.
fn note_shortcuts(dir: &Path, deeper: u8, out: &mut HashMap<String, SystemTime>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if deeper > 0 {
                note_shortcuts(&path, deeper - 1, out);
            }
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            if let (Some(name), Ok(at)) = (path.file_stem(), entry.metadata().and_then(|m| m.created())) {
                out.insert(name.to_string_lossy().to_lowercase(), at);
            }
        }
    }
}

/// Из программ с датами — поставленные позже `first`, свежие впереди. Ярлыки
/// удаления, справки и сайтов программами не считаются.
fn newest(apps: Vec<(Found, SystemTime)>, first: SystemTime) -> Vec<Found> {
    const EXTRA: [&str; 8] = ["uninstall", "удал", "деинстал", "readme", "release notes", "website", "manual", "справка"];
    let mut found: Vec<_> = apps
        .into_iter()
        .filter(|(app, at)| {
            let name = app.name.to_lowercase();
            *at >= first && !app.target.contains("://") && !EXTRA.iter().any(|w| name.contains(w))
        })
        .collect();
    found.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    found.into_iter().take(5).map(|(app, _)| app).collect()
}

/// Программы, поставленные за последний месяц. Windows этого не говорит: у
/// обычных смотрится ярлык, у программ из Магазина — папка с их данными.
#[tauri::command(async)]
pub fn apps_added(index: State<'_, Index>) -> Vec<Found> {
    aside(|| {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
        let mut shortcuts = HashMap::new();
        for root in [folder("ProgramData"), roaming()] {
            note_shortcuts(&root.join(r"Microsoft\Windows\Start Menu\Programs"), 4, &mut shortcuts);
        }
        let packages = folder("LOCALAPPDATA").join("Packages");
        let dated = files::all_apps(index)
            .into_iter()
            .filter_map(|app| {
                let id = app.target.strip_prefix(r"shell:AppsFolder\")?;
                let at = match id.split_once('!') {
                    Some((family, _)) => fs::metadata(packages.join(family)).ok()?.created().ok()?,
                    None => *shortcuts.get(&app.name.to_lowercase())?,
                };
                Some((app, at))
            })
            .collect();
        // Всё, что пришло вместе с Windows, новым не считается.
        let windows: u32 = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|k| k.get_value("InstallDate"))
            .unwrap_or(0);
        let installed = SystemTime::UNIX_EPOCH + Duration::from_secs(windows.into());
        newest(dated, (SystemTime::now() - 30 * DAY).max(installed + DAY))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallpaper_of_the_first_monitor() {
        let config = r#"{"?version": 1, "ada": {"general": {"wallpaperconfig": {"selectedwallpapers":
            {"Monitor1": {"file": "D:/b/scene.pkg"}, "Monitor0": {"file": "D:/a/scene.pkg"}}}}}}"#;
        assert_eq!(engine_file(config).as_deref(), Some("D:/a/scene.pkg"));
        assert_eq!(engine_file("{}"), None);
    }

    #[test]
    fn only_new_programs_and_the_latest_first() {
        let day = |n: u32| SystemTime::UNIX_EPOCH + n * DAY;
        let app = |name: &str, n| (Found { name: name.into(), target: name.into(), game_url: None }, day(n));
        let list = vec![app("Старая", 1), app("Игра", 11), app("Uninstall Игра", 12), app("Редактор", 14), app("Удалить", 14)];
        let names: Vec<_> = newest(list, day(10)).into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Редактор", "Игра"]);
    }
}
