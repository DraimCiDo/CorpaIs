//! Панель задач Windows: спрятать, пока работает своя, и вернуть как была.
//!
//! Прежнее состояние пишется в файл-отметку до того, как что-то меняется. По
//! ней панель возвращают и обычный выход, и сторож (вторая копия программы),
//! если CorpaIs завершился аварийно, и следующий запуск.
//!
//! Устройство и порядок действий взяты у PixelPerch (MIT), см. THIRD_PARTY.md.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetAncestor, GetShellWindow, GetSystemMetrics, GetWindowThreadProcessId, IsWindowVisible,
    ShowWindow, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, GA_ROOT, OBJID_WINDOW, SM_SHUTTINGDOWN,
    SW_HIDE, SW_SHOWNA, WINEVENT_OUTOFCONTEXT,
};

use super::windows::class_of;

const MARKER: &str = "taskbar-hidden.txt";

pub fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

fn all(class: PCWSTR) -> Vec<HWND> {
    let mut found = Vec::new();
    let mut after = None;
    while let Ok(window) = unsafe { FindWindowExW(None, after, class, None) } {
        if window.is_invalid() {
            break;
        }
        found.push(window);
        after = Some(window);
    }
    found
}

fn explorer_pid() -> u32 {
    pid_of(unsafe { GetShellWindow() })
}

/// Панели самой Windows: главная и на остальных мониторах.
fn trays() -> Vec<HWND> {
    let explorer = explorer_pid();
    let mut found = all(w!("Shell_TrayWnd"));
    found.extend(all(w!("Shell_SecondaryTrayWnd")));
    found.retain(|h| explorer != 0 && pid_of(*h) == explorer);
    found
}

pub fn main_tray() -> Option<HWND> {
    let explorer = explorer_pid();
    all(w!("Shell_TrayWnd")).into_iter().find(|h| explorer != 0 && pid_of(*h) == explorer)
}

/// Программа, которая уже заменила панель задач собой: две замены сразу не работают.
pub fn rival() -> Option<String> {
    let (explorer, own) = (explorer_pid(), std::process::id());
    all(w!("Shell_TrayWnd"))
        .into_iter()
        .map(pid_of)
        .find(|pid| explorer != 0 && *pid != explorer && *pid != own)
        .map(crate::island::process_name)
}

fn bar(window: HWND, lparam: isize) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        lParam: LPARAM(lparam),
        ..Default::default()
    }
}

fn auto_hide(tray: HWND) -> bool {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut bar(tray, 0)) as u32 & ABS_AUTOHIDE != 0 }
}

fn set_auto_hide(tray: HWND, on: bool) {
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut bar(tray, if on { ABS_AUTOHIDE as isize } else { 0 })) };
}

fn marker(dir: &Path) -> PathBuf {
    dir.join(MARKER)
}

/// Что было до нас. Испорченная отметка всё равно значит, что панель спрятана.
fn read(dir: &Path) -> Option<bool> {
    fs::read_to_string(marker(dir)).ok().map(|text| text.trim() == "autohide=1")
}

pub fn hide(dir: &Path) -> Result<(), String> {
    let tray = main_tray().ok_or(crate::i18n::tr("Панель задач Windows не найдена", "Windows taskbar not found"))?;
    // Прежняя отметка остаётся: иначе за исходное сойдёт уже наше автоскрытие.
    if read(dir).is_none() {
        let text = format!("autohide={}", u8::from(auto_hide(tray)));
        fs::write(marker(dir), text).map_err(|e| e.to_string())?;
    }
    // Автоскрытие освобождает полосу экрана, которую панель держала за собой.
    set_auto_hide(tray, true);
    hide_again();
    Ok(())
}

fn hide_again() {
    for tray in trays() {
        hide_visible_tray(tray);
    }
}

/// Возвращает панель Windows, если её прятали мы.
pub fn restore(dir: &Path) {
    let Some(was) = read(dir) else { return };
    for tray in trays() {
        unsafe {
            let _ = ShowWindow(tray, SW_SHOWNA);
        }
    }
    if let Some(tray) = main_tray() {
        set_auto_hide(tray, was);
        let _ = fs::remove_file(marker(dir));
    }
}

// Панель с автоскрытием может выехать с края, переместив уже видимое окно.
// Слушаем два отдельных события, а не весь диапазон между ними.
const REVEAL_EVENTS: [u32; 2] = [EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE];

struct Hook(HWINEVENTHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { let _ = UnhookWinEvent(self.0); }
    }
}

struct Hooks<H> {
    pid: u32,
    slots: [Option<H>; 2],
}

impl<H> Hooks<H> {
    fn new() -> Self {
        Self { pid: 0, slots: [None, None] }
    }

    fn bind(&mut self, pid: u32, mut install: impl FnMut(u32, u32) -> Option<H>) {
        if self.pid != pid {
            self.slots = [None, None]; // Снять подписки старого процесса до установки новых.
            self.pid = pid;
        }
        if pid == 0 { return; } // Ноль означал бы события всей системы.
        for (slot, event) in self.slots.iter_mut().zip(REVEAL_EVENTS) {
            if slot.is_none() {
                *slot = install(pid, event);
            }
        }
    }
}

