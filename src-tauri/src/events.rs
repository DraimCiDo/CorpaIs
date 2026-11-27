//! Живые события: микрофон и камера, раскладка и Caps Lock, загрузки, заряд устройств.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Win32::Globalization::LCIDToLocaleName;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::{audio, system};

const CONSENT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const LOW_BATTERY: u8 = 20;

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Indicators {
    mic: bool,
    camera: bool,
    muted: bool,
    layout: String,
    caps: bool,
}

#[derive(Clone, Serialize)]
pub struct Download {
    name: String,
    size: u64,
    /// Байт в секунду.
    speed: u64,
}

/// Windows отмечает идущее использование нулевым временем окончания.
fn in_use(device: &str) -> bool {
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!(r"{CONSENT}\{device}"))
    else {
        return false;
    };
    let active = |key: &RegKey| {
        key.get_value::<u64, _>("LastUsedTimeStop").is_ok_and(|stop| stop == 0)
            && key.get_value::<u64, _>("LastUsedTimeStart").is_ok_and(|start| start != 0)
    };
    let any = |key: &RegKey| {
        key.enum_keys()
            .flatten()
            .filter_map(|name| key.open_subkey(name).ok())
            .any(|sub| active(&sub))
    };
    any(&root) || root.open_subkey("NonPackaged").is_ok_and(|key| any(&key))
}

/// «RU», «EN» — раскладка окна, в котором печатают.
fn layout() -> String {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let language = GetKeyboardLayout(thread).0 as usize & 0xffff;
        if language == 0 {
            return String::new();
        }
        let mut name = [0u16; 85];
        if LCIDToLocaleName(language as u32, Some(&mut name), 0) == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&name[..2]).to_uppercase()
    }
}

fn caps() -> bool {
    unsafe {
        // Первый вызов обновляет состояние клавиатуры потока.
        let _ = GetKeyState(0);
        GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0
    }
}

fn current(app: &AppHandle) -> Indicators {
    Indicators {
        mic: in_use("microphone"),
        camera: in_use("webcam"),
        muted: audio::microphone_muted(app),
        layout: layout(),
        caps: caps(),
    }
}

#[tauri::command(async)]
pub fn indicators(app: AppHandle) -> Indicators {
    current(&app)
}

#[tauri::command(async)]
pub fn toggle_mic(app: AppHandle) -> Result<bool, String> {
    audio::toggle_microphones(&app)
}

pub fn is_partial(name: &str) -> bool {
    [".crdownload", ".part", ".partial", ".opdownload", ".download"]
        .iter()
        .any(|ending| name.to_lowercase().ends_with(ending))
}

/// Следит за папкой по снимкам «имя → размер».
#[derive(Default)]
pub struct Downloads {
    files: Option<HashSet<String>>,
    partial: HashMap<String, u64>,
}

impl Downloads {
    /// Возвращает идущую загрузку (имя, размер, прирост) и только что законченные файлы.
    pub fn update(
        &mut self,
        now: &HashMap<String, u64>,
    ) -> (Option<(String, u64, u64)>, Vec<(String, u64)>) {
        let partial: HashMap<String, u64> = now
            .iter()
            .filter(|(name, _)| is_partial(name))
            .map(|(name, size)| (name.clone(), *size))
            .collect();
        let files: HashSet<String> = now.keys().filter(|n| !is_partial(n)).cloned().collect();

        // Законченное: только что пропала недокачка и появился новый файл.
        let finished = match &self.files {
            Some(before) if self.partial.keys().any(|name| !partial.contains_key(name)) => files
                .difference(before)
                // Firefox создаёт пустой файл рядом с недокачкой.
                .filter(|name| now[*name] > 0)
                .map(|name| (name.clone(), now[name]))
                .collect(),
            _ => Vec::new(),
        };

        let active = partial
            .iter()
            .map(|(name, size)| {
                let before = self.partial.get(name).copied().unwrap_or(*size);
                (name.clone(), *size, size.saturating_sub(before))
            })
            .filter(|(_, _, grown)| *grown > 0)
            .max_by_key(|(_, _, grown)| *grown);

        self.files = Some(files);
        self.partial = partial;
        (active, finished)
    }
}

fn downloads_folder() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Downloads"))
}

fn listing(folder: &PathBuf) -> HashMap<String, u64> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (entry.file_name().to_string_lossy().into_owned(), meta.len()))
        })
        .collect()
}

#[derive(Clone, Serialize)]
struct Finished {
    name: String,
    size: u64,
    path: String,
}

#[derive(Clone, Serialize)]
struct LowBattery {
    name: String,
    level: u8,
}

pub fn watch(app: AppHandle) {
    let fast = app.clone();
    thread::spawn(move || {
        let mut last = current(&fast);
        loop {
            thread::sleep(Duration::from_millis(500));
            let next = current(&fast);
            if next != last {
                last = next.clone();
                let _ = fast.emit("indicators", next);
            }
        }
    });

    thread::spawn(move || {
        let folder = downloads_folder();
        let mut downloads = Downloads::default();
        let mut downloading = false;
        let mut warned: HashSet<String> = HashSet::new();
        let mut battery_check = Instant::now();
        loop {
            thread::sleep(Duration::from_secs(1));
            if let Some(folder) = &folder {
                let (active, finished) = downloads.update(&listing(folder));
                if active.is_some() || downloading {
                    downloading = active.is_some();
                    let payload = active.map(|(name, size, speed)| Download { name, size, speed });
                    let _ = app.emit("download", payload);
                }
                for (name, size) in finished {
                    let path = folder.join(&name).to_string_lossy().into_owned();
                    let _ = app.emit("downloaded", Finished { name, size, path });
                }
            }
            if battery_check.elapsed() >= Duration::from_secs(180) {
                battery_check = Instant::now();
                for (name, level) in system::batteries() {
                    if level <= LOW_BATTERY && warned.insert(name.clone()) {
                        let _ = app.emit("low-battery", LowBattery { name, level });
                    } else if level > LOW_BATTERY + 10 {
                        warned.remove(&name);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(items: &[(&str, u64)]) -> HashMap<String, u64> {
        items.iter().map(|(n, s)| (n.to_string(), *s)).collect()
    }

    #[test]
    fn reports_progress_then_the_finished_file() {
        let mut d = Downloads::default();
        assert_eq!(d.update(&folder(&[("old.zip", 5)])), (None, vec![]));
        d.update(&folder(&[("old.zip", 5), ("x.crdownload", 10)]));
        let (active, _) = d.update(&folder(&[("old.zip", 5), ("x.crdownload", 30)]));
        assert_eq!(active, Some(("x.crdownload".into(), 30, 20)));
        let (active, done) = d.update(&folder(&[("old.zip", 5), ("film.mp4", 40)]));
        assert_eq!((active, done), (None, vec![("film.mp4".into(), 40)]));
    }

    #[test]
    fn a_copied_file_is_not_a_download() {
        let mut d = Downloads::default();
        d.update(&folder(&[]));
        assert_eq!(d.update(&folder(&[("copy.zip", 5)])).1, vec![]);
    }
}
