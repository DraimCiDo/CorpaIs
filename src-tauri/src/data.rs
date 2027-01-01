//! Чтение и запись JSON-файлов интерфейса.

use std::fs;
use std::path::PathBuf;

use tauri::{Emitter, EventTarget, State, WebviewWindow};

pub struct DataDir(pub PathBuf);

/// Только известные имена: интерфейс не выбирает, куда писать.
fn file(dir: &DataDir, name: &str) -> Result<PathBuf, String> {
    match name {
        "shelf" | "notes" | "schedule" | "weather" | "chat" => Ok(dir.0.join(format!("{name}.json"))),
        _ => Err(crate::trf!("Неизвестные данные: {name}", "Unknown data: {name}")),
    }
}

#[tauri::command(async)]
pub fn load(name: String, dir: State<'_, DataDir>) -> Result<Option<String>, String> {
    match fs::read_to_string(file(&dir, &name)?) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command(async)]
pub fn save(
    name: String,
    data: String,
    window: WebviewWindow,
    dir: State<'_, DataDir>,
) -> Result<(), String> {
    let path = file(&dir, &name)?;
    // Через временный файл: обрыв записи не портит старые данные.
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, data).map_err(|e| e.to_string())?;
    fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    // Остальные окна перечитывают; сохранившему это не нужно.
    let sender = window.label().to_string();
    window
        .emit_filter("data-changed", &name, |target| {
            !matches!(target, EventTarget::WebviewWindow { label } if *label == sender)
        })
        .map_err(|e| e.to_string())
}