/// Сам Keeper означает, что CorpaIs заменяет панель. Отказ одного хука
/// (например, во время перезапуска Explorer) не должен выключить этот режим.
pub struct Keeper(Hooks<Hook>);

impl Keeper {
    /// Вызывать только в потоке наблюдателя с очередью сообщений.
    pub fn start() -> Self {
        let mut keeper = Self(Hooks::new());
        keeper.reconcile();
        keeper
    }

    pub fn reconcile(&mut self) {
        self.0.bind(explorer_pid(), |pid, event| {
            let hook = unsafe {
                SetWinEventHook(event, event, None, Some(revealed), pid, 0, WINEVENT_OUTOFCONTEXT)
            };
            (!hook.is_invalid()).then(|| Hook(hook))
        });
        // Сразу после подписки закрываем промежуток между hide и запуском Watch.
        // Позднее так же подбираем новые панели и пропущенные события.
        hide_again();
    }
}

fn reveal_event(event: u32, object: i32, child: i32) -> bool {
    REVEAL_EVENTS.contains(&event) && object == OBJID_WINDOW.0 && child == 0
}

fn native_class(name: &str) -> bool {
    matches!(name, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

fn hide_visible_tray(window: HWND) {
    unsafe {
        // Проверяем текущее окно заново: событие может стоять в очереди после
        // замены HWND. Не трогаем одноимённый прокси CorpaIs или чужой док.
        if window.is_invalid() || !IsWindowVisible(window).as_bool()
            || !native_class(&class_of(window)) || GetAncestor(window, GA_ROOT) != window {
            return;
        }
        let explorer = explorer_pid();
        if explorer != 0 && pid_of(window) == explorer {
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

unsafe extern "system" fn revealed(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if reveal_event(event, object, child) {
        hide_visible_tray(window);
    }
}

/// Сторож: ждёт конца программы и возвращает панель, если та осталась спрятанной.
pub struct Watchdog(Child);

impl Watchdog {
    pub fn start(dir: &Path) -> Option<Self> {
        Command::new(std::env::current_exe().ok()?)
            .arg("--watchdog")
            .arg(std::process::id().to_string())
            .arg(dir)
            .spawn()
            .ok()
            .map(Self)
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Запуск в роли сторожа. `true` — это был он, окна открывать не нужно.
pub fn handle_watchdog_call() -> bool {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.get(1).is_none_or(|a| a != "--watchdog") {
        return false;
    }
    let (Some(pid), Some(dir)) = (args.get(2).and_then(|p| p.to_str()?.parse().ok()), args.get(3)) else {
        return true;
    };
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, INFINITE);
            let _ = CloseHandle(process);
        }
        // При выключении компьютера мелькать панелью незачем.
        if GetSystemMetrics(SM_SHUTTINGDOWN) == 0 {
            restore(Path::new(dir));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_reveal_only_matches_top_level_window_events() {
        for event in [EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE] {
            assert!(reveal_event(event, OBJID_WINDOW.0, 0));
            assert!(!reveal_event(event, OBJID_WINDOW.0, 1));
            assert!(!reveal_event(event, -4, 0)); // OBJID_CLIENT
        }
        assert!(!reveal_event(windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_HIDE, OBJID_WINDOW.0, 0));
        assert!(native_class("Shell_TrayWnd"));
        assert!(native_class("Shell_SecondaryTrayWnd"));
        assert!(!native_class("NotifyIconOverflowWindow"));
        assert!(!native_class("Progman"));
    }

    #[test]
    fn keep_working_hook_retry_missing_and_rebind_after_restart() {
        let mut hooks = Hooks::new();
        hooks.bind(0, |_, _| panic!("never install a desktop-wide hook"));
        hooks.bind(10, |_, event| (event == EVENT_OBJECT_SHOW).then_some((10, event)));
        hooks.bind(10, |pid, event| {
            assert_eq!(event, EVENT_OBJECT_LOCATIONCHANGE);
            Some((pid, event))
        });
        hooks.bind(10, |_, _| panic!("both hooks already installed"));
        hooks.bind(0, |_, _| panic!("Explorer has not restarted yet"));
        assert_eq!(hooks.slots, [None, None]);
        hooks.bind(20, |pid, event| Some((pid, event)));
        assert_eq!(hooks.slots, REVEAL_EVENTS.map(|event| Some((20, event))));
        // Прямой перезапуск, без вызова с промежуточным нулевым pid.
        hooks.bind(30, |pid, event| Some((pid, event)));
        assert_eq!(hooks.slots, REVEAL_EVENTS.map(|event| Some((30, event))));
    }

    #[test]
    fn a_broken_marker_still_means_hidden() {
        let dir = std::env::temp_dir().join(format!("corpais-marker-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), None);
        fs::write(marker(&dir), "autohide=1\n").unwrap();
        assert_eq!(read(&dir), Some(true));
        fs::write(marker(&dir), "??").unwrap();
        assert_eq!(read(&dir), Some(false));
        fs::remove_dir_all(&dir).unwrap();
    }
}
