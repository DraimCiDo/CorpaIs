//! Живые события: микрофон и камера, раскладка и Caps Lock, загрузки, заряд устройств.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(windows)]
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
#[cfg(windows)]
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
#[cfg(windows)]
use windows::Win32::Globalization::LCIDToLocaleName;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, INPUTLANGCHANGE_FORWARD,
    WM_INPUTLANGCHANGEREQUEST,
};
#[cfg(windows)]
use winreg::enums::HKEY_CURRENT_USER;
#[cfg(windows)]
use winreg::RegKey;

#[cfg(target_os = "linux")]
use crate::linux::events::{camera_in_use, caps, desktop_name as desktop, downloads_folder, layout, vpn};
use crate::settings::Current;
use crate::{audio, periph, steam, system};

#[cfg(windows)]
const CONSENT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

/// Камера: Windows сама сообщает, когда её включают и выключают.
#[cfg(windows)]
mod camera {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    use windows::core::{implement, Ref, Result};
    use windows::Win32::Media::MediaFoundation::{
        IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback,
        IMFSensorActivitiesReportCallback_Impl, IMFSensorActivityMonitor, MFCreateSensorActivityMonitor,
    };
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    static BUSY: AtomicBool = AtomicBool::new(false);

    #[implement(IMFSensorActivitiesReportCallback)]
    struct Watcher;

    impl IMFSensorActivitiesReportCallback_Impl for Watcher_Impl {
        fn OnActivitiesReport(&self, report: Ref<'_, IMFSensorActivitiesReport>) -> Result<()> {
            let report = report.ok()?;
            let mut busy = false;
            unsafe {
                for i in 0..report.GetCount()? {
                    let device = report.GetActivityReport(i)?;
                    for j in 0..device.GetProcessCount()? {
                        busy |= device.GetProcessActivity(j)?.GetStreamingState()?.as_bool();
                    }
                }
            }
            BUSY.store(busy, Ordering::Relaxed);
            Ok(())
        }
    }

    /// Слежение живёт, пока жив этот объект.
    struct Monitor(#[allow(dead_code)] IMFSensorActivityMonitor);
    // Объект свободнопоточный, и после запуска к нему никто не обращается.
    unsafe impl Send for Monitor {}
    unsafe impl Sync for Monitor {}

    fn start() -> Result<Monitor> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let callback: IMFSensorActivitiesReportCallback = Watcher.into();
            let monitor = MFCreateSensorActivityMonitor(&callback)?;
            monitor.Start()?;
            Ok(Monitor(monitor))
        }
    }

    pub fn in_use() -> bool {
        static MONITOR: OnceLock<Option<Monitor>> = OnceLock::new();
        MONITOR.get_or_init(|| start().map_err(|e| eprintln!("камера: {e}")).ok());
        BUSY.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Indicators {
    mic: bool,
    camera: bool,
    muted: bool,
    layout: String,
    caps: bool,
    /// Номер или имя виртуального стола, если столов больше одного.
    desktop: String,
    /// Имя сетевого адаптера включённого VPN.
    vpn: String,
}

#[derive(Clone, Serialize)]
pub struct Download {
    name: String,
    size: u64,
    /// Байт в секунду.
    speed: u64,
    /// Сколько процентов готово. Браузеры этого не сообщают, известно только для Steam.
    percent: Option<u8>,
}

#[cfg(windows)]
/// Windows отмечает идущее использование нулевым временем окончания. Новые сборки
/// Windows 11 этих отметок уже не делают, поэтому одного реестра мало.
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

#[cfg(windows)]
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

#[cfg(windows)]
fn caps() -> bool {
    unsafe {
        // Первый вызов обновляет состояние клавиатуры потока.
        let _ = GetKeyState(0);
        GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0
    }
}

#[cfg(windows)]
fn desktop() -> String {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
    let read = || -> Option<String> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY).ok()?;
        let all = key.get_raw_value("VirtualDesktopIDs").ok()?.bytes;
        let current = key.get_raw_value("CurrentVirtualDesktop").ok()?.bytes;
        if all.len() / 16 < 2 || current.len() < 16 {
            return None;
        }
        let index = all.chunks(16).position(|id| id == &current[..])?;
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
        let guid = format!(
            "{{{:08X}-{:04X}-{:04X}-{}-{}}}",
            u32::from_le_bytes(current[0..4].try_into().ok()?),
            u16::from_le_bytes(current[4..6].try_into().ok()?),
            u16::from_le_bytes(current[6..8].try_into().ok()?),
            hex(&current[8..10]),
            hex(&current[10..16]),
        );
        let name = key
            .open_subkey(format!(r"Desktops\{guid}"))
            .and_then(|k| k.get_value::<String, _>("Name"))
            .unwrap_or_default();
        Some(if name.is_empty() { (index + 1).to_string() } else { name })
    };
    read().unwrap_or_default()
}

