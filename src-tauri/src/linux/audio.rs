//! Звук на Linux через pactl: работает и с PipeWire, и с PulseAudio.

use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::{spectrum, AppVolume, Device, Devices, Volume};
use crate::linux::{self, output, run};
use crate::settings::Current;

fn list(kind: &str) -> Vec<Value> {
    output("pactl", &["--format=json", "list", kind])
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok())
        .unwrap_or_default()
}

fn default_of(command: &str) -> String {
    output("pactl", &[command]).unwrap_or_default().trim().to_string()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Средняя громкость каналов в процентах.
fn percent(entry: &Value) -> u8 {
    let Some(channels) = entry["volume"].as_object() else {
        return 0;
    };
    let levels: Vec<u32> = channels
        .values()
        .filter_map(|c| c["value_percent"].as_str()?.trim_end_matches('%').trim().parse().ok())
        .collect();
    if levels.is_empty() {
        return 0;
    }
    (levels.iter().sum::<u32>() / levels.len() as u32).min(100) as u8
}

fn muted(entry: &Value) -> bool {
    entry["mute"].as_bool().unwrap_or(false)
}

/// Микрофоны — это источники, кроме «мониторов» устройств вывода.
fn microphones_list() -> Vec<Value> {
    list("sources")
        .into_iter()
        .filter(|s| !text(&s["name"]).ends_with(".monitor"))
        .collect()
}

fn describe(entries: Vec<Value>, default: &str) -> Vec<Device> {
    entries
        .iter()
        .map(|entry| {
            let id = text(&entry["name"]);
            Device {
                default: id == default,
                name: text(&entry["description"]),
                id,
            }
        })
        .collect()
}

pub fn devices() -> Devices {
    Devices {
        outputs: describe(list("sinks"), &default_of("get-default-sink")),
        inputs: describe(microphones_list(), &default_of("get-default-source")),
    }
}

/// Выбранное в настройках устройство вывода, а если его нет — системное.
fn chosen_sink(app: &AppHandle) -> Option<Value> {
    let wanted = app
        .state::<Current>()
        .0
        .lock()
        .map(|s| s.volume_device.clone())
        .unwrap_or_default();
    let sinks = list("sinks");
    let default = default_of("get-default-sink");
    sinks
        .iter()
        .find(|s| !wanted.is_empty() && text(&s["name"]) == wanted)
        .or_else(|| sinks.iter().find(|s| text(&s["name"]) == default))
        .cloned()
}

pub fn volume(app: &AppHandle) -> Option<Volume> {
    let sink = chosen_sink(app)?;
    Some(Volume {
        level: percent(&sink),
        muted: muted(&sink),
        device: text(&sink["description"]),
    })
}

fn flag(on: bool) -> &'static str {
    if on {
        "1"
    } else {
        "0"
    }
}

pub fn set_volume(app: &AppHandle, level: Option<u8>, mute: Option<bool>) -> Result<(), String> {
    let sink = chosen_sink(app).ok_or(crate::i18n::tr("Нет устройства вывода", "Output device unavailable"))?;
    let name = text(&sink["name"]);
    if let Some(level) = level {
        run("pactl", &["set-sink-volume", &name, &format!("{}%", level.min(100))])?;
    }
    if let Some(mute) = mute {
        run("pactl", &["set-sink-mute", &name, flag(mute)])?;
    }
    Ok(())
}

pub fn set_default_output(id: &str) -> Result<(), String> {
    run("pactl", &["set-default-sink", id])
}

/// Номер потока служит вместо номера процесса: у одной программы их бывает несколько.
pub fn app_volumes(app: &AppHandle) -> Vec<AppVolume> {
    let Some(sink) = chosen_sink(app) else {
        return Vec::new();
    };
    let mut found: Vec<AppVolume> = Vec::new();
    for input in list("sink-inputs") {
        if input["sink"] != sink["index"] {
            continue;
        }
        let properties = &input["properties"];
        let name = [
            "application.process.binary",
            "application.name",
            "node.name",
        ]
        .iter()
        .map(|key| text(&properties[*key]))
        .find(|name| !name.is_empty())
        .unwrap_or_default();
        let Some(id) = input["index"].as_u64() else { continue };
        if !name.is_empty() && !found.iter().any(|a| a.name == name) {
            found.push(AppVolume { pid: id as u32, name, level: percent(&input), muted: muted(&input) });
        }
    }
    found
}

