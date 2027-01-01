//! Окно «Файлы»: свой проводник. Читают и меняют файлы части PixelR
//! (папка `pixelr`), здесь — окно и команды для него. Пока только в Windows.

pub mod act;
pub mod away;
pub mod clip;
pub mod far;
pub mod instead;
pub mod look;
pub mod tools;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "files";

/// Только не из потока событий: создание окна ждёт его же.
pub fn open_window(app: &AppHandle, folder: Option<String>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        if let Some(folder) = folder {
            let _ = window.emit_to(LABEL, "fx-open", folder);
        }
        return window.set_focus().map_err(|e| e.to_string());
    }
    if let Ok(mut first) = app.state::<look::Eye>().first.lock() {
        *first = folder;
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(crate::i18n::tr("Файлы CorpaIs", "CorpaIs Files"))
        .inner_size(1180.0, 760.0)
        .min_inner_size(760.0, 480.0)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    let app = app.clone();
    window.on_window_event(move |event| {
        // Слежение за папками и имена файлов без окна не нужны. Начатое
        // копирование доводится до конца.
        if let tauri::WindowEvent::Destroyed = event {
            app.state::<look::Eye>().close();
        }
    });
    Ok(())
}

#[tauri::command(async)]
pub fn fx_open(folder: Option<String>, app: AppHandle) -> Result<(), String> {
    open_window(&app, folder)
}