#[cfg(windows)]
/// Включённый VPN узнаётся по виду сетевого адаптера.
fn vpn() -> String {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() {
            return String::new();
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let text = |raw: &[u16]| {
            let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
            String::from_utf16_lossy(&raw[..end])
        };
        let found = rows
            .iter()
            .filter(|row| row.OperStatus == IfOperStatusUp)
            .find_map(|row| {
                is_vpn(row.Type, &text(&row.Description)).then(|| text(&row.Alias))
            });
        FreeMibTable(table as *const _);
        found.unwrap_or_default()
    }
}

#[cfg(windows)]
fn is_vpn(kind: u32, description: &str) -> bool {
    let name = description.to_lowercase();
    // Служебные фильтры повторяют адаптеры и не считаются.
    if name.contains("filter") || name.contains("teredo") || name.contains("isatap") {
        return false;
    }
    // 23 — PPP: так выглядят подключения самой Windows.
    kind == 23
        || ["wintun", "wireguard", "tap-windows", "openvpn", "vpn", "warp", "sing-tun"]
            .iter()
            .any(|mark| name.contains(mark))
}

/// Совпадение с маской, где «*» — любые знаки, «?» — один.
fn matches_mask(name: &str, mask: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let mask: Vec<char> = mask.trim().to_lowercase().chars().collect();
    let (mut n, mut m, mut star, mut resume) = (0, 0, None, 0);
    while n < name.len() {
        if m < mask.len() && (mask[m] == '?' || mask[m] == name[n]) {
            n += 1;
            m += 1;
        } else if m < mask.len() && mask[m] == '*' {
            star = Some(m);
            resume = n;
            m += 1;
        } else if let Some(s) = star {
            m = s + 1;
            resume += 1;
            n = resume;
        } else {
            return false;
        }
    }
    mask[m..].iter().all(|&c| c == '*')
}

/// Что известно о загрузках Steam между проверками.
#[derive(Default)]
struct SteamWatch {
    /// Запущен ли Steam и какой длины его журнал.
    seen: Option<(bool, Option<u64>)>,
    /// Сколько ещё проверок перечитывать описания: Steam пишет их чуть позже журнала.
    rescan: u8,
    updates: HashMap<String, steam::Update>,
    running: Vec<(String, Option<u64>)>,
    /// Счётчик принятых байт сети на прошлой проверке; 0 — его ещё нет.
    received: u64,
    progress: steam::Progress,
    active: bool,
}

/// Вызывается раз в три секунды.
fn watch_steam(app: &AppHandle, watch: &mut SteamWatch) {
    let started = steam::started();
    let seen = Some((started, steam::log_length()));
    if watch.seen != seen {
        watch.seen = seen;
        watch.rescan = 3;
        watch.running = if started { steam::running() } else { Vec::new() };
    }
    if watch.rescan > 0 {
        watch.rescan -= 1;
        let now: HashMap<String, steam::Update> =
            steam::updates().into_iter().map(|u| (u.id.clone(), u)).collect();
        for (id, update) in &now {
            if watch.updates.get(id).is_some_and(|before| update.done > before.done && update.done >= update.total) {
                let _ = app.emit("steam-done", update.name.clone());
            }
        }
        watch.updates = now;
    }
    let running = watch.running.iter().find_map(|(id, logged)| Some((watch.updates.get(id)?, *logged)));
    let Some((update, logged)) = running else {
        if std::mem::take(&mut watch.active) {
            watch.received = 0;
            watch.progress = steam::Progress::default();
            let _ = app.emit("steam", None::<Download>);
        }
        return;
    };
    let total = system::traffic().0;
    let fresh = if watch.received == 0 { 0 } else { total.saturating_sub(watch.received) };
    watch.received = total;
    watch.active = true;
    let download = Download {
        name: update.name.clone(),
        percent: Some(watch.progress.percent(update, logged, fresh)),
        size: update.total,
        speed: fresh / 3,
    };
    let _ = app.emit("steam", Some(download));
}

fn current(app: &AppHandle) -> Indicators {
    Indicators {
        #[cfg(windows)]
        mic: audio::microphone_in_use() || in_use("microphone"),
        #[cfg(windows)]
        camera: camera::in_use() || in_use("webcam"),
        #[cfg(target_os = "linux")]
        mic: crate::linux::audio::microphone_in_use(),
        #[cfg(target_os = "linux")]
        camera: camera_in_use(),
        muted: audio::microphone_muted(app),
        layout: layout(),
        caps: caps(),
        desktop: desktop(),
        vpn: vpn(),
    }
}

#[tauri::command(async)]
pub fn indicators(app: AppHandle) -> Indicators {
    current(&app)
}

