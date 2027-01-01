//! Окна программ для своей панели задач. Ничего не опрашивается: о переменах
//! сообщает сама Windows (shell hook и события окон), а список собирается
//! заново, когда они утихнут.
//!
//! Правила, какому окну нужна кнопка, — как у PixelPerch (MIT), см. THIRD_PARTY.md.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use windows::core::{w, BOOL, GUID, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, PROPERTYKEY, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetProcessTimes, IsProcessCritical, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::shell::{self, Keeper};

const PKEY_APP_ID: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

/// События приходят пачками: список собирается один раз, после последнего.
const SETTLE: u32 = 90;
const TIMER_LIST: usize = 1;
const TIMER_SCREENS: usize = 2;
const TIMER_RIVAL: usize = 3;
const TIMER_KEEPER: usize = 4;
const KEEPER_INTERVAL_MS: u32 = 2_000;
const MSG_NUDGE: u32 = WM_APP + 1;

#[derive(Clone, PartialEq, Serialize)]
pub struct Window {
    pub id: isize,
    title: String,
    /// Идентификатор программы в Windows; пусто — его нет.
    app: String,
    exe: String,
    /// Имя программы из описания её файла.
    name: String,
    screen: usize,
    active: bool,
    flashing: bool,
    minimized: bool,
    end_task: Option<TaskTarget>,
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    windows: Vec<Window>,
    /// По мониторам: верхнее окно развёрнуто на весь экран монитора.
    covered: Vec<bool>,
    /// По мониторам: впереди игра или видео на весь экран.
    fullscreen: Vec<bool>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Screen {
    pub handle: isize,
    pub rect: RECT,
    pub scale: f64,
    pub primary: bool,
}

/// Мониторы, основной первым.
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<Screen>);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut x, mut y) = (96, 96);
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            list.push(Screen {
                handle: monitor.0 as isize,
                rect: info.rcMonitor,
                scale: f64::from(x) / 96.0,
                primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        true.into()
    }
    let mut list: Vec<Screen> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|s| (!s.primary, s.rect.left, s.rect.top));
    list
}

pub fn class_of(window: HWND) -> String {
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

/// Заголовок без вопроса самому окну: оно могло зависнуть.
pub fn title_of(window: HWND) -> String {
    let mut title = [0u16; 256];
    let length = unsafe { InternalGetWindowText(window, &mut title) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

#[derive(Default)]
struct Facts {
    visible: bool,
    cloaked: bool,
    owned: bool,
    tool: bool,
    app_window: bool,
    no_activate: bool,
    /// Окно само попросило не показывать его на панели.
    deleted: bool,
    class: String,
}

impl Facts {
    /// Те же правила, что у Alt+Tab.
    fn is_task(&self) -> bool {
        const SHELL: [&str; 5] =
            ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW", "Windows.UI.Core.CoreWindow"];
        self.visible
            && !self.cloaked
            && !self.deleted
            && !SHELL.contains(&self.class.as_str())
            && (self.app_window || (!self.owned && !self.tool && !self.no_activate))
    }
}

fn facts(window: HWND) -> Facts {
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return Facts::default();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        Facts {
            visible: true,
            cloaked: cloaked != 0,
            owned: GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            tool: style & WS_EX_TOOLWINDOW.0 != 0,
            app_window: style & WS_EX_APPWINDOW.0 != 0,
            no_activate: style & WS_EX_NOACTIVATE.0 != 0,
            deleted: !GetPropW(window, w!("ITaskList_Deleted")).is_invalid(),
            class: class_of(window),
        }
    }
}

fn is_task(window: HWND) -> bool {
    if !facts(window).is_task() {
        return false;
    }
    // Из своих окон кнопка нужна только настройкам.
    shell::pid_of(window) != std::process::id() || crate::settings::is_settings_title(&title_of(window))
}

pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let found =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).is_ok();
        let _ = CloseHandle(process);
        found.then(|| String::from_utf16_lossy(&path[..length as usize]))
    }
}

/// Программа из Магазина, которой принадлежит процесс.
fn package_app(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut id = [0u16; 256];
        let mut length = id.len() as u32;
        let result = GetApplicationUserModelId(process, &mut length, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        (result.is_ok() && length > 1).then(|| String::from_utf16_lossy(&id[..length as usize - 1]))
    }
}

