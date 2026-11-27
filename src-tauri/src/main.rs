#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod clipboard;
mod history;
mod image;
mod input;
mod island;
mod launcher;
mod media;
mod power;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const TOGGLE_HOTKEY: &str = "ctrl+alt+i";

fn main() {
    tauri::Builder::default()
        // Второй запуск не создаёт второй остров.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = app.emit("toggle", ());
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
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
            launcher::snip_area,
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
            clipboard::watch(app.handle().clone());

            let window = app
                .get_webview_window("island")
                .ok_or("окно острова не создано")?;
            island::place(&window)?;
            window.set_ignore_cursor_events(true)?;
            window.show()?;
            island::watch_cursor(window);

            // Клавиша может быть занята другой программой: это не повод падать.
            let registered = app.global_shortcut().on_shortcut(TOGGLE_HOTKEY, |app, _, event| {
                if event.state() == ShortcutState::Pressed {
                    let _ = app.emit("toggle", ());
                }
            });
            if let Err(error) = registered {
                eprintln!("не удалось занять {TOGGLE_HOTKEY}: {error}");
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
