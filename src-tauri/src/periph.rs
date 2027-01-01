//! Заряд периферии: то, что знает Windows (Bluetooth), и опрос приёмников
//! ASUS ROG, Logitech и Compx по HID. Посылаются только запросы на чтение.

use crate::patience::{aside, Lane};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};
use serde::Serialize;

use crate::system;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Peripheral {
    pub name: String,
    pub level: u8,
    /// «mouse», «keyboard», «headphones», «phone», «gamepad» или «other».
    pub kind: String,
}

pub fn entry(name: String, level: u8, kind: &str) -> Peripheral {
    Peripheral {
        name,
        level,
        kind: kind.into(),
    }
}

/// Когда Windows не сказала, что это, — по названию. Порядок важен:
/// в «iPhone» есть «phone», а в «headphones» тоже.
fn kind_by_name(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["headphone", "headset", "earbud", "buds", "airpods", "ear (", " ear", "hd ", "wh-", "wf-", "наушник"]) {
        "headphones"
    } else if has(&["keyboard", "клавиатура", "kb"]) {
        "keyboard"
    } else if has(&["mouse", "мышь", "rog", "mx "]) {
        "mouse"
    } else if has(&["controller", "gamepad", "dualsense", "xbox"]) {
        "gamepad"
    } else if has(&["iphone", "galaxy", "pixel", "redmi", "poco", "xiaomi", "ultra", "phone"]) {
        "phone"
    } else {
        "other"
    }
}

/// Что показывать из заряда, известного Windows. Она помнит и отключённые
/// устройства, поэтому они отсеиваются по списку сопряжённых.
fn connected_only(levels: Vec<(String, u8)>, paired: &[system::Paired]) -> Vec<Peripheral> {
    let mut found: Vec<Peripheral> = Vec::new();
    for (raw, level) in levels {
        let name = tidy(&raw);
        let known: Vec<&system::Paired> = paired
            .iter()
            .filter(|p| name.starts_with(&p.name) || p.name.starts_with(&name))
            .collect();
        if !known.is_empty() && !known.iter().any(|p| p.connected) {
            continue;
        }
        if found.iter().any(|p| p.name == name) {
            continue;
        }
        let kind = known
            .iter()
            .map(|p| p.kind)
            .find(|kind| *kind != "other")
            .unwrap_or_else(|| kind_by_name(&name));
        found.push(entry(name, level, kind));
    }
    found
}

const ASUS: u16 = 0x0B05;
const LOGITECH: u16 = 0x046D;
/// Приёмники на чипе Compx: DAREU, VGN, ATK и другие мыши.
const COMPX: [u16; 2] = [0x260D, 0x3554];
const WAIT: Duration = Duration::from_millis(250);

