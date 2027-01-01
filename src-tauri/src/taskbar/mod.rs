//! Своя панель задач вместо панели Windows.
//!
//! На каждый нужный монитор — прозрачное окно у края. Клики оно принимает только
//! там, где нарисована панель: остальное вырезано из окна (`SetWindowRgn`),
//! поэтому следить за курсором не нужно.

pub mod config;
mod icons;
mod keys;
pub mod pictures;
mod region;
pub mod shell;
pub mod start;
mod start_position;
pub mod switcher;
mod tray;
pub mod windows;

use crate::patience::aside;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::LazyLock;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use ::windows::Win32::Foundation::{HWND, LPARAM, RECT};
use ::windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, MonitorFromWindow, MONITOR_DEFAULTTONEAREST, HRGN, RGN_OR};
use ::windows::Win32::UI::HiDpi::GetDpiForWindow;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
use ::windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowInfo, GetWindowRect, SetForegroundWindow, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, WINDOWINFO, WM_APP,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub use config::{Dock, Pin};
use config::{PinOperation, PinScope};

use crate::data::DataDir;
use crate::island::Rect;
use crate::settings::Current;
use windows::{Screen, State, Watch};

/// Высота окна панели: над ней открываются её меню и списки.
const HEIGHT: f64 = 620.0;

#[derive(Default)]
struct Running {
    screens: Vec<Screen>,
    /// Полосы, которые держат за собой окна панели.
    bars: Vec<(isize, u32, RECT)>,
    watch: Option<Watch>,
    tray: Option<tray::Tray>,
    keys: Option<keys::Keys>,
    watchdog: Option<shell::Watchdog>,
    rival: String,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// Последнее состояние окон: окну панели, открытому позже.
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn remember(state: &State) {
    if let Ok(mut last) = STATE.lock() {
        *last = Some(state.clone());
    }
}

fn dock(app: &AppHandle) -> Option<Dock> {
    Some(app.state::<Current>().0.lock().ok()?.dock.clone())
}

fn data(app: &AppHandle) -> std::path::PathBuf {
    app.state::<DataDir>().0.clone()
}

fn release(running: &mut Running) {
    let bars = std::mem::take(&mut running.bars);
    let give = || {
        for (window, _, _) in &bars {
            let mut bar = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: HWND(*window as *mut _),
                ..Default::default()
            };
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut bar) };
        }
    };
    if bars.is_empty() {
        return;
    }
    match &running.tray {
        Some(tray) => tray.aside(give),
        None => give(),
    }
}

/// Занимает полосы у края, чтобы развёрнутые окна не заходили под панель.
fn reserve(running: &mut Running, wanted: Vec<(isize, u32, RECT)>) {
    if running.bars == wanted {
        return;
    }
    release(running);
    let take = || {
        for (window, edge, strip) in &wanted {
            let mut bar = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: HWND(*window as *mut _),
                uCallbackMessage: WM_APP + 40,
                uEdge: *edge,
                rc: *strip,
                lParam: LPARAM(0),
            };
            unsafe {
                SHAppBarMessage(ABM_NEW, &mut bar);
                SHAppBarMessage(ABM_SETPOS, &mut bar);
            }
        }
    };
    if !wanted.is_empty() {
        match &running.tray {
            Some(tray) => tray.aside(take),
            None => take(),
        }
    }
    running.bars = wanted;
}

fn label(index: usize) -> String {
    format!("dock-{index}")
}

fn docks(app: &AppHandle) -> Vec<(usize, WebviewWindow)> {
    app.webview_windows()
        .into_iter()
        .filter_map(|(name, window)| Some((name.strip_prefix("dock-")?.parse().ok()?, window)))
        .collect()
}

fn overlay(app: &AppHandle, name: &str, title: &str) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, name, WebviewUrl::App("index.html".into()))
        .title(title)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .focusable(name == "start")
        .build()
}

fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|h| HWND(h.0))
}

/// Где должны стоять окна панели.
static PLACES: Mutex<Vec<(isize, RECT, u32)>> = Mutex::new(Vec::new());

fn put(window: HWND, place: RECT) {
    unsafe {
        let _ = SetWindowPos(
            window, Some(HWND_TOPMOST), place.left, place.top, place.right - place.left, place.bottom - place.top,
            SWP_NOACTIVATE,
        );
    }
}

