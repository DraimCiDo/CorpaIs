//! Настройки: хранение, применение к окну, клавиши и автозапуск.

use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
use winreg::RegKey;

use crate::data::DataDir;
use crate::island::{self, Shell};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "CorpaIs";

/// Действия, которым можно назначить клавиши, и клавиши по умолчанию.
const HOTKEYS: [(&str, &str); 14] = [
    ("toggle", "ctrl+alt+i"),
    ("command", "alt+space"),
    ("history", "ctrl+alt+v"),
    ("paste-plain", "ctrl+alt+shift+v"),
    ("shot", "ctrl+alt+s"),
    ("screen", "ctrl+alt+shift+s"),
    ("color", "ctrl+alt+c"),
    ("qr", "ctrl+alt+q"),
    ("mic", "ctrl+alt+m"),
    ("ocr", "ctrl+alt+o"),
    ("voice", "ctrl+alt+d"),
    ("record", "ctrl+alt+r"),
    ("through", ""),
    ("auto-hide", ""),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub autostart: bool,
    pub hide_fullscreen: bool,
    pub auto_hide: bool,
    pub through: bool,
    pub show_in_capture: bool,
    /// 0 — основной, дальше по номерам.
    pub monitor: usize,
    pub offset: f64,
    /// Проценты: 80–200.
    pub scale: u32,
    /// «dark», «light» или «system».
    pub theme: String,
    pub accent: String,
    pub opacity_closed: u32,
    pub opacity_open: u32,
    pub seconds: bool,
    pub character: String,
    /// «off», «on» или «winter».
    pub holiday: String,
    pub pill_temperature: bool,
    pub rain_warning: bool,
    pub auto_update: bool,
    pub hidden_tabs: Vec<String>,
    pub hotkeys: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: false,
            hide_fullscreen: true,
            auto_hide: false,
            through: false,
            show_in_capture: false,
            monitor: 0,
            offset: 0.0,
            scale: 100,
            theme: "dark".into(),
            accent: "#8ea2ff".into(),
            opacity_closed: 100,
            opacity_open: 100,
            seconds: false,
            character: "none".into(),
            holiday: "off".into(),
            pill_temperature: true,
            rain_warning: true,
            auto_update: true,
            hidden_tabs: Vec::new(),
            hotkeys: HOTKEYS
                .iter()
                .map(|(action, keys)| (action.to_string(), keys.to_string()))
                .collect(),
        }
    }
}

impl Settings {
    /// Чинит значения из файла: чужие правки не должны ломать окно.
    fn sanitize(mut self) -> Self {
        self.scale = self.scale.clamp(80, 200);
        self.opacity_closed = self.opacity_closed.clamp(30, 100);
        self.opacity_open = self.opacity_open.clamp(50, 100);
        self.offset = if self.offset.is_finite() {
            self.offset.clamp(-50.0, 50.0)
        } else {
            0.0
        };
        // Действия, появившиеся в новой версии, получают клавиши по умолчанию.
        for (action, keys) in HOTKEYS {
            self.hotkeys.entry(action.into()).or_insert_with(|| keys.into());
        }
        self.hotkeys
            .retain(|action, _| HOTKEYS.iter().any(|(known, _)| known == action));
        self
    }
}

pub struct Current(pub Mutex<Settings>);

pub fn load(dir: &DataDir) -> Settings {
    fs::read(dir.0.join("settings.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<Settings>(&data).ok())
        .unwrap_or_default()
        .sanitize()
}

fn set_autostart(on: bool) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value(RUN_NAME, &format!("\"{}\"", exe.display()))
            .map_err(|e| e.to_string())
    } else {
        match key.delete_value(RUN_NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// Занимает клавиши заново. Возвращает те, что занять не вышло.
fn register_hotkeys(
    app: &AppHandle,
    hotkeys: &BTreeMap<String, String>,
    run: fn(&AppHandle, String),
) -> Vec<String> {
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut failed = Vec::new();
    for (action, keys) in hotkeys {
        if keys.is_empty() {
            continue;
        }
        let action = action.clone();
        let registered = shortcuts.on_shortcut(keys.as_str(), move |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                run(app, action.clone());
            }
        });
        if registered.is_err() {
            failed.push(keys.clone());
        }
    }
    failed
}

/// Применяет настройки к окну и клавишам.
pub fn apply(app: &AppHandle, settings: &Settings) -> Result<Vec<String>, String> {
    let window = app
        .get_webview_window("island")
        .ok_or("окно острова не создано")?;
    island::place(
        &window,
        settings.monitor,
        settings.offset,
        f64::from(settings.scale) / 100.0,
    )
    .map_err(|e| e.to_string())?;
    window
        .set_content_protected(!settings.show_in_capture)
        .map_err(|e| e.to_string())?;
    app.state::<Shell>()
        .hide_fullscreen
        .store(settings.hide_fullscreen, Ordering::Relaxed);
    Ok(register_hotkeys(app, &settings.hotkeys, crate::run_hotkey))
}

#[tauri::command]
pub fn settings_get(current: State<'_, Current>) -> Result<Settings, String> {
    Ok(current.0.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command(async)]
pub fn settings_save(settings: Settings, app: AppHandle) -> Result<Vec<String>, String> {
    let settings = settings.sanitize();
    let current = app.state::<Current>();
    let autostart_changed = {
        let mut current = current.0.lock().map_err(|e| e.to_string())?;
        let changed = current.autostart != settings.autostart;
        *current = settings.clone();
        changed
    };
    if autostart_changed {
        set_autostart(settings.autostart)?;
    }
    let data = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
    fs::write(app.state::<DataDir>().0.join("settings.json"), data).map_err(|e| e.to_string())?;
    app.emit("settings", &settings).map_err(|e| e.to_string())?;
    apply(&app, &settings)
}

/// Пока окно настроек ждёт новое сочетание, старые не должны срабатывать.
#[tauri::command(async)]
pub fn hotkeys_pause(paused: bool, app: AppHandle) -> Result<(), String> {
    if paused {
        return app.global_shortcut().unregister_all().map_err(|e| e.to_string());
    }
    let hotkeys = app
        .state::<Current>()
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .hotkeys
        .clone();
    register_hotkeys(&app, &hotkeys, crate::run_hotkey);
    Ok(())
}

#[tauri::command(async)]
pub fn monitors(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(app
        .available_monitors()
        .map_err(|e| e.to_string())?
        .iter()
        .enumerate()
        .map(|(i, m)| format!("{} · {}×{}", i + 1, m.size().width, m.size().height))
        .collect())
}

pub fn open_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title("CorpaIs — настройки")
        .inner_size(1000.0, 760.0)
        .min_inner_size(640.0, 420.0)
        .center()
        .build()
        .map(drop)
        .map_err(|e| e.to_string())
}

// Окно нельзя создавать из синхронной команды: Windows зависает.
#[tauri::command(async)]
pub fn settings_open(app: AppHandle) -> Result<(), String> {
    open_window(&app)
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_get_new_defaults_and_bad_values_are_fixed() {
        let saved: Settings =
            serde_json::from_str(r#"{"scale": 900, "hotkeys": {"toggle": "ctrl+shift+x", "gone": "f1"}}"#)
                .unwrap();
        let fixed = saved.sanitize();
        assert_eq!(fixed.scale, 200);
        assert_eq!(fixed.hotkeys["toggle"], "ctrl+shift+x");
        assert_eq!(fixed.hotkeys["command"], "alt+space");
        assert!(!fixed.hotkeys.contains_key("gone"));
    }
}
