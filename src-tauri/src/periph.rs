//! Заряд периферии: то, что знает Windows (Bluetooth), и опрос приёмников
//! ASUS ROG и Logitech по HID. Посылаются только запросы на чтение.

use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};
use serde::Serialize;

use crate::system;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Peripheral {
    pub name: String,
    pub level: u8,
}

const ASUS: u16 = 0x0B05;
const LOGITECH: u16 = 0x046D;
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
        if !matches!(vendor, ASUS | LOGITECH) || info.usage_page() < 0xFF00 {
            continue;
        }
        let product = info.product_string().unwrap_or("Устройство").to_string();
        if found.iter().any(|p| p.name.starts_with(&product)) {
            continue;
        }
        let Ok(device) = info.open_device(&api) else {
            continue;
        };
        if vendor == ASUS {
            if let Some(level) = asus(&device) {
                found.push(Peripheral { name: product, level });
            }
        } else {
            for (n, level) in logitech(&device).into_iter().enumerate() {
                let name = if n == 0 { product.clone() } else { format!("{product} {}", n + 1) };
                found.push(Peripheral { name, level });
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
    for (name, level) in system::batteries() {
        let name = tidy(&name);
        if !radio.iter().any(|p| p.name == name) {
            radio.push(Peripheral { name, level });
        }
    }
    radio
}

#[tauri::command(async)]
pub fn peripherals() -> Vec<Peripheral> {
    read_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replies_and_names() {
        assert_eq!(asus_level(&[3, 0x12, 0x07, 0, 0, 85]), Some(85));
        assert_eq!(asus_level(&[3, 0x12, 0x07, 0, 0, 0]), None);
        assert_eq!(asus_level(&[3, 0x51, 0x07, 0, 0, 85]), None);
        assert_eq!(tidy("HD 450BT Hands-Free AG"), "HD 450BT");
    }

    /// Не проверка, а опрос настоящих устройств: `cargo test probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe() {
        for p in read_all() {
            println!("{}: {} %", p.name, p.level);
        }
    }
}
