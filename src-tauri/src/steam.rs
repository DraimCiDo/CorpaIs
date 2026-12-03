//! Загрузки Steam: что качается — по журналу Steam, названия — по манифестам.
//! Сам манифест во время загрузки не обновляется, поэтому одного его мало.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

#[cfg(windows)]
use winreg::enums::HKEY_CURRENT_USER;
#[cfg(windows)]
use winreg::RegKey;

#[derive(Debug, PartialEq)]
pub struct Update {
    pub id: String,
    pub name: String,
    pub done: u64,
    pub total: u64,
}

/// Подпись загрузки. Steam записывает скачанное не всегда по ходу дела, поэтому
/// процент показывается, только если цифра изменилась уже во время этой загрузки:
/// иначе это был бы процент с прошлой паузы.
pub fn label(update: &Update, first: u64) -> String {
    if update.done == first {
        return update.name.clone();
    }
    format!("{} · {} %", update.name, update.done * 100 / update.total)
}

/// Значения ключа из текстового формата Valve: `"ключ"  "значение"`.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    text.lines().filter_map(move |line| {
        let mut parts = line.split('"');
        let (_, found, _, value) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        found.eq_ignore_ascii_case(key).then_some(value)
    })
}

fn parse(manifest: &str) -> Option<Update> {
    let number = |key| values(manifest, key).next()?.parse::<u64>().ok();
    let (total, done) = (number("BytesToDownload")?, number("BytesDownloaded")?);
    (total > 0).then(|| Update {
        id: values(manifest, "appid").next().unwrap_or_default().into(),
        name: values(manifest, "name").next().unwrap_or_default().into(),
        done: done.min(total),
        total,
    })
}

#[cfg(windows)]
fn root() -> Option<PathBuf> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|key| key.get_value::<String, _>("SteamPath"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(windows)]
/// Номер процесса Steam; ноль — Steam закрыт.
fn started() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .and_then(|key| key.get_value::<u32, _>("pid"))
        .is_ok_and(|pid| pid != 0)
}

#[cfg(target_os = "linux")]
fn root() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    [
        ".steam/steam",
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ]
    .iter()
    .map(|path| home.join(path))
    .find(|path| path.join("steamapps").is_dir())
}

/// Идёт ли процесс с именем «steam».
#[cfg(target_os = "linux")]
fn started() -> bool {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|p| fs::read_to_string(p.path().join("comm")).is_ok_and(|name| name.trim() == "steam"))
}

/// Приложения, которые по журналу обновляются сейчас. Пауза, отмена и
/// окончание переводят их в «None» или «Stopping».
fn running_in(log: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in log.lines() {
        let Some((_, rest)) = line.split_once("] AppID ") else {
            continue;
        };
        let Some((id, what)) = rest.split_once(' ') else {
            continue;
        };
        let running = match what.strip_prefix("App update changed : ") {
            Some(flags) => flags.contains("Running Update") && !flags.contains("Stopping"),
            None if what.starts_with("update canceled") => false,
            None => continue,
        };
        found.retain(|other| other != id);
        if running {
            found.push(id.into());
        }
    }
    found
}

/// Конец журнала: целиком он бывает в несколько мегабайт.
fn log_tail() -> Option<String> {
    const TAIL: u64 = 256 * 1024;
    let mut file = fs::File::open(root()?.join("logs").join("content_log.txt")).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Что Steam качает или ставит прямо сейчас.
pub fn running() -> Vec<String> {
    if !started() {
        return Vec::new();
    }
    log_tail().map(|log| running_in(&log)).unwrap_or_default()
}

fn libraries() -> Vec<PathBuf> {
    let Some(root) = root() else {
        return Vec::new();
    };
    let mut found = vec![root.join("steamapps")];
    if let Ok(text) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for path in values(&text, "path") {
            let folder = PathBuf::from(path.replace("\\\\", "\\")).join("steamapps");
            if !found.contains(&folder) {
                found.push(folder);
            }
        }
    }
    found
}

/// Все приложения, у которых есть что скачивать (в том числе уже скачанное).
pub fn updates() -> Vec<Update> {
    libraries()
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| parse(&fs::read_to_string(entry.path()).ok()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_from_a_manifest() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"10\"\n\t\"name\"\t\t\"Game\"\n\t\"BytesToDownload\"\t\t\"200\"\n\t\"BytesDownloaded\"\t\t\"50\"\n}";
        assert_eq!(
            parse(text),
            Some(Update { id: "10".into(), name: "Game".into(), done: 50, total: 200 })
        );
        assert_eq!(parse("\"AppState\" {}"), None);
    }

    #[test]
    fn shows_percent_only_when_it_moves() {
        let update = Update { id: "10".into(), name: "Game".into(), done: 50, total: 200 };
        assert_eq!(label(&update, 50), "Game");
        assert_eq!(label(&update, 20), "Game · 25 %");
    }

    #[test]
    fn follows_the_log() {
        let mut log = String::from(
            "[2026-11-27 16:24:51] AppID 10 state changed : Update Required,\n\
             [2026-11-27 16:24:51] AppID 10 App update changed : Running Update,Reconfiguring,\n\
             [2026-11-27 16:24:52] Current download rate: 0.000 Mbps\n\
             [2026-11-27 16:24:53] AppID 20 App update changed : Running Update,Downloading,Staging,\n",
        );
        assert_eq!(running_in(&log), ["10", "20"]);
        log.push_str("[2026-11-27 16:24:59] AppID 10 update canceled : Disabled (Suspended)\n");
        log.push_str("[2026-11-27 16:25:00] AppID 20 App update changed : None\n");
        assert!(running_in(&log).is_empty());
    }

    /// `cargo test probe_steam -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe_steam() {
        println!("running: {:?}", running());
    }
}
