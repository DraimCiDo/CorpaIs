//! Слежение за буфером обмена и команды вкладки «Буфер».

use std::borrow::Cow;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arboard::{Clipboard, ImageData};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
#[cfg(windows)]
use windows::core::{w, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HGLOBAL, HWND};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};
#[cfg(windows)]
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::history::{Content, Entry, History, Store};
use crate::image;
use crate::settings::Current;
use crate::input::{self, Typing};

/// Тексты и картинки крупнее этого не запоминаются.
const MAX_TEXT: usize = 1_000_000;
const MAX_PIXELS: usize = 40_000_000;

/// Что показать в карточке «Скопировано».
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Copied {
    Text { text: String },
    Image { preview: String, width: u32, height: u32 },
    Files { names: Vec<String> },
}

/// Начало текста одной строкой.
fn excerpt(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.len() > 600 {
            break;
        }
    }
    line.chars().take(140).collect()
}

fn announce(app: &AppHandle, copied: Copied) {
    // Файлы в историю не попадают: список обновлять незачем.
    if !matches!(copied, Copied::Files { .. }) {
        let _ = app.emit("clipboard-changed", ());
    }
    let _ = app.emit("copied", copied);
}

/// Буфер открывается по одному: свои потоки встают в очередь. В Linux буфер
/// держит тот, кто скопировал, поэтому подключение живёт всё время.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

pub fn with_clipboard<T>(
    mut action: impl FnMut(&mut Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    let mut kept = CLIPBOARD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut last = None;
    for attempt in 0..6 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(40 * attempt));
        }
        let result = match kept.take() {
            Some(clipboard) => Ok(clipboard),
            None => Clipboard::new(),
        }
        .and_then(|mut clipboard| {
            let result = action(&mut clipboard);
            if cfg!(target_os = "linux") {
                *kept = Some(clipboard);
            }
            result
        });
        match result {
            Ok(value) => return Ok(value),
            // Нужного содержимого нет — повторять незачем.
            Err(arboard::Error::ContentNotAvailable) => {
                return Err(crate::i18n::tr("В буфере нет подходящего содержимого", "The clipboard has no suitable content").into())
            }
            Err(error) => last = Some(error),
        }
    }
    eprintln!("буфер обмена: {last:?}");
    Err(crate::i18n::tr("Буфер обмена занят другой программой. Попробуйте ещё раз", "The clipboard is busy. Try again").into())
}

fn with<T>(
    store: &State<'_, Store>,
    action: impl FnOnce(&History) -> rusqlite::Result<T>,
) -> Result<T, String> {
    store.access(action)
}

#[cfg(windows)]
pub fn watch(app: AppHandle) {
    thread::spawn(move || {
        // То, что лежало в буфере до запуска, не записывается.
        let mut seen = unsafe { GetClipboardSequenceNumber() };
        loop {
            thread::sleep(Duration::from_millis(300));
            let number = unsafe { GetClipboardSequenceNumber() };
            if number == seen {
                continue;
            }
            seen = number;
            // Программа-источник может ещё держать буфер открытым.
            thread::sleep(Duration::from_millis(60));
            if let Some(copied) = capture(&app, &|| unsafe { GetClipboardSequenceNumber() } == number) {
                announce(&app, copied);
            }
        }
    });
}

