//! Вкладка «Управление» на Linux: радио, тема, яркость, нагрузка и сон.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use tauri::State;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::linux::{self, desktop, has, output, property, run, session_bus, system_bus, Desktop};

#[derive(Serialize)]
pub struct Switches {
    /// `None`, если такого радио в компьютере нет.
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    network: String,
    #[serde(rename = "wifiName")]
    wifi_name: Option<String>,
    dark: bool,
}

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// Все объекты службы вместе с их свойствами.
fn objects(service: &str) -> Vec<(OwnedObjectPath, Interfaces)> {
    let read = || -> Option<HashMap<OwnedObjectPath, Interfaces>> {
        let reply = system_bus()
            .ok()?
            .call_method(
                Some(service),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .ok()?;
        reply.body().deserialize().ok()
    };
    read().unwrap_or_default().into_iter().collect()
}

fn text(properties: &HashMap<String, OwnedValue>, key: &str) -> String {
    properties
        .get(key)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or_default()
        .to_string()
}

fn boolean(properties: &HashMap<String, OwnedValue>, key: &str) -> bool {
    properties
        .get(key)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// Адаптеры BlueZ: путь и включён ли.
fn adapters() -> Vec<(OwnedObjectPath, bool)> {
    objects("org.bluez")
        .into_iter()
        .filter_map(|(path, all)| {
            let on = boolean(all.get("org.bluez.Adapter1")?, "Powered");
            Some((path, on))
        })
        .collect()
}

fn has_wifi() -> bool {
    fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.path().join("wireless").exists() || entry.path().join("phy80211").exists())
}

fn wifi() -> Option<bool> {
    has_wifi()
        .then(|| output("nmcli", &["radio", "wifi"]))
        .flatten()
        .map(|state| state.trim() == "enabled")
}

/// По одному снимку nmcli отделяем Wi-Fi от Ethernet и VPN.
fn connection_names(list: &str) -> (String, Option<String>) {
    let mut network = None;
    let mut wlan = None;
    for (kind, escaped) in list.lines().filter_map(|line| line.split_once(':')) {
        let wifi = matches!(kind, "wifi" | "802-11-wireless");
        if !wifi && !matches!(kind, "ethernet" | "802-3-ethernet") {
            continue;
        }
        let name = escaped.replace("\\:", ":").replace("\\\\", "\\");
        if !name.is_empty() {
            network.get_or_insert_with(|| name.clone());
            if wifi && wlan.is_none() {
                wlan = Some(name);
            }
        }
    }
    (network.unwrap_or_default(), wlan)
}

fn dark_theme() -> bool {
    if desktop() == Desktop::Kde {
        return output("kreadconfig6", &["--group", "General", "--key", "ColorScheme"])
            .or_else(|| output("kreadconfig5", &["--group", "General", "--key", "ColorScheme"]))
            .is_some_and(|name| name.to_lowercase().contains("dark"));
    }
    output("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"])
        .is_some_and(|value| value.contains("dark"))
}

#[tauri::command(async)]
pub fn switches() -> Switches {
    let adapters = adapters();
    let list = output("nmcli", &["-t", "-f", "TYPE,NAME", "connection", "show", "--active"])
        .unwrap_or_default();
    let (network, wifi_name) = connection_names(&list);
    Switches {
        wifi: wifi(),
        bluetooth: (!adapters.is_empty()).then(|| adapters.iter().any(|(_, on)| *on)),
        network,
        wifi_name,
        dark: dark_theme(),
    }
}

