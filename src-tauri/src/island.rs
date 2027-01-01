//! Окно острова: место у верхнего края, слежение за курсором и скрытие над
//! полноэкранными программами.
//!
//! Окно всегда одного размера и в основном прозрачное. Клики оно принимает,
//! только пока курсор внутри области, которую прислал интерфейс.

mod geometry;
pub(crate) use geometry::horizontal_origin;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State, WebviewWindow};
#[cfg(windows)]
use tauri::{LogicalSize, PhysicalPosition};
#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::GetDpiForWindow;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos,
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed,
};

#[cfg(target_os = "linux")]
use crate::linux::{front, island as os};
#[cfg(target_os = "linux")]
pub use crate::linux::island::{place, watch_cursor};

/// Размер окна при масштабе 100 %. Совпадает с tauri.conf.json.
pub const WIDTH: f64 = 1000.0;
/// Раскрытый остров с запасом: от него считается сдвиг вдоль края. Окно шире, чтобы
/// вместить длинную пилюлю, и его прозрачные бока могут выходить за монитор.
pub const SPAN: f64 = 760.0;
pub const HEIGHT: f64 = 460.0;

#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(windows)]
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

#[cfg(target_os = "linux")]
impl HitArea {
    pub fn get(&self) -> Option<Rect> {
        self.0.lock().ok().map(|area| *area)
    }
}

/// Общее состояние окна, которое меняют настройки и интерфейс.
#[derive(Default)]
pub struct Shell {
    /// Масштаб интерфейса, биты f32.
    zoom: AtomicU32,
}

impl Shell {
    pub fn store_zoom(&self, zoom: f64) {
        self.zoom.store((zoom as f32).to_bits(), Ordering::Relaxed);
    }

