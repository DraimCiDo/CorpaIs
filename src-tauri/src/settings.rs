//! Настройки: хранение, применение к окну, клавиши и автозапуск.

use std::collections::BTreeMap;
use std::fs;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
#[cfg(windows)]
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
#[cfg(windows)]
use winreg::RegKey;

#[cfg(target_os = "linux")]
use crate::linux::{hotkeys, settings as os};

use crate::data::DataDir;
use crate::island;
use crate::i18n::{self, Locale};
use crate::taskbar::{self, Dock};

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_NAME: &str = "CorpaIs";

/// Действия, которым можно назначить клавиши, и клавиши по умолчанию.
const HOTKEYS: [(&str, &str); 20] = [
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
    ("chat", "ctrl+alt+a"),
    ("voice-command", ""),
    ("pill-style", ""),
    ("theme", ""),
    ("fullscreen-hide", ""),
    ("web-ai", ""),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Locale,
    pub island_enabled: bool,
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
    /// «off», «always» или «dates».
    pub holiday: String,
    /// «MM-DD», обе даты включительно.
    pub holiday_from: String,
    pub holiday_to: String,
    /// Где праздник: «island», «dock» или «both».
    pub holiday_place: String,
    pub snow: bool,
    pub snow_cap: bool,
    /// «off», «blink», «wave» или «music».
    pub garland: String,
    pub snow_density: u32,
    pub screen_snow: bool,
    /// Персонаж на время музыки; пусто — тот же.
    pub character_music: String,
    pub liquid_under: bool,
    pub character_large: bool,
    /// «short», «normal» или «long».
    pub card_time: String,
    pub ev_volume: bool,
    /// Клавиши громкости забирает остров, и полоска Windows не появляется.
    pub volume_only_island: bool,
    pub ev_privacy: bool,
    pub ev_downloads: bool,
    /// «together» — вместе с остальной пилюлей, «separate» — вместо неё.
    pub download_style: String,
    pub download_ignore: Vec<String>,
    pub download_folder: String,
    pub ev_layout: bool,
    pub ev_caps: bool,
    /// «off», «low» или «always».
    pub battery_mode: String,
    pub hidden_devices: Vec<String>,
    pub obs: bool,
    pub obs_port: u16,
    pub obs_password: String,
    pub bt_threshold: u32,
    pub load_pill: Vec<String>,
    /// Раскладка в пилюле: щелчок по ней переключает язык.
    pub pill_layout: bool,
    /// Жёлтый значок в пилюле, пока включён Caps Lock.
    pub pill_caps: bool,
    /// Карточка о том, что скопировано.
    pub ev_copy: bool,
    pub desktop_pill: bool,
    pub ev_steam: bool,
    pub ev_qbittorrent: bool,
    pub ev_replays: bool,
    pub replay_app: String,
    /// Состояние записи ReplayLite и кнопки управления ею.
    pub replay_control: bool,
    pub ev_vpn: bool,
    pub vpn_geo: bool,
    pub ev_agents: bool,
    /// Запросы и вопросы ИИ-агентов показываются карточкой с кнопками.
    pub agent_ask: bool,
    /// Уведомления телефона, которые принимает «Связь с Windows».
    pub phone_notices: bool,
    /// «asterisk», «exclamation», «hand» или «none».
    pub timer_sound: String,
    /// Выключенные блоки «Главной» и функции.
    pub hidden_blocks: Vec<String>,
    pub search_folders: Vec<String>,
    /// «google», «yandex», «bing» или «duckduckgo».
    pub search_engine: String,
    pub history_size: u32,
    pub clipboard_ignore: Vec<String>,
    pub record_fps: u32,
    pub record_high: bool,
    pub record_sound: bool,
    pub record_folder: String,
    pub shot_markup: bool,
    pub shot_folder: String,
    /// «c» или «f».
    pub units: String,
    /// «notch» (вырез от края) или «capsule».
    pub shape: String,
    /// Свой цвет острова «#rrggbb»; пусто — цвет темы.
    pub island_color: String,
    pub through_opacity: u32,
    /// Размытый фон острова, панели задач и больших окон.
    pub blur: bool,
    pub open_delay: u32,
    pub close_delay: u32,
    pub show_clock: bool,
    pub show_battery: bool,
    /// «auto», «24» или «12».
    pub time_format: String,
    pub keep_on_desktop: bool,
    pub keep_on_music: bool,
    pub only_when_covering: bool,
    /// Что делать с программами из списка: «hide» или «keep».
    pub app_mode: String,
    pub apps: Vec<String>,
    pub reveal_over_fullscreen: bool,
    pub yield_hotkeys: bool,
    pub under_taskbar: bool,
    pub gpu: bool,
    /// «normal», «titled», «mini» или «lyrics».
    pub pill_music: String,
    /// «mirror», «fill» или «compact».
    pub home_player: String,
    pub hidden_players: Vec<String>,
    /// Выбранный плеер; пусто — тот, что считает текущим Windows.
    pub player: String,
    /// Пусто — устройство Windows по умолчанию.
    pub volume_device: String,
    /// Пусто — выключаются все микрофоны.
    pub mic_device: String,
    pub edge_spectrum: bool,
    pub pill_temperature: bool,
    pub rain_warning: bool,
    pub auto_update: bool,
    pub hidden_tabs: Vec<String>,
    /// ИИ, которые видны на вкладке «Чат», по порядку.
    pub chats: Vec<String>,
    /// Отступ парящего острова от края экрана.
    pub gap: u32,
    /// «hover» — раскрывается под курсором, «click» — по щелчку.
    pub open_on: String,
    /// Всплывающие карточки; выключены — молчат все сразу.
    pub popups: bool,
    /// Подключение и отключение устройств Bluetooth.
    pub ev_devices: bool,
    /// Уведомления программ на вкладке и карточкой.
    pub ev_notices: bool,
    pub screen_time: bool,
    /// История нагрузки в диспетчере: сколько занимала каждая программа.
    pub load_history: bool,
    pub dock: Dock,
    pub hotkeys: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Locale::Ru,
            island_enabled: true,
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
            character: "liquid".into(),
            holiday: "off".into(),
            holiday_from: "12-15".into(),
            holiday_to: "01-15".into(),
            holiday_place: "island".into(),
            snow: true,
            snow_cap: true,
            garland: "blink".into(),
            snow_density: 100,
            screen_snow: false,
            character_music: String::new(),
            liquid_under: true,
            character_large: false,
            card_time: "normal".into(),
            ev_volume: true,
            volume_only_island: true,
            ev_privacy: true,
            ev_downloads: true,
            download_style: "together".into(),
            download_ignore: Vec::new(),
            download_folder: String::new(),
            ev_layout: true,
            ev_caps: true,
            battery_mode: "low".into(),
            hidden_devices: Vec::new(),
            obs: false,
            obs_port: 4455,
            obs_password: String::new(),
            bt_threshold: 20,
            load_pill: Vec::new(),
            pill_layout: true,
            pill_caps: true,
            ev_copy: true,
            desktop_pill: false,
            ev_steam: true,
            ev_qbittorrent: false,
            ev_replays: true,
            replay_app: String::new(),
            replay_control: true,
            ev_vpn: true,
            vpn_geo: false,
            ev_agents: true,
            agent_ask: true,
            phone_notices: false,
            timer_sound: "asterisk".into(),
            hidden_blocks: Vec::new(),
            search_folders: Vec::new(),
            search_engine: "google".into(),
            history_size: 200,
            clipboard_ignore: Vec::new(),
            record_fps: 30,
            record_high: false,
            record_sound: true,
            record_folder: String::new(),
            shot_markup: true,
            shot_folder: String::new(),
            units: "c".into(),
            shape: "notch".into(),
            island_color: String::new(),
            through_opacity: 45,
            blur: false,
            open_delay: 150,
            close_delay: 350,
            show_clock: true,
            show_battery: true,
            time_format: "auto".into(),
            keep_on_desktop: true,
            keep_on_music: false,
            only_when_covering: false,
            app_mode: "hide".into(),
            apps: Vec::new(),
            reveal_over_fullscreen: false,
            yield_hotkeys: false,
            under_taskbar: true,
            gpu: true,
            pill_music: "normal".into(),
            home_player: "mirror".into(),
            hidden_players: Vec::new(),
            player: String::new(),
            volume_device: String::new(),
            mic_device: String::new(),
            edge_spectrum: false,
            pill_temperature: true,
            rain_warning: true,
            auto_update: true,
            hidden_tabs: Vec::new(),
            chats: ["island", "chatgpt", "deepseek"].map(String::from).to_vec(),
            gap: 6,
            open_on: "hover".into(),
            popups: true,
            ev_devices: true,
            ev_notices: false,
            screen_time: true,
            load_history: true,
            dock: Dock::default(),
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
        self.gap = self.gap.min(40);
        self.dock.sanitize();
        self.opacity_closed = self.opacity_closed.clamp(20, 100);
        self.opacity_open = self.opacity_open.clamp(20, 100);
        self.through_opacity = self.through_opacity.clamp(20, 100);
        self.open_delay = self.open_delay.min(600);
        self.snow_density = self.snow_density.clamp(25, 300);
        self.bt_threshold = self.bt_threshold.clamp(5, 50);
        self.history_size = self.history_size.clamp(20, 2000);
        self.record_fps = if self.record_fps >= 60 { 60 } else { 30 };
        self.clipboard_ignore = self
            .clipboard_ignore
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect();
        // Названия из прежних версий.
        match self.holiday.as_str() {
            "on" => self.holiday = "always".into(),
            "winter" => self.holiday = "dates".into(),
            _ => {}
        }
        match self.download_style.as_str() {
            "pill" => self.download_style = "together".into(),
            "icon" => self.download_style = "separate".into(),
            _ => {}
        }
        self.close_delay = self.close_delay.clamp(100, 1500);
        self.apps = self
            .apps
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .take(100)
            .collect();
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

/// По нему своя панель задач узнаёт единственное окно программы, которому нужна кнопка.
pub const WINDOW_TITLE: &str = "CorpaIs — настройки";
pub const WINDOW_TITLE_EN: &str = "CorpaIs — Settings";
#[cfg(windows)]
pub fn is_settings_title(title: &str) -> bool {
    title == WINDOW_TITLE || title == WINDOW_TITLE_EN
}

pub struct Current(pub Mutex<Settings>);

/// The native gate is authoritative even when a hidden webview still has an old snapshot.
pub fn island_enabled(app: &AppHandle) -> bool {
    app.try_state::<Current>()
        .and_then(|state| state.0.lock().ok().map(|settings| settings.island_enabled))
        .unwrap_or(false)
}

/// Shortcuts whose only purpose is manipulating or opening the island.
/// Recording, dictation, clipboard paste, capture and system actions remain usable.
pub fn island_only_action(action: &str) -> bool {
    matches!(action, "toggle" | "command" | "history" | "chat" | "voice-command"
        | "through" | "auto-hide" | "pill-style" | "fullscreen-hide" | "theme")
}

fn available_hotkeys(hotkeys: &BTreeMap<String, String>, enabled: bool) -> BTreeMap<String, String> {
    hotkeys.iter().filter(|(action, _)| enabled || !island_only_action(action))
        .map(|(action, keys)| (action.clone(), keys.clone())).collect()
}
// Serialize file writes and settings events across the taskbar and settings windows.
static SETTINGS_WRITES: Mutex<()> = Mutex::new(());
// A preference edit must not seize keys already yielded to a full-screen app
// or paused while the user is assigning a shortcut in Settings.
static HOTKEYS_PAUSED: AtomicBool = AtomicBool::new(false);
static HOTKEYS_YIELDED: AtomicBool = AtomicBool::new(false);
// Startup calls this before watchers exist; subsequent registration/release runs
// off the UI thread, so one binding update cannot interleave with another.
static HOTKEY_BINDINGS: Mutex<()> = Mutex::new(());

pub fn load(dir: &DataDir) -> Settings {
    fs::read(dir.0.join("settings.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<Settings>(&data).ok())
        .unwrap_or_default()
        .sanitize()
}

#[cfg(target_os = "linux")]
use os::set_autostart;

#[cfg(windows)]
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
    let _bindings = HOTKEY_BINDINGS.lock().unwrap_or_else(|e| e.into_inner());
    if !hotkeys_allowed(HOTKEYS_PAUSED.load(Ordering::Acquire), HOTKEYS_YIELDED.load(Ordering::Acquire)) {
        let _ = release_hotkeys_unlocked(app);
        return Vec::new();
    }
    let hotkeys = available_hotkeys(hotkeys, island_enabled(app));
    #[cfg(target_os = "linux")]
    if crate::linux::wayland() {
        hotkeys::register(app, &hotkeys, run);
        return Vec::new();
    }
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut failed = Vec::new();
    for (action, keys) in &hotkeys {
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

fn place(window: &tauri::WebviewWindow, settings: &Settings) -> Result<(), String> {
    let zoom = f64::from(settings.scale) / 100.0;
    island::place(
        window,
        settings.monitor,
        settings.offset,
        zoom,
        !settings.under_taskbar,
    )
    .map_err(|e| e.to_string())
}

fn current(app: &AppHandle) -> Option<Settings> {
    Some(app.state::<Current>().0.lock().ok()?.clone())
}

/// Заново ставит окно: после смены набора мониторов.
pub fn replace(app: &AppHandle) {
    if let (Some(window), Some(settings)) = (app.get_webview_window("island"), current(app)) {
        let _ = place(&window, &settings);
    }
}

pub fn yields_hotkeys(app: &AppHandle) -> bool {
    current(app).is_some_and(|s| s.yield_hotkeys)
}

fn release_hotkeys(app: &AppHandle) -> Result<(), String> {
    let _bindings = HOTKEY_BINDINGS.lock().unwrap_or_else(|e| e.into_inner());
    release_hotkeys_unlocked(app)
}

fn release_hotkeys_unlocked(app: &AppHandle) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if crate::linux::wayland() {
        hotkeys::unregister();
        return Ok(());
    }
    app.global_shortcut().unregister_all().map_err(|e| e.to_string())
}

/// Отдаёт клавиши программе на весь экран и забирает их обратно.
fn hotkeys_allowed(paused: bool, yielded: bool) -> bool { !paused && !yielded }

pub fn set_hotkeys_active(app: &AppHandle, active: bool) {
    HOTKEYS_YIELDED.store(!active, Ordering::Release);
    if !active {
        let _ = release_hotkeys(app);
    } else if let Some(settings) = current(app) {
        register_hotkeys(app, &settings.hotkeys, crate::run_hotkey);
    }
}

/// Где лежат данные, когда приложение ещё не запущено.
#[cfg(windows)]
pub fn default_data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("dev.corpais.island"))
}

#[cfg(target_os = "linux")]
pub fn default_data_dir() -> Option<std::path::PathBuf> {
    dirs::data_dir().map(|d| d.join(crate::linux::APP_ID))
}

/// Читается до запуска окон: от этого зависит, как их создавать.
pub fn gpu_wanted() -> bool {
    let dir = match std::env::var_os("CORPAIS_DATA_DIR") {
        Some(dir) => Some(std::path::PathBuf::from(dir)),
        None => default_data_dir(),
    };
    dir.is_none_or(|dir| load(&DataDir(dir)).gpu)
}

/// Окно снега по всему экрану появляется и убирается вместе с настройкой.
fn sync_snow(app: &AppHandle, on: bool) {
    let existing = app.get_webview_window("snow");
    if !on {
        if let Some(window) = existing {
            let _ = window.close();
        }
        return;
    }
    if existing.is_some() {
        return;
    }
    let app = app.clone();
    // Окно нельзя создавать из потока событий: Windows зависает.
    std::thread::spawn(move || {
        let build = || -> tauri::Result<()> {
            let Some(monitor) = app.primary_monitor()? else {
                return Ok(());
            };
            let window = WebviewWindowBuilder::new(&app, "snow", WebviewUrl::App("index.html".into()))
                .title(i18n::tr("CorpaIs — снег", "CorpaIs — Snow"))
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .focusable(false)
                .content_protected(true)
                .visible(false)
                .build()?;
            #[cfg(windows)]
            window.set_ignore_cursor_events(true)?;
            window.set_position(*monitor.position())?;
            window.set_size(*monitor.size())?;
            #[cfg(windows)]
            window.show()?;
            #[cfg(target_os = "linux")]
            {
                let target = window.clone();
                window.run_on_main_thread(move || {
                    if let Err(error) = os::make_overlay(&target) {
                        eprintln!("снег: {error}");
                    }
                })?;
            }
            Ok(())
        };
        if let Err(error) = build() {
            eprintln!("снег: {error}");
        }
    });
}

pub fn screen_snow(app: &AppHandle, on: bool) {
    sync_snow(app, on);
}

/// Применяет настройки к окну и клавишам.
pub fn apply(app: &AppHandle, settings: &Settings) -> Result<Vec<String>, String> {
    let window = app
        .get_webview_window("island")
        .ok_or(i18n::tr("окно острова не создано", "The island window has not been created"))?;
    place(&window, settings)?;
    refresh_volume_hook(app);
    window
        .set_content_protected(!settings.show_in_capture)
        .map_err(|e| e.to_string())?;
    Ok(register_hotkeys(app, &settings.hotkeys, crate::run_hotkey))
}

#[tauri::command]
pub fn settings_get(current: State<'_, Current>) -> Result<Settings, String> {
    Ok(current.0.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command(async)]
pub fn settings_save(settings: Settings, app: AppHandle) -> Result<Vec<String>, String> {
    let write = SETTINGS_WRITES.lock().map_err(|e| e.to_string())?;
    let mut settings = settings.sanitize();
    let current = app.state::<Current>();
    let autostart_changed = {
        let mut current = current.0.lock().map_err(|e| e.to_string())?;
        // Tray placement now has its own command. An older full-settings
        // snapshot from another monitor cannot undo a completed move.
        settings.dock.tray_shown.clone_from(&current.dock.tray_shown);
        settings.dock.tray_hidden.clone_from(&current.dock.tray_hidden);
        settings.dock.keep_pin_groups(&current.dock);
        // Язык также меняется отдельной командой; старый снимок не отменяет выбор.
        settings.language = current.language;
        settings.island_enabled = current.island_enabled;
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
    drop(write);
    taskbar::changed(&app);
    apply(&app, &settings)
}

/// Narrow, atomic language edit; safe when another open window has an older
/// full Settings snapshot. No shell, window-placement or hotkey changes.
#[tauri::command(async)]
pub fn settings_set_language(language: String, app: AppHandle) -> Result<(), String> {
    let language = Locale::from_code(&language)
        .ok_or_else(|| i18n::tr("Неизвестный язык", "Unknown language").to_string())?;
    let _write = SETTINGS_WRITES.lock().map_err(|e| e.to_string())?;
    let state = app.state::<Current>();
    let mut current = state.0.lock().map_err(|e| e.to_string())?;
    if current.language != language {
        let mut next = current.clone();
        next.language = language;
        let path = app.state::<DataDir>().0.join("settings.json");
        let temporary = path.with_extension("language.tmp");
        let data = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        let result = fs::write(&temporary, data).and_then(|_| fs::rename(&temporary, &path));
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(error.to_string());
        }
        *current = next;
    }
    let next = current.clone();
    i18n::set(language);
    drop(current);
    // Keep write serialization through emit; other settings cannot be published
    // out of order. Native menu methods dispatch to the main event thread.
    app.emit("settings", &next).map_err(|e| e.to_string())?;
    drop(_write);
    crate::refresh_native_language(&app);
    Ok(())
}

/// Independent island switch, durable and immune to older full-setting snapshots.
#[tauri::command(async)]
pub fn settings_set_island_enabled(enabled: bool, app: AppHandle) -> Result<(), String> {
    let _write = SETTINGS_WRITES.lock().map_err(|e| e.to_string())?;
    let state = app.state::<Current>();
    let mut current = state.0.lock().map_err(|e| e.to_string())?;
    if current.island_enabled != enabled {
        let mut next = current.clone();
        next.island_enabled = enabled;
        let path = app.state::<DataDir>().0.join("settings.json");
        let temporary = path.with_extension("island.tmp");
        let data = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        let result = fs::write(&temporary, data).and_then(|_| fs::rename(&temporary, &path));
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(error.to_string());
        }
        *current = next;
    }
    let next = current.clone();
    drop(current);
    app.emit("settings", &next).map_err(|e| e.to_string())?;
    drop(_write);

    // Re-read authoritative state; a delayed application of another window's
    // snapshot must neither re-enable the volume hook nor reveal the island.
    refresh_volume_hook(&app);
    if let Some(settings) = current_settings(&app) {
        if !settings.island_enabled {
            crate::agents::release_waiters(&app.state::<DataDir>());
            if let Some(window) = app.get_webview_window("island") {
                island::deactivate(&window)?;
            }
        }
        register_hotkeys(&app, &settings.hotkeys, crate::run_hotkey);
    }
    crate::refresh_island_menu(&app);
    Ok(())
}

fn current_settings(app: &AppHandle) -> Option<Settings> { current(app) }

fn refresh_volume_hook(app: &AppHandle) {
    if let Ok(settings) = app.state::<Current>().0.lock() {
        crate::volkeys::set_enabled(settings.island_enabled && settings.popups && settings.ev_volume && settings.volume_only_island);
    }
}

#[cfg(any(windows, test))]
fn persist_pin_settings(path: &std::path::Path, next: &Settings) -> Result<(), String> {
    let temporary = path.with_extension("pins.tmp");
    let data = serde_json::to_vec_pretty(next).map_err(|e| e.to_string())?;
    let result = fs::write(&temporary, data).and_then(|_| fs::rename(&temporary, path));
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error.to_string());
    }
    Ok(())
}