#[tauri::command(async)]
pub fn set_radio(kind: String, on: bool) -> Result<(), String> {
    match kind.as_str() {
        "wifi" => run("nmcli", &["radio", "wifi", if on { "on" } else { "off" }]),
        "bluetooth" => {
            let adapters = adapters();
            if adapters.is_empty() {
                return Err(crate::i18n::tr("Такого адаптера нет", "Adapter not found").into());
            }
            // Заблокированный адаптер нельзя включить, не сняв блокировку.
            if on && has("rfkill") {
                let _ = run("rfkill", &["unblock", "bluetooth"]);
            }
            let bus = system_bus().map_err(|e| e.to_string())?;
            for (path, _) in adapters {
                bus.call_method(
                    Some("org.bluez"),
                    path.as_str(),
                    Some("org.freedesktop.DBus.Properties"),
                    "Set",
                    &("org.bluez.Adapter1", "Powered", zbus::zvariant::Value::from(on)),
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        _ => Err(crate::i18n::tr("Неизвестное радио", "Unknown radio").into()),
    }
}

#[tauri::command(async)]
pub fn set_dark(on: bool) -> Result<(), String> {
    if desktop() == Desktop::Kde {
        return run("plasma-apply-colorscheme", &[if on { "BreezeDark" } else { "BreezeLight" }]);
    }
    let scheme = if on { "prefer-dark" } else { "prefer-light" };
    run("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", scheme])
}

#[derive(Serialize)]
pub struct Device {
    name: String,
    connected: bool,
    battery: Option<u8>,
}

/// Вид по значку, который BlueZ и UPower назначают устройству.
pub fn kind_of_icon(icon: &str) -> &'static str {
    match icon {
        "input-keyboard" => "keyboard",
        "input-mouse" | "input-tablet" => "mouse",
        "input-gaming" => "gamepad",
        "audio-headset" | "audio-headphones" => "headphones",
        "audio-card" => "speaker",
        "phone" => "phone",
        "camera-video" | "camera-photo" => "camera",
        "printer" => "printer",
        "video-display" => "monitor",
        _ => "other",
    }
}

/// Тип устройства UPower; `None` — это не периферия (блок питания, батарея ноутбука).
fn upower_kind(kind: u32) -> Option<&'static str> {
    match kind {
        0..=3 => None,
        4 => Some("monitor"),
        5 => Some("mouse"),
        6 => Some("keyboard"),
        8 => Some("phone"),
        10 | 12 => Some("gamepad"),
        17 | 19 => Some("headphones"),
        18 => Some("speaker"),
        _ => Some("other"),
    }
}

pub struct Powered {
    pub name: String,
    pub level: u8,
    pub kind: &'static str,
}

fn upower() -> Vec<Powered> {
    let Ok(bus) = system_bus() else {
        return Vec::new();
    };
    const SERVICE: &str = "org.freedesktop.UPower";
    const DEVICE: &str = "org.freedesktop.UPower.Device";
    let paths = || -> Option<Vec<OwnedObjectPath>> {
        let reply = bus
            .call_method(Some(SERVICE), "/org/freedesktop/UPower", Some(SERVICE), "EnumerateDevices", &())
            .ok()?;
        reply.body().deserialize().ok()
    };
    paths()
        .unwrap_or_default()
        .iter()
        .filter_map(|path| {
            let kind = upower_kind(property(&bus, SERVICE, path.as_str(), DEVICE, "Type")?)?;
            let level: f64 = property(&bus, SERVICE, path.as_str(), DEVICE, "Percentage")?;
            // 1 — «неизвестно»: так выглядят устройства, не сообщающие заряд.
            let level_known: u32 = property(&bus, SERVICE, path.as_str(), DEVICE, "BatteryLevel").unwrap_or(1);
            let name: String = property(&bus, SERVICE, path.as_str(), DEVICE, "Model")?;
            (!name.is_empty() && (level > 0.0 || level_known > 1)).then(|| Powered {
                name,
                level: level.clamp(0.0, 100.0).round() as u8,
                kind,
            })
        })
        .collect()
}

pub struct Paired {
    pub name: String,
    pub connected: bool,
    pub kind: &'static str,
}

fn bluez() -> Vec<(Paired, Option<u8>)> {
    objects("org.bluez")
        .into_iter()
        .filter_map(|(_, all)| {
            let device = all.get("org.bluez.Device1")?;
            if !boolean(device, "Paired") {
                return None;
            }
            let name = text(device, "Alias");
            let battery = all
                .get("org.bluez.Battery1")
                .and_then(|b| b.get("Percentage"))
                .and_then(|v| v.downcast_ref::<u8>().ok());
            (!name.is_empty()).then(|| {
                (
                    Paired {
                        name,
                        connected: boolean(device, "Connected"),
                        kind: kind_of_icon(&text(device, "Icon")),
                    },
                    battery,
                )
            })
        })
        .collect()
}

pub fn paired() -> Result<Vec<Paired>, String> {
    Ok(bluez().into_iter().map(|(device, _)| device).collect())
}

/// Периферия с зарядом по данным UPower.
pub fn powered() -> Vec<Powered> {
    upower()
}

/// Заряд по именам устройств, которые его сообщают.
pub fn batteries() -> Vec<(String, u8)> {
    let mut found: Vec<(String, u8)> = bluez()
        .into_iter()
        .filter_map(|(device, level)| Some((device.name, level.filter(|_| device.connected)?)))
        .collect();
    for device in upower() {
        if !found.iter().any(|(name, _)| *name == device.name) {
            found.push((device.name, device.level));
        }
    }
    found
}

