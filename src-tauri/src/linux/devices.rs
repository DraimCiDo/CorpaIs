//! Вся подключённая периферия на Linux: Bluetooth, USB-устройства ввода,
//! камеры, звук и мониторы, с зарядом там, где он известен.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::linux::audio;
use crate::periph::{self, Peripheral};
use crate::system;

#[derive(Debug, PartialEq, Serialize)]
pub struct Connected {
    name: String,
    /// «mouse», «keyboard», «headphones», «speaker», «microphone», «camera»,
    /// «gamepad», «phone», «monitor», «printer», «storage» или «other».
    kind: String,
    /// `None`, когда устройство не сообщает заряд (или он ему не нужен).
    level: Option<u8>,
}

fn device(name: impl Into<String>, kind: &str) -> Connected {
    Connected { name: name.into(), kind: kind.into(), level: None }
}

/// Устройства ввода на USB и Bluetooth из /proc/bus/input/devices. У одного
/// приёмника несколько записей: мышь важнее клавиатуры, геймпад важнее всех.
fn parse_input(text: &str) -> Vec<Connected> {
    let mut found: Vec<(String, u8)> = Vec::new();
    for block in text.split("\n\n") {
        let line = |prefix: &str| block.lines().find_map(|l| l.strip_prefix(prefix));
        let Some(id) = line("I: ") else { continue };
        // 0003 — USB, 0005 — Bluetooth. Остальное встроено в компьютер.
        if !(id.contains("Bus=0003") || id.contains("Bus=0005")) {
            continue;
        }
        let Some(name) = line("N: Name=").map(|n| n.trim_matches('"').trim()) else { continue };
        let handlers = line("H: Handlers=").unwrap_or_default();
        let lower = name.to_lowercase();
        // Дополнительные узлы того же устройства.
        let name = [" Consumer Control", " System Control"]
            .iter()
            .fold(name, |n, tail| n.strip_suffix(tail).unwrap_or(n));
        let rank = if handlers.split_whitespace().any(|h| h.starts_with("js")) {
            3
        } else if handlers.split_whitespace().any(|h| h.starts_with("mouse")) {
            2
        } else if handlers.contains("kbd") && block.contains("B: EV=120013") {
            // Настоящая клавиатура умеет и индикаторы, и повтор.
            1
        } else {
            continue;
        };
        // Мышь с кнопками мультимедиа называется клавиатурой и наоборот.
        let rank = if rank == 2 && lower.contains("keyboard") { 1 } else { rank };
        match found.iter_mut().find(|(known, _)| known == name) {
            Some(entry) => entry.1 = entry.1.max(rank),
            None => found.push((name.to_string(), rank)),
        }
    }
    // «Board Mouse» рядом с «Board» — тоже узел того же устройства.
    let names: Vec<String> = found.iter().map(|(name, _)| name.clone()).collect();
    let mut merged: Vec<(String, u8)> = Vec::new();
    for (name, rank) in found {
        let name = [" Keyboard", " Mouse"]
            .iter()
            .filter_map(|tail| name.strip_suffix(tail))
            .find(|base| names.iter().any(|n| n == base))
            .map(str::to_string)
            .unwrap_or(name);
        match merged.iter_mut().find(|(known, _)| *known == name) {
            Some(entry) => entry.1 = entry.1.max(rank),
            None => merged.push((name, rank)),
        }
    }
    merged
        .into_iter()
        .map(|(name, rank)| device(name, ["other", "keyboard", "mouse", "gamepad"][rank as usize]))
        .collect()
}

fn cameras() -> Vec<Connected> {
    fs::read_dir("/sys/class/video4linux")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| fs::read_to_string(e.path().join("name")).ok())
        // «Модель: Модель» — так называет камеры драйвер USB.
        .map(|n| n.split(':').next().unwrap_or_default().trim().to_string())
        .filter(|n| !n.is_empty())
        .map(|n| device(n, "camera"))
        .collect()
}