    pub fn zoom(&self) -> f64 {
        match self.zoom.load(Ordering::Relaxed) {
            0 => 1.0,
            bits => f64::from(f32::from_bits(bits)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
pub struct Cursor {
    pub x: f64,
    pub y: f64,
}

#[tauri::command]
pub fn set_hit_area(area: Rect, state: State<'_, HitArea>, window: WebviewWindow) {
    if let Ok(mut current) = state.0.lock() {
        *current = if crate::settings::island_enabled(window.app_handle()) { area } else { Rect::default() };
    }
}

/// Ставит окно у верхнего края выбранного монитора (под панель задач, если она сверху).
/// `offset` — сдвиг от центра в процентах свободного места: от -50 до 50.
#[cfg(windows)]
pub fn place(
    window: &WebviewWindow,
    monitor: usize,
    offset: f64,
    zoom: f64,
    // Вплотную к краю экрана, даже если там панель задач или зарезервированная полоса.
    at_edge: bool,
) -> tauri::Result<()> {
    let monitors = window.available_monitors()?;
    let chosen = match monitor.checked_sub(1).and_then(|i| monitors.get(i)) {
        Some(monitor) => monitor.clone(),
        None => match window.primary_monitor()? {
            Some(monitor) => monitor,
            None => return Ok(()),
        },
    };
    let work = chosen.work_area();
    let top = if at_edge { chosen.position().y } else { work.position.y };
    window.state::<Shell>().store_zoom(zoom);
    // Перенос на монитор до расчёта ширины: у него может быть свой масштаб.
    window.set_position(work.position)?;
    window.set_size(LogicalSize::new(WIDTH * zoom, HEIGHT * zoom))?;
    window.set_zoom(zoom)?;
    let scale = zoom * chosen.scale_factor();
    let left = horizontal_origin(work.size.width as i32, scale, offset);
    window.set_position(PhysicalPosition::new(work.position.x + left, top))
}

/// Что сейчас впереди: по этому интерфейс решает, прятать ли остров.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Front {
    /// Имя файла программы, например «code.exe».
    process: String,
    desktop: bool,
    /// Занимает весь монитор острова.
    fullscreen: bool,
    /// Заходит под свёрнутый остров.
    covering: bool,
}

#[cfg(windows)]
/// Имя exe-файла процесса, которому принадлежит окно.
pub fn process_of(window: HWND) -> String {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process_name(process)
}

#[cfg(windows)]
pub fn process_name(process: u32) -> String {
    unsafe {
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
        path.rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

#[cfg(windows)]
/// `None`, когда впереди сам CorpaIs: прежнее состояние остаётся в силе.
fn front(own: HWND, zoom: f64) -> Option<Front> {
    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() {
            return None;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        if process == std::process::id() {
            return None;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        // Рабочий стол тоже во весь экран, но это не программа.
        let desktop = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd");
        let mut found = Front {
            process: process_of(window),
            desktop,
            ..Default::default()
        };
        let screen = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if desktop || screen != MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST) {
            return Some(found);
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut area, mut island) = (RECT::default(), RECT::default());
        if !GetMonitorInfoW(screen, &mut info).as_bool()
            || GetWindowRect(window, &mut area).is_err()
            || GetWindowRect(own, &mut island).is_err()
        {
            return Some(found);
        }
        let m = info.rcMonitor;
        // Без панели задач развёрнутое окно тоже занимает весь монитор, но это не игра.
        found.fullscreen = !crate::taskbar::windows::is_plain_maximized(window)
            && area.left <= m.left && area.top <= m.top && area.right >= m.right && area.bottom >= m.bottom;
        // Свёрнутый остров: полоса около 150 точек в обе стороны от середины окна.
        let scale = f64::from(GetDpiForWindow(own)) / 96.0 * zoom;
        let middle = (island.left + island.right) / 2;
        let half = (150.0 * scale) as i32;
        found.covering = area.top <= island.top + (38.0 * scale) as i32
            && area.left < middle + half
            && area.right > middle - half;
        Some(found)
    }
}

pub fn watch_front(window: WebviewWindow) {
    thread::spawn(move || {
        let mut last = Front::default();
        let mut monitors = window.available_monitors().map(|m| m.len()).unwrap_or(1);
        let mut yielded = false;
        let mut ticks = 0u32;
        #[cfg(windows)]
        let mut shape = (0, false);
        loop {
            thread::sleep(Duration::from_millis(400));
            // О развороте окна на весь экран Windows отдельно не сообщает.
            #[cfg(windows)]
            {
                let front = unsafe { GetForegroundWindow() };
                let now = (front.0 as isize, unsafe { IsZoomed(front) }.as_bool());
                if now != shape {
                    shape = now;
                    crate::taskbar::windows::nudge();
                }
            }
            if let Some(next) = current_front(&window) {
                let give_way = next.fullscreen && crate::settings::yields_hotkeys(window.app_handle());
                if give_way != yielded {
                    yielded = give_way;
                    crate::settings::set_hotkeys_active(window.app_handle(), !give_way);
                }
                if next != last {
                    last = next.clone();
                    let _ = window.emit("front", next);
                }
            }
            // Монитор подключили или отключили: остров возвращается на своё место.
            ticks += 1;
            if ticks % 5 == 0 {
                let count = window.available_monitors().map(|m| m.len()).unwrap_or(monitors);
                if count != monitors {
                    monitors = count;
                    crate::settings::replace(window.app_handle());
                }
            }
        }
    });
}

#[cfg(windows)]
fn current_front(window: &WebviewWindow) -> Option<Front> {
    let handle = window.hwnd().ok()?;
    front(HWND(handle.0), window.state::<Shell>().zoom())
}

/// `None`, когда впереди сам CorpaIs или об окне впереди ничего не известно.
#[cfg(target_os = "linux")]
fn current_front(_: &WebviewWindow) -> Option<Front> {
    let active = front::report().active?;
    if active.pid == std::process::id() {
        return None;
    }
    let (fullscreen, covering) = front::judge(&active, os::spot());
    Some(Front { process: active.process, desktop: active.desktop, fullscreen, covering })
}

#[tauri::command(async)]
pub fn front_window(window: WebviewWindow) -> Front {
    current_front(&window).unwrap_or_default()
}

/// Clear input ownership and hide the island on the UI thread, not by changing raw HWND flags.
/// Checking the latest preference inside the queued closure avoids hiding a newly enabled island.
pub fn deactivate(window: &WebviewWindow) -> Result<(), String> {
    if let Ok(mut area) = window.state::<HitArea>().0.lock() {
        *area = Rect::default();
    }
    let target = window.clone();
    window.run_on_main_thread(move || {
        if crate::settings::island_enabled(target.app_handle()) { return; }
        let _ = crate::input::release_island_typing(&target);
        #[cfg(windows)]
        let _ = target.set_ignore_cursor_events(true);
        let _ = set_window_visible(false, target);
    }).map_err(|e| e.to_string())
}

/// Прячет или показывает окно без передачи ему фокуса.
#[cfg(windows)]
#[tauri::command]
pub fn set_window_visible(on: bool, window: WebviewWindow) -> Result<(), String> {
    // Нельзя менять видимость HWND напрямую: Tao хранит собственный флаг
    // VISIBLE. При смене click-through под курсором Tao снова применит свои
    // флаги, и вручную показанное окно исчезнет. Вызываем тот же API Tauri,
    // через который меняется пропуск кликов. focusable=false остаётся в силе.
    // This command is also used by taskbar windows. Only the island is gated.
    let on = on && (window.label() != "island" || crate::settings::island_enabled(window.app_handle()));
    (if on { window.show() } else { window.hide() }).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn set_window_visible(on: bool, window: WebviewWindow) -> Result<(), String> {
    // Остальные окна (сайты ИИ) этой командой не пользуются.
    os::set_visible(&window, on)
}

/// Программы с видимыми окнами: для списков «прятать» и «оставлять».
#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn open_programs() -> Vec<String> {
    let mut names = front::report().programs;
    names.retain(|name| !name.contains("corpais"));
    names.sort();
    names.dedup();
    names
}

/// Разрешает острову выйти над полноэкранной программой.
#[tauri::command]
pub fn set_above_fullscreen(on: bool, window: WebviewWindow) {
    #[cfg(target_os = "linux")]
    os::set_above_fullscreen(&window, on && crate::settings::island_enabled(window.app_handle()));
    #[cfg(windows)]
    let _ = (on, window);
}

#[cfg(windows)]
/// Программы с видимыми окнами: для списков «прятать» и «оставлять».
#[tauri::command(async)]
pub fn open_programs() -> Vec<String> {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> windows::core::BOOL {
        let mut title = [0u16; 2];
        if IsWindowVisible(window).as_bool() && GetWindowTextW(window, &mut title) > 0 {
            let name = process_of(window);
            let list = &mut *(list.0 as *mut Vec<String>);
            if !name.is_empty() && name != "corpais.exe" && !list.contains(&name) {
                list.push(name);
            }
        }
        true.into()
    }
    let mut names: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut names as *mut _ as isize));
    }
    names.sort();
    names
}

#[cfg(windows)]
/// Опрашивает курсор: окно без фокуса и с пропуском кликов само событий мыши не получает.
pub fn watch_cursor(window: WebviewWindow) {
    let Ok(handle) = window.hwnd().map(|h| h.0 as isize) else {
        return;
    };
    thread::spawn(move || {
        let mut last: Option<Cursor> = None;
        let mut interactive = false;
        loop {
            thread::sleep(Duration::from_millis(16));
            if !crate::settings::island_enabled(window.app_handle()) {
                if interactive { let _ = window.set_ignore_cursor_events(true); interactive = false; }
                last = None;
                thread::sleep(Duration::from_millis(100));
                continue;
            }
            // Прямо у Windows: через Tauri каждый вопрос будил бы поток окна.
            let (mut mouse, mut area) = (POINT::default(), RECT::default());
            let own = HWND(handle as *mut _);
            let scale = unsafe {
                if GetCursorPos(&mut mouse).is_err() || GetWindowRect(own, &mut area).is_err() {
                    continue;
                }
                f64::from(GetDpiForWindow(own)) / 96.0
            };
            // Координаты в пикселях страницы: с учётом масштаба Windows и своего.
            let scale = scale * window.state::<Shell>().zoom();
            let cursor = Cursor {
                x: f64::from(mouse.x - area.left) / scale,
                y: f64::from(mouse.y - area.top) / scale,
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

#[cfg(windows)]
fn hit(window: &WebviewWindow, cursor: Cursor) -> bool {
    if !crate::settings::island_enabled(window.app_handle()) { return false; }
    window
        .state::<HitArea>()
        .0
        .lock()
        .map(|area| area.contains(cursor.x, cursor.y))
        .unwrap_or(false)
}

#[cfg(all(test, windows))]
mod visibility_tests {
    use super::*;
    use std::sync::mpsc;

    /// Нужна интерактивная сессия Windows с WebView2, а не headless runner.
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn visibility_survives_cursor_and_fullscreen_transitions() {
        let (send, received) = mpsc::channel();
        let app = tauri::Builder::default()
            .any_thread()
            .manage(crate::settings::Current(Mutex::new(crate::settings::Settings::default())))
            .manage(HitArea::default())
            .setup(move |app| {
                let island = app.get_webview_window("island").unwrap();
                let handle = app.handle().clone();
                thread::spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let own = HWND(island.hwnd().unwrap().0);
                        let visible = |want| assert_eq!(island.is_visible().unwrap(), want);

                        visible(false);
                        island.set_ignore_cursor_events(true).unwrap();
                        set_window_visible(true, island.clone()).unwrap();
                        visible(true);
                        // Вход/выход курсора меняют стиль. Окно должно остаться видимым.
                        for ignore in [false, true, false] {
                            island.set_ignore_cursor_events(ignore).unwrap();
                            visible(true);
                            assert_ne!(unsafe { GetForegroundWindow() }, own);
                        }
                        set_window_visible(false, island.clone()).unwrap();
                        visible(false);
                        island.set_ignore_cursor_events(true).unwrap();
                        visible(false);
                        set_window_visible(true, island.clone()).unwrap();
                        visible(true);
                        island.set_ignore_cursor_events(false).unwrap();
                        visible(true);
                        assert_ne!(unsafe { GetForegroundWindow() }, own);
                        // Stale frontend messages cannot reveal or enable hit-testing
                        // after the persisted preference switches off.
                        island.state::<crate::settings::Current>().0.lock().unwrap().island_enabled = false;
                        set_hit_area(Rect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 }, island.state(), island.clone());
                        set_window_visible(true, island.clone()).unwrap();
                        visible(false);
                        assert!(!hit(&island, Cursor { x: 50.0, y: 50.0 }));
                        island.state::<crate::settings::Current>().0.lock().unwrap().island_enabled = true;
                        set_window_visible(true, island.clone()).unwrap();
                        visible(true);
                    }));
                    let _ = send.send(result.is_ok());
                    handle.exit(0);
                });
                Ok(())
            })
            .build(tauri::generate_context!())
            .unwrap();
        app.run_return(|_, _| {});
        assert!(received.recv_timeout(Duration::from_secs(5)).unwrap());
    }
}
