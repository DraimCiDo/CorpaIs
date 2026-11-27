//! Окно острова: место у верхнего края, слежение за курсором и скрытие над
//! полноэкранными программами.
//!
//! Окно всегда одного размера и в основном прозрачное. Клики оно принимает,
//! только пока курсор внутри области, которую прислал интерфейс.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, ShowWindow,
    SW_HIDE, SW_SHOWNOACTIVATE,
};

/// Размер окна при масштабе 100 %. Совпадает с tauri.conf.json.
const WIDTH: f64 = 760.0;
const HEIGHT: f64 = 460.0;

#[derive(Clone, Copy, Default, Deserialize)]
pub struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        self.width > 0.0
            && x >= self.x
            && x <= self.x + self.width
            && y >= self.y
            && y <= self.y + self.height
    }
}

#[derive(Default)]
pub struct HitArea(Mutex<Rect>);

/// Общее состояние окна, которое меняют настройки и интерфейс.
#[derive(Default)]
pub struct Shell {
    /// Масштаб интерфейса, биты f32.
    zoom: AtomicU32,
    pub hide_fullscreen: AtomicBool,
    /// Интерфейс показывает что-то важное: прятать нельзя.
    peek: AtomicBool,
}

impl Shell {
    fn zoom(&self) -> f64 {
        match self.zoom.load(Ordering::Relaxed) {
            0 => 1.0,
            bits => f64::from(f32::from_bits(bits)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
struct Cursor {
    x: f64,
    y: f64,
}

#[tauri::command]
pub fn set_hit_area(area: Rect, state: State<'_, HitArea>) {
    if let Ok(mut current) = state.0.lock() {
        *current = area;
    }
}

#[tauri::command]
pub fn set_peek(on: bool, shell: State<'_, Shell>) {
    shell.peek.store(on, Ordering::Relaxed);
}

/// Ставит окно у верхнего края выбранного монитора (под панель задач, если она сверху).
/// `offset` — сдвиг от центра в процентах свободного места: от -50 до 50.
pub fn place(window: &WebviewWindow, monitor: usize, offset: f64, zoom: f64) -> tauri::Result<()> {
    let monitors = window.available_monitors()?;
    let chosen = match monitor.checked_sub(1).and_then(|i| monitors.get(i)) {
        Some(monitor) => monitor.clone(),
        None => match window.primary_monitor()? {
            Some(monitor) => monitor,
            None => return Ok(()),
        },
    };
    let area = chosen.work_area();
    window
        .state::<Shell>()
        .zoom
        .store((zoom as f32).to_bits(), Ordering::Relaxed);
    // Перенос на монитор до расчёта ширины: у него может быть свой масштаб.
    window.set_position(area.position)?;
    window.set_size(LogicalSize::new(WIDTH * zoom, HEIGHT * zoom))?;
    window.set_zoom(zoom)?;
    let width = (WIDTH * zoom * chosen.scale_factor()).round() as i32;
    let free = (area.size.width as i32 - width).max(0);
    let shift = (f64::from(free) * (0.5 + offset.clamp(-50.0, 50.0) / 100.0)).round() as i32;
    window.set_position(PhysicalPosition::new(area.position.x + shift, area.position.y))
}

/// Занимает ли чужая программа весь монитор, на котором стоит остров.
fn covered(own: HWND) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.0.is_null() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(front, Some(&mut process));
        if process == std::process::id() {
            return false;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(front, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        // Рабочий стол тоже во весь экран, но это не программа.
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return false;
        }
        let screen = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        if screen != MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut area = RECT::default();
        if !GetMonitorInfoW(screen, &mut info).as_bool() || GetWindowRect(front, &mut area).is_err() {
            return false;
        }
        let m = info.rcMonitor;
        area.left <= m.left && area.top <= m.top && area.right >= m.right && area.bottom >= m.bottom
    }
}

pub fn watch_fullscreen(window: WebviewWindow) {
    thread::spawn(move || {
        let mut hidden = false;
        loop {
            thread::sleep(Duration::from_millis(500));
            let shell = window.state::<Shell>();
            let Ok(handle) = window.hwnd() else { continue };
            let handle = HWND(handle.0);
            let hide = shell.hide_fullscreen.load(Ordering::Relaxed)
                && !shell.peek.load(Ordering::Relaxed)
                && covered(handle);
            if hide != hidden {
                hidden = hide;
                unsafe {
                    // Показ без активации: фокус остаётся у программы.
                    let _ = ShowWindow(handle, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
            }
        }
    });
}

/// Опрашивает курсор: окно без фокуса и с пропуском кликов само событий мыши не получает.
pub fn watch_cursor(window: WebviewWindow) {
    thread::spawn(move || {
        let mut last: Option<Cursor> = None;
        let mut interactive = false;
        loop {
            thread::sleep(Duration::from_millis(16));
            let (Ok(mouse), Ok(origin), Ok(scale)) = (
                window.cursor_position(),
                window.outer_position(),
                window.scale_factor(),
            ) else {
                continue;
            };
            // Координаты в пикселях страницы: с учётом масштаба Windows и своего.
            let scale = scale * window.state::<Shell>().zoom();
            let cursor = Cursor {
                x: (mouse.x - origin.x as f64) / scale,
                y: (mouse.y - origin.y as f64) / scale,
            };
            // Проверяется каждый раз: область меняется и при неподвижном курсоре.
            let inside = hit(&window, cursor);
            if inside != interactive && window.set_ignore_cursor_events(!inside).is_ok() {
                interactive = inside;
            }
            if last != Some(cursor) {
                last = Some(cursor);
                let _ = window.emit("cursor", cursor);
            }
        }
    });
}

fn hit(window: &WebviewWindow, cursor: Cursor) -> bool {
    window
        .state::<HitArea>()
        .0
        .lock()
        .map(|area| area.contains(cursor.x, cursor.y))
        .unwrap_or(false)
}
