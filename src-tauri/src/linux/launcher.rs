//! Значки и запуск программ на Linux.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::files::{data_folders, parse_entry, terminal};
use super::{has, spawn};
use crate::image;

/// Программы по умолчанию для лаунчера: файлы, терминал, диспетчер задач.
pub fn defaults() -> Vec<(String, String)> {
    let applications = |names: &[&str]| -> Option<String> {
        names.iter().find_map(|name| {
            data_folders()
                .iter()
                .map(|f| f.join("applications").join(format!("{name}.desktop")))
                .find(|p| p.exists())
                .map(|p| p.to_string_lossy().into_owned())
        })
    };
    let terminal_name = terminal().map(|(name, _)| name).unwrap_or_default();
    let terminal_ids = [
        "org.kde.konsole",
        "org.gnome.Terminal",
        "org.gnome.Ptyxis",
        terminal_name.as_str(),
    ];
    [
        (crate::i18n::tr("Файлы", "Files"), applications(&["org.kde.dolphin", "org.gnome.Nautilus", "thunar", "nemo", "pcmanfm"])),
        (crate::i18n::tr("Редактор", "Editor"), applications(&["org.kde.kate", "org.kde.kwrite", "org.gnome.TextEditor", "org.xfce.mousepad"])),
        (crate::i18n::tr("Терминал", "Terminal"), applications(&terminal_ids)),
        (crate::i18n::tr("Системный монитор", "System Monitor"), applications(&["org.kde.plasma-systemmonitor", "org.gnome.SystemMonitor", "xfce4-taskmanager"])),
    ]
    .into_iter()
    .filter_map(|(name, target)| Some((name.to_string(), target?)))
    .collect()
}

fn picture(path: &Path) -> Option<String> {
    let mime = match path.extension()?.to_str()?.to_lowercase().as_str() {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    let size = fs::metadata(path).ok()?.len();
    if size > 1_500_000 {
        return None;
    }
    Some(image::data_url(mime, &fs::read(path).ok()?))
}

/// Ищет значок по имени в темах значков.
fn themed(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return picture(Path::new(name));
    }
    let mut roots: Vec<PathBuf> = data_folders().into_iter().map(|f| f.join("icons")).collect();
    roots.extend(dirs::home_dir().map(|h| h.join(".icons")));
    const PLACES: [&str; 10] = [
        "hicolor/64x64/apps",
        "hicolor/scalable/apps",
        "hicolor/128x128/apps",
        "hicolor/48x48/apps",
        "breeze/apps/48",
        "breeze/places/64",
        "breeze/mimetypes/64",
        "Adwaita/scalable/mimetypes",
        "hicolor/256x256/apps",
        "hicolor/32x32/apps",
    ];
    for place in PLACES {
        for root in &roots {
            for extension in ["svg", "png"] {
                let path = root.join(place).join(format!("{name}.{extension}"));
                if let Some(found) = picture(&path) {
                    return Some(found);
                }
            }
        }
    }
    ["png", "svg"]
        .iter()
        .find_map(|e| picture(&PathBuf::from(format!("/usr/share/pixmaps/{name}.{e}"))))
}

/// Значок программы, папки или файла по его расширению.
pub fn icon(path: &str) -> Option<String> {
    let path = Path::new(path);
    if path.extension().is_some_and(|e| e == "desktop") {
        let entry = parse_entry(&fs::read_to_string(path).ok()?, "")?;
        return themed(&entry.icon);
    }
    if path.is_dir() {
        return themed("folder");
    }
    let kind = match path.extension()?.to_str()?.to_lowercase().as_str() {
        "pdf" => "application-pdf",
        "zip" | "7z" | "rar" | "gz" | "xz" | "zst" => "application-zip",
        "mp3" | "flac" | "ogg" | "wav" => "audio-x-generic",
        "mp4" | "mkv" | "webm" | "mov" => "video-x-generic",
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "image-x-generic",
        _ => "text-x-generic",
    };
    themed(kind)
}

/// Миниатюра содержимого, а если её нет — значок.
pub fn preview(path: &str) -> Option<String> {
    picture(Path::new(path)).or_else(|| icon(path))
}

/// Страницы параметров Windows, которые просит интерфейс, и их замены.
fn settings_page(target: &str) -> Option<(&'static str, &'static [&'static str])> {
    let (kde, gnome): (&[&str], &[&str]) = match target {
        "ms-settings:network" | "ms-availablenetworks:" => (&["kcm_networkmanagement"], &["wifi"]),
        "ms-settings:bluetooth" => (&["kcm_bluetooth"], &["bluetooth"]),
        _ => return None,
    };
    if has("systemsettings") {
        Some(("systemsettings", kde))
    } else if has("kcmshell6") {
        Some(("kcmshell6", kde))
    } else {
        Some(("gnome-control-center", gnome))
    }
}

pub fn open(target: &str, admin: bool) -> Result<(), String> {
    if admin {
        return Err(crate::i18n::tr("Запуск с правами администратора в Linux не поддерживается", "Running as administrator is not supported on Linux").into());
    }
    let command = if let Some((program, args)) = settings_page(target) {
        let mut command = Command::new(program);
        command.args(args);
        command
    } else if target.ends_with(".desktop") && Path::new(target).is_file() {
        let mut command = Command::new("gio");
        command.args(["launch", target]);
        command
    } else if Path::new(target).is_file() && is_program(Path::new(target)) {
        // Исполняемый файл из лаунчера: пользователь добавил его сам.
        Command::new(target)
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(target);
        command
    };
    spawn(command).map_err(|_| crate::i18n::tr("Не удалось открыть", "Could not open").to_string())
}

/// Файл с правом запуска и заголовком программы: ELF, сценарий или AppImage.
fn is_program(path: &Path) -> bool {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let executable = fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    let mut head = [0u8; 4];
    executable
        && fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok()
        && (head == *b"\x7fELF" || head.starts_with(b"#!"))
}