pub fn set_app_volume(id: u32, level: Option<u8>, mute: Option<bool>) -> Result<(), String> {
    let id = id.to_string();
    if let Some(level) = level {
        run("pactl", &["set-sink-input-volume", &id, &format!("{}%", level.min(100))])?;
    }
    if let Some(mute) = mute {
        run("pactl", &["set-sink-input-mute", &id, flag(mute)])?;
    }
    Ok(())
}

/// Микрофоны, которыми управляет остров: выбранный или все сразу.
fn controlled(app: &AppHandle) -> Vec<Value> {
    let wanted = app
        .state::<Current>()
        .0
        .lock()
        .map(|s| s.mic_device.clone())
        .unwrap_or_default();
    let all = microphones_list();
    if all.iter().any(|m| text(&m["name"]) == wanted) {
        all.into_iter().filter(|m| text(&m["name"]) == wanted).collect()
    } else {
        all
    }
}

pub fn microphone_muted(app: &AppHandle) -> bool {
    let list = controlled(app);
    !list.is_empty() && list.iter().all(muted)
}

pub fn toggle_microphones(app: &AppHandle) -> Result<bool, String> {
    let list = controlled(app);
    if list.is_empty() {
        return Err(crate::i18n::tr("Микрофон не найден", "Microphone not found").into());
    }
    let next = !list.iter().all(muted);
    for microphone in list {
        run("pactl", &["set-source-mute", &text(&microphone["name"]), flag(next)])?;
    }
    Ok(next)
}

/// Идёт ли запись с микрофона какой-нибудь программой.
pub fn microphone_in_use() -> bool {
    list("source-outputs").iter().any(|stream| {
        let properties = &stream["properties"];
        // Индикаторы уровня в микшерах не записывают, а только смотрят.
        let meter = text(&properties["media.name"]).to_lowercase().contains("peak detect")
            || properties["stream.monitor"] == "true"
            || properties["stream.capture.sink"] == "true"
            || text(&properties["application.id"]) == "org.PulseAudio.pavucontrol";
        let own = text(&properties["application.process.id"]) == std::process::id().to_string()
            && text(&properties["media.name"]).contains("monitor");
        !meter && !own && !stream["corked"].as_bool().unwrap_or(false)
    })
}

fn capture(rate: u32) -> std::io::Result<Child> {
    linux::command("parec")
        .args([
            "--device=@DEFAULT_MONITOR@",
            "--format=float32le",
            "--channels=1",
            &format!("--rate={rate}"),
            "--latency-msec=30",
            "--client-name=CorpaIs",
            "--property=stream.monitor=true",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

/// Слушает то, что играет компьютер, пока интерфейс этого просит.
pub fn listen(app: AppHandle, running: Arc<AtomicBool>) {
    const RATE: u32 = 48_000;
    thread::spawn(move || {
        let Ok(mut child) = capture(RATE) else {
            running.store(false, Ordering::SeqCst);
            return;
        };
        if let Some(mut stream) = child.stdout.take() {
            // 50 мс звука.
            let mut bytes = vec![0u8; RATE as usize / 20 * 4];
            while running.load(Ordering::SeqCst) && stream.read_exact(&mut bytes).is_ok() {
                let samples: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let from = samples.len().saturating_sub(2048);
                let _ = app.emit("spectrum", spectrum(&samples[from..], RATE as f32));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        running.store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn averages_channels() {
        let entry = serde_json::json!({"volume": {"front-left": {"value_percent": "40%"}, "front-right": {"value_percent": " 60%"}}});
        assert_eq!(percent(&entry), 50);
        assert_eq!(percent(&serde_json::json!({})), 0);
    }
}