/// Возвращает сдвинутое окно на место.
fn hold(window: isize) {
    let Some((place, dpi)) = PLACES.lock().ok().and_then(|p| p.iter().find(|(w, _, _)| *w == window).map(|(_, r, dpi)| (*r, *dpi))) else {
        return;
    };
    let own = HWND(window as *mut _);
    // WM_DPICHANGED меняет физический размер окна. Пока arrange не пересчитал
    // монитор, не возвращаем размер со старого масштаба.
    if unsafe { GetDpiForWindow(own) } != dpi {
        return;
    }
    let mut now = RECT::default();
    if unsafe { GetWindowRect(own, &mut now) }.is_ok() && now != place {
        put(own, place);
    }
}

static DPI_REFRESH: AtomicBool = AtomicBool::new(false);
fn refresh_dpi(app: &AppHandle) {
    if DPI_REFRESH.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        // Несколько окон могут получить WM_DPICHANGED подряд. Не ждать
        // RUNNING прямо в обработчике события окна.
        thread::sleep(Duration::from_millis(100));
        DPI_REFRESH.store(false, Ordering::Release);
        refresh(&app);
    });
}

/// Ставит окна панели по мониторам и настройкам.
fn arrange(app: &AppHandle, running: &mut Running, dock: &Dock) -> Result<(), String> {
    running.screens = windows::screens();
    let count = if dock.screens == "all" { running.screens.len() } else { running.screens.len().min(1) };
    for (index, window) in docks(app) {
        if index >= count {
            let _ = window.destroy();
        }
    }
    let mut wanted = Vec::new();
    for (index, screen) in running.screens.iter().take(count).enumerate() {
        let window = match app.get_webview_window(&label(index)) {
            Some(window) => window,
            None => {
                let window = overlay(app, &label(index), crate::i18n::tr("CorpaIs — панель задач", "CorpaIs — Taskbar")).map_err(|e| e.to_string())?;
                let own = handle(&window).map_or(0, |w| w.0 as isize);
                // Занятая у края полоса сдвигает все окна, и своё тоже: оно возвращается.
                let geometry = window.clone();
                window.on_window_event(move |event| {
                    if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                        hold(own);
                    }
                    // На новом DPI размеры CSS могут не измениться. Регион при
                    // этом должен быть пересчитан в физических пикселях.
                    if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                        let _ = geometry.emit_to(geometry.label(), "dock-geometry", ());
                        refresh_dpi(geometry.app_handle());
                    }
                });
                window
            }
        };
        let Some(own) = handle(&window) else { continue };
        let area = screen.rect;
        let height = ((HEIGHT * screen.scale) as i32).min(area.bottom - area.top);
        let top = if dock.edge == "top" { area.top } else { area.bottom - height };
        let place = RECT { left: area.left, top, right: area.right, bottom: top + height };
        let dpi = (screen.scale * 96.0).round() as u32;
        let mut changed_place = true;
        if let Ok(mut places) = PLACES.lock() {
            let at = (own.0 as isize, place, dpi);
            changed_place = !places.contains(&at);
            places.retain(|(window, _, _)| *window != own.0 as isize);
            places.push(at);
        }
        // Дважды: переход на монитор с другим масштабом меняет размер окна.
        put(own, place);
        put(own, place);
        if changed_place {
            let _ = window.emit_to(window.label(), "dock-geometry", ());
        }
        let keep = (f64::from(dock.reserve()) * screen.scale).round() as i32;
        if keep > 0 {
            let (edge, strip) = if dock.edge == "top" {
                (ABE_TOP, RECT { bottom: area.top + keep, ..area })
            } else {
                (ABE_BOTTOM, RECT { top: area.bottom - keep, ..area })
            };
            wanted.push((own.0 as isize, edge, strip));
        }
    }
    reserve(running, wanted);
    for (_, window) in docks(app) {
        if let Some(own) = handle(&window) {
            hold(own.0 as isize);
        }
    }
    Ok(())
}

/// Приводит панель в соответствие с настройками. Звать не из потока событий.
pub fn refresh(app: &AppHandle) {
    let switcher = dock(app).map_or(Ok(()), |dock| switcher::apply(app, &dock));
    for error in [sync(app), switcher].into_iter().filter_map(Result::err) {
        let _ = app.emit("failure", error);
    }
}

