#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod ai;
mod audio;
mod capture;
mod clipboard;
mod convert;
mod data;
mod deep_index;
mod deep_search;
#[cfg_attr(target_os = "linux", path = "linux/devices.rs")]
mod devices;
mod events;
#[cfg(windows)]
mod explorer;
mod files;
#[cfg(windows)]
mod glass;
mod history;
mod image;
mod i18n;
#[cfg_attr(target_os = "linux", path = "linux/input.rs")]
mod input;
mod island;
mod launcher;
#[cfg(target_os = "linux")]
mod linux;
#[cfg_attr(target_os = "linux", path = "linux/media.rs")]
mod media;
#[cfg_attr(target_os = "linux", path = "linux/ocr.rs")]
mod ocr;
mod patience;
mod periph;
mod phone;
mod phonelink;
mod power;
mod programs;
#[cfg_attr(target_os = "linux", path = "linux/record.rs")]
mod record;
mod qbittorrent;
mod replay;
mod replaylite;
mod screentime;
mod secret;
mod settings;
mod speech;
mod sound;
mod steam;
#[cfg_attr(target_os = "linux", path = "linux/system.rs")]
mod system;
#[cfg_attr(target_os = "linux", path = "linux/taskbar.rs")]
mod taskbar;
mod taskmgr;
mod update;
mod voice;
mod volkeys;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};

/// Храним элементы меню, чтобы смена языка не требовала перезапуска.
struct TrayLabels(Vec<(MenuItem<tauri::Wry>, &'static str, &'static str)>);

fn refresh_native_language(app: &tauri::AppHandle) {
    if let Some(labels) = app.try_state::<TrayLabels>() {
        for (item, ru, en) in &labels.0 {
            let _ = item.set_text(i18n::tr(ru, en));
        }
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with("dock-") {
            let _ = window.set_title(i18n::tr("CorpaIs — панель задач", "CorpaIs — Taskbar"));
        }
    }
    for (label, ru, en) in [
        ("settings", "CorpaIs — настройки", "CorpaIs — Settings"),
        ("taskmgr", "Диспетчер CorpaIs", "CorpaIs Task Manager"),
        ("files", "Файлы CorpaIs", "CorpaIs Files"),
        ("capture", "CorpaIs — снимок", "CorpaIs — Capture"),
        ("snow", "CorpaIs — снег", "CorpaIs — Snow"),
        ("start", "CorpaIs — пуск", "CorpaIs — Start"),
        ("switcher", "CorpaIs — окна", "CorpaIs — Windows"),
    ] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_title(i18n::tr(ru, en));
        }
    }
}

/// Что делает горячая клавиша (какая именно, задаётся в настройках).
fn refresh_island_menu(app: &tauri::AppHandle) {
    if let Some(labels) = app.try_state::<TrayLabels>() {
        if let Some((toggle, _, _)) = labels.0.first() {
            let _ = toggle.set_enabled(settings::island_enabled(app));
        }
    }
}

pub(crate) fn run_hotkey(app: &tauri::AppHandle, action: String) {
    let app = app.clone();
    // Не в потоке событий: снимок и создание окна ждут его же.
    std::thread::spawn(move || {
        if settings::island_only_action(&action) && !settings::island_enabled(&app) { return; }
        let result = match action.as_str() {
            "shot" | "color" | "qr" | "ocr" => capture::start(&app, &action),
            "screen" => capture::full_screen(&app),
            "mic" => audio::toggle_microphones(&app).and_then(|muted| {
                app.emit("mic-toggled", muted).map_err(|e| e.to_string())
            }),
            "taskmgr" => taskmgr::open_window(&app),
            _ => app.emit(&action, ()).map_err(|e| e.to_string()),
        };
        if let Err(error) = result {
            let _ = app.emit("failure", error);
        }
    });
}
/// `corpais --action toggle`: действие горячей клавиши из командной строки.
/// Так клавиши назначаются там, где система не даёт занять их самому.
fn action_of(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|a| a == "--action")?;
    args.get(at + 1).map(String::as_str)
}