/// Процесс окна; рамка приложения из Магазина принадлежит другому процессу.
fn task_owner(window: HWND) -> (u32, String) {
    let mut pid = shell::pid_of(window);
    let mut exe = exe_path(pid).unwrap_or_default();
    // Рамка приложения из Магазина чужая, само оно — внутри.
    if exe.to_lowercase().ends_with("\\applicationframehost.exe") {
        if let Ok(core) = unsafe { FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None) } {
            if let Some(path) = exe_path(shell::pid_of(core)) {
                pid = shell::pid_of(core);
                exe = path;
            }
        }
    }
    (pid, exe)
}

/// Программа окна: идентификатор и путь.
pub fn owner(window: HWND) -> (String, String) {
    let (pid, exe) = task_owner(window);
    let named = unsafe {
        SHGetPropertyStoreForWindow::<IPropertyStore>(window)
            .and_then(|store| store.GetValue(&PKEY_APP_ID))
            .map(|value| value.to_string())
            .unwrap_or_default()
    };
    (if named.is_empty() { package_app(pid).unwrap_or_default() } else { named }, exe)
}

/// Устаревший номер процесса не должен завершить уже другую программу.
/// Время создания передаётся строкой: FILETIME не помещается точно в JS number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTarget {
    id: isize,
    pid: u32,
    started: String,
}

struct ProcessHandle(HANDLE);
impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}

fn started(handle: HANDLE) -> Result<String, String> {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .map_err(|e| e.message())?;
    Ok(((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime)).to_string())
}

/// A live process identity, independent of HWND reuse and path spelling.
pub(super) fn birth_stamp(pid: u32) -> Option<u64> {
    let process = ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    started(process.0).ok()?.parse().ok()
}

fn can_end(pid: u32, path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    pid != 0 && pid != std::process::id() && !name.is_empty()
        && !crate::programs::is_vital(name)
        // Проводник также держит рабочий стол, а чужая рамка — другие приложения.
        && !["explorer.exe", "applicationframehost.exe"].iter().any(|blocked| name.eq_ignore_ascii_case(blocked))
}

fn end_task_target(window: HWND) -> Option<TaskTarget> {
    let (pid, path) = task_owner(window);
    if !can_end(pid, &path) {
        return None;
    }
    let handle = ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    Some(TaskTarget { id: window.0 as isize, pid, started: started(handle.0).ok()? })
}

/// Сначала проверяются все окна и фиксируются дескрипторы процессов.
/// Только затем завершаются уникальные процессы, принадлежащие выбранным окнам.
pub fn end_tasks(targets: Vec<TaskTarget>) -> Result<(), String> {
    if targets.is_empty() {
        return Err(crate::i18n::tr("Нет запущенной задачи", "No running task").into());
    }
    let mut processes = HashMap::new();
    for target in targets {
        let window = HWND(target.id as *mut _);
        if !is_task(window) {
            return Err(crate::i18n::tr("Список окон изменился. Откройте меню заново", "The window list changed. Reopen the menu").into());
        }
        let (pid, path) = task_owner(window);
        if pid != target.pid || !can_end(pid, &path) {
            return Err(crate::i18n::tr("Нельзя завершить этот процесс или список окон изменился", "This process cannot be terminated or the window list has changed").into());
        }
        let handle = ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) }
            .map_err(|_| crate::i18n::tr("Windows не даёт завершить этот процесс. Проверьте права доступа", "Windows cannot terminate this process. Check access permissions").to_string())?);
        if started(handle.0)? != target.started || task_owner(window).0 != pid {
            return Err(crate::i18n::tr("Список окон изменился. Откройте меню заново", "The window list changed. Reopen the menu").into());
        }
        let mut critical = BOOL::default();
        unsafe { IsProcessCritical(handle.0, &mut critical) }.map_err(|e| e.message())?;
        if critical.as_bool() {
            return Err(crate::i18n::tr("Этот процесс нужен Windows", "Windows requires this process").into());
        }
        processes.entry(pid).or_insert(handle);
    }
    let mut refused = None;
    for handle in processes.values() {
        if let Err(e) = unsafe { TerminateProcess(handle.0, 1) } {
            refused = Some(e.message());
        }
    }
    refused.map_or(Ok(()), Err)
}