#[tauri::command(async)]
pub fn bluetooth_devices() -> Vec<Device> {
    let mut devices: Vec<Device> = bluez()
        .into_iter()
        .map(|(device, battery)| Device {
            battery: battery.filter(|_| device.connected),
            name: device.name,
            connected: device.connected,
        })
        .collect();
    devices.sort_by_key(|d| !d.connected);
    devices
}

#[derive(Serialize)]
pub struct Screen {
    name: String,
    level: u8,
}

/// Экран, яркостью которого можно управлять.
struct Panel {
    name: String,
    current: u32,
    max: u32,
    control: Control,
}

enum Control {
    /// PowerDevil в KDE: умеет и встроенный экран, и мониторы по DDC/CI.
    Plasma(String),
    /// Подсветка ноутбука из /sys.
    Backlight(String),
}

const POWERDEVIL: &str = "org.kde.org_kde_powerdevil";
const SCREENS: &str = "/org/kde/ScreenBrightness";

fn plasma_panels() -> Vec<Panel> {
    let Ok(bus) = session_bus() else {
        return Vec::new();
    };
    let names: Vec<String> =
        property(&bus, POWERDEVIL, SCREENS, "org.kde.ScreenBrightness", "DisplaysDBusNames")
            .unwrap_or_default();
    names
        .into_iter()
        .filter_map(|id| {
            let path = format!("{SCREENS}/{id}");
            let read = |name: &str| {
                property::<i32>(&bus, POWERDEVIL, &path, "org.kde.ScreenBrightness.Display", name)
            };
            let max = u32::try_from(read("MaxBrightness")?).ok().filter(|&m| m > 0)?;
            Some(Panel {
                current: u32::try_from(read("Brightness")?).ok()?,
                max,
                name: property(&bus, POWERDEVIL, &path, "org.kde.ScreenBrightness.Display", "Label")
                    .unwrap_or_else(|| crate::i18n::tr("Экран", "Display").into()),
                control: Control::Plasma(path),
            })
        })
        .collect()
}

fn number(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn backlight_panels() -> Vec<Panel> {
    fs::read_dir("/sys/class/backlight")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let max = number(&entry.path().join("max_brightness")).filter(|&m| m > 0)?;
            let id = entry.file_name().to_string_lossy().into_owned();
            Some(Panel {
                current: number(&entry.path().join("brightness"))?,
                max,
                name: crate::i18n::tr("Встроенный экран", "Built-in display").into(),
                control: Control::Backlight(id),
            })
        })
        .collect()
}

fn panels() -> Vec<Panel> {
    let plasma = plasma_panels();
    if plasma.is_empty() {
        backlight_panels()
    } else {
        plasma
    }
}

#[tauri::command(async)]
pub fn brightness() -> Vec<Screen> {
    panels()
        .into_iter()
        .map(|p| Screen {
            level: (u64::from(p.current) * 100 / u64::from(p.max)).min(100) as u8,
            name: p.name,
        })
        .collect()
}

fn apply(panel: &Panel, level: u8) -> Result<(), String> {
    let value = (u64::from(panel.max) * u64::from(level.min(100)) / 100) as u32;
    match &panel.control {
        Control::Plasma(path) => {
            // 1 — без всплывающего индикатора Plasma.
            session_bus()
                .map_err(|e| e.to_string())?
                .call_method(
                    Some(POWERDEVIL),
                    path.as_str(),
                    Some("org.kde.ScreenBrightness.Display"),
                    "SetBrightness",
                    &(value as i32, 1u32),
                )
                .map(drop)
                .map_err(|e| e.to_string())
        }
        // logind разрешает это владельцу сеанса без прав администратора.
        Control::Backlight(id) => system_bus()
            .map_err(|e| e.to_string())?
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1/session/auto",
                Some("org.freedesktop.login1.Session"),
                "SetBrightness",
                &("backlight", id.as_str(), value),
            )
            .map(drop)
            .map_err(|e| e.to_string()),
    }
}

/// `index` — номер среди тех, что вернула `brightness`; `None` — все сразу.
#[tauri::command(async)]
pub fn set_brightness(index: Option<usize>, level: u8) -> Result<(), String> {
    let mut changed = false;
    let mut last = None;
    for (position, panel) in panels().iter().enumerate() {
        if index.is_none_or(|wanted| wanted == position) {
            match apply(panel, level) {
                Ok(()) => changed = true,
                Err(error) => last = Some(error),
            }
        }
    }
    if changed {
        Ok(())
    } else {
        Err(last.unwrap_or_else(|| crate::i18n::tr("Монитор не даёт менять яркость", "The monitor does not support brightness control").into()))
    }
}

#[derive(Serialize)]
pub struct Load {
    cpu: u8,
    memory: u8,
    gpu: Option<u8>,
    /// Байт в секунду.
    down: u64,
    up: u64,
}

