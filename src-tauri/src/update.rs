//! Обновление из релизов GitHub. Ставится только файл с нашей подписью:
//! открытый ключ задан в tauri.conf.json, закрытый в репозитории не хранится.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Updater, UpdaterExt};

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

/// Ключ AppImage в latest.json. Он назван по нужной версии glibc: копии 0.10.0,
/// собранные под более старую, ищут «linux-x86_64» и не заменят себя файлом,
/// который у них может не запуститься. Тот же ключ — в scripts/release-files.mjs.
#[cfg(target_os = "linux")]
const APPIMAGE_TARGET: &str = "linux-x86_64-glibc239";

fn updater(app: &AppHandle) -> Result<Updater, String> {
    let builder = app.updater_builder();
    #[cfg(target_os = "linux")]
    let builder = builder.target(APPIMAGE_TARGET);
    builder.build().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Status, String> {
    let current = app.package_info().version.to_string();
    // Сам себя в Linux обновляет только AppImage; пакеты обновляет система.
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none() {
        return Ok(Status { current, available: None });
    }
    let update = updater(&app)?
        .check()
        .await
        .map_err(|e| crate::trf!("Не удалось проверить обновления: {e}", "Could not check for updates: {e}"))?;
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
        return Err(crate::i18n::tr("Сначала остановите запись экрана", "Stop screen recording first").into());
    }
    let update = updater(&app)?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or(crate::i18n::tr("Новой версии нет", "No new version available"))?;
    let failed = |e| crate::trf!("Не удалось обновить: {e}", "Could not update: {e}");
    let installer = update.download(|_, _| {}, || {}).await.map_err(failed)?;
    // Установщик закрывает программу сразу: панель Windows возвращается до него.
    crate::taskbar::stop(&app);
    update.install(installer).map_err(failed)?;
    app.restart();
}
