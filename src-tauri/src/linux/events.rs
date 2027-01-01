//! Живые индикаторы на Linux: камера, раскладка, Caps Lock, виртуальный стол и VPN.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use zbus::zvariant::OwnedValue;

use super::front::X11;
use super::{desktop, output, output_within, property, session_bus, wayland, Desktop};

/// Открыта ли камера какой-нибудь программой этого пользователя. Обход всех
/// процессов не бесплатен, поэтому ответ держится несколько секунд.
pub fn camera_in_use() -> bool {
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else {
        return false;
    };
    if let Some((at, value)) = *cache {
        if at.elapsed() < Duration::from_secs(3) {
            return value;
        }
    }
    let (mut direct, mut service) = (false, false);
    for process in fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
    {
        let holds = fs::read_dir(process.path().join("fd"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|fd| {
                fs::read_link(fd.path())
                    .is_ok_and(|target| target.to_string_lossy().starts_with("/dev/video"))
            });
        if !holds {
            continue;
        }
        if fs::read_to_string(process.path().join("comm"))
            .is_ok_and(|name| matches!(name.trim(), "wireplumber" | "pipewire"))
        {
            service = true;
        } else {
            direct = true;
            break;
        }
    }
    // Службы PipeWire держат устройство и без съёмки, но через них же снимают
    // программы, пользующиеся порталом: тогда узел камеры работает.
    let found = direct
        || service
            && output_within("pw-dump", &[], Duration::from_secs(2))
                .and_then(|text| serde_json::from_str(&text).ok())
                .is_some_and(|dump| camera_node_running(&dump));
    *cache = Some((Instant::now(), found));
    found
}

/// Есть ли в выводе `pw-dump` камера, которая сейчас передаёт кадры.
fn camera_node_running(dump: &Value) -> bool {
    dump.as_array().into_iter().flatten().any(|object| {
        let info = &object["info"];
        info["state"] == "running"
            && info["props"]["media.class"] == "Video/Source"
            && matches!(info["props"]["device.api"].as_str(), Some("v4l2" | "libcamera"))
    })
}

pub fn caps() -> bool {
    fs::read_dir("/sys/class/leds")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with("::capslock"))
        .any(|e| fs::read_to_string(e.path().join("brightness")).is_ok_and(|v| v.trim() != "0"))
}

/// «us» → «EN»: на острове показывается язык, а не название раскладки.
fn short(layout: &str) -> String {
    let code: String = layout.chars().take(2).collect::<String>().to_uppercase();
    match code.as_str() {
        "US" | "GB" => "EN".into(),
        "UA" => "UK".into(),
        _ => code,
    }
}

fn kde_layout() -> Option<String> {
    let bus = session_bus().ok()?;
    let call = |method: &str| {
        bus.call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), method, &())
            .ok()
    };
    let current: u32 = call("getLayout")?.body().deserialize().ok()?;
    let list: Vec<(String, String, String)> = call("getLayoutsList")?.body().deserialize().ok()?;
    Some(short(&list.get(current as usize)?.0))
}

fn hypr_layout() -> Option<String> {
    let data: Value = serde_json::from_str(&output("hyprctl", &["-j", "devices"])?).ok()?;
    let keyboard = data["keyboards"]
        .as_array()?
        .iter()
        .find(|k| k["main"].as_bool() == Some(true))?;
    Some(short(keyboard["active_keymap"].as_str()?))
}

fn x11_layout() -> Option<String> {
    let x = X11::open()?;
    x.connection.xkb_use_extension(1, 0).ok()?.reply().ok()?;
    let group = x
        .connection
        .xkb_get_state(xkb::ID::USE_CORE_KBD.into())
        .ok()?
        .reply()
        .ok()?
        .group;
    // Имена раскладок через запятую в пятом поле свойства.
    let reply = {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
        x.connection
            .get_property(false, x.root, x.atom("_XKB_RULES_NAMES")?, AtomEnum::STRING, 0, 1024)
            .ok()?
            .reply()
            .ok()?
    };
    let layouts = reply.value.split(|&b| b == 0).nth(2)?;
    let layouts = String::from_utf8_lossy(layouts);
    Some(short(layouts.split(',').nth(u8::from(group) as usize)?))
}

pub fn layout() -> String {
    let found = match desktop() {
        Desktop::Kde => kde_layout(),
        Desktop::Hyprland => hypr_layout(),
        _ if !wayland() => x11_layout(),
        _ => None,
    };
    found.unwrap_or_default()
}

