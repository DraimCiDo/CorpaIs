#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod island;
mod power;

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
        .manage(island::HitArea::default())
        .invoke_handler(tauri::generate_handler![island::set_hit_area, power::battery])
        .setup(|app| {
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