/// Название монитора из его EDID.
fn edid_name(edid: &[u8]) -> Option<String> {
    (54..=108).step_by(18).find_map(|at| {
        let block = edid.get(at..at + 18)?;
        if block[..4] != [0, 0, 0, 0xFC] {
            return None;
        }
        let text: String = block[5..].iter().take_while(|&&b| b != b'\n').map(|&b| b as char).collect();
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(text)
    })
}

fn monitors() -> Vec<Connected> {
    fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "connected")
        })
        .filter_map(|e| edid_name(&fs::read(e.path().join("edid")).ok()?))
        .map(|n| device(n, "monitor"))
        .collect()
}

/// Звуковые устройства на USB: встроенные в компьютер не перечисляются.
fn sound() -> Vec<Connected> {
    let all = audio::devices();
    let usb = |list: Vec<crate::audio::Device>, kind: &'static str| {
        list.into_iter()
            .filter(|d| d.id.contains(".usb-"))
            .map(move |d| device(d.name, kind))
    };
    usb(all.inputs, "microphone").chain(usb(all.outputs, "speaker")).collect()
}

/// Подставляет заряд по совпадению названий; кому не нашлось пары, добавляется.
fn with_levels(mut devices: Vec<Connected>, batteries: Vec<Peripheral>) -> Vec<Connected> {
    for battery in batteries {
        let name = battery.name.to_lowercase();
        let same = devices.iter_mut().find(|d| {
            let other = d.name.to_lowercase();
            other.starts_with(&name) || name.starts_with(&other) || other.ends_with(&name)
        });
        match same {
            Some(device) => {
                device.level = Some(battery.level);
                if device.kind == "other" || device.kind == "speaker" {
                    device.kind = battery.kind;
                }
            }
            None => devices.push(Connected {
                name: battery.name,
                kind: battery.kind,
                level: Some(battery.level),
            }),
        }
    }
    // Сначала те, у кого есть заряд, потом по видам и названиям.
    devices.sort_by(|a, b| {
        (a.level.is_none(), &a.kind, &a.name).cmp(&(b.level.is_none(), &b.kind, &b.name))
    });
    devices.dedup_by(|a, b| a.name == b.name && a.kind == b.kind);
    devices
}

pub fn list() -> Vec<Connected> {
    let mut devices: Vec<Connected> = system::paired()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.connected)
        .map(|p| device(p.name, p.kind))
        .collect();
    let input = fs::read_to_string(Path::new("/proc/bus/input/devices")).unwrap_or_default();
    for found in parse_input(&input).into_iter().chain(cameras()).chain(monitors()).chain(sound()) {
        if !devices.iter().any(|d| d.name == found.name && d.kind == found.kind) {
            devices.push(found);
        }
    }
    with_levels(devices, periph::read_all())
}

#[tauri::command(async)]
pub fn connected_devices() -> Vec<Connected> {
    list()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_input_devices() {
        let text = "I: Bus=0003 Vendor=046d\nN: Name=\"Logi Mouse\"\nH: Handlers=sysrq kbd event3 mouse0\nB: EV=17\n\n\
                    I: Bus=0019 Vendor=0000\nN: Name=\"Power Button\"\nH: Handlers=kbd event0\nB: EV=3\n\n\
                    I: Bus=0003 Vendor=1234\nN: Name=\"Board\"\nH: Handlers=sysrq kbd leds event4\nB: EV=120013\n\n\
                    I: Bus=0003 Vendor=1234\nN: Name=\"Board Consumer Control\"\nH: Handlers=kbd event5\nB: EV=1f\n";
        assert_eq!(parse_input(text), [device("Logi Mouse", "mouse"), device("Board", "keyboard")]);
    }

    #[test]
    fn reads_monitor_names() {
        let mut edid = vec![0u8; 128];
        edid[54..72].copy_from_slice(b"\0\0\0\xfc\0Q27G2G4\n     ");
        assert_eq!(edid_name(&edid), Some("Q27G2G4".into()));
        assert_eq!(edid_name(&[0; 128]), None);
    }
}