#[cfg(target_os = "linux")]
pub fn watch(app: AppHandle) {
    let changes = crate::linux::clipboard::changes();
    thread::spawn(move || {
        for change in changes {
            let unchanged = || crate::linux::clipboard::unchanged(change.number);
            if change.private {
                continue;
            }
            if let Some(copied) = capture(&app, &unchanged) {
                announce(&app, copied);
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn source_name() -> String {
    crate::linux::front::active_process()
}

/// `unchanged` отвечает, лежит ли в буфере всё та же проверенная копия: иначе
/// прочитанным мог оказаться пароль, скопированный уже после проверки.
fn capture(app: &AppHandle, unchanged: &dyn Fn() -> bool) -> Option<Copied> {
    #[cfg(windows)]
    if is_private() {
        return None;
    }
    let source = source_name();
    let (limit, ignored) = app
        .state::<Current>()
        .0
        .lock()
        .map(|s| (i64::from(s.history_size), s.clipboard_ignore.clone()))
        .unwrap_or((200, Vec::new()));
    let lower = source.to_lowercase();
    if ignored.iter().any(|name| name.trim_end_matches(".exe") == lower) {
        return None;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    let store = app.state::<Store>();

    if let Ok(text) = with_clipboard(|c| c.get_text()) {
        if text.trim().is_empty() || text.len() > MAX_TEXT || !unchanged() {
            return None;
        }
        with(&store, |h| h.add(Content::Text(&text), &source, now, limit)).ok()?;
        return Some(Copied::Text { text: excerpt(&text) });
    }
    let Ok(picture) = with_clipboard(|c| c.get_image()) else {
        let files = with_clipboard(|c| c.get().file_list()).ok()?;
        if files.is_empty() || !unchanged() {
            return None;
        }
        let names = files
            .iter()
            .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
            .collect();
        return Some(Copied::Files { names });
    };
    let (width, height) = (picture.width as u32, picture.height as u32);
    if picture.width * picture.height > MAX_PIXELS || !unchanged() {
        return None;
    }
    let (small_width, small_height, small) = image::shrink(width, height, &picture.bytes, 96);
    let (Some(png), Some(thumb)) = (
        image::encode_png(width, height, &picture.bytes),
        image::encode_png(small_width, small_height, &small),
    ) else {
        return None;
    };
    let content = Content::Image { png: &png, thumb: &thumb };
    with(&store, |h| h.add(content, &source, now, limit)).ok()?;
    Some(Copied::Image { preview: image::data_url("image/png", &thumb), width, height })
}

#[cfg(windows)]
/// Менеджеры паролей помечают копии, которые нельзя сохранять в историю.
fn is_private() -> bool {
    unsafe {
        let exclude =
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(exclude).is_ok() {
            return true;
        }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(history).is_err() {
            return false;
        }
        // Если прочитать пометку не вышло, считаем запись приватной.
        if OpenClipboard(None).is_err() {
            return true;
        }
        let mut allowed = false;
        if let Ok(handle) = GetClipboardData(history) {
            let memory = HGLOBAL(handle.0);
            let pointer = GlobalLock(memory) as *const u32;
            if !pointer.is_null() {
                allowed = *pointer != 0;
                let _ = GlobalUnlock(memory);
            }
        }
        let _ = CloseClipboard();
        !allowed
    }
}

#[cfg(windows)]
/// Имя программы, из которой скопировали.
fn source_name() -> String {
    unsafe {
        let window: HWND = GetClipboardOwner().unwrap_or_else(|_| GetForegroundWindow());
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return String::new();
        };
        let mut buffer = [0u16; 512];
        let mut length = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !found {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        std::path::Path::new(&path)
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

#[tauri::command(async)]
pub fn clips(query: String, store: State<'_, Store>) -> Result<Vec<Entry>, String> {
    let mut entries = with(&store, |h| h.list(&query))?;
    for entry in &mut entries {
        entry.preview = entry.thumb.take().map(|png| image::data_url("image/png", &png));
        // Списку хватает начала: полный текст берётся из базы при вставке.
        if let Some(text) = &mut entry.text {
            if let Some((cut, _)) = text.char_indices().nth(300) {
                text.truncate(cut);
            }
        }
    }
    Ok(entries)
}

#[tauri::command(async)]
pub fn clip_use(id: i64, store: State<'_, Store>) -> Result<(), String> {
    let (text, png) = with(&store, |h| h.content(id))?;
    if let Some(text) = text {
        with_clipboard(|c| c.set_text(text.clone()))?;
    } else if let Some((width, height, bytes)) = png.as_deref().and_then(image::decode_png) {
        with_clipboard(|c| {
            c.set_image(ImageData {
                width: width as usize,
                height: height as usize,
                bytes: Cow::Borrowed(&bytes),
            })
        })?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn clip_pin(id: i64, store: State<'_, Store>) -> Result<(), String> {
    with(&store, |h| h.toggle_pin(id))
}

#[tauri::command(async)]
pub fn clip_remove(id: i64, store: State<'_, Store>) -> Result<(), String> {
    with(&store, |h| h.remove(id))
}

#[tauri::command(async)]
pub fn clip_clear(store: State<'_, Store>) -> Result<(), String> {
    with(&store, |h| h.clear())
}

#[tauri::command(async)]
pub fn clipboard_text() -> String {
    with_clipboard(|c| c.get_text()).unwrap_or_default()
}

#[tauri::command(async)]
pub fn copy_text(text: String) -> Result<(), String> {
    with_clipboard(|c| c.set_text(text.clone()))
}

/// Вставка без форматирования: в буфере остаётся только сам текст.
#[tauri::command(async)]
pub fn paste_plain(window: WebviewWindow, typing: State<'_, Typing>) -> Result<(), String> {
    let text = with_clipboard(|c| c.get_text()).map_err(|_| crate::i18n::tr("В буфере нет текста", "There is no text in the clipboard").to_string())?;
    with_clipboard(|c| c.set_text(text.clone()))?;
    input::paste(&window, &typing)
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn excerpt_is_one_short_line() {
        assert_eq!(excerpt("  Поезд в 07:40,\r\n\tвагон 5 "), "Поезд в 07:40, вагон 5");
        assert_eq!(excerpt(&"я".repeat(5000)).chars().count(), 140);
    }
}