fn sync(app: &AppHandle) -> Result<(), String> {
    let Some(dock) = dock(app) else { return Ok(()) };
    let mut running = RUNNING.lock().map_err(|e| e.to_string())?;
    if !dock.enabled {
        return halt(app, &mut running);
    }
    let running = running.get_or_insert_default();
    // Свой трей ставится только на свободное место; чужую замену не трогаем.
    let rival = shell::rival().unwrap_or_default();
    let screens = windows::screens();
    if running.watch.is_none() || running.rival != rival || running.screens != screens {
        running.watch = None;
        if rival.is_empty() {
            let dir = data(app);
            shell::hide(&dir)?;
            if running.watchdog.is_none() {
                running.watchdog = shell::Watchdog::start(&dir);
            }
        } else {
            running.tray = None;
            shell::restore(&data(app));
            running.watchdog = None;
        }
        running.watch = Some(Watch::start(app.clone(), rival.is_empty(), !rival.is_empty())?);
        if running.rival != rival {
            let _ = app.emit("dock-rival", &rival);
        }
        running.rival = rival;
    }
    if dock.tray == "off" || !running.rival.is_empty() {
        running.tray = None;
    } else if running.tray.is_none() {
        running.tray = Some(tray::Tray::start(app.clone())?);
    }
    if dock.win_key {
        if running.keys.is_none() {
            running.keys = keys::Keys::start(app);
        }
        if let Some(keys) = &running.keys {
            keys.set(dock.start_opens == "own", dock.search_opens == "own");
        }
    } else {
        running.keys = None;
    }
    arrange(app, running, &dock)
}

fn halt(app: &AppHandle, running: &mut Option<Running>) -> Result<(), String> {
    clear_start_owner();
    let Some(mut was) = running.take() else { return Ok(()) };
    was.watch = None;
    was.keys = None;
    release(&mut was);
    was.tray = None;
    shell::restore(&data(app));
    was.watchdog = None;
    for (_, window) in docks(app) {
        if let Some(own) = handle(&window) {
            pictures::forget(own.0 as isize);
        }
        let _ = window.destroy();
    }
    if let Some(window) = app.get_webview_window("start") {
        let _ = window.destroy();
    }
    Ok(())
}

/// Перед выходом из программы и перед обновлением.
pub fn stop(app: &AppHandle) {
    switcher::stop();
    // Поток, который держит замок, мог ждать поток событий: выходу это не мешает,
    // панель Windows вернёт сторож.
    if let Ok(mut running) = RUNNING.try_lock() {
        let _ = halt(app, &mut running);
    }
}

/// При запуске: вернуть панель, спрятанную прошлым запуском, если своя выключена.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        if !dock(&app).is_some_and(|d| d.enabled) {
            shell::restore(&data(&app));
        }
        refresh(&app);
    });
}

/// Настройки изменились.
pub fn changed(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || refresh(&app));
}

#[derive(Serialize)]
pub struct Status {
    /// Программа, которая сама заменяет панель задач.
    rival: String,
}

#[tauri::command(async)]
pub fn dock_status() -> Status {
    Status { rival: shell::rival().unwrap_or_default() }
}

#[tauri::command(async)]
pub fn dock_state() -> Option<State> {
    STATE.lock().ok()?.clone()
}

