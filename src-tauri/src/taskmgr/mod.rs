//! Большое окно «Диспетчер». Сведения собирают части PixelR (папка `pixelr`),
//! здесь — окно и команды для него. В Linux окно обходится командами
//! маленького диспетчера из пилюли.

#[cfg(windows)]
pub mod act;
#[cfg(windows)]
pub mod look;
#[cfg(windows)]
pub mod past;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "taskmgr";

/// Только не из потока событий: создание окна ждёт его же.
pub fn open_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(crate::i18n::tr("Диспетчер CorpaIs", "CorpaIs Task Manager"))
        .inner_size(1120.0, 760.0)
        .min_inner_size(760.0, 480.0)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let app = app.clone();
        window.on_window_event(move |event| {
            // Счётчики Windows без окна не нужны.
            if let tauri::WindowEvent::Destroyed = event {
                app.state::<look::Watch>().stop();
            }
        });
    }
    #[cfg(not(windows))]
    drop(window);
    Ok(())
}

#[tauri::command(async)]
pub fn tm_open(app: AppHandle) -> Result<(), String> {
    open_window(&app)
}