/// Persist one pin mutation against the latest state under the same ordered
/// write lock used by settings, language, island and tray edits.
#[cfg(windows)]
pub fn save_pin_edit(
    app: &AppHandle,
    scope: taskbar::config::PinScope,
    operation: taskbar::config::PinOperation,
    native: Option<Result<Vec<taskbar::Pin>, String>>,
) -> Result<(), String> {
    use taskbar::config::{PinError, PinOperation, PinScope};
    let _write = SETTINGS_WRITES.lock().map_err(|e| e.to_string())?;
    let state = app.state::<Current>();
    let mut current = state.0.lock().map_err(|e| e.to_string())?;
    // Another window may have imported or explicitly added pins while the
    // native read ran. Only surface its error if we still require that read.
    let native = if scope == PinScope::Taskbar && matches!(operation, PinOperation::Import)
        && !current.dock.imported && current.dock.pins.is_empty()
    {
        native.transpose()?
    } else {
        None
    };
    let mut next = current.clone();
    let changed = next.dock.edit_pins(scope, operation, native).map_err(|e| match e {
        PinError::InvalidTarget => i18n::tr("Неверная цель ярлыка", "Invalid shortcut target"),
        PinError::Full => i18n::tr("В этой группе уже 60 закреплений", "This group already contains 60 pins"),
        PinError::Missing => i18n::tr("Список закреплений изменился. Повторите действие", "The pin list changed. Try again"),
        PinError::Ambiguous => i18n::tr("Несколько совпадающих закреплений. Выберите точный ярлык", "Several pins match. Choose the exact shortcut"),
        PinError::ImportScope => i18n::tr("Закрепления Windows можно импортировать только в панель задач", "Windows taskbar pins can only be imported to the taskbar"),
        PinError::ImportUnavailable => i18n::tr("Не удалось прочитать закрепления Windows. Повторите импорт", "Could not read Windows taskbar pins. Retry import"),
    }.to_string())?;
    if changed {
        let path = app.state::<DataDir>().0.join("settings.json");
        persist_pin_settings(&path, &next)?;
        *current = next.clone();
    }
    drop(current);
    // Emit even on idempotent no-op so stale renderers receive the actual lists.
    // Pin-only edits don't need to reconfigure taskbar, island or hotkeys.
    app.emit("settings", &next).map_err(|e| e.to_string())
}