/// Все окна с кнопками, верхние первыми.
pub fn tasks() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        if is_task(window) {
            (*(list.0 as *mut Vec<HWND>)).push(window);
        }
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

/// Развёрнутое окно с заголовком бывает размером с монитор, но это не игра.
pub fn is_plain_maximized(window: HWND) -> bool {
    unsafe {
        IsZoomed(window).as_bool() && GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0
    }
}

fn fills(window: HWND, screen: &RECT) -> bool {
    let mut area = RECT::default();
    unsafe { GetWindowRect(window, &mut area) }.is_ok()
        && area.left <= screen.left
        && area.top <= screen.top
        && area.right >= screen.right
        && area.bottom >= screen.bottom
}

struct Context {
    app: AppHandle,
    /// Окна в порядке появления.
    order: Vec<isize>,
    owners: HashMap<isize, (String, String)>,
    flashing: HashSet<isize>,
    active: isize,
    last: Option<State>,
    keeper: Option<Keeper>,
    screens: Vec<Screen>,
}

impl Context {
    fn read(&mut self) -> State {
        let found = tasks();
        self.order.retain(|id| found.iter().any(|w| w.0 as isize == *id));
        self.owners.retain(|id, _| self.order.contains(id));
        self.flashing.retain(|id| self.order.contains(id));
        // Новые встают в конец; из нескольких сразу раньше — то, что ниже.
        for window in found.iter().rev() {
            let id = window.0 as isize;
            if !self.order.contains(&id) {
                self.order.push(id);
            }
            // Программа иногда называет себя уже после появления окна.
            let unnamed = self.owners.get(&id).is_none_or(|(app, _)| app.is_empty());
            if unnamed {
                self.owners.insert(id, owner(*window));
            }
        }
        let front = unsafe { GetForegroundWindow() };
        // Свои пуск и панель впереди не меняют того, какое окно считать текущим.
        if shell::pid_of(front) != std::process::id() || is_task(front) {
            self.active = front.0 as isize;
            self.flashing.remove(&self.active);
        }
        let screen_of = |window: HWND| {
            let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) }.0 as isize;
            self.screens.iter().position(|s| s.handle == monitor).unwrap_or(0)
        };
        let shown: Vec<(HWND, usize)> = found
            .iter()
            .filter(|w| !unsafe { IsIconic(**w) }.as_bool())
            .map(|w| (*w, screen_of(*w)))
            .collect();
        let (mut covered, mut fullscreen) = (Vec::new(), Vec::new());
        for (index, screen) in self.screens.iter().enumerate() {
            let top = shown.iter().find(|(_, at)| *at == index).map(|(w, _)| *w);
            covered.push(top.is_some_and(|w| unsafe { IsZoomed(w) }.as_bool() || fills(w, &screen.rect)));
            fullscreen.push(
                top.is_some_and(|w| w == front && fills(w, &screen.rect) && !is_plain_maximized(w)),
            );
        }
        let windows = self
            .order
            .iter()
            .map(|id| {
                let window = HWND(*id as *mut _);
                let (app, exe) = self.owners.get(id).cloned().unwrap_or_default();
                Window {
                    id: *id,
                    title: title_of(window),
                    app,
                    name: if exe.is_empty() { String::new() } else { crate::programs::title(&exe) },
                    exe,
                    screen: screen_of(window),
                    active: self.active == *id,
                    flashing: self.flashing.contains(id),
                    minimized: unsafe { IsIconic(window) }.as_bool(),
                    end_task: end_task_target(window),
                }
            })
            .collect();
        State { windows, covered, fullscreen }
    }

    fn reconcile_trays(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            keeper.reconcile();
        }
    }

    fn update(&mut self) {
        let next = self.read();
        if self.last.as_ref() != Some(&next) {
            super::remember(&next);
            let _ = self.app.emit("dock-state", &next);
            self.last = Some(next);
        }
    }
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// Windows может позвать `procedure` и посреди сбора списка (вопрос чужому окну
/// ждёт ответа, а сообщения идут): тогда этот вызов пропускается.
fn with(mut run: impl FnMut(&mut Context)) {
    CONTEXT.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            c.iter_mut().for_each(&mut run);
        }
    });
}

