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

/// Идущая загрузка. В манифест Steam пишет скачанное только на паузе, поэтому счёт
/// идёт от журнала: там есть начало и раз в минуту средняя скорость, а между
/// этими записями прибавляется принятое по сети.
#[derive(Default)]
pub struct Progress {
    id: String,
    /// Последнее, что посчитано по журналу.
    logged: u64,
    /// Принято по сети с тех пор.
    since: u64,
    shown: u64,
}

impl Progress {
    /// `logged` — счёт по журналу, `received` — принято с прошлого вызова.
    pub fn percent(&mut self, update: &Update, logged: Option<u64>, received: u64) -> u8 {
        if self.id != update.id {
            *self = Self { id: update.id.clone(), ..Self::default() };
        }
        match logged.filter(|now| *now != self.logged) {
            Some(now) => (self.logged, self.since) = (now, 0),
            None => self.since += received,
        }
        // Назад процент не идёт: сеть считает и служебные байты.
        self.shown = self.shown.max(update.done).max(self.logged + self.since);
        // До конца ещё установка: сотню Steam показывает сам.
        (self.shown.saturating_mul(100) / update.total.max(1)).min(99) as u8
    }
}

/// Секунды из начала строки журнала: «[2026-12-27 20:37:38] …».
fn stamp(line: &str) -> Option<u64> {
    let text = line.strip_prefix('[')?.get(..19)?;
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    // Нужны только промежутки: дни считаются от условного начала.
    let (y, m) = if month > 2 { (year, month) } else { (year - 1, month + 12) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + day;
    Some(days * 86_400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

/// Сколько байт приложения скачано к последней записи о скорости.
fn received_in(log: &str, id: &str) -> Option<u64> {
    let mut found: Option<(u64, u64)> = None;
    for line in log.lines() {
        let Some(now) = stamp(line) else { continue };
        if let Some((_, rest)) = line.split_once(&format!("] AppID {id} update started : download ")) {
            let done = rest.split('/').next().and_then(|n| n.parse().ok());
            found = done.map(|done| (done, now));
        } else if let Some((_, rate)) = line.split_once("] Current download rate: ") {
            let rate = rate.split(' ').next().and_then(|n| n.parse::<f64>().ok());
            if let (Some((done, since)), Some(rate)) = (found.as_mut(), rate) {
                *done += (rate * 125_000.0) as u64 * now.saturating_sub(*since);
                *since = now;
            }
        }
    }
    found.map(|(done, _)| done)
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
pub(crate) fn root() -> Option<PathBuf> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|key| key.get_value::<String, _>("SteamPath"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(windows)]
/// Номер процесса Steam; ноль — Steam закрыт.
pub fn started() -> bool {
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
pub fn started() -> bool {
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
/// Длина журнала: пока она та же, ничего не началось и не кончилось.
pub fn log_length() -> Option<u64> {
    Some(fs::metadata(root()?.join("logs").join("content_log.txt")).ok()?.len())
}

fn log_tail() -> Option<String> {
    // Начало долгой загрузки уходит далеко назад.
    const TAIL: u64 = 1024 * 1024;
    let mut file = fs::File::open(root()?.join("logs").join("content_log.txt")).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Что Steam качает или ставит прямо сейчас и сколько скачано по журналу.
pub fn running() -> Vec<(String, Option<u64>)> {
    let Some(log) = log_tail() else { return Vec::new() };
    running_in(&log)
        .into_iter()
        .map(|id| {
            let done = received_in(&log, &id);
            (id, done)
        })
        .collect()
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
    fn percent_grows_between_the_records() {
        let mut progress = Progress::default();
        let mut update = Update { id: "10".into(), name: "Game".into(), done: 50, total: 1000 };
        assert_eq!(progress.percent(&update, Some(100), 0), 10);
        assert_eq!(progress.percent(&update, Some(100), 50), 15);
        // По журналу чуть меньше, чем насчитала сеть: назад не идём.
        assert_eq!(progress.percent(&update, Some(140), 50), 15);
        assert_eq!(progress.percent(&update, Some(140), 5000), 99);
        update.id = "20".into();
        assert_eq!(progress.percent(&update, None, 0), 5);
    }

    #[test]
    fn counts_the_download_from_the_log() {
        // Настоящая загрузка: на паузе через 21 секунду Steam записал 17 697 371 952.
        let log = "[2026-12-27 20:37:38] AppID 3768760 update started : download 5177806656/53568311696, store 0/0\n\
                   [2026-12-27 20:38:06] Current download rate: 879.875 Mbps\n\
                   [2026-12-27 20:39:06] Current download rate: 931.553 Mbps\n";
        assert_eq!(received_in(log, "3768760"), Some(5_177_806_656 + 109_984_375 * 28 + 116_444_125 * 60));
        assert_eq!(received_in(log, "1"), None);
        assert_eq!(stamp("[2027-01-01 00:00:10] x").unwrap() - stamp("[2026-12-31 23:59:50] x").unwrap(), 20);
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