/// Placement is a narrow edit to the current settings (not a stale copy of
/// all settings sent by a taskbar window). No shell/autostart/hotkey changes.
#[cfg(windows)]
pub fn save_tray_choice(app: &AppHandle, keys: Vec<String>, shown: bool) -> Result<(), String> {
    let _write = SETTINGS_WRITES.lock().map_err(|e| e.to_string())?;
    let state = app.state::<Current>();
    let mut current = state.0.lock().map_err(|e| e.to_string())?;
    let mut next = current.clone();
    for key in keys { next.dock.place_tray(key, shown); }
    let data = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
    fs::write(app.state::<DataDir>().0.join("settings.json"), data).map_err(|e| e.to_string())?;
    *current = next.clone();
    drop(current);
    app.emit("settings", &next).map_err(|e| e.to_string())
}

/// Пока окно настроек ждёт новое сочетание, старые не должны срабатывать.
#[tauri::command(async)]
pub fn hotkeys_pause(paused: bool, app: AppHandle) -> Result<(), String> {
    HOTKEYS_PAUSED.store(paused, Ordering::Release);
    if paused {
        return release_hotkeys(&app);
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
        #[cfg(windows)]
        if window.is_minimized().map_err(|e| e.to_string())? {
            window.unminimize().map_err(|e| e.to_string())?;
        }
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title(i18n::tr(WINDOW_TITLE, WINDOW_TITLE_EN))
        // В Windows заголовок рисует само окно настроек. Системное
        // изменение размера, тень и ограничения размеров сохраняются.
        .decorations(!cfg!(windows))
        .inner_size(1120.0, 780.0)
        .min_inner_size(720.0, 480.0)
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

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn system_24h() -> bool {
    os::system_24h()
}

/// Какие часы показывает сама Windows: в её формате «H» означает 24 часа.
#[cfg(windows)]
#[tauri::command]
pub fn system_24h() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\International")
        .and_then(|key| key.get_value::<String, _>("sShortTime"))
        .map_or(true, |format| format.contains('H'))
}

/// Идёт ли снег по экрану прямо сейчас, решает интерфейс: он знает даты.
#[tauri::command(async)]
pub fn snow_set(on: bool, app: AppHandle) {
    screen_snow(&app, on);
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn pin_settings_write_atomically_and_keep_legacy_preferences() {
        use crate::taskbar::config::{Pin, PinOperation, PinScope};
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("corpais-pins-test-{}-{stamp}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("settings.json");
        fs::write(&path, r#"{"language":"en","scale":140,"dock":{"pins":[{"target":"old"}],"startPins":[]}}"#).unwrap();
        let mut saved: Settings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        saved.dock.edit_pins(PinScope::Search, PinOperation::Add { pin: Pin { target: "new".into(), ..Pin::default() } }, None).unwrap();
        persist_pin_settings(&path, &saved).unwrap();
        let restored: Settings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(restored.language, Locale::En);
        assert_eq!(restored.scale, 140);
        assert_eq!(restored.dock.pins[0].target, "old");
        assert!(restored.dock.start_pins.is_empty());
        assert_eq!(restored.dock.search_pins[0].target, "new");
        let blocked = folder.join("blocked.json");
        fs::create_dir(&blocked).unwrap();
        assert!(persist_pin_settings(&blocked, &saved).is_err());
        assert!(blocked.is_dir());
        assert!(!blocked.with_extension("pins.tmp").exists());
        fs::remove_dir(blocked).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    use super::*;

    #[test]
    fn unknown_language_does_not_discard_other_preferences() {
        let loaded: Settings = serde_json::from_str(r#"{"language":null,"scale":120,"autostart":true}"#).unwrap();
        assert_eq!(loaded.language, Locale::Ru);
        assert_eq!(loaded.scale, 120);
        assert!(loaded.autostart);
        let english: Settings = serde_json::from_str(r#"{"language":"en","scale":140}"#).unwrap();
        let data = serde_json::to_string(&english).unwrap();
        let restored: Settings = serde_json::from_str(&data).unwrap();
        assert_eq!(restored.language, Locale::En);
        assert_eq!(restored.scale, 140);
    }

    #[test]
    fn old_files_get_new_defaults_and_bad_values_are_fixed() {
        let saved: Settings =
            serde_json::from_str(r#"{"scale": 900, "hotkeys": {"toggle": "ctrl+shift+x", "gone": "f1"}}"#)
                .unwrap();
        let fixed = saved.sanitize();
        assert_eq!(fixed.language, Locale::Ru);
        assert_eq!(fixed.scale, 200);
        assert_eq!(fixed.hotkeys["toggle"], "ctrl+shift+x");
        assert_eq!(fixed.hotkeys["command"], "alt+space");
        assert!(!fixed.hotkeys.contains_key("gone"));
    }
}

#[cfg(test)]
mod island_switch_tests {
    use super::*;
    #[test]
    fn legacy_defaults_and_disabled_setting_round_trip() {
        let legacy: Settings = serde_json::from_str(r#"{"autostart":true,"language":"en","dock":{"enabled":true}}"#).unwrap();
        assert!(legacy.island_enabled);
        let mut changed = legacy.clone();
        changed.island_enabled = false;
        let saved = serde_json::to_string(&changed).unwrap();
        let restored: Settings = serde_json::from_str(&saved).unwrap();
        assert!(!restored.island_enabled);
        assert!(restored.autostart);
        assert!(restored.dock.enabled);
        assert_eq!(restored.language, Locale::En);
    }
    #[test]
    fn reapplying_preferences_does_not_override_fullscreen_or_capture_pause() {
        assert!(hotkeys_allowed(false, false));
        assert!(!hotkeys_allowed(true, false));
        assert!(!hotkeys_allowed(false, true));
        assert!(!hotkeys_allowed(true, true));
    }
    #[test]
    fn disabled_island_releases_visual_hotkeys_only() {
        let settings = Settings::default();
        let active = available_hotkeys(&settings.hotkeys, false);
        for action in ["command", "toggle", "history", "chat", "voice-command"] {
            assert!(!active.contains_key(action));
        }
        for action in ["shot", "screen", "record", "voice", "paste-plain", "mic", "web-ai"] {
            assert_eq!(active.get(action), settings.hotkeys.get(action));
        }
        assert_eq!(available_hotkeys(&settings.hotkeys, true), settings.hotkeys);
    }
}
