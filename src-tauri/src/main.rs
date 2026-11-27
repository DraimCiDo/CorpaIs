#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod audio;
mod capture;
mod clipboard;
mod data;
mod events;
mod files;
mod history;
mod image;
mod input;
mod island;
mod launcher;
mod media;
mod ocr;
mod power;
mod record;
mod sound;
mod system;
mod voice;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Клавиши и действия.
const HOTKEYS: [(&str, &str); 12] = [
    ("ctrl+alt+i", "toggle"),
    ("alt+space", "command"),
    ("ctrl+alt+v", "history"),
    ("ctrl+alt+shift+v", "paste-plain"),
    ("ctrl+alt+s", "shot"),
    ("ctrl+alt+shift+s", "screen"),
    ("ctrl+alt+c", "color"),
    ("ctrl+alt+q", "qr"),
    ("ctrl+alt+m", "mic"),
    ("ctrl+alt+o", "ocr"),
    ("ctrl+alt+d", "voice"),
    ("ctrl+alt+r", "record"),
];

fn run_hotkey(app: &tauri::AppHandle, action: &'static str) {
    let app = app.clone();
    // Не в потоке событий: снимок и создание окна ждут его же.
    std::thread::spawn(move || {
        let result = match action {
            "shot" | "color" | "qr" | "ocr" => capture::start(&app, action),
            "screen" => capture::full_screen(&app),
            "mic" => events::toggle_microphone().and_then(|muted| {
                app.emit("mic-toggled", muted).map_err(|e| e.to_string())
            }),
            _ => app.emit(action, ()).map_err(|e| e.to_string()),
        };
        if let Err(error) = result {
            let _ = app.emit("failure", error);
        }
    });
}

fn main() {
    tauri::Builder::default()
        // Второй запуск не создаёт второй остров.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = app.emit("toggle", ());
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .manage(files::Index::default())
        .manage(system::Meter::default())
        .manage(capture::Pending::default())
        .manage(ai::Generation::default())
        .manage(voice::Voice::default())
        .manage(record::Recorder::default())
        .manage(island::HitArea::default())
        .manage(input::Typing::default())
        .invoke_handler(tauri::generate_handler![
            island::set_hit_area,
            power::battery,
            input::set_typing,
            clipboard::clips,
            clipboard::clip_use,
            clipboard::clip_pin,
            clipboard::clip_remove,
            clipboard::clip_clear,
            clipboard::clipboard_text,
            clipboard::copy_text,
            clipboard::paste_plain,
            media::media,
            media::media_control,
            audio::volume,
            audio::set_volume,
            launcher::shortcuts,
            launcher::shortcut_open,
            launcher::shortcut_pick,
            launcher::shortcut_link,
            launcher::shortcut_remove,
            data::load,
            data::save,
            files::file_info,
            files::find_apps,
            files::find_files,
            files::open_target,
            files::reveal,
            files::run_console,
            files::power_action,
            files::beep,
            system::switches,
            system::set_radio,
            system::set_dark,
            system::bluetooth_devices,
            system::brightness,
            system::set_brightness,
            system::load_meter,
            system::sleep_computer,
            events::indicators,
            events::toggle_mic,
            capture::capture_start,
            capture::capture_edit,
            capture::capture_mode,
            capture::capture_frame,
            capture::capture_save,
            capture::capture_close,
            ai::ai_config,
            ai::ai_save,
            ai::ai_remove_key,
            ai::ai_models,
            ai::ai_chat,
            ai::ai_stop,
            voice::voice_start,
            voice::voice_stop,
            voice::voice_cancel,
            record::record_start,
            record::record_stop,
            ocr::ocr,
        ])
        .setup(|app| {
            // Переменная позволяет держать данные в другой папке (переносной запуск, проверки).
            let data = match std::env::var_os("CORPAIS_DATA_DIR") {
                Some(dir) => dir.into(),
                None => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&data)?;
            let database = rusqlite::Connection::open(data.join("corpais.db"))?;
            app.manage(clipboard::Store(Mutex::new(history::History::new(database)?)));
            app.manage(launcher::Launcher::load(data.join("launcher.json")));
            app.manage(data::DataDir(data.clone()));
            app.manage(capture::Shots::new(app.handle())?);
            clipboard::watch(app.handle().clone());
            events::watch(app.handle().clone());

            let window = app
                .get_webview_window("island")
                .ok_or("окно острова не создано")?;
            island::place(&window)?;
            window.set_ignore_cursor_events(true)?;
            window.show()?;
            island::watch_cursor(window);

            // Клавиша может быть занята другой программой: это не повод падать.
            for (keys, action) in HOTKEYS {
                let registered = app.global_shortcut().on_shortcut(keys, move |app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        run_hotkey(app, action);
                    }
                });
                if let Err(error) = registered {
                    eprintln!("не удалось занять {keys}: {error}");
                }
            }

            let toggle = MenuItem::with_id(app, "toggle", "Открыть или закрыть", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("CorpaIs")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => {
                        let _ = app.emit("toggle", ());
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("не удалось запустить CorpaIs");
}
