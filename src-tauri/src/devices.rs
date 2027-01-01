//! Вся подключённая периферия: так её видит Windows в «Устройствах и принтерах»
//! (по одной записи на физическое устройство), с зарядом там, где он известен.

use serde::Serialize;
use windows::core::{Interface, HSTRING};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows::Foundation::IPropertyValue;
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL, BATTERY_TYPE_ALKALINE,
    BATTERY_TYPE_NIMH, XINPUT_BATTERY_INFORMATION,
};
use windows_collections::IIterable;

use crate::patience::Lane;
use crate::periph::{self, Peripheral};

#[derive(Debug, PartialEq, Serialize)]
pub struct Connected {
    name: String,
    /// «mouse», «keyboard», «headphones», «speaker», «microphone», «camera»,
    /// «gamepad», «phone», «monitor», «printer», «storage» или «other».
    kind: String,
    /// `None`, когда устройство не сообщает заряд (или он ему не нужен).
    level: Option<u8>,
}

/// Вид по категориям Windows вида «Input.Mouse», «Audio.Headphone».
fn kind_of(categories: &[String]) -> &'static str {
    let has = |part: &str| categories.iter().any(|c| c.to_lowercase().contains(part));
    // Порядок важен: гарнитура — это и микрофон, а мышь часто заодно клавиатура.
    for (part, kind) in [
        ("headphone", "headphones"),
        ("headset", "headphones"),
        ("gam", "gamepad"),
        ("input.mouse", "mouse"),
        ("input.keyboard", "keyboard"),
        ("camera", "camera"),
        ("webcam", "camera"),
        ("imaging", "camera"),
        ("microphone", "microphone"),
        ("speaker", "speaker"),
        ("audio", "speaker"),
        ("phone", "phone"),
        ("display", "monitor"),
        ("monitor", "monitor"),
        ("print", "printer"),
        ("storage", "storage"),
    ] {
        if has(part) {
            return kind;
        }
    }
    "other"
}

/// Поправляет вид по названию и убирает служебные записи (`None`).
fn refine(name: &str, kind: &str) -> Option<(String, &'static str)> {
    let lower = name.to_lowercase();
    // Радиомодули, фильтры драйверов и виртуальные принтеры — не периферия.
    if ["radio", "filter", "print to pdf", "onenote", "xps document", "fax"]
        .iter()
        .any(|mark| lower.contains(mark))
    {
        return None;
    }
    // У мониторов со звуком Windows называет и колонки: это всё равно монитор.
    if let Some(model) = name.strip_prefix("Generic Monitor (").and_then(|n| n.strip_suffix(')')) {
        return Some((model.to_string(), "monitor"));
    }
    let kind = if lower.contains("microphone") || lower.contains("микрофон") {
        "microphone"
    } else if lower.contains("keyboard") || lower.contains("клавиатура") {
        "keyboard"
    } else if lower.contains("webcam") || lower.contains("camera") {
        "camera"
    } else {
        match kind {
            "mouse" => "mouse",
            "keyboard" => "keyboard",
            "headphones" => "headphones",
            "speaker" => "speaker",
            "microphone" => "microphone",
            "camera" => "camera",
            "gamepad" => "gamepad",
            "phone" => "phone",
            "monitor" => "monitor",
            "printer" => "printer",
            "storage" => "storage",
            _ => "other",
        }
    };
    Some((name.to_string(), kind))
}

fn text(info: &DeviceInformation, key: &str) -> Vec<String> {
    let Ok(value) = info
        .Properties()
        .and_then(|p| p.Lookup(&HSTRING::from(key)))
        .and_then(|v| v.cast::<IPropertyValue>())
    else {
        return Vec::new();
    };
    let mut many = Default::default();
    if value.GetStringArray(&mut many).is_ok() {
        return many.iter().map(|s: &HSTRING| s.to_string()).collect();
    }
    value
        .GetString()
        .map(|s| vec![s.to_string()])
        .unwrap_or_default()
}

fn flag(info: &DeviceInformation, key: &str) -> Option<bool> {
    info.Properties()
        .and_then(|p| p.Lookup(&HSTRING::from(key)))
        .and_then(|v| v.cast::<IPropertyValue>())
        .and_then(|v| v.GetBoolean())
        .ok()
}