fn main() {
    // Вызов из хука ИИ-агента: передать событие или запрос острову и выйти, не открывая окон.
    if agents::handle_hook_call() {
        return;
    }
    // Вторая копия, которая вернёт панель задач Windows, если первая упадёт.
    #[cfg(windows)]
    if taskbar::shell::handle_watchdog_call() {
        return;
    }
    // Одно действие диспетчера с правами администратора.
    #[cfg(windows)]
    if taskmgr::act::handle_call() {
        return;
    }
    // Вместо диспетчера Windows — и обратно перед удалением программы.
    #[cfg(windows)]
    if explorer::instead::handle_call() {
        return;
    }
    #[cfg(windows)]
    if !settings::gpu_wanted() {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
    }
    #[cfg(target_os = "linux")]
    linux::prepare_environment();
    tauri::Builder::default()
        // Иначе, пока впереди своё окно, Windows не отдаёт нажатия перехвату клавиш:
        // Alt+Tab и Win достались бы ей.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Второй запуск не создаёт второй остров.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            #[cfg(windows)]
            if explorer::instead::open(app, &args) {
                return;
            }
            if action_of(&args).is_none() && !settings::island_enabled(app) {
                let app = app.clone();
                std::thread::spawn(move || settings::open_window(&app));
            } else {
                run_hotkey(app, action_of(&args).unwrap_or("toggle").to_string());
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(qbittorrent::Saved::default())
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
        .manage(speech::Loading::default())
        .invoke_handler(tauri::generate_handler![
            island::set_hit_area,
            #[cfg(windows)]
            glass::glass_ready,
            #[cfg(windows)]
            glass::glass_set,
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
            deep_search::deep_search_status,
            deep_search::deep_search_build,
            deep_search::deep_search_clear,
            deep_search::find_deep_files,
            deep_search::deep_open,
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
            events::next_layout,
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
            replay::replay_open,
            replay::replay_cut,
            replaylite::replay_state,
            replaylite::replay_control,
            ocr::ocr,
            island::front_window,
            island::set_window_visible,
            island::open_programs,
            island::set_above_fullscreen,
            qbittorrent::qbit_port,
            qbittorrent::qbit_connect,
            qbittorrent::qbit_forget,
            qbittorrent::qbit_download,
            settings::settings_get,
            settings::settings_save,
            settings::settings_set_language,
            settings::settings_set_island_enabled,
            settings::hotkeys_pause,
            settings::monitors,
            settings::settings_open,
            settings::quit,
            speech::speech_status,
            speech::speech_download,
            speech::speech_cancel,
            speech::speech_remove,
            settings::snow_set,
            settings::system_24h,
            agents::agent_asks,
            agents::agent_reply,
            agents::agent_status,
            agents::agent_connect,
            phonelink::phone_link,
            phonelink::phone_link_ask,
            phone::phone_start,
            phone::phone_stop,
            phone::phone_status,
            phone::phone_share,
            update::update_check,
            update::update_install,
            #[cfg(windows)]
            taskbar::dock_status,
            #[cfg(windows)]
            taskbar::dock_state,
            #[cfg(windows)]
            taskbar::dock_region,
            #[cfg(windows)]
            taskbar::dock_icon,
            #[cfg(windows)]
            taskbar::dock_window,
            #[cfg(windows)]
            taskbar::dock_end_task,
            #[cfg(windows)]
            taskbar::dock_tray,
            #[cfg(windows)]
            taskbar::dock_tray_click,
            #[cfg(windows)]
            taskbar::dock_tray_place,
            #[cfg(windows)]
            taskbar::dock_pin,
            #[cfg(windows)]
            taskbar::dock_pins_update,
            #[cfg(windows)]
            taskbar::dock_windows_pins,
            #[cfg(windows)]
            taskbar::dock_system,
            #[cfg(windows)]
            taskbar::dock_watch_outside,
            #[cfg(windows)]
            taskbar::start_toggle,
            #[cfg(windows)]
            taskbar::start_reposition,
            #[cfg(windows)]
            taskbar::start_hidden,
            #[cfg(windows)]
            taskbar::start_view,
            #[cfg(windows)]
            taskbar::start::recent_files,
            #[cfg(windows)]
            taskbar::start::account,
            #[cfg(windows)]
            taskbar::start::wallpaper,
            #[cfg(windows)]
            taskbar::start::apps_added,
            #[cfg(windows)]
            taskbar::switcher::switcher_view,
            #[cfg(windows)]
            taskbar::pictures::pictures_place,
            #[cfg(windows)]
            taskbar::pictures::pictures_ratio,
            #[cfg(windows)]
            taskbar::switcher::switcher_mouse,
            files::all_apps,
            phonelink::notices,
            phonelink::notices_remove,
            programs::task_list,
            programs::task_end,
            taskmgr::tm_open,
            #[cfg(windows)]
            explorer::instead::instead_now,
            #[cfg(windows)]
            explorer::instead::instead_set,
            #[cfg(windows)]
            explorer::instead::tm_windows,
            #[cfg(windows)]
            taskmgr::past::tm_history,
            #[cfg(windows)]
            taskmgr::past::tm_history_net,
            #[cfg(windows)]
            taskmgr::past::tm_history_clear,
            #[cfg(windows)]
            taskmgr::look::tm_read,
            #[cfg(windows)]
            taskmgr::look::tm_about,
            #[cfg(windows)]
            taskmgr::look::tm_details,
            #[cfg(windows)]
            taskmgr::look::tm_threads,
            #[cfg(windows)]
            taskmgr::look::tm_files,
            #[cfg(windows)]
            taskmgr::look::tm_signed,
            #[cfg(windows)]
            taskmgr::look::tm_startup,
            #[cfg(windows)]
            taskmgr::look::tm_services,
            #[cfg(windows)]
            taskmgr::look::tm_tasks,
            #[cfg(windows)]
            taskmgr::look::tm_sockets,
            #[cfg(windows)]
            taskmgr::look::tm_disks,
            #[cfg(windows)]
            taskmgr::look::tm_holders,
            #[cfg(windows)]
            taskmgr::look::tm_pick,
            #[cfg(windows)]
            taskmgr::act::tm_act,
            #[cfg(windows)]
            explorer::fx_open,
            #[cfg(windows)]
            explorer::look::fx_list,
            #[cfg(windows)]
            explorer::look::fx_watch,
            #[cfg(windows)]
            explorer::look::fx_places,
            #[cfg(windows)]
            explorer::look::fx_pictures,
            #[cfg(windows)]
            explorer::look::fx_peek,
            #[cfg(windows)]
            explorer::look::fx_size,
            #[cfg(windows)]
            explorer::look::fx_find,
            #[cfg(windows)]
            explorer::clip::fx_copy,
            #[cfg(windows)]
            explorer::clip::fx_held,
            #[cfg(windows)]
            explorer::clip::fx_forget,
            #[cfg(windows)]
            explorer::act::fx_act,
            #[cfg(windows)]
            explorer::act::fx_stop,
            #[cfg(windows)]
            explorer::act::fx_names,
            #[cfg(windows)]
            explorer::act::fx_shell,
            #[cfg(windows)]
            explorer::far::fx_far_list,
            #[cfg(windows)]
            explorer::far::fx_far,
            #[cfg(windows)]
            explorer::far::fx_servers,
            #[cfg(windows)]
            explorer::far::fx_server_enter,
            #[cfg(windows)]
            explorer::far::fx_server_trust,
            #[cfg(windows)]
            explorer::far::fx_server_forget,
            #[cfg(windows)]
            explorer::away::fx_away,
            #[cfg(windows)]
            explorer::away::fx_away_send,
            #[cfg(windows)]
            explorer::away::fx_away_get,
            #[cfg(windows)]
            explorer::away::fx_away_again,
            #[cfg(windows)]
            explorer::away::fx_away_forget,
            #[cfg(windows)]
            explorer::away::fx_away_end,
            #[cfg(windows)]
            explorer::tools::fx_map,
            #[cfg(windows)]
            explorer::tools::fx_same,
            #[cfg(windows)]
            explorer::tools::fx_tags,
            #[cfg(windows)]
            explorer::tools::fx_tag,
            #[cfg(windows)]
            explorer::tools::fx_pairs,
            #[cfg(windows)]
            explorer::tools::fx_pair_forget,
            #[cfg(windows)]
            explorer::tools::fx_compare,
            #[cfg(windows)]
            explorer::tools::fx_sync,
            screentime::screen_time,
            screentime::screen_time_clear,
            convert::convert,
            convert::convert_pick,
            convert::convert_stop,
        ])
        .setup(|app| {
            // Переменная позволяет держать данные в другой папке (переносной запуск, проверки).
            let data = match std::env::var_os("CORPAIS_DATA_DIR") {
                Some(dir) => dir.into(),
                None => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&data)?;
            let saved = settings::load(&data::DataDir(data.clone()));
            i18n::set(saved.language);
            app.manage(settings::Current(Mutex::new(saved.clone())));
            app.manage(history::Store::new(data.join("corpais.db")));
            app.manage(launcher::Launcher::load(data.join("launcher.json")));
            app.manage(data::DataDir(data.clone()));
            app.manage(deep_search::DeepSearch::new(app.path().app_local_data_dir().ok(), app.handle().clone()));
            app.manage(capture::Shots::new(app.handle())?);
            clipboard::watch(app.handle().clone());
            events::watch(app.handle().clone());
            volkeys::watch(app.handle().clone());

            agents::watch(app.handle().clone(), data.clone());

            let window = app
                .get_webview_window("island")
                .ok_or(i18n::tr("окно острова не создано", "The island window has not been created"))?;
            replay::watch(app.handle().clone());
            replaylite::watch(app.handle().clone());
            phonelink::watch(app.handle().clone());
            screentime::watch(app.handle().clone());
            app.manage(programs::Tasks::default());
            #[cfg(windows)]
            app.manage(taskmgr::look::Watch::default());
            #[cfg(windows)]
            app.manage(explorer::look::Eye::default());
            #[cfg(windows)]
            {
                app.manage(explorer::act::Desk::default());
                app.manage(explorer::away::Ways::default());
                app.manage(explorer::tools::Colours::default());
                pixelr::kept::keep_in(data.clone());
                app.manage(taskmgr::past::Past::default());
                taskmgr::past::watch(app.handle().clone());
            }
            #[cfg(windows)]
            {
                explorer::instead::start();
                glass::watch(app.handle());
                // Первый запуск — уже с папкой или вместо диспетчера Windows.
                let args: Vec<String> = std::env::args().collect();
                if !explorer::instead::open(app.handle(), &args) && action_of(&args) == Some("taskmgr") {
                    run_hotkey(app.handle(), "taskmgr".into());
                }
            }
            #[cfg(windows)]
            window.set_ignore_cursor_events(true)?;
            #[cfg(target_os = "linux")]
            {
                linux::island::init(&window)?;
                linux::front::start();
                // Первый запуск с `--action`: интерфейсу нужно время загрузиться.
                let args: Vec<String> = std::env::args().collect();
                if let Some(action) = action_of(&args).map(str::to_string) {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        run_hotkey(&handle, action);
                    });
                }
                linux::settings::ensure_desktop_entry();
            }
            // Клавиша может быть занята другой программой: это не повод падать.
            for keys in settings::apply(app.handle(), &saved)? {
                eprintln!("не удалось занять {keys}");
            }
            // В Windows первый кадр сам покажет окно через Tauri, когда
            // сохранённые правила видимости его разрешают. focusable=false.
            #[cfg(target_os = "linux")]
            if saved.island_enabled { window.show()?; }
            island::watch_front(window.clone());
            island::watch_cursor(window);
            let toggle = MenuItem::with_id(app, "toggle", i18n::tr("Открыть или закрыть", "Open or close"), saved.island_enabled, None::<&str>)?;
            let manager = MenuItem::with_id(app, "taskmgr", i18n::tr("Диспетчер", "Task Manager"), true, None::<&str>)?;
            let preferences = MenuItem::with_id(app, "settings", i18n::tr("Настройки", "Settings"), true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", i18n::tr("Выход", "Exit"), true, None::<&str>)?;
            #[cfg(windows)]
            let files = MenuItem::with_id(app, "files", i18n::tr("Файлы", "Files"), true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle, #[cfg(windows)] &files, &manager, &preferences, &quit])?;
            app.manage(TrayLabels(vec![
                (toggle, "Открыть или закрыть", "Open or close"),
                (manager, "Диспетчер", "Task Manager"),
                (preferences, "Настройки", "Settings"),
                (quit, "Выход", "Exit"),
                #[cfg(windows)]
                (files, "Файлы", "Files"),
            ]));
            let mut tray = TrayIconBuilder::new()
                .tooltip("CorpaIs")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => {
                        if settings::island_enabled(app) { let _ = app.emit("toggle", ()); }
                    }
                    "settings" => {
                        let app = app.clone();
                        // Не из обработчика меню: создание окна ждёт поток событий.
                        std::thread::spawn(move || settings::open_window(&app));
                    }
                    "taskmgr" => {
                        let app = app.clone();
                        std::thread::spawn(move || taskmgr::open_window(&app));
                    }
                    #[cfg(windows)]
                    "files" => {
                        let app = app.clone();
                        std::thread::spawn(move || explorer::open_window(&app, None));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            taskbar::start(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("не удалось запустить CorpaIs")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                screentime::save(app);
            }
            #[cfg(target_os = "linux")]
            if let tauri::RunEvent::Exit = event {
                app.state::<record::Recorder>().finish();
                linux::front::stop();
            }
            #[cfg(windows)]
            if let tauri::RunEvent::Exit = event {
                taskmgr::past::save(app);
                explorer::away::leave(app);
                taskbar::stop(app);
            }
        });
}
