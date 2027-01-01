//! Программы, файлы, питание и звуки на Linux.

use std::fs;
use std::path::{Path, PathBuf};

use super::{command, desktop, has, run, session_bus, spawn, Desktop};

/// Запись о программе из файла .desktop.
#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub icon: String,
}

/// Читает раздел [Desktop Entry]; `None` — программу не нужно показывать.
pub fn parse_entry(text: &str, language: &str) -> Option<Entry> {
    let mut entry = Entry::default();
    let (mut localized, mut inside) = (None, false);
    let own = format!("Name[{language}]");
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Name" => entry.name = value.into(),
            "Icon" => entry.icon = value.into(),
            "NoDisplay" | "Hidden" if value == "true" => return None,
            "Type" if value != "Application" => return None,
            _ if key == own => localized = Some(value.to_string()),
            _ => {}
        }
    }
    if let Some(name) = localized {
        entry.name = name;
    }
    (!entry.name.is_empty()).then_some(entry)
}

pub fn language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .map(|v| v.chars().take(2).collect())
        .unwrap_or_default()
}

/// Папки с данными: свои раньше системных.
pub fn data_folders() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = dirs::data_dir().into_iter().collect();
    if let Some(home) = dirs::home_dir() {
        found.push(home.join(".local/share/flatpak/exports/share"));
    }
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    found.extend(system.split(':').filter(|p| !p.is_empty()).map(PathBuf::from));
    found.push("/var/lib/flatpak/exports/share".into());
    found.push("/var/lib/snapd/desktop".into());
    let mut seen = Vec::new();
    found.retain(|p| {
        let new = !seen.contains(p);
        seen.push(p.clone());
        new
    });
    found
}

fn collect(folder: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            collect(&path, depth - 1, found);
        } else if path.extension().is_some_and(|e| e == "desktop") {
            found.push(path);
        }
    }
}

/// Название и путь каждой программы из меню.
pub fn installed_apps() -> Vec<(String, String)> {
    let language = language();
    let mut seen: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for folder in data_folders() {
        let mut files = Vec::new();
        collect(&folder.join("applications"), 2, &mut files);
        for path in files {
            let id = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // Свой файл перекрывает системный, даже если он прячет программу.
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(entry) = fs::read_to_string(&path).ok().and_then(|t| parse_entry(&t, &language)) {
                found.push((entry.name, path.to_string_lossy().into_owned()));
            }
        }
    }
    found
}

pub fn user_folders() -> Vec<PathBuf> {
    [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::video_dir(),
        dirs::audio_dir(),
    ]
    .into_iter()
    .flatten()
    // Не настроенные папки указывают на саму домашнюю: она слишком велика.
    .filter(|p| Some(p) != dirs::home_dir().as_ref())
    .collect()
}

/// Показывает файл в файловом менеджере.
pub fn reveal(path: &str) -> Result<(), String> {
    let url = reqwest::Url::from_file_path(path).map_err(|_| crate::i18n::tr("Неверный путь", "Invalid path").to_string())?;
    let shown = session_bus().and_then(|bus| {
        bus.call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(vec![url.as_str()], ""),
        )
    });
    if shown.is_ok() {
        return Ok(());
    }
    let folder = Path::new(path).parent().ok_or(crate::i18n::tr("Неверный путь", "Invalid path"))?;
    super::launcher::open(&folder.to_string_lossy(), false)
}

/// Терминалы по убыванию желательности и ключ, после которого идёт команда.
const TERMINALS: [(&str, &str); 9] = [
    ("konsole", "-e"),
    ("gnome-terminal", "--"),
    ("ptyxis", "--"),
    ("kitty", "--"),
    ("alacritty", "-e"),
    ("foot", "--"),
    ("wezterm", "start"),
    ("xfce4-terminal", "-x"),
    ("xterm", "-e"),
];

/// Ключ перед командой для терминала, заданного именем или путём.
fn separator(program: &str) -> &'static str {
    let name = program.rsplit('/').next().unwrap_or(program);
    TERMINALS.iter().find(|(known, _)| *known == name).map_or("-e", |(_, key)| key)
}

pub fn terminal() -> Option<(String, &'static str)> {
    if let Ok(own) = std::env::var("TERMINAL") {
        if has(&own) {
            let key = separator(&own);
            return Some((own, key));
        }
    }
    let mut list = TERMINALS.to_vec();
    if desktop() == Desktop::Gnome {
        list.swap(0, 1);
    }
    list.into_iter()
        .find(|(name, _)| has(name))
        .map(|(name, key)| (name.to_string(), key))
}

/// Строка после «>» в командной строке: человек набрал её сам.
pub fn run_console(line: &str) -> Result<(), String> {
    let (program, key) = terminal().ok_or(crate::i18n::tr("Не найден терминал. Задайте переменную TERMINAL", "Terminal not found. Set the TERMINAL environment variable"))?;
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    // Строка передаётся отдельным аргументом, затем окно остаётся с оболочкой.
    let mut command = std::process::Command::new(program);
    command
        .arg(key)
        .args(["sh", "-c", r#""$0" -c "$1"; exec "$0""#])
        .arg(shell)
        .arg(line);
    spawn(command).map_err(|e| e.to_string())
}

const LOGIND: &str = "org.freedesktop.login1";

fn logind(method: &str, body: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> Result<(), String> {
    super::system_bus()
        .map_err(|e| e.to_string())?
        .call_method(Some(LOGIND), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), method, body)
        .map(drop)
        .map_err(|e| crate::trf!("Система отклонила команду: {e}", "The system rejected the command: {e}"))
}

pub fn power_action(action: &str, seconds: u32) -> Result<(), String> {
    let kind = match action {
        "shutdown" => "poweroff",
        "restart" => "reboot",
        "cancel" => {
            return logind("CancelScheduledShutdown", &());
        }
        "lock" => return run("loginctl", &["lock-session"]),
        _ => return Err(crate::i18n::tr("Неизвестная команда", "Unknown command").into()),
    };
    if seconds == 0 {
        return run("systemctl", &[kind]);
    }
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        + std::time::Duration::from_secs(u64::from(seconds.min(7 * 86400)));
    logind("ScheduleShutdown", &(kind, at.as_micros() as u64))
}

pub fn beep(sound: &str) {
    let name = match sound {
        "none" => return,
        "exclamation" => "dialog-warning",
        "hand" => "dialog-error",
        _ => "dialog-information",
    };
    if has("canberra-gtk-play") {
        let mut play = command("canberra-gtk-play");
        play.args(["-i", name]);
        let _ = spawn(play);
        return;
    }
    let file = format!("/usr/share/sounds/freedesktop/stereo/{name}.oga");
    if Path::new(&file).exists() {
        let mut play = command(if has("pw-play") { "pw-play" } else { "paplay" });
        play.arg(file);
        let _ = spawn(play);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_terminal_keeps_its_own_separator() {
        assert_eq!(separator("/usr/bin/gnome-terminal"), "--");
        assert_eq!(separator("wezterm"), "start");
        assert_eq!(separator("unknown-term"), "-e");
    }

    #[test]
    fn reads_desktop_files() {
        let text = "[Desktop Entry]\nType=Application\nName=Files\nName[ru]=Файлы\nIcon=folder\n[Desktop Action new]\nName=New";
        assert_eq!(parse_entry(text, "ru"), Some(Entry { name: "Файлы".into(), icon: "folder".into() }));
        assert_eq!(parse_entry(text, "de").unwrap().name, "Files");
        assert_eq!(parse_entry("[Desktop Entry]\nName=x\nNoDisplay=true", "ru"), None);
    }
}
