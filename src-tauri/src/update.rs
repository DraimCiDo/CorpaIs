//! Обновление из релизов GitHub. Ставится только файл с нашей подписью:
//! открытый ключ задан в tauri.conf.json, закрытый в репозитории не хранится.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::UpdaterExt;

use crate::record::Recorder;

#[derive(Serialize)]
pub struct Available {
    version: String,
    notes: String,
}

#[derive(Serialize)]
pub struct Status {
    current: String,
    available: Option<Available>,
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Status, String> {
    let current = app.package_info().version.to_string();
    // Сам себя в Linux обновляет только AppImage; пакеты обновляет система.
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none() {
        return Ok(Status { current, available: None });
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Не удалось проверить обновления: {e}"))?;
    Ok(Status {
        current,
        available: update.map(|u| Available {
            version: u.version,
            notes: u.body.unwrap_or_default(),
        }),
    })
}

/// Скачивает, проверяет подпись и запускает установщик. Приложение после этого
/// закрывается, а установщик открывает новую версию.
#[tauri::command]
pub async fn update_install(app: AppHandle, recorder: State<'_, Recorder>) -> Result<(), String> {
    if recorder.active() {
        return Err("Сначала остановите запись экрана".into());
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Новой версии нет")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Не удалось обновить: {e}"))?;
    app.restart();
}
