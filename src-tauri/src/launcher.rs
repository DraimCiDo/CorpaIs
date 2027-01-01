//! Ярлыки на «Главной» и запуск программ.

use crate::patience::aside;
#[cfg(windows)]
use crate::patience::Slots;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
#[cfg(windows)]
use windows::core::{w, HSTRING, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::SIZE;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    DIB_RGB_COLORS, HBITMAP,
};
#[cfg(windows)]
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, ShellExecuteW, SIIGBF,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[cfg(windows)]
use crate::image;
#[cfg(target_os = "linux")]
use crate::linux::launcher::icon;
#[cfg(target_os = "linux")]
pub use crate::linux::launcher::{open as open_as, preview};

#[derive(Clone, Serialize, Deserialize)]
pub struct Shortcut {
    name: String,
    /// Путь к файлу или ссылка.
    target: String,
}

#[derive(Serialize)]
pub struct ShortcutView {
    name: String,
    target: String,
    icon: Option<String>,
}

pub struct Launcher {
    file: PathBuf,
    items: Mutex<Vec<Shortcut>>,
    defaults_only: AtomicBool,
}

impl Launcher {
    pub fn load(file: PathBuf) -> Self {
        let items = fs::read(&file)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok());
        Self {
            file,
            defaults_only: AtomicBool::new(items.is_none()),
            items: Mutex::new(items.unwrap_or_else(defaults)),
        }
    }

    fn change(&self, edit: impl FnOnce(&mut Vec<Shortcut>)) -> Result<(), String> {
        let mut items = self.items.lock().map_err(|e| e.to_string())?;
        if self.defaults_only.swap(false, Ordering::Relaxed) {
            for item in &mut *items { item.name = default_label(&item.name); }
        }
        edit(&mut items);
        let data = serde_json::to_vec_pretty(&*items).map_err(|e| e.to_string())?;
        fs::write(&self.file, data).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
fn defaults() -> Vec<Shortcut> {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    [
        (crate::i18n::tr("Проводник", "File Explorer"), r"explorer.exe"),
        (crate::i18n::tr("Блокнот", "Notepad"), r"System32\notepad.exe"),
        ("PowerShell", r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        (crate::i18n::tr("Диспетчер задач", "Task Manager"), r"System32\Taskmgr.exe"),
    ]
    .into_iter()
    .map(|(name, path)| Shortcut {
        name: name.into(),
        target: format!(r"{windows}\{path}"),
    })
    .collect()
}

fn default_label(name: &str) -> String {
    for (ru, en) in [
        ("Проводник", "File Explorer"), ("Блокнот", "Notepad"), ("Диспетчер задач", "Task Manager"),
        ("Файлы", "Files"), ("Редактор", "Editor"), ("Терминал", "Terminal"),
        ("Системный монитор", "System Monitor"),
    ] {
        if name == ru || name == en { return crate::i18n::tr(ru, en).into(); }
    }
    name.into()
}

fn is_link(target: &str) -> bool {
    // «C:» тоже выглядит как схема, поэтому у схемы должно быть хотя бы две буквы.
    target.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

#[cfg(windows)]
/// Значок файла так, как его показывает Проводник.
pub fn icon(path: &str) -> Option<String> {
    shell_image(path, 64, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
}

#[cfg(windows)]
/// Миниатюра содержимого, а если её нет — значок.
pub fn preview(path: &str) -> Option<String> {
    shell_image(path, 64, SIIGBF_BIGGERSIZEOK)
}

#[cfg(windows)]
/// Уменьшенная картинка из файла, не значок.
pub fn picture(path: &str, size: i32) -> Option<String> {
    shell_image(path, size, SIIGBF_THUMBNAILONLY)
}

#[cfg(windows)]
/// Для окна «Файлы»: значок, а с `content` — миниатюра содержимого, если она есть.
pub fn file_image(path: &str, size: i32, content: bool) -> Option<String> {
    let icon = if content { SIIGBF_BIGGERSIZEOK } else { SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK };
    shell_image(path, size, icon)
}

#[cfg(windows)]
fn shell_image(path: &str, size: i32, flags: SIIGBF) -> Option<String> {
    // A slow Shell extension must not create unlimited workers. Reserve a
    // slot before starting, then release it only when the worker actually exits.
    static IMAGE_WORKERS: Slots = Slots::new(8);
    let permit = IMAGE_WORKERS.try_take()?;
    // The dedicated thread also keeps its own COM apartment.
    let (answer, wait) = std::sync::mpsc::channel();
    let path = path.to_string();
    std::thread::Builder::new()
        .spawn(move || {
            let _permit = permit;
            let _ = answer.send(read_image(&path, size, flags));
        })
        .ok()?;
    wait.recv_timeout(std::time::Duration::from_secs(8)).ok().flatten()
}

#[cfg(windows)]
fn read_image(path: &str, size: i32, flags: SIIGBF) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .ok()?;
        let png = bitmap_png(bitmap);
        let _ = DeleteObject(bitmap.into());
        png.map(|png| image::data_url("image/png", &png))
    }
}

#[cfg(windows)]
unsafe fn bitmap_png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut info = BITMAP::default();
    let size = size_of::<BITMAP>() as i32;
    if GetObjectW(bitmap.into(), size, Some((&mut info as *mut BITMAP).cast())) == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    let mut header = BITMAPINFO::default();
    header.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        // Отрицательная высота: строки сверху вниз.
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let screen = GetDC(None);
    let lines = GetDIBits(
        screen,
        bitmap,
        0,
        height as u32,
        Some(pixels.as_mut_ptr().cast()),
        &mut header,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    if lines == 0 {
        return None;
    }
    // Из BGRA с умноженной прозрачностью в обычный RGBA.
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        let alpha = u32::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }
    image::encode_png(width as u32, height as u32, &pixels)
}

#[cfg(target_os = "linux")]
fn defaults() -> Vec<Shortcut> {
    crate::linux::launcher::defaults()
        .into_iter()
        .map(|(name, target)| Shortcut { name, target })
        .collect()
}

pub fn open(target: &str) -> Result<(), String> {
    open_as(target, false)
}

#[cfg(windows)]
pub fn open_as(target: &str, admin: bool) -> Result<(), String> {
    let result = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(
            None,
            if admin { w!("runas") } else { w!("open") },
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Значения до 32 включительно — коды ошибок.
    if result.0 as isize <= 32 {
        return Err(crate::i18n::tr("Не удалось открыть", "Could not open").into());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn shortcuts(launcher: State<'_, Launcher>) -> Result<Vec<ShortcutView>, String> {
    aside(|| {
        let items = {
            let items = launcher.items.lock().map_err(|e| e.to_string())?;
            let mut items = items.clone();
            if launcher.defaults_only.load(Ordering::Relaxed) {
                for item in &mut items { item.name = default_label(&item.name); }
            }
            items
        };
        Ok(items
            .into_iter()
            .map(|item| ShortcutView {
                icon: if is_link(&item.target) {
                    None
                } else {
                    icon(&item.target)
                },
                name: item.name,
                target: item.target,
            })
            .collect())
    })
}

/// Запускает только то, что уже есть в лаунчере.
#[tauri::command(async)]
pub fn shortcut_open(index: usize, launcher: State<'_, Launcher>) -> Result<(), String> {
    aside(|| {
        let target = launcher
            .items
            .lock()
            .map_err(|e| e.to_string())?
            .get(index)
            .map(|item| item.target.clone())
            .ok_or(crate::i18n::tr("Нет такого ярлыка", "Shortcut not found"))?;
        open(&target)
    })
}

#[tauri::command(async)]
pub fn shortcut_pick(app: AppHandle, launcher: State<'_, Launcher>) -> Result<(), String> {
    aside(|| {
        let Some(file) = app.dialog().file().set_title(crate::i18n::tr("Добавить в лаунчер", "Add to launcher")).blocking_pick_file()
        else {
            return Ok(());
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = path.to_string_lossy().into_owned();
        launcher.change(|items| items.push(Shortcut { name, target }))
    })
}

#[tauri::command(async)]
pub fn shortcut_link(link: String, launcher: State<'_, Launcher>) -> Result<(), String> {
    let link = link.trim();
    if link.is_empty() {
        return Ok(());
    }
    let target = if is_link(link) {
        link.to_string()
    } else {
        format!("https://{link}")
    };
    let name = target
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or(&target)
        .to_string();
    launcher.change(|items| items.push(Shortcut { name, target }))
}

#[tauri::command(async)]
pub fn shortcut_remove(index: usize, launcher: State<'_, Launcher>) -> Result<(), String> {
    launcher.change(|items| {
        if index < items.len() {
            items.remove(index);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::is_link;

    #[test]
    fn tells_links_from_paths() {
        assert!(is_link("https://example.com"));
        assert!(is_link("steam://run/10"));
        assert!(!is_link(r"C:\Windows\explorer.exe"));
        assert!(!is_link("example.com/page"));
    }
}
