//! Указанный пользователем ключ привязан к одному локальному порту.
//! В настройки, события, сообщения об ошибке и ответы WebView ключ не попадает.
mod api;
use self::api::{Connection, Download};
use crate::{data::DataDir, settings::Current};
use std::{fs, io::ErrorKind, path::Path, sync::Mutex};
use tauri::{Emitter, State, WebviewWindow};

const SERVICE: &str = "qbittorrent";
const FILE: &str = "qbittorrent.key";
type Cached = Result<Option<Connection>, String>;

#[derive(Default)]
pub struct Saved(Mutex<Option<Cached>>);

fn read(path: &Path) -> Cached {
    let protected = match fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    #[cfg(windows)]
    let bytes = crate::secret::unprotect(&protected)?;
    #[cfg(target_os = "linux")]
    let bytes = crate::linux::ai::unprotect_for(SERVICE, &protected)?;
    let c: Connection = serde_json::from_slice(&bytes)
        .map_err(|_| crate::i18n::tr("Не удалось прочитать подключение qBittorrent", "Could not read the qBittorrent connection"))?;
    Connection::new(c.port, &c.token).map(Some)
}

impl Saved {
    fn get(&self, dir: &DataDir) -> Cached {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .get_or_insert_with(|| read(&dir.0.join(FILE)))
            .clone()
    }
}

fn settings_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" {
        Ok(())
    } else {
        Err(crate::i18n::tr("Откройте настройки CorpaIs", "Open CorpaIs settings").into())
    }
}

#[tauri::command(async)]
pub fn qbit_port(
    window: WebviewWindow,
    saved: State<'_, Saved>,
    dir: State<'_, DataDir>,
) -> Result<Option<u16>, String> {
    settings_window(&window)?;
    Ok(saved.get(&dir)?.map(|c| c.port))
}

#[tauri::command]
pub async fn qbit_connect(
    port: u16,
    key: String,
    window: WebviewWindow,
    saved: State<'_, Saved>,
    dir: State<'_, DataDir>,
    current: State<'_, Current>,
) -> Result<(), String> {
    settings_window(&window)?;
    if !current.0.lock().map_err(|e| e.to_string())?.ev_qbittorrent {
        return Err(crate::i18n::tr("Сначала включите загрузки qBittorrent", "Enable qBittorrent downloads first").into());
    }
    let connection = Connection::new(port, &key)?;
    connection.download().await?; // Не заменяем рабочий ключ, если новый не подошёл.
    let mut entry = saved.0.lock().map_err(|e| e.to_string())?;
    let data = serde_json::to_vec(&connection).map_err(|e| e.to_string())?;
    let protected = crate::secret::protect(SERVICE, &data)?;
    fs::write(dir.0.join(FILE), protected).map_err(|e| e.to_string())?;
    *entry = Some(Ok(Some(connection)));
    let _ = window.emit("qbit-changed", ());
    Ok(())
}

#[tauri::command(async)]
pub fn qbit_forget(
    window: WebviewWindow,
    saved: State<'_, Saved>,
    dir: State<'_, DataDir>,
) -> Result<(), String> {
    settings_window(&window)?;
    let mut entry = saved.0.lock().map_err(|e| e.to_string())?;
    let path = dir.0.join(FILE);
    #[cfg(target_os = "linux")]
    if path.exists() {
        crate::linux::ai::forget_checked(SERVICE)?;
    }
    match fs::remove_file(path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.to_string()),
    }
    *entry = Some(Ok(None));
    let _ = window.emit("qbit-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn qbit_download(
    window: WebviewWindow,
    saved: State<'_, Saved>,
    dir: State<'_, DataDir>,
    current: State<'_, Current>,
) -> Result<Option<Download>, String> {
    if window.label() != "island" || !current.0.lock().map_err(|e| e.to_string())?.ev_qbittorrent {
        return Ok(None);
    }
    match saved.get(&dir)? {
        Some(connection) => connection.download().await,
        None => Ok(None),
    }
}
