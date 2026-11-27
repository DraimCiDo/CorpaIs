#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod ai;
mod audio;
mod capture;
mod clipboard;
mod data;
mod devices;
mod events;
mod files;
mod history;
mod image;
mod input;
mod island;
mod launcher;
mod media;
mod ocr;
mod periph;
mod phone;
mod power;
mod record;
mod settings;
mod sites;
mod sound;
mod steam;
mod system;
mod update;
mod voice;
mod volkeys;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};

/// Что делает горячая клавиша (какая именно, задаётся в настройках).
pub(crate) fn run_hotkey(app: &tauri::AppHandle, action: String) {
    let app = app.clone();
    // Не в потоке событий: снимок и создание окна ждут его же.
    std::thread::spawn(move || {
        let result = match action.as_str() {
            "shot" | "color" | "qr" | "ocr" => capture::start(&app, &action),
            "screen" => capture::full_screen(&app),
            "mic" => audio::toggle_microphones(&app).and_then(|muted| {
                app.emit("mic-toggled", muted).map_err(|e| e.to_string())
            }),
            _ => app.emit(&action, ()).map_err(|e| e.to_string()),
        };
        if let Err(error) = result {
            let _ = app.emit("failure", error);
        }
    });
}
fn main() {
    // Вызов из хука Claude Code: записать статус и выйти, не открывая окон.
    if agents::handle_hook_call() {
        return;
    }
    if !settings::gpu_wanted() {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
    }
    tauri::Builder::default()
        // Второй запуск не создаёт второй остров.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = app.emit("toggle", ());
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(files::Index::default())
        .manage(system::Meter::default())
        .manage(capture::Pending::default())
        .manage(ai::Generation::default())
        .manage(voice::Voice::default())
        .manage(record::Recorder::default())
        .manage(phone::Phone::default())
        .manage(audio::Spectrum::default())
        .manage(island::Shell::default())
        .manage(island::HitArea::default())
        .manage(input::Typing::default())
        .manage(sites::Wanted::default())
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
            audio::audio_devices,
            audio::set_default_output,
            audio::app_volumes,
            audio::set_app_volume,
            audio::spectrum_set,
            media::media_players,
            periph::peripherals,
            periph::device_report,
            devices::connected_devices,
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
            island::front_window,
            island::set_window_visible,
            island::open_programs,
            settings::settings_get,
            settings::settings_save,
            settings::hotkeys_pause,
            settings::monitors,
            settings::settings_open,
            settings::quit,
            sites::open_ai_site,
            sites::site_show,
            sites::site_hide,
            sites::site_reload,
            settings::snow_set,
            settings::system_24h,
            agents::agent_connected,
            agents::agent_connect,
            phone::phone_start,
            phone::phone_stop,
            phone::phone_status,
            phone::phone_share,
            update::update_check,
            update::update_install,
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
            volkeys::watch(app.handle().clone());

            agents::watch(app.handle().clone(), data.clone());

            let window = app
                .get_webview_window("island")
                .ok_or("окно острова не создано")?;
            let saved = settings::load(&app.state::<data::DataDir>());
            app.manage(settings::Current(Mutex::new(saved.clone())));
            window.set_ignore_cursor_events(true)?;
            // Клавиша может быть занята другой программой: это не повод падать.
            for keys in settings::apply(app.handle(), &saved)? {
                eprintln!("не удалось занять {keys}");
            }
            window.show()?;
            island::watch_front(window.clone());
            island::watch_cursor(window);
            let toggle = MenuItem::with_id(app, "toggle", "Открыть или закрыть", true, None::<&str>)?;
            let preferences = MenuItem::with_id(app, "settings", "Настройки", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle, &preferences, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("CorpaIs")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => {
                        let _ = app.emit("toggle", ());
                    }
                    "settings" => {
                        let app = app.clone();
                        // Не из обработчика меню: создание окна ждёт поток событий.
                        std::thread::spawn(move || settings::open_window(&app));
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
        .build(tauri::generate_context!())
        .expect("не удалось запустить CorpaIs")
        .run(|app, event| {
            // Зарезервированная полоса не должна остаться после выхода.
            if let tauri::RunEvent::Exit = event {
                if let Some(window) = app.get_webview_window("island") {
                    island::reserve(&window, None);
                }
            }
        });
}