/// Следующая раскладка в окне, где печатают. Остров фокус не берёт, поэтому
/// впереди остаётся окно пользователя.
#[cfg(windows)]
#[tauri::command(async)]
pub fn next_layout() -> Result<(), String> {
    unsafe {
        PostMessageW(
            Some(GetForegroundWindow()),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(INPUTLANGCHANGE_FORWARD as usize),
            LPARAM(0),
        )
    }
    .map_err(|_| crate::i18n::tr("Это окно не даёт сменить раскладку", "This window does not allow switching keyboard layout").to_string())
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn next_layout() -> Result<(), String> {
    crate::linux::events::next_layout()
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

#[cfg(windows)]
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
    kind: String,
}

pub fn watch(app: AppHandle) {
    let fast = app.clone();
    thread::spawn(move || {
        let mut last = current(&fast);
        #[cfg(windows)]
        let mut step = 0;
        loop {
            // На Linux каждый опрос запускает pactl и ходит в D-Bus: реже.
            #[cfg(target_os = "linux")]
            let next = {
                thread::sleep(Duration::from_millis(1200));
                current(&fast)
            };
            // Раскладка и Caps Lock читаются дёшево, и задержка в них заметна.
            #[cfg(windows)]
            let next = {
                thread::sleep(Duration::from_millis(100));
                step = (step + 1) % 5;
                if step == 0 {
                    current(&fast)
                } else {
                    Indicators { layout: layout(), caps: caps(), ..last.clone() }
                }
            };
            if next != last {
                last = next.clone();
                let _ = fast.emit("indicators", next);
            }
        }
    });

    thread::spawn(move || {
        let mut folder = downloads_folder();
        let mut downloads = Downloads::default();
        let mut downloading = false;
        let mut warned: HashSet<String> = HashSet::new();
        let mut battery_check: Option<Instant> = None;
        let mut devices: Option<HashSet<String>> = None;
        let mut steam = SteamWatch::default();
        let mut ticks = 0u32;
        loop {
            thread::sleep(Duration::from_secs(1));
            ticks += 1;
            let (custom, masks, threshold) = app
                .state::<Current>()
                .0
                .lock()
                .map(|s| (s.download_folder.clone(), s.download_ignore.clone(), s.bt_threshold as u8))
                .unwrap_or_default();
            let wanted = if custom.is_empty() {
                downloads_folder()
            } else {
                Some(PathBuf::from(custom))
            };
            if wanted != folder {
                folder = wanted;
                downloads = Downloads::default();
            }
            if ticks % 3 == 0 {
                watch_steam(&app, &mut steam);
            }
            if let Some(folder) = &folder {
                let mut files = listing(folder);
                files.retain(|name, _| !masks.iter().any(|mask| matches_mask(name, mask)));
                let (active, finished) = downloads.update(&files);
                if active.is_some() || downloading {
                    downloading = active.is_some();
                    let payload = active.map(|(name, size, speed)| Download { name, size, speed, percent: None });
                    let _ = app.emit("download", payload);
                }
                for (name, size) in finished {
                    let path = folder.join(&name).to_string_lossy().into_owned();
                    let _ = app.emit("downloaded", Finished { name, size, path });
                }
            }
            if battery_check.is_none_or(|at| at.elapsed() >= Duration::from_secs(30)) {
                battery_check = Some(Instant::now());
                let all: Vec<LowBattery> = periph::read_all()
                    .into_iter()
                    .map(|p| LowBattery { name: p.name, level: p.level, kind: p.kind })
                    .collect();
                let _ = app.emit("device-batteries", all.clone());
                for device in &all {
                    // Появилось после запуска — значит только что подключили.
                    if devices.as_ref().is_some_and(|known| !known.contains(&device.name)) {
                        let _ = app.emit("device-connected", device.clone());
                    }
                    if device.level <= threshold && warned.insert(device.name.clone()) {
                        let _ = app.emit("low-battery", device.clone());
                    } else if device.level > threshold.saturating_add(10) {
                        warned.remove(&device.name);
                    }
                }
                devices = Some(all.into_iter().map(|d| d.name).collect());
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
    fn masks() {
        assert!(matches_mask("Setup-1.2.EXE", "setup-*.exe"));
        assert!(matches_mask("a.crdownload", "*.crdownload"));
        assert!(!matches_mask("a.crdownload.zip", "*.crdownload"));
    }

    #[cfg(windows)]
    #[test]
    fn vpn_adapters() {
        assert!(is_vpn(53, "WireGuard Tunnel"));
        assert!(is_vpn(23, "My connection"));
        assert!(!is_vpn(6, "Realtek Gaming GbE Family Controller"));
        assert!(!is_vpn(53, "Wintun Userspace Tunnel-WFP Filter"));
    }

    #[test]
    fn a_copied_file_is_not_a_download() {
        let mut d = Downloads::default();
        d.update(&folder(&[]));
        assert_eq!(d.update(&folder(&[("copy.zip", 5)])).1, vec![]);
    }
}