/// Номера сообщений, которые раздаёт Windows.
static HOOK: AtomicU32 = AtomicU32::new(0);
static CREATED: AtomicU32 = AtomicU32::new(0);

/// Окно, которое слушает Windows; 0 — панель выключена.
static LISTENER: AtomicIsize = AtomicIsize::new(0);

fn listener() -> Option<HWND> {
    let id = LISTENER.load(Ordering::Relaxed);
    (id != 0).then_some(HWND(id as *mut _))
}

/// Перечитать список: зовут те, кто заметил перемену без события от Windows.
pub fn nudge() {
    if let Some(window) = listener() {
        unsafe {
            let _ = PostMessageW(Some(window), MSG_NUDGE, WPARAM(0), LPARAM(0));
        }
    }
}

fn schedule(window: HWND) {
    unsafe { SetTimer(Some(window), TIMER_LIST, SETTLE, None) };
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && !window.is_invalid() {
        if let Some(own) = listener() {
            schedule(own);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => {
            // У Keeper свой редкий периодический таймер. Не перечисляет приложения
            // и не проверяет курсор: только две известные категории окон панели.
            if wparam.0 == TIMER_KEEPER {
                with(Context::reconcile_trays);
                return LRESULT(0);
            }
            let _ = KillTimer(Some(window), wparam.0);
            match wparam.0 {
                TIMER_LIST => with(Context::update),
                TIMER_SCREENS | TIMER_RIVAL => {
                    // Окна панели создаются не из потока, который слушает события.
                    with(|c| {
                        let app = c.app.clone();
                        thread::spawn(move || super::refresh(&app));
                    });
                }
                _ => {}
            }
            return LRESULT(0);
        }
        MSG_NUDGE => {
            schedule(window);
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE => {
            SetTimer(Some(window), TIMER_SCREENS, 700, None);
            return LRESULT(0);
        }
        WM_CLOSE => {
            let _ = DestroyWindow(window);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = DeregisterShellHookWindow(window);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    if message >= 0xC000 && message == HOOK.load(Ordering::Relaxed) {
        // HSHELL_FLASH — это HSHELL_REDRAW со старшим битом.
        if wparam.0 == 0x8006 {
            with(|c| {
                if c.active != lparam.0 {
                    c.flashing.insert(lparam.0);
                }
            });
        }
        schedule(window);
        return LRESULT(0);
    }
    // Проводник перезапустился: его новая панель прячется заново.
    if message >= 0xC000 && message == CREATED.load(Ordering::Relaxed) {
        with(Context::reconcile_trays);
        return LRESULT(0);
    }
    DefWindowProcW(window, message, wparam, lparam)
}

/// Поток, который следит за окнами, пока панель включена.
pub struct Watch(Option<thread::JoinHandle<()>>);

impl Watch {
    /// `hiding` — держать панель Windows спрятанной; `retry` — её место занято
    /// другой программой, проверить снова.
    pub fn start(app: AppHandle, hiding: bool, retry: bool) -> Result<Self, String> {
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || unsafe {
            let class = w!("CorpaIsDockWatch");
            let instance = GetModuleHandleW(None).unwrap_or_default();
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            // Обычное окно, которое не показывается: служебному события не приходят.
            let window = match CreateWindowExW(
                WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None,
            ) {
                Ok(window) => window,
                Err(e) => return drop(ready.send(Err(e.to_string()))),
            };
            LISTENER.store(window.0 as isize, Ordering::Relaxed);
            let hook = RegisterWindowMessageW(w!("SHELLHOOK"));
            let created = RegisterWindowMessageW(w!("TaskbarCreated"));
            HOOK.store(hook, Ordering::Relaxed);
            CREATED.store(created, Ordering::Relaxed);
            // Иначе программы администратора до нас не достучатся.
            for message in [hook, created] {
                let _ = ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, None);
            }
            let _ = RegisterShellHookWindow(window);
            for (first, last) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            ] {
                // Снимаются сами вместе с потоком.
                SetWinEventHook(first, last, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
            CONTEXT.set(Some(Context {
                app,
                order: Vec::new(),
                owners: HashMap::new(),
                flashing: HashSet::new(),
                active: 0,
                last: None,
                keeper: hiding.then(Keeper::start),
                screens: screens(),
            }));
            with(Context::update);
            if hiding {
                SetTimer(Some(window), TIMER_KEEPER, KEEPER_INTERVAL_MS, None);
            }
            if retry {
                SetTimer(Some(window), TIMER_RIVAL, 10_000, None);
            }
            let _ = ready.send(Ok(()));
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
            CONTEXT.set(None);
        });
        match started.recv() {
            Ok(Ok(())) => Ok(Self(Some(thread))),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(crate::i18n::tr("Слежение за окнами не запустилось", "Window monitoring failed to start").into()),
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(window) = listener() {
            LISTENER.store(0, Ordering::Relaxed);
            unsafe {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(thread) = self.0.take() {
            let _ = thread.join();
        }
    }
}

/// Windows выпускает вперёд программу, с которой только что работали. Щелчок
/// достаётся процессу WebView2, поэтому нужен ещё и свой, пустой.
pub fn claim_foreground() {
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[nothing], size_of::<INPUT>() as i32) };
}

pub fn activate(window: HWND) {
    claim_foreground();
    unsafe {
        let was_away = IsIconic(window).as_bool();
        if was_away {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() || GetForegroundWindow() != window {
            thread::sleep(Duration::from_millis(30));
            if GetForegroundWindow() != window {
                SwitchToThisWindow(window, true);
            }
        }
        // Окно администратора чужую просьбу развернуться не слышит, а Windows — да.
        if was_away {
            thread::sleep(Duration::from_millis(60));
            if IsIconic(window).as_bool() {
                SwitchToThisWindow(window, true);
            }
        }
    }
}

/// Для значка из снимка трея доступен лишь процесс-владелец. Скрытое окно
/// программы может не входить в tasks(), но должно оставаться обычным окном с
/// заголовком. Окна таймеров, диалоги, служебные окна и другие рабочие столы не трогаем.
fn is_restore_target(style: u32, exstyle: u32, owned: bool, uncloaked: bool, title: &str, class: String) -> bool {
    let info = Facts {
        visible: true, // Окно как раз могло быть скрыто вместо сворачивания.
        cloaked: !uncloaked,
        owned,
        tool: exstyle & WS_EX_TOOLWINDOW.0 != 0,
        app_window: exstyle & WS_EX_APPWINDOW.0 != 0,
        no_activate: exstyle & WS_EX_NOACTIVATE.0 != 0,
        class,
        ..Default::default()
    };
    info.is_task() && !info.owned && !info.tool && !info.no_activate
        && style & WS_CHILD.0 == 0 && !title.trim().is_empty()
        && (info.app_window || style & WS_CAPTION.0 == WS_CAPTION.0)
}

fn can_restore(window: HWND, pid: u32) -> bool {
    unsafe {
        if !IsWindow(Some(window)).as_bool() || shell::pid_of(window) != pid {
            return false;
        }
        let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
        let exstyle = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let uncloaked = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4).is_ok()
            && cloaked == 0;
        is_restore_target(style, exstyle, GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            uncloaked, &title_of(window), class_of(window))
    }
}

fn only_window(mut windows: impl Iterator<Item = HWND>) -> Option<HWND> {
    let first = windows.next()?;
    windows.next().is_none().then_some(first)
}

/// Осторожный запасной путь: открыть уже существующее пользовательское окно,
/// не запускать EXE заново и не выбирать произвольно из нескольких окон.
pub fn restore_tray_window(pid: u32, birth: u64, exe: &str) -> bool {
    let same_process = || pid != 0 && birth != 0 && birth_stamp(pid) == Some(birth) && !exe.is_empty()
        && exe_path(pid).is_some_and(|path| path.eq_ignore_ascii_case(exe));
    if !same_process() {
        return false;
    }
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HWND>)).push(window);
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    if unsafe { EnumWindows(Some(add), LPARAM(&mut list as *mut _ as isize)) }.is_err() {
        return false;
    }
    let Some(window) = only_window(list.into_iter().filter(|w| can_restore(*w, pid))) else { return false };
    if !same_process() || !can_restore(window, pid) {
        return false;
    }
    unsafe {
        let show = if IsIconic(window).as_bool() {
            Some(SW_RESTORE)
        } else if !IsWindowVisible(window).as_bool() {
            Some(SW_SHOW)
        } else {
            None
        };
        if let Some(command) = show {
            if !ShowWindowAsync(window, command).as_bool() {
                return false;
            }
            // Не ждём зависшее окно; проверяем, что просьба действительно сработала.
            for _ in 0..10 {
                if IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        if !same_process() || !can_restore(window, pid)
            || !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return false;
        }
    }
    activate(window);
    unsafe {
        same_process() && shell::pid_of(window) == pid && IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool() && shell::pid_of(GetForegroundWindow()) == pid
    }
}

pub fn minimize(window: HWND) {
    unsafe {
        let _ = ShowWindowAsync(window, SW_MINIMIZE);
    }
}

pub fn close(window: HWND) {
    unsafe {
        let _ = PostMessageW(Some(window), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_tasks_cannot_be_ended() {
        let pid = if std::process::id() == 123 { 124 } else { 123 };
        assert!(can_end(pid, r"C:\Apps\notepad.exe"));
        assert!(!can_end(pid, r"C:\Windows\explorer.EXE"));
        assert!(!can_end(pid, r"C:\Windows\System32\LSASS.exe"));
        assert!(!can_end(pid, r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(!can_end(0, r"C:\Apps\notepad.exe"));
        assert!(!can_end(std::process::id(), r"C:\Apps\corpais.exe"));
        assert!(!can_end(pid, ""));
    }


    fn window() -> Facts {
        Facts { visible: true, class: "Notepad".into(), ..Default::default() }
    }

    #[test]
    fn tray_restore_excludes_service_windows() {
        let allowed = |style, exstyle, owned, uncloaked, title, class: &str| {
            is_restore_target(style, exstyle, owned, uncloaked, title, class.into())
        };
        let frame = WS_CAPTION.0;
        assert!(allowed(frame, 0, false, true, "qBittorrent", "QtWindow"));
        assert!(allowed(0, WS_EX_APPWINDOW.0, false, true, "App", "Custom"));
        assert!(!allowed(frame, 0, false, true, "", "QtWindow"));
        assert!(!allowed(0, 0, false, true, "Message window", "Internal"));
        assert!(!allowed(frame, WS_EX_TOOLWINDOW.0, false, true, "Tool", "QtWindow"));
        assert!(!allowed(frame, WS_EX_NOACTIVATE.0, false, true, "Tool", "QtWindow"));
        assert!(!allowed(frame, WS_EX_APPWINDOW.0, true, true, "Owned dialog", "QtWindow"));
        assert!(!allowed(frame, 0, false, false, "Other desktop", "QtWindow"));
        assert!(!allowed(frame | WS_CHILD.0, 0, false, true, "Child", "QtWindow"));
        assert!(!allowed(frame, 0, false, true, "Tray", "Shell_TrayWnd"));
    }

    #[test]
    fn tray_restore_requires_exactly_one_window() {
        let a = HWND(1usize as *mut _);
        let b = HWND(2usize as *mut _);
        assert_eq!(only_window([a].into_iter()), Some(a));
        assert_eq!(only_window([a, b].into_iter()), None);
        assert_eq!(only_window([].into_iter()), None);
    }

    #[test]
    fn buttons_follow_alt_tab() {
        assert!(window().is_task());
        assert!(!Facts { cloaked: true, ..window() }.is_task());
        assert!(!Facts { owned: true, ..window() }.is_task());
        assert!(Facts { owned: true, app_window: true, ..window() }.is_task());
        assert!(!Facts { no_activate: true, ..window() }.is_task());
        assert!(!Facts { class: "Progman".into(), ..window() }.is_task());
    }
}
