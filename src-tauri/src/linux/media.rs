//! Плеер на Linux: всё, что сообщает о себе по MPRIS.

use std::collections::HashMap;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager as _};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

use crate::image;
use crate::linux::{property, session_bus};
use crate::settings::Current;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Serialize)]
pub struct Track {
    key: String,
    source: String,
    title: String,
    artist: String,
    playing: bool,
    /// Секунды.
    position: f64,
    duration: f64,
    /// Обложка. Присылается только когда сменился трек.
    art: Option<String>,
}

#[derive(Serialize)]
pub struct Player {
    id: String,
    name: String,
}

fn preferences(app: &AppHandle) -> (String, Vec<String>) {
    app.state::<Current>()
        .0
        .lock()
        .map(|s| (s.player.clone(), s.hidden_players.clone()))
        .unwrap_or_default()
}

/// «org.mpris.MediaPlayer2.firefox.instance_1_42» → «firefox». Номер экземпляра
/// меняется с каждым запуском, а выбор в настройках должен сохраняться.
fn id_of(service: &str) -> String {
    let name = service.strip_prefix(PREFIX).unwrap_or(service);
    match name.find(".instance") {
        Some(end) => name[..end].into(),
        None => name.into(),
    }
}

fn services(bus: &Connection) -> Vec<String> {
    let names = || -> Option<Vec<String>> {
        let reply = bus
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "ListNames",
                &(),
            )
            .ok()?;
        reply.body().deserialize().ok()
    };
    let mut found: Vec<String> = names()
        .unwrap_or_default()
        .into_iter()
        // playerctld повторяет чужие плееры.
        .filter(|n| n.starts_with(PREFIX) && !n.ends_with(".playerctld"))
        .collect();
    found.sort();
    found
}

fn playing(bus: &Connection, service: &str) -> bool {
    property::<String>(bus, service, PATH, PLAYER, "PlaybackStatus").is_some_and(|s| s == "Playing")
}

/// Играющий плеер, среди играющих — выбранный; на паузе — выбранный; скрытые пропускаются.
fn chosen(app: &AppHandle, bus: &Connection) -> Option<String> {
    let (preferred, hidden) = preferences(app);
    let visible: Vec<String> = services(bus)
        .into_iter()
        .filter(|s| !hidden.contains(&id_of(s)))
        .collect();
    visible
        .iter()
        .find(|s| id_of(s) == preferred && playing(bus, s))
        .or_else(|| visible.iter().find(|s| playing(bus, s)))
        .or_else(|| visible.iter().find(|s| id_of(s) == preferred))
        .or_else(|| visible.first())
        .cloned()
}

#[tauri::command(async)]
pub fn media_players() -> Vec<Player> {
    let Ok(bus) = session_bus() else {
        return Vec::new();
    };
    let mut found: Vec<Player> = Vec::new();
    for service in services(&bus) {
        let id = id_of(&service);
        if found.iter().any(|p| p.id == id) {
            continue;
        }
        let name = property::<String>(&bus, &service, PATH, ROOT, "Identity").unwrap_or_else(|| id.clone());
        found.push(Player { id, name });
    }
    found
}

fn text(data: &HashMap<String, OwnedValue>, key: &str) -> String {
    data.get(key)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .unwrap_or_default()
        .to_string()
}

fn artists(data: &HashMap<String, OwnedValue>) -> String {
    data.get("xesam:artist")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .map(|list| list.join(", "))
        .unwrap_or_default()
}

/// Микросекунды. Плееры присылают то знаковое, то беззнаковое число.
fn micros(value: &OwnedValue) -> Option<i64> {
    value
        .downcast_ref::<i64>()
        .ok()
        .or_else(|| value.downcast_ref::<u64>().ok().and_then(|v| i64::try_from(v).ok()))
}

fn mime_of(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"RIFF") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

/// Отдельный поток: команда плеера уже идёт внутри асинхронной среды, а ждать
/// ответа изнутри неё нельзя — программа упадёт.
fn download(url: reqwest::Url, limit: usize) -> Option<Vec<u8>> {
    std::thread::spawn(move || {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().timeout(Duration::from_secs(5)).build().ok()?;
            let reply = client.get(url).send().await.ok()?.error_for_status().ok()?;
            if reply.content_length().is_some_and(|n| n > limit as u64) {
                return None;
            }
            let bytes = reply.bytes().await.ok()?;
            (bytes.len() <= limit).then(|| bytes.to_vec())
        })
    })
    .join()
    .ok()?
}

fn read_art(url: &str) -> Option<String> {
    const LIMIT: usize = 4_000_000;
    let parsed = reqwest::Url::parse(url).ok()?;
    let bytes = match parsed.scheme() {
        "file" => {
            let path = parsed.to_file_path().ok()?;
            let size = std::fs::metadata(&path).ok()?.len();
            (size <= LIMIT as u64).then(|| std::fs::read(path).ok())??
        }
        "https" | "http" => download(parsed, LIMIT)?,
        "data" => return Some(url.to_string()),
        _ => return None,
    };
    Some(image::data_url(mime_of(&bytes), &bytes))
}

fn read(app: &AppHandle, known: &str) -> Option<Track> {
    let bus = session_bus().ok()?;
    let service = chosen(app, &bus)?;
    let data: HashMap<String, OwnedValue> = property(&bus, &service, PATH, PLAYER, "Metadata")?;
    let title = text(&data, "xesam:title");
    let artist = artists(&data);
    let duration = data.get("mpris:length").and_then(micros).unwrap_or(0) as f64 / 1e6;
    let position = property::<i64>(&bus, &service, PATH, PLAYER, "Position").unwrap_or(0) as f64 / 1e6;
    let key = format!("{title}\u{1f}{artist}");
    let art = if key == known {
        None
    } else {
        read_art(&text(&data, "mpris:artUrl"))
    };
    Some(Track {
        key,
        source: id_of(&service),
        title,
        artist,
        playing: playing(&bus, &service),
        position: position.clamp(0.0, duration.max(0.0)),
        duration,
        art,
    })
}

/// `None`, если ни один плеер не сообщает о себе.
#[tauri::command(async)]
pub fn media(known: String, app: AppHandle) -> Option<Track> {
    read(&app, &known).filter(|t| !t.title.is_empty())
}

#[tauri::command(async)]
pub fn media_control(action: String, app: AppHandle) -> Result<(), String> {
    let method = match action.as_str() {
        "toggle" => "PlayPause",
        "next" => "Next",
        "previous" => "Previous",
        _ => return Ok(()),
    };
    let bus = session_bus().map_err(|e| e.to_string())?;
    let service = chosen(&app, &bus).ok_or(crate::i18n::tr("Плеер не найден", "Player not found"))?;
    bus.call_method(Some(service.as_str()), PATH, Some(PLAYER), method, &())
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{id_of, read_art};

    #[test]
    fn cover_download_works_inside_an_async_command() {
        tauri::async_runtime::block_on(async {
            tauri::async_runtime::spawn(async { assert!(read_art("http://127.0.0.1:1/a.png").is_none()) })
                .await
                .unwrap();
        });
    }

    #[test]
    fn instance_numbers_are_dropped() {
        assert_eq!(id_of("org.mpris.MediaPlayer2.spotify"), "spotify");
        assert_eq!(id_of("org.mpris.MediaPlayer2.firefox.instance_1_42"), "firefox");
    }
}