/// До успешного SetWindowRgn областью владеет вызывающая сторона.
struct OwnedRegion(HRGN);
impl OwnedRegion {
    fn new([left, top, right, bottom]: [i32; 4]) -> Result<Self, String> {
        let handle = unsafe { CreateRectRgn(left, top, right, bottom) };
        if handle.is_invalid() {
            Err(crate::i18n::tr("Не удалось создать область панели", "Could not create the taskbar region").into())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for OwnedRegion {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

#[derive(Deserialize)]
pub struct DockViewport {
    width: f64,
    height: f64,
    scale: f64,
}

/// Где окно панели принимает мышь: сама панель и открытые над ней списки.
#[tauri::command(async)]
pub fn dock_region(rects: Vec<Rect>, viewport: DockViewport, window: WebviewWindow) -> Result<(), String> {
    let own = handle(&window).ok_or(crate::i18n::tr("Нет окна", "Window unavailable"))?;
    let scale = f64::from(unsafe { GetDpiForWindow(own) }) / 96.0;
    // DOM rectangles use the client origin; Win32 regions use the outer window.
    let mut info = WINDOWINFO { cbSize: size_of::<WINDOWINFO>() as u32, ..Default::default() };
    unsafe { GetWindowInfo(own, &mut info) }.map_err(|e| e.to_string())?;
    let client = [
        i64::from(info.rcClient.right) - i64::from(info.rcClient.left),
        i64::from(info.rcClient.bottom) - i64::from(info.rcClient.top),
    ];
    if !region::matches_viewport([viewport.width, viewport.height, viewport.scale], client, scale) {
        return Err(crate::i18n::tr("Размеры панели ещё обновляются", "The taskbar dimensions are still updating").into());
    }
    let origin = region::client_offset(
        [info.rcWindow.left, info.rcWindow.top], [info.rcClient.left, info.rcClient.top],
    ).ok_or(crate::i18n::tr("Неверное положение панели", "Invalid taskbar position"))?;
    let whole = OwnedRegion::new([0, 0, 0, 0])?;
    for r in rects {
        let coords = region::pixels([r.x, r.y, r.width, r.height], scale, origin)
            .ok_or(crate::i18n::tr("Неверные размеры области панели", "Invalid taskbar region dimensions"))?;
        let part = OwnedRegion::new(coords)?;
        if unsafe { CombineRgn(Some(whole.0), Some(whole.0), Some(part.0), RGN_OR) }.0 == 0 {
            return Err(crate::i18n::tr("Не удалось объединить области панели", "Could not combine taskbar regions").into());
        }
    }
    if unsafe { SetWindowRgn(own, Some(whole.0), true) } == 0 {
        return Err(crate::i18n::tr("Не удалось обновить область панели", "Could not update the taskbar region").into());
    }
    // Windows забирает HRGN только после успеха; при отказе Drop освобождает его.
    std::mem::forget(whole);
    Ok(())
}

#[tauri::command(async)]
pub fn dock_icon(app: String, exe: String, window: isize) -> Option<String> {
    aside(|| {
        icons::app_icon(&app, &exe, window)
    })
}

#[tauri::command(async)]
pub fn dock_window(id: isize, action: String) {
    aside(|| {
        let window = HWND(id as *mut _);
        match action.as_str() {
            "minimize" => windows::minimize(window),
            "close" => windows::close(window),
            _ => windows::activate(window),
        }
    })
}

#[tauri::command(async)]
pub fn dock_end_task(targets: Vec<windows::TaskTarget>) -> Result<(), String> {
    aside(|| {
        windows::end_tasks(targets)
    })
}

#[tauri::command(async)]
pub fn dock_tray() -> Vec<tray::View> {
    tray::views()
}

#[tauri::command(async)]
pub fn dock_tray_place(id: String, key: String, shown: bool, app: AppHandle) -> Result<(), String> {
    crate::settings::save_tray_choice(&app, tray::placement_keys(&id, &key)?, shown)
}

#[tauri::command(async)]
pub fn dock_tray_click(id: String, kind: String) -> Result<(), String> {
    aside(|| {
        tray::click(&id, &kind)
    })
}

/// Чем узнаётся программа, которую закрепляют.
#[tauri::command(async)]
pub fn dock_pin(name: String, target: String) -> Pin {
    aside(|| {
        let (app, exe) = icons::identify(&target);
        Pin { name, target, app, exe, game_url: None }
    })
}

#[tauri::command(async)]
pub fn dock_windows_pins() -> Vec<Pin> {
    aside(|| {
        start::windows_pins()
    })
}

/// One scoped pin operation. Resolve native imports before holding the settings
/// lock; a slow Shell service must not block other windows' settings writes.
#[tauri::command(async)]
pub fn dock_pins_update(scope: PinScope, operation: PinOperation, app: AppHandle) -> Result<(), String> {
    aside(|| {
        let native = if scope == PinScope::Taskbar
            && matches!(operation, PinOperation::Import)
            && dock(&app).is_some_and(|dock| !dock.imported && dock.pins.is_empty())
        {
            Some(start::windows_pins_checked())
        } else {
            None
        };
        crate::settings::save_pin_edit(&app, scope, operation, native)
    })
}

/// Системное: «start», «search», «desktop», «network», «quick», «taskmgr».
#[tauri::command(async)]
pub fn dock_system(what: String) -> Result<(), String> {
    aside(|| {
        match what.as_str() {
            "start" => keys::win(),
            "search" => keys::with_win(u16::from(b'S')),
            "desktop" => keys::with_win(u16::from(b'D')),
            "network" => return crate::launcher::open("ms-availablenetworks:"),
            "sound" => return crate::launcher::open("ms-settings:sound"),
            "clock" => keys::with_win(u16::from(b'N')),
            "taskmgr" => return crate::launcher::open("taskmgr.exe"),
            _ => return Err(crate::i18n::tr("Неизвестная команда", "Unknown command").into()),
        }
        Ok(())
    })
}

// A panel is unfocusable, so its existing short-lived poll also handles
// Escape during a captured drag. A drag may cross the transparent gap.
static WATCHING: LazyLock<Mutex<HashMap<String, (u64, bool, u64)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static WATCH_TOKEN: AtomicU64 = AtomicU64::new(1);

#[tauri::command(async)]
pub fn dock_watch_outside(on: bool, dragging: Option<bool>, revision: Option<u64>, window: WebviewWindow) {
    let label = window.label().to_string();
    let Ok(mut watching) = WATCHING.lock() else { return; };
    if !on {
        watching.remove(&label);
        return;
    }
    let dragging = dragging.unwrap_or(false);
    let revision = revision.unwrap_or_default();
    if let Some((_, mode, seq)) = watching.get_mut(&label) {
        *mode = dragging;
        *seq = revision;
        return;
    }
    let token = WATCH_TOKEN.fetch_add(1, Ordering::Relaxed);
    watching.insert(label.clone(), (token, dragging, revision));
    drop(watching);
    thread::spawn(move || {
        let down = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
        loop {
            thread::sleep(Duration::from_millis(40));
            let Ok(mut watching) = WATCHING.lock() else { break; };
            let Some(&(live, dragging, revision)) = watching.get(&label) else { break; };
            if live != token { break; }
            let outside = !dragging && (down(VK_LBUTTON.0) || down(VK_RBUTTON.0)) && !under_cursor(&window);
            if outside || down(VK_ESCAPE.0) || window.app_handle().get_webview_window(&label).is_none() {
                watching.remove(&label);
                drop(watching);
                let _ = window.emit_to(label.as_str(), "dock-close", revision);
                break;
            }
        }
    });
}

fn under_cursor(window: &WebviewWindow) -> bool {
    use ::windows::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};
    let mut at = Default::default();
    unsafe {
        GetCursorPos(&mut at).is_ok()
            && handle(window).is_some_and(|own| GetAncestor(WindowFromPoint(at), GA_ROOT) == own)
    }
}

static VIEW: Mutex<String> = Mutex::new(String::new());
/// Which real dock opened Start. Other monitors must not move this window.
static START_DOCK: Mutex<String> = Mutex::new(String::new());
fn clear_start_owner() {
    if let Ok(mut owner) = START_DOCK.lock() { owner.clear(); }
}

fn start_place(view: &str, x: f64, inset: f64, viewport: &DockViewport, window: &WebviewWindow, settings: &Dock) -> Result<[i32; 4], String> {
    let own = handle(window).ok_or(crate::i18n::tr("Нет окна", "Window unavailable"))?;
    // The calling HWND, not the old monitor enumeration index, determines
    // both the desktop monitor and the live client origin at mixed DPI.
    let monitor = unsafe { MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST) };
    let screens = windows::screens();
    let screen = screens.iter().find(|s| s.handle == monitor.0 as isize)
        .ok_or(crate::i18n::tr("Нет монитора", "Monitor unavailable"))?;
    let area = screen.rect;
    let size;
    let mode;
    if view == "search" {
        let row = 44.0 * (f64::from(settings.search_icon) / 100.0).max(1.0);
        size = [f64::from(settings.search_width) + 24.0, 96.0 + row * f64::from(settings.search_count)];
        mode = start_position::View::Search { percent: settings.search_top };
    } else {
        let zoom = f64::from(settings.start_size) / 100.0;
        size = [780.0 * zoom + 24.0, 578.0 * zoom + 24.0];
        let dpi = f64::from(unsafe { GetDpiForWindow(own) }) / 96.0;
        let mut info = WINDOWINFO { cbSize: size_of::<WINDOWINFO>() as u32, ..Default::default() };
        let center = if unsafe { GetWindowInfo(own, &mut info) }.is_ok()
            && region::matches_viewport(
                [viewport.width, viewport.height, viewport.scale],
                [i64::from(info.rcClient.right) - i64::from(info.rcClient.left),
                 i64::from(info.rcClient.bottom) - i64::from(info.rcClient.top)],
                dpi,
            )
            && x.is_finite()
            && (0.0..=viewport.width).contains(&x)
        {
            f64::from(info.rcClient.left) + x * dpi
        } else {
            // A DPI transition can race a click. Open safely on the correct
            // monitor; the dock's geometry refresh reanchors to the measured bar.
            (f64::from(area.left) + f64::from(area.right)) / 2.0
        };
        mode = start_position::View::Start { top: settings.edge == "top", center };
    }
    start_position::place([area.left, area.top, area.right, area.bottom], screen.scale, size, inset, mode)
        .ok_or_else(|| crate::i18n::tr("Неверные размеры области панели", "Invalid taskbar region dimensions").into())
}

fn move_start(own: HWND, [left, top, width, height]: [i32; 4]) -> Result<(), String> {
    // The first move can trigger WM_DPICHANGED on another monitor.
    for _ in 0..2 {
        unsafe { SetWindowPos(own, Some(HWND_TOPMOST), left, top, width, height, SWP_NOACTIVATE) }
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Open Start centered on the measured bar, Search centered on its monitor.
#[tauri::command(async)]
pub fn start_toggle(view: String, x: f64, inset: f64, viewport: DockViewport, window: WebviewWindow) -> Result<(), String> {
    aside(|| {
        let app = window.app_handle().clone();
        let settings = dock(&app).ok_or(crate::i18n::tr("Нет настроек", "Settings unavailable"))?;
        // Stop queued reanchors as soon as the old menu starts closing or changes view.
        clear_start_owner();
        if let Some(panel) = app.get_webview_window("start") {
            if panel.is_visible().unwrap_or(false) {
                return panel.emit_to("start", "start-hide", &view).map_err(|e| e.to_string());
            }
        }
        let place = start_place(&view, x, inset, &viewport, &window, &settings)?;
        if let Ok(mut wanted) = VIEW.lock() {
            wanted.clone_from(&view);
        }
        let panel = match app.get_webview_window("start") {
            Some(panel) => panel,
            None => {
                let panel = overlay(&app, "start", crate::i18n::tr("CorpaIs — пуск", "CorpaIs — Start")).map_err(|e| e.to_string())?;
                let own = panel.clone();
                panel.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        clear_start_owner();
                        let _ = own.emit_to("start", "start-hide", "");
                    }
                });
                panel
            }
        };
        let own = handle(&panel).ok_or(crate::i18n::tr("Нет окна", "Window unavailable"))?;
        panel.emit_to("start", "start-show", &view).map_err(|e| e.to_string())?;
        move_start(own, place)?;
        panel.show().map_err(|e| e.to_string())?;
        if let Ok(mut owner) = START_DOCK.lock() {
            *owner = if view == "start" { window.label().to_string() } else { String::new() };
        }
        let _ = app.emit("dock-start", true);
        windows::claim_foreground();
        unsafe {
            let _ = SetForegroundWindow(own);
        }
        panel.set_focus().map_err(|e| e.to_string())
    })
}

/// Keep an already-open Start aligned if the owning bar changes width or monitor.
/// Never reveal or focus a hidden menu, move Search, or respond to another dock.
#[tauri::command(async)]
pub fn start_reposition(x: f64, inset: f64, viewport: DockViewport, window: WebviewWindow) -> Result<(), String> {
    aside(|| {
        let app = window.app_handle().clone();
        if !START_DOCK.lock().is_ok_and(|owner| owner.as_str() == window.label()) {
            return Ok(());
        }
        let Some(panel) = app.get_webview_window("start").filter(|p| p.is_visible().unwrap_or(false)) else {
            return Ok(());
        };
        let settings = dock(&app).ok_or(crate::i18n::tr("Нет настроек", "Settings unavailable"))?;
        let place = start_place("start", x, inset, &viewport, &window, &settings)?;
        let own = handle(&panel).ok_or(crate::i18n::tr("Нет окна", "Window unavailable"))?;
        // The panel may have closed while its new geometry was being calculated.
        if !START_DOCK.lock().is_ok_and(|owner| owner.as_str() == window.label()) || !panel.is_visible().unwrap_or(false) {
            return Ok(());
        }
        let mut existing = RECT::default();
        let [l, t, w, h] = place;
        if unsafe { GetWindowRect(own, &mut existing) }.is_ok()
            && existing == (RECT { left: l, top: t, right: l + w, bottom: t + h })
        {
            return Ok(());
        }
        move_start(own, place)
    })
}

/// Страница доиграла закрытие: окно можно убрать.
#[tauri::command(async)]
pub fn start_hidden(window: WebviewWindow) -> Result<(), String> {
    aside(|| {
        clear_start_owner();
        let _ = window.emit("dock-start", false);
        window.hide().map_err(|e| e.to_string())
    })
}

/// Что открыть странице, которая только загрузилась и события ещё не слышала.
#[tauri::command]
pub fn start_view() -> String {
    VIEW.lock().map(|v| v.clone()).unwrap_or_default()
}
