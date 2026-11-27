//! Снимки экрана и окно разметки поверх замороженного кадра.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use arboard::{Clipboard, ImageData};
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::data::DataDir;
use crate::image;
use crate::settings::Current;

const WINDOW: &str = "capture";

#[derive(Clone)]
struct Frame {
    mode: String,
    png: Vec<u8>,
}

#[derive(Default)]
pub struct Pending(Mutex<Option<Frame>>);

/// Куда складываются снимки.
pub struct Shots(pub PathBuf);

impl Shots {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        // В переносном режиме и в проверках снимки не попадают в «Изображения».
        let folder = if std::env::var_os("CORPAIS_DATA_DIR").is_some() {
            app.state::<DataDir>().0.join("shots")
        } else {
            app.path().picture_dir()?.join("CorpaIs")
        };
        Ok(Self(folder))
    }
}

/// Папка из настроек, а если не задана — обычная.
fn shots_folder(app: &AppHandle) -> PathBuf {
    app.state::<Current>()
        .0
        .lock()
        .ok()
        .map(|s| s.shot_folder.clone())
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| app.state::<Shots>().0.clone())
}

/// Кадр прямоугольника экрана в физических пикселях.
fn grab(x: i32, y: i32, width: i32, height: i32) -> Option<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, previous);

        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if copied.is_err() || lines == 0 {
            return None;
        }
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        image::encode_png(width as u32, height as u32, &pixels)
    }
}

struct Area {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// Монитор, на котором сейчас курсор.
fn monitor_under_cursor(app: &AppHandle) -> Result<Area, String> {
    let text = |e: tauri::Error| e.to_string();
    let cursor = app.cursor_position().map_err(text)?;
    let monitor = match app.monitor_from_point(cursor.x, cursor.y).map_err(text)? {
        Some(monitor) => monitor,
        None => app.primary_monitor().map_err(text)?.ok_or("Монитор не найден")?,
    };
    Ok(Area {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width,
        height: monitor.size().height,
    })
}

fn frame_of(area: &Area) -> Result<Vec<u8>, String> {
    grab(area.x, area.y, area.width as i32, area.height as i32)
        .ok_or_else(|| "Не удалось снять экран".into())
}

fn open_editor(app: &AppHandle, area: Area, frame: Frame) -> Result<(), String> {
    if app.get_webview_window(WINDOW).is_some() {
        return Ok(());
    }
    *app.state::<Pending>().0.lock().map_err(|e| e.to_string())? = Some(frame);
    let run = || -> tauri::Result<()> {
        let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
            .title("CorpaIs — снимок")
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .build()?;
        window.set_position(tauri::PhysicalPosition::new(area.x, area.y))?;
        window.set_size(tauri::PhysicalSize::new(area.width, area.height))?;
        window.show()?;
        window.set_focus()
    };
    run().map_err(|e| e.to_string())
}

/// `mode`: «shot», «color», «qr» или «ocr».
pub fn start(app: &AppHandle, mode: &str) -> Result<(), String> {
    let area = monitor_under_cursor(app)?;
    let png = frame_of(&area)?;
    let mode = mode.to_string();
    open_editor(app, area, Frame { mode, png })
}

fn file_name() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "Снимок {:04}-{:02}-{:02} {:02}-{:02}-{:02}-{:03}.png",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

#[derive(Clone, Serialize)]
struct Shot {
    path: String,
    preview: String,
    width: u32,
    height: u32,
}

/// В буфер и в папку, затем карточка на острове.
fn keep(app: &AppHandle, png: &[u8]) -> Result<(), String> {
    let (width, height, rgba) = image::decode_png(png).ok_or("Не удалось прочитать снимок")?;
    let folder = &shots_folder(app);
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let path = folder.join(file_name());
    fs::write(&path, png).map_err(|e| e.to_string())?;

    let (small_width, small_height, small) = image::shrink(width, height, &rgba, 192);
    let preview = image::encode_png(small_width, small_height, &small)
        .map(|png| image::data_url("image/png", &png))
        .unwrap_or_default();
    let picture = ImageData {
        width: width as usize,
        height: height as usize,
        bytes: rgba.into(),
    };
    Clipboard::new()
        .and_then(|mut c| c.set_image(picture))
        .map_err(|e| e.to_string())?;

    let shot = Shot {
        path: path.to_string_lossy().into_owned(),
        preview,
        width,
        height,
    };
    app.emit("screenshot", shot).map_err(|e| e.to_string())
}

pub fn full_screen(app: &AppHandle) -> Result<(), String> {
    let area = monitor_under_cursor(app)?;
    keep(app, &frame_of(&area)?)
}

// Окно нельзя создавать из синхронной команды: Windows зависает.
#[tauri::command(async)]
pub fn capture_start(mode: String, app: AppHandle) -> Result<(), String> {
    match mode.as_str() {
        "screen" => full_screen(&app),
        "shot" | "color" | "qr" | "ocr" => start(&app, &mode),
        _ => Err("Неизвестный режим".into()),
    }
}

/// Разметка уже сделанного снимка.
#[tauri::command(async)]
pub fn capture_edit(path: String, app: AppHandle) -> Result<(), String> {
    let path = PathBuf::from(path);
    if path.parent() != Some(shots_folder(&app).as_path()) {
        return Err("Это не снимок CorpaIs".into());
    }
    let png = fs::read(&path).map_err(|e| e.to_string())?;
    let area = monitor_under_cursor(&app)?;
    open_editor(&app, area, Frame { mode: "edit".into(), png })
}

#[tauri::command(async)]
pub fn capture_mode(pending: State<'_, Pending>) -> Result<String, String> {
    let frame = pending.0.lock().map_err(|e| e.to_string())?;
    Ok(frame.as_ref().ok_or("Нет кадра")?.mode.clone())
}

#[tauri::command(async)]
pub fn capture_frame(pending: State<'_, Pending>) -> Result<Response, String> {
    let frame = pending.0.lock().map_err(|e| e.to_string())?;
    Ok(Response::new(frame.as_ref().ok_or("Нет кадра")?.png.clone()))
}

fn close(app: &AppHandle) {
    if let Ok(mut frame) = app.state::<Pending>().0.lock() {
        *frame = None;
    }
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.close();
    }
}

/// Тело запроса — готовый PNG.
#[tauri::command(async)]
pub fn capture_save(request: Request<'_>, app: AppHandle) -> Result<(), String> {
    let InvokeBody::Raw(png) = request.body() else {
        return Err("Ожидалась картинка".into());
    };
    keep(&app, png)?;
    close(&app);
    Ok(())
}

/// Закрывает окно разметки; `result` уходит острову карточкой.
#[tauri::command(async)]
pub fn capture_close(result: Option<(String, String)>, app: AppHandle) -> Result<(), String> {
    close(&app);
    if let Some((kind, value)) = result {
        if matches!(kind.as_str(), "color" | "qr" | "ocr") {
            Clipboard::new()
                .and_then(|mut c| c.set_text(value.clone()))
                .map_err(|e| e.to_string())?;
            app.emit(&format!("picked-{kind}"), value)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
