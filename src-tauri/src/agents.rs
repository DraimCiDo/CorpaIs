//! Статус Claude Code на острове: работает, ждёт ответа, закончил.
//!
//! Claude Code по своим хукам запускает `corpais.exe --agent-event <состояние>`.
//! Тот пишет маленький файл и сразу выходит, а запущенный остров его читает.
//! Отвечать на запросы разрешений остров не умеет и не пытается.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

const FLAG: &str = "--agent-event";
/// Событие хука и состояние, которое оно означает.
const HOOKS: [(&str, &str); 4] = [
    ("UserPromptSubmit", "working"),
    ("Notification", "waiting"),
    ("Stop", "done"),
    ("SessionEnd", "ended"),
];

#[derive(Clone, Serialize, Deserialize)]
pub struct AgentEvent {
    state: String,
    project: String,
    message: String,
}

fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("CORPAIS_DATA_DIR") {
        Some(dir) => Some(dir.into()),
        None => crate::settings::default_data_dir(),
    }
}

fn short(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn read_event(state: &str, input: &str) -> Option<AgentEvent> {
    if !HOOKS.iter().any(|(_, known)| *known == state) {
        return None;
    }
    let input: Value = serde_json::from_str(input).unwrap_or_default();
    let project = input["cwd"]
        .as_str()
        // Разделители обеих систем: путь приходит от самого агента.
        .and_then(|cwd| cwd.split(['/', '\\']).rfind(|part| !part.is_empty()))
        .map(str::to_string)
        .unwrap_or_default();
    Some(AgentEvent {
        state: state.into(),
        project: short(&project, 60),
        message: short(input["message"].as_str().unwrap_or_default(), 200),
    })
}

/// Вызывается до запуска приложения. `true` — это был вызов из хука.
pub fn handle_hook_call() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return false;
    }
    let state = args.next().unwrap_or_default();
    let mut input = String::new();
    let _ = std::io::stdin().take(64 * 1024).read_to_string(&mut input);
    if let (Some(dir), Some(event)) = (data_dir(), read_event(&state, &input)) {
        if let Ok(data) = serde_json::to_vec(&event) {
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(dir.join("agent.json"), data);
        }
    }
    true
}

pub fn watch(app: AppHandle, dir: PathBuf) {
    thread::spawn(move || {
        let file = dir.join("agent.json");
        let modified = |file: &Path| fs::metadata(file).and_then(|m| m.modified()).ok();
        // Старое событие при запуске не показывается.
        let mut seen: Option<SystemTime> = modified(&file);
        loop {
            thread::sleep(Duration::from_millis(400));
            let now = modified(&file);
            if now == seen {
                continue;
            }
            let event = fs::read(&file)
                .ok()
                .and_then(|data| serde_json::from_slice::<AgentEvent>(&data).ok());
            // Недописанный файл читается в следующий раз.
            if let Some(event) = event {
                seen = now;
                let _ = app.emit("agent", event);
            }
        }
    });
}

fn claude_settings() -> Result<PathBuf, String> {
    let home = std::env::var_os("CORPAIS_AGENT_HOME")
        .or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))
        .ok_or("Не найдена домашняя папка")?;
    Ok(PathBuf::from(home).join(".claude").join("settings.json"))
}

fn is_ours(entry: &Value) -> bool {
    entry["hooks"].as_array().is_some_and(|hooks| {
        hooks
            .iter()
            .any(|h| h["command"].as_str().is_some_and(|c| c.contains(FLAG)))
    })
}

/// Добавляет или убирает только свои строки, остальное не трогает.
fn edit(mut settings: Value, exe: Option<&str>) -> Result<Value, String> {
    let root = settings
        .as_object_mut()
        .ok_or("settings.json устроен неожиданно")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("Раздел hooks устроен неожиданно")?;
    for (event, state) in HOOKS {
        let list = hooks.entry(event).or_insert_with(|| json!([]));
        let list = list.as_array_mut().ok_or("Раздел hooks устроен неожиданно")?;
        list.retain(|entry| !is_ours(entry));
        if let Some(exe) = exe {
            list.push(json!({
                "hooks": [{ "type": "command", "command": format!("\"{exe}\" {FLAG} {state}"), "timeout": 5 }]
            }));
        }
        if list.is_empty() {
            hooks.remove(event);
        }
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
    Ok(settings)
}

fn read_settings(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|_| "settings.json содержит ошибку, поэтому не изменён".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command(async)]
pub fn agent_connected() -> bool {
    claude_settings()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|text| text.contains(FLAG))
}

/// Меняет настройки Claude Code. Вызывается только кнопкой в настройках.
#[tauri::command(async)]
pub fn agent_connect(on: bool) -> Result<(), String> {
    let path = claude_settings()?;
    let before = read_settings(&path)?;
    // Хуки запускает bash, поэтому в пути прямые косые черты.
    #[cfg(windows)]
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    let exe = crate::linux::settings::executable()?;
    let exe = exe.to_string_lossy().replace('\\', "/");
    let after = edit(before, on.then_some(exe.as_str()))?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        fs::copy(&path, path.with_extension("json.corpais-backup")).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&after).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.corpais-tmp");
    fs::write(&temporary, text).map_err(|e| e.to_string())?;
    fs::rename(&temporary, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connecting_and_disconnecting_keeps_other_settings() {
        let original = json!({
            "model": "x",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "mine.sh" }] }] }
        });
        let connected = edit(original.clone(), Some("C:/c.exe")).unwrap();
        assert_eq!(connected["hooks"]["Stop"].as_array().unwrap().len(), 2);
        let twice = edit(connected.clone(), Some("C:/c.exe")).unwrap();
        assert_eq!(twice, connected);
        assert_eq!(edit(connected, None).unwrap(), original);
    }

    #[test]
    fn hook_input_becomes_a_short_event() {
        let event = read_event("waiting", r#"{"cwd":"C:\\dev\\shop","message":"Нужно разрешение"}"#).unwrap();
        assert_eq!((event.project.as_str(), event.message.as_str()), ("shop", "Нужно разрешение"));
        assert!(read_event("approve", "{}").is_none());
    }
}