/// Следующая раскладка: где рабочая среда умеет переключать её по просьбе.
pub fn next_layout() -> Result<(), String> {
    let done = match desktop() {
        Desktop::Kde => session_bus().ok().and_then(|bus| {
            bus.call_method(
                Some("org.kde.keyboard"),
                "/Layouts",
                Some("org.kde.KeyboardLayouts"),
                "switchToNextLayout",
                &(),
            )
            .ok()
            .map(|_| ())
        }),
        Desktop::Hyprland => output("hyprctl", &["switchxkblayout", "main", "next"]).map(|_| ()),
        _ => None,
    };
    done.ok_or_else(|| crate::i18n::tr("Здесь раскладка с острова не переключается", "The keyboard layout cannot be switched from the island here").into())
}

fn kde_desktop() -> Option<String> {
    let bus = session_bus().ok()?;
    let read = |name: &str| {
        property::<OwnedValue>(
            &bus,
            "org.kde.KWin",
            "/VirtualDesktopManager",
            "org.kde.KWin.VirtualDesktopManager",
            name,
        )
    };
    let all: Vec<(u32, String, String)> = read("desktops")?.try_into().ok()?;
    let current: String = read("current")?.try_into().ok()?;
    if all.len() < 2 {
        return None;
    }
    let (index, (_, _, name)) = all.iter().enumerate().find(|(_, d)| d.1 == current)?;
    // Имена по умолчанию длинные: вместо них номер.
    Some(if name.is_empty() || name.ends_with(&format!(" {}", index + 1)) {
        (index + 1).to_string()
    } else {
        name.clone()
    })
}

fn x11_desktop() -> Option<String> {
    let x = X11::open()?;
    let count = *x.numbers(x.root, "_NET_NUMBER_OF_DESKTOPS").first()?;
    let current = *x.numbers(x.root, "_NET_CURRENT_DESKTOP").first()?;
    (count > 1).then(|| (current + 1).to_string())
}

fn hypr_desktop() -> Option<String> {
    let data: Value = serde_json::from_str(&output("hyprctl", &["-j", "activeworkspace"])?).ok()?;
    data["name"].as_str().map(str::to_string)
}

pub fn desktop_name() -> String {
    let found = match desktop() {
        Desktop::Kde => kde_desktop(),
        Desktop::Hyprland => hypr_desktop(),
        _ if !wayland() => x11_desktop(),
        _ => None,
    };
    found.unwrap_or_default()
}

/// Похож ли сетевой интерфейс на VPN: туннель, WireGuard или PPP.
fn is_vpn(name: &str, uevent: &str, tun: bool, kind: &str) -> bool {
    // Мосты контейнеров и виртуальных машин — не VPN.
    if ["docker", "veth", "virbr", "br-", "vnet", "waydroid", "podman"]
        .iter()
        .any(|p| name.starts_with(p))
    {
        return false;
    }
    uevent.contains("DEVTYPE=wireguard")
        || kind.trim() == "512" // PPP
        || (tun && !name.starts_with("tap"))
        || ["wg", "tun", "ppp", "proton", "nordlynx", "tailscale", "warp"]
            .iter()
            .any(|p| name.starts_with(p))
}

pub fn vpn() -> String {
    fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // Выключенный интерфейс не считается.
            let flags = fs::read_to_string(path.join("flags")).ok()?;
            let flags = u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).ok()?;
            let uevent = fs::read_to_string(path.join("uevent")).unwrap_or_default();
            let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
            (flags & 1 != 0 && is_vpn(&name, &uevent, path.join("tun_flags").exists(), &kind))
                .then_some(name)
        })
        .unwrap_or_default()
}

pub fn downloads_folder() -> Option<PathBuf> {
    dirs::download_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_counts_only_while_streaming() {
        let node = |state: &str, api: &str| serde_json::json!([{"info":{"state":state,"props":{"media.class":"Video/Source","device.api":api}}}]);
        assert!(camera_node_running(&node("running", "v4l2")));
        assert!(!camera_node_running(&node("suspended", "v4l2")));
        assert!(!camera_node_running(&node("running", "other")));
    }

    #[test]
    fn tells_vpn_interfaces() {
        assert!(is_vpn("wg0", "DEVTYPE=wireguard", false, "65534"));
        assert!(is_vpn("utun", "", true, "65534"));
        assert!(!is_vpn("docker0", "", false, "1"));
        assert!(!is_vpn("enp5s0", "", false, "1"));
        assert_eq!(short("us"), "EN");
        assert_eq!(short("ru"), "RU");
    }
}