fn containers() -> windows::core::Result<Vec<Connected>> {
    const CATEGORY: &str = "System.Devices.Category";
    const CATEGORY_IDS: &str = "System.Devices.CategoryIds";
    const CONNECTED: &str = "System.Devices.Connected";
    const LOCAL: &str = "System.Devices.LocalMachine";

    let wanted: IIterable<HSTRING> = [CATEGORY, CATEGORY_IDS, CONNECTED, LOCAL]
        .map(HSTRING::from)
        .to_vec()
        .into();
    let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::new(),
        &wanted,
        DeviceInformationKind::DeviceContainer,
    )?
    .join()?;

    let mut found = Vec::new();
    for info in all {
        // Сам компьютер и отключённые устройства не нужны.
        if flag(&info, LOCAL) == Some(true) || flag(&info, CONNECTED) == Some(false) {
            continue;
        }
        let name = info.Name()?.to_string();
        if name.is_empty() {
            continue;
        }
        let mut categories = text(&info, CATEGORY_IDS);
        categories.extend(text(&info, CATEGORY));
        if let Some((name, kind)) = refine(&name, kind_of(&categories)) {
            found.push(Connected {
                name,
                kind: kind.into(),
                level: None,
            });
        }
    }
    Ok(found)
}

/// Беспроводные геймпады Xbox и совместимые сообщают заряд ступенями.
fn gamepads() -> Vec<u8> {
    (0..4)
        .filter_map(|index| {
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            let ok = unsafe { XInputGetBatteryInformation(index, BATTERY_DEVTYPE_GAMEPAD, &mut info) } == 0;
            let battery = info.BatteryType == BATTERY_TYPE_ALKALINE || info.BatteryType == BATTERY_TYPE_NIMH;
            (ok && battery).then(|| match info.BatteryLevel {
                BATTERY_LEVEL(0) => 5,
                BATTERY_LEVEL(1) => 30,
                BATTERY_LEVEL(2) => 65,
                _ => 100,
            })
        })
        .collect()
}

/// Подставляет заряд по совпадению названий; кому не нашлось пары, добавляется.
fn with_levels(mut devices: Vec<Connected>, batteries: Vec<Peripheral>) -> Vec<Connected> {
    for battery in batteries {
        let name = battery.name.to_lowercase();
        let same = devices.iter_mut().find(|d| {
            let other = d.name.to_lowercase();
            other.starts_with(&name) || name.starts_with(&other)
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
    let mut devices = containers().unwrap_or_default();
    let mut batteries = periph::read_all();
    for (n, level) in gamepads().into_iter().enumerate() {
        // Keep the device key stable across language changes.
        batteries.push(periph::entry(format!("Геймпад {}", n + 1), level, "gamepad"));
    }
    devices = with_levels(devices, batteries);
    devices
}

#[tauri::command(async)]
pub fn connected_devices() -> Vec<Connected> {
    static LANE: Lane = Lane::new();
    LANE.ask(crate::system::DEVICES, list).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, kind: &str) -> Connected {
        Connected { name: name.into(), kind: kind.into(), level: None }
    }

    #[test]
    fn reads_windows_categories() {
        let kind = |c: &[&str]| kind_of(&c.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(kind(&["Input.Keyboard", "Input.Mouse"]), "mouse");
        assert_eq!(kind(&["Audio.Headphone", "Audio.Microphone"]), "headphones");
        assert_eq!(kind(&["Input.Gaming"]), "gamepad");
        assert_eq!(kind(&["Display.Monitor"]), "monitor");
        assert_eq!(kind(&[]), "other");
    }

    #[test]
    fn drops_service_entries_and_fixes_kinds() {
        assert_eq!(refine("Bluetooth 5.3 Radio", "other"), None);
        assert_eq!(refine("Microsoft Print to PDF", "printer"), None);
        assert_eq!(refine("Generic Monitor (Q27G2G4)", "speaker"), Some(("Q27G2G4".into(), "monitor")));
        assert_eq!(refine("Fifine K690 Microphone", "speaker").unwrap().1, "microphone");
    }

    #[test]
    fn batteries_join_their_devices() {
        let devices = vec![device("Fifine Microphone", "microphone"), device("HD 450BT", "speaker")];
        let joined = with_levels(devices, vec![periph::entry("HD 450BT".into(), 70, "headphones")]);
        assert_eq!(joined.len(), 2);
        assert_eq!((joined[0].name.as_str(), joined[0].level, joined[0].kind.as_str()), ("HD 450BT", Some(70), "headphones"));
    }

    /// `cargo test probe_devices -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe_devices() {
        for d in list() {
            println!("{} | {} | {:?}", d.kind, d.name, d.level);
        }
    }
}