/// Читает ответы, пока не придёт подходящий или не выйдет время.
fn answer(device: &HidDevice, matches: impl Fn(&[u8]) -> bool) -> Option<[u8; 65]> {
    let deadline = Instant::now() + WAIT;
    let mut buffer = [0u8; 65];
    while Instant::now() < deadline {
        match device.read_timeout(&mut buffer, 60) {
            Ok(n) if n > 0 && matches(&buffer) => return Some(buffer),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

/// Ответ мыши ASUS на запрос «заряд» (0x12 0x07): процент в пятом байте.
fn asus_level(reply: &[u8]) -> Option<u8> {
    (reply.len() > 5 && reply[1] == 0x12 && reply[2] == 0x07 && (1..=100).contains(&reply[5]))
        .then(|| reply[5])
}

fn asus(device: &HidDevice) -> Option<u8> {
    // У приёмника ROG Omni мышь отвечает на отчёт 3, у проводных и старых — на 0.
    for report in [0x03u8, 0x00] {
        let mut request = [0u8; 65];
        request[..3].copy_from_slice(&[report, 0x12, 0x07]);
        if device.write(&request).is_err() {
            continue;
        }
        if let Some(level) = answer(device, |r| r[1] == 0x12 && r[2] == 0x07).and_then(|r| asus_level(&r)) {
            return Some(level);
        }
    }
    None
}

/// Запрос заряда Compx: команда 4; сумма всех 17 байт всегда 0x55.
fn compx_request() -> [u8; 17] {
    let mut request = [0u8; 17];
    request[0] = 0x08;
    request[1] = 0x04;
    request[16] = 0x55 - 0x08 - 0x04;
    request
}

/// Ответ: эхо команды, нулевой статус и процент в шестом байте.
fn compx_level(reply: &[u8]) -> Option<u8> {
    (reply.len() > 6 && reply[..3] == [0x08, 0x04, 0x00] && (1..=100).contains(&reply[6])).then(|| reply[6])
}

fn compx(device: &HidDevice) -> Option<u8> {
    device.write(&compx_request()).ok()?;
    answer(device, |r| r[..2] == [0x08, 0x04]).and_then(|r| compx_level(&r))
}

/// Запрос HID++ 2.0: возвращает параметры ответа.
fn hidpp(device: &HidDevice, index: u8, feature: u8, function: u8, params: [u8; 3]) -> Option<[u8; 16]> {
    let mut request = [0u8; 20];
    // 0x11 — длинный отчёт; 0x0A — наш идентификатор программы.
    request[..7].copy_from_slice(&[0x11, index, feature, (function << 4) | 0x0A, params[0], params[1], params[2]]);
    device.write(&request).ok()?;
    let reply = answer(device, |r| {
        // Своя функция или сообщение об ошибке (0xFF).
        r[0] == 0x11 && r[1] == index && (r[2] == feature && r[3] == request[3] || r[2] == 0xFF)
    })?;
    if reply[2] == 0xFF {
        return None;
    }
    reply[4..20].try_into().ok()
}

fn logitech(device: &HidDevice) -> Vec<u8> {
    let mut found = Vec::new();
    // 0xFF — устройство подключено напрямую, 1..6 — через приёмник.
    for index in [0xFFu8, 1, 2, 3] {
        // Возможности: 0x1004 «единая батарея» (функция 1) и старая 0x1000 (функция 0).
        for (id, function) in [(0x1004u16, 1u8), (0x1000, 0)] {
            let [high, low] = id.to_be_bytes();
            let Some(root) = hidpp(device, index, 0, 0, [high, low, 0]) else {
                continue;
            };
            if root[0] == 0 {
                continue;
            }
            if let Some(status) = hidpp(device, index, root[0], function, [0; 3]) {
                if (1..=100).contains(&status[0]) {
                    found.push(status[0]);
                    break;
                }
            }
        }
    }
    found
}

fn vendors() -> Vec<Peripheral> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let mut found: Vec<Peripheral> = Vec::new();
    for info in api.device_list() {
        // Только служебные интерфейсы производителя: обычные мышь и клавиатура не трогаются.
        let vendor = info.vendor_id();
        let known = if COMPX.contains(&vendor) {
            // У приёмника несколько служебных коллекций, заряд отдаёт только эта.
            info.usage_page() == 0xFF02 && info.usage() == 0x0002
        } else {
            matches!(vendor, ASUS | LOGITECH) && info.usage_page() >= 0xFF00
        };
        if !known {
            continue;
        }
        // This fallback is also a persisted hidden-device identity; do not change it with the UI language.
        let product = info.product_string().unwrap_or("Устройство").to_string();
        if found.iter().any(|p| p.name.starts_with(&product)) {
            continue;
        }
        let Ok(device) = info.open_device(&api) else {
            continue;
        };
        if vendor == ASUS {
            if let Some(level) = asus(&device) {
                let kind = if kind_by_name(&product) == "keyboard" { "keyboard" } else { "mouse" };
                found.push(entry(product, level, kind));
            }
        } else if COMPX.contains(&vendor) {
            if let Some(level) = compx(&device) {
                let kind = if kind_by_name(&product) == "keyboard" { "keyboard" } else { "mouse" };
                found.push(entry(product, level, kind));
            }
        } else {
            for (n, level) in logitech(&device).into_iter().enumerate() {
                let name = if n == 0 { product.clone() } else { format!("{product} {}", n + 1) };
                let kind = match kind_by_name(&name) {
                    "other" | "phone" => "mouse",
                    known => known,
                };
                found.push(entry(name, level, kind));
            }
        }
    }
    found
}

/// «HD 450BT Hands-Free AG» → «HD 450BT».
fn tidy(name: &str) -> String {
    name.trim_end_matches(" Hands-Free AG")
        .trim_end_matches(" Hands-Free HF")
        .trim_end_matches(" Avrcp Transport")
        .trim()
        .to_string()
}

pub fn read_all() -> Vec<Peripheral> {
    // Спящая мышь иногда не отвечает с первого раза.
    let mut radio = vendors();
    if radio.is_empty() {
        thread::sleep(Duration::from_millis(100));
        radio = vendors();
    }
    let paired = system::paired().unwrap_or_default();
    #[allow(unused_mut)]
    let mut known = connected_only(system::batteries(), &paired);
    // UPower знает вид устройства точнее, чем догадка по названию.
    #[cfg(target_os = "linux")]
    for device in system::powered() {
        if let Some(entry) = known.iter_mut().find(|k| k.name == tidy(&device.name)) {
            if device.kind != "other" {
                entry.kind = device.kind.into();
            }
        }
    }
    for found in known {
        if !radio.iter().any(|p| p.name == found.name) {
            radio.push(found);
        }
    }
    radio
}

#[tauri::command(async)]
pub fn peripherals() -> Vec<Peripheral> {
    static LANE: Lane = Lane::new();
    LANE.ask(Duration::from_secs(9), read_all).unwrap_or_default()
}

/// Список HID-интерфейсов производителей: без серийных номеров и путей.
/// Нужен, чтобы добавить поддержку устройства, которого у разработчика нет.
#[tauri::command(async)]
pub fn device_report() -> Result<String, String> {
    aside(|| {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let mut lines: Vec<String> = api
            .device_list()
            .map(|d| {
                format!(
                    "{:04X}:{:04X} page={:04X} usage={:04X} if={} {} | {}",
                    d.vendor_id(),
                    d.product_id(),
                    d.usage_page(),
                    d.usage(),
                    d.interface_number(),
                    d.manufacturer_string().unwrap_or(""),
                    d.product_string().unwrap_or(""),
                )
            })
            .collect();
        lines.sort();
        lines.dedup();
        let mut report = crate::trf!("CorpaIs {} · HID\n{}\n\nЗаряд, который видит CorpaIs:\n", "CorpaIs {} · HID\n{}\n\nBattery levels detected by CorpaIs:\n", env!("CARGO_PKG_VERSION"), lines.join("\n"));
        for p in read_all() {
            report.push_str(&format!("{} {}% ({})\n", p.name, p.level, p.kind));
        }
        Ok(report)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replies_and_names() {
        assert_eq!(asus_level(&[3, 0x12, 0x07, 0, 0, 85]), Some(85));
        assert_eq!(asus_level(&[3, 0x12, 0x07, 0, 0, 0]), None);
        assert_eq!(asus_level(&[3, 0x51, 0x07, 0, 0, 85]), None);
        assert_eq!(compx_request().iter().map(|&b| u32::from(b)).sum::<u32>() % 256, 0x55);
        // Пример ответа из драйвера mouse_tray: 35 %.
        assert_eq!(compx_level(&[8, 4, 0, 0, 0, 2, 0x23, 0, 0x0E, 0x94]), Some(35));
        assert_eq!(compx_level(&[8, 4, 1, 0, 0, 2, 0x23]), None);
        assert_eq!(compx_level(&[8, 4, 0, 0, 0, 2, 0]), None);
        assert_eq!(tidy("HD 450BT Hands-Free AG"), "HD 450BT");
    }

    #[test]
    fn hides_disconnected_and_tells_kinds_apart() {
        let paired = [
            system::Paired { name: "iPhone".into(), connected: true, kind: "phone" },
            system::Paired { name: "Nothing Ear (a)".into(), connected: false, kind: "headphones" },
        ];
        let levels = vec![
            ("iPhone Hands-Free HF".to_string(), 24),
            ("Nothing Ear (a) Hands-Free AG".to_string(), 70),
        ];
        let shown = connected_only(levels, &paired);
        assert_eq!(shown, [entry("iPhone".into(), 24, "phone")]);
        assert_eq!(kind_by_name("iPhone"), "phone");
        assert_eq!(kind_by_name("Nothing Ear (a)"), "headphones");
        assert_eq!(kind_by_name("Sony Headphones"), "headphones");
        assert_eq!(kind_by_name("EK868 BT keyboard"), "keyboard");
    }

    /// Не проверка, а опрос настоящих устройств: `cargo test probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe() {
        for p in read_all() {
            println!("{}: {} % ({})", p.name, p.level, p.kind);
        }
    }
}