struct Sample {
    at: Instant,
    idle: u64,
    total: u64,
    received: u64,
    sent: u64,
}

#[derive(Default)]
pub struct Meter(Mutex<Option<Sample>>);

/// Простой и всё время процессора из первой строки /proc/stat.
fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let values: Vec<u64> = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    // Гостевое время уже входит в пользовательское.
    let total = values.iter().take(8).sum();
    let idle = values.get(3)? + values.get(4).unwrap_or(&0);
    Some((idle, total))
}

/// Занятая память в процентах из /proc/meminfo.
fn memory_used(meminfo: &str) -> Option<u8> {
    let value = |key: &str| -> Option<u64> {
        meminfo
            .lines()
            .find_map(|l| l.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let (total, free) = (value("MemTotal:")?, value("MemAvailable:")?);
    (total > 0).then(|| (total.saturating_sub(free) * 100 / total) as u8)
}

/// Принято и отправлено настоящими адаптерами: у виртуальных нет устройства.
pub(crate) fn traffic() -> (u64, u64) {
    fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.join("device").exists())
        .fold((0, 0), |(received, sent), path| {
            let read = |name: &str| {
                fs::read_to_string(path.join("statistics").join(name))
                    .ok()
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(0)
            };
            (received + read("rx_bytes"), sent + read("tx_bytes"))
        })
}

fn gpu() -> Option<u8> {
    // AMD и часть остальных отдают загрузку прямо в /sys.
    let sysfs = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| number(&e.path().join("device/gpu_busy_percent")))
        .max();
    if let Some(value) = sysfs {
        return Some(value.min(100) as u8);
    }
    if !Path::new("/proc/driver/nvidia/version").exists() {
        return None;
    }
    output("nvidia-smi", &["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"])?
        .lines()
        .filter_map(|l| l.trim().parse::<u8>().ok())
        .max()
}

/// Первый вызов только запоминает точку отсчёта.
#[tauri::command(async)]
pub fn load_meter(meter: State<'_, Meter>) -> Result<Load, String> {
    let mut state = meter.0.lock().map_err(|e| e.to_string())?;
    let stat = fs::read_to_string("/proc/stat").map_err(|e| e.to_string())?;
    let (idle, total) = cpu_times(&stat).ok_or(crate::i18n::tr("Не удалось прочитать нагрузку", "Could not read system usage"))?;
    let meminfo = fs::read_to_string("/proc/meminfo").map_err(|e| e.to_string())?;
    let (received, sent) = traffic();
    let sample = Sample { at: Instant::now(), idle, total, received, sent };
    let mut load = Load {
        cpu: 0,
        memory: memory_used(&meminfo).unwrap_or(0),
        gpu: gpu(),
        down: 0,
        up: 0,
    };
    if let Some(before) = state.as_ref() {
        let total = sample.total.saturating_sub(before.total);
        let idle = sample.idle.saturating_sub(before.idle);
        if total > 0 {
            load.cpu = (total.saturating_sub(idle) * 100 / total) as u8;
        }
        let seconds = sample.at.duration_since(before.at).as_secs_f64().max(0.001);
        load.down = (sample.received.saturating_sub(before.received) as f64 / seconds) as u64;
        load.up = (sample.sent.saturating_sub(before.sent) as f64 / seconds) as u64;
    }
    *state = Some(sample);
    Ok(load)
}

#[tauri::command(async)]
pub fn sleep_computer() -> Result<(), String> {
    linux::run("systemctl", &["suspend"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wired_or_vpn_connection_is_not_a_wifi_name() {
        let list = "vpn:Work\n802-3-ethernet:Wired\n802-11-wireless:Home\\:5G";
        assert_eq!(connection_names(list), ("Wired".into(), Some("Home:5G".into())));
        assert_eq!(connection_names("ethernet:LAN"), ("LAN".into(), None));
        assert_eq!(connection_names("vpn:Work"), (String::new(), None));
    }

    #[test]
    fn reads_proc_files() {
        assert_eq!(cpu_times("cpu  10 0 10 70 10 0 0 0 0 0\ncpu0 1"), Some((80, 100)));
        assert_eq!(memory_used("MemTotal: 1000 kB\nMemFree: 1 kB\nMemAvailable: 250 kB\n"), Some(75));
        assert_eq!(memory_used(""), None);
    }

    #[test]
    fn tells_peripherals_from_power_supplies() {
        assert_eq!(upower_kind(2), None);
        assert_eq!(upower_kind(5), Some("mouse"));
        assert_eq!(kind_of_icon("audio-headset"), "headphones");
    }
}
