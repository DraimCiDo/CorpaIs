//! Свой Alt+Tab: окна проезжают живыми картинками, выбранное крупно посередине.
//! Устройство — из PixelPerch (MIT), см. THIRD_PARTY.md.
//!
//! Перехват клавиш живёт в своём потоке и только передаёт, что нажали. Окно
//! переключателя рисует карточки, а живые картинки поверх них — `pictures`.
//! Фокуса оно не берёт, кроме одного случая: см. `on_front`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LCONTROL, VK_LEFT, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, IsIconic, IsWindowVisible, PostThreadMessageW,
    SetForegroundWindow, SetWindowsHookExW, UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, MSG, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use super::{handle, keys, pictures, put, windows as list, Dock};

/// Что из настроек важно самому переключателю.
struct Options {
    /// Быстрое Alt+Tab только меняет окна: раньше этого ничего не показывается.
    delay: Duration,
    minimized: bool,
    own_screen: bool,
}

static OPTIONS: Mutex<Options> =
    Mutex::new(Options { delay: Duration::from_millis(90), minimized: true, own_screen: false });

fn show_after() -> Duration {
    OPTIONS.lock().map_or(Duration::from_millis(90), |o| o.delay)
}

/// Проверка, что Alt ещё держат: отпускание может потеряться на экране блокировки.
const WATCH: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Says {
    Next,
    Back,
    Close,
    Cancel,
    Done,
    /// Alt+Tab открыла сама Windows: переключатель занимает её место.
    Instead(i64),
    /// Щелчок по карточке.
    Pick(isize),
}

#[derive(Clone, Copy, Default)]
struct Held {
    alt: bool,
    shift: bool,
    /// Ctrl или Windows: это уже другое сочетание.
    other: bool,
}

#[derive(Debug, PartialEq)]
enum Does {
    Pass,
    PassAnd(Says),
    Take(Option<Says>),
}

/// Открыт ли переключатель и чьё нажатие забрали: отпускание тоже не должно дойти.
#[derive(Default)]
struct Keyboard {
    open: bool,
    down: Vec<u16>,
}

impl Keyboard {
    fn on_key(&mut self, key: VIRTUAL_KEY, up: bool, held: Held) -> Does {
        let alt = [VK_LMENU, VK_RMENU, VK_MENU].contains(&key);
        if up {
            if let Some(i) = self.down.iter().position(|k| *k == key.0) {
                self.down.remove(i);
                return Does::Take(None);
            }
            if alt && std::mem::take(&mut self.open) {
                return Does::PassAnd(Says::Done);
            }
            return Does::Pass;
        }
        self.open &= held.alt || alt;
        if !self.open {
            if key != VK_TAB || !held.alt || held.other {
                self.down.retain(|k| *k != key.0);
                return Does::Pass;
            }
            self.open = true;
        }
        let says = match key {
            VK_TAB if held.shift => Some(Says::Back),
            VK_TAB | VK_RIGHT | VK_DOWN => Some(Says::Next),
            VK_LEFT | VK_UP => Some(Says::Back),
            VK_DELETE => Some(Says::Close),
            VK_ESCAPE => {
                self.open = false;
                Some(Says::Cancel)
            }
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_LWIN | VK_RWIN => {
                return Does::Pass
            }
            _ if alt => return Does::Pass,
            // Буква с Alt открыла бы меню окна позади.
            _ => None,
        };
        if !self.down.contains(&key.0) {
            self.down.push(key.0);
        }
        Does::Take(says)
    }
}

thread_local! {
    static KEYBOARD: RefCell<Keyboard> = RefCell::default();
}
static SAYS: Mutex<Option<mpsc::Sender<Says>>> = Mutex::new(None);
/// Переключатель закрылся не с клавиатуры: перехват должен об этом узнать.
static CLOSED: AtomicBool = AtomicBool::new(false);

fn tell(says: Says) {
    if let Some(sender) = SAYS.lock().ok().and_then(|s| s.clone()) {
        let _ = sender.send(says);
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pressed = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if code < 0 || pressed.dwExtraInfo == keys::OWN {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let up = !matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let does = KEYBOARD.with_borrow_mut(|keyboard| {
        if CLOSED.swap(false, Ordering::Relaxed) {
            keyboard.open = false;
        }
        let key = VIRTUAL_KEY(pressed.vkCode as u16);
        // Остальные клавиши узнаются, только когда это может понадобиться.
        if !keyboard.open && keyboard.down.is_empty() && key != VK_TAB {
            return Does::Pass;
        }
        let held = Held {
            alt: pressed.flags.contains(LLKHF_ALTDOWN) || is_down(VK_MENU),
            shift: is_down(VK_SHIFT),
            other: is_down(VK_CONTROL) || is_down(VK_LWIN) || is_down(VK_RWIN),
        };
        keyboard.on_key(key, up, held)
    });
    match does {
        Does::Pass => {}
        Does::PassAnd(says) => tell(says),
        Does::Take(says) => {
            if let Some(says) = says {
                // Иначе окно, не видя Tab, сочло бы Alt нажатым ради своего меню,
                // а Alt+Shift — ради смены раскладки.
                keys::send(&[(keys::NOTHING, false), (keys::NOTHING, true)]);
                tell(says);
            }
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Над окном администратора Windows не отдаёт нажатия перехвату и открывает своё
/// переключение. Но оно принадлежит Проводнику, и над ним перехват снова слышит
/// всё: свой ряд встаёт на его место.
unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    const THEIRS: [&str; 2] = ["XamlExplorerHostIslandWindow", "MultitaskingViewFrame"];
    if !THEIRS.contains(&list::class_of(window).as_str()) {
        return;
    }
    // Так же выглядит Win+Tab, а Ctrl+Alt+Tab открывают, чтобы отпустить клавиши.
    if !is_down(VK_MENU) || is_down(VK_CONTROL) || is_down(VK_LWIN) || is_down(VK_RWIN) {
        return;
    }
    let first = KEYBOARD.with_borrow_mut(|keyboard| !std::mem::replace(&mut keyboard.open, true));
    if first {
        CLOSED.store(false, Ordering::Relaxed);
        tell(Says::Instead(if is_down(VK_SHIFT) { -1 } else { 1 }));
    }
}

/// Окно в списке переключателя.
#[derive(Clone, PartialEq, Serialize)]
pub struct Item {
    id: isize,
    title: String,
    app: String,
    exe: String,
    /// Отношение ширины к высоте; 0 — свёрнуто, живой картинки нет.
    ratio: f64,
}

#[derive(Clone, Default, Serialize)]
pub struct View {
    open: bool,
    windows: Vec<Item>,
    /// Сколько шагов сделано от первого окна, с направлением: выбранное — по
    /// остатку от числа окон.
    step: i64,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);
/// Показан ли переключатель.
pub fn is_open() -> bool {
    VIEW.lock().is_ok_and(|v| v.is_some())
}

fn item(window: HWND) -> Item {
    let (app, exe) = list::owner(window);
    Item { id: window.0 as isize, title: list::title_of(window), app, exe, ratio: pictures::ratio(window) }
}

fn chosen(step: i64, count: usize) -> usize {
    step.rem_euclid(count.max(1) as i64) as usize
}

struct Open {
    windows: Vec<isize>,
    /// Окно, с которого начали.
    front: Option<isize>,
    step: i64,
    since: Instant,
    shown: bool,
    /// Переключатель держит фокус: иначе клавиши ушли бы окну администратора.
    focused: bool,
}

struct Worker {
    app: AppHandle,
    open: Option<Open>,
}

impl Worker {
    fn run(mut self, said: mpsc::Receiver<Says>) {
        loop {
            let wait = match &self.open {
                None => None,
                Some(open) if !open.shown => Some(show_after().saturating_sub(open.since.elapsed())),
                Some(_) => Some(WATCH),
            };
            let says = match wait {
                None => said.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
                Some(wait) => said.recv_timeout(wait),
            };
            match says {
                Ok(says) => self.on(says),
                Err(mpsc::RecvTimeoutError::Timeout) => self.tick(),
                Err(mpsc::RecvTimeoutError::Disconnected) => return self.hide(),
            }
        }
    }

    fn on(&mut self, says: Says) {
        match says {
            Says::Next => self.go(1),
            Says::Back => self.go(-1),
            Says::Instead(by) => {
                if self.open.is_none() {
                    self.go(by);
                    self.reveal(true);
                }
            }
            Says::Cancel => {
                let back = self.open.as_ref().filter(|o| o.focused).and_then(|o| o.front);
                self.finish(back);
            }
            Says::Done => {
                let window = self.open.as_ref().and_then(|o| o.windows.get(chosen(o.step, o.windows.len())).copied());
                self.finish(window);
            }
            Says::Pick(window) => {
                CLOSED.store(true, Ordering::Relaxed);
                self.finish(Some(window));
            }
            Says::Close => {
                if let Some(open) = &self.open {
                    if let Some(window) = open.windows.get(chosen(open.step, open.windows.len())) {
                        list::close(HWND(*window as *mut _));
                    }
                }
            }
        }
    }

    fn go(&mut self, by: i64) {
        if let Some(open) = &mut self.open {
            open.step += by;
            if open.shown {
                self.report();
            }
            return;
        }
        let mut all = list::tasks();
        let first = all.first().map(|w| w.0 as isize);
        if let Ok(options) = OPTIONS.lock() {
            let screen = |w: HWND| unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY) };
            let here = screen(unsafe { GetForegroundWindow() });
            all.retain(|w| {
                Some(w.0 as isize) == first
                    || ((options.minimized || !unsafe { IsIconic(*w) }.as_bool())
                        && (!options.own_screen || screen(*w) == here))
            });
        }
        let windows: Vec<isize> = all.iter().map(|w| w.0 as isize).collect();
        // Первым стоит нынешнее окно; если впереди рабочий стол, начинать с него незачем.
        let front = unsafe { GetForegroundWindow() };
        let started = first == Some(front.0 as isize) || list::class_of(front).starts_with("Xaml");
        let step = if by > 0 && !started { 0 } else { by };
        self.open = Some(Open { windows, front: first, step, since: Instant::now(), shown: false, focused: false });
    }

    fn tick(&mut self) {
        let Some(open) = &mut self.open else { return };
        if !is_down(VK_MENU) {
            CLOSED.store(true, Ordering::Relaxed);
            return self.on(Says::Done);
        }
        if !open.shown {
            return self.reveal(false);
        }
        // Закрытое окно уходит из ряда, выбор остаётся на том же месте.
        let alive = list::tasks();
        let before = open.windows.len();
        let at = chosen(open.step, before);
        open.windows.retain(|id| alive.iter().any(|w| w.0 as isize == *id));
        if open.windows.len() != before {
            open.step = at.min(open.windows.len().saturating_sub(1)) as i64;
            self.report();
        }
    }

    fn reveal(&mut self, focused: bool) {
        if let Some(open) = &mut self.open {
            open.shown = true;
            open.focused = focused;
        }
        self.show(focused);
    }

    /// Рассказывает странице, что показывать.
    fn report(&self) {
        let Some(open) = &self.open else { return };
        let Ok(mut view) = VIEW.lock() else { return };
        let known = view.take().map(|v| v.windows).unwrap_or_default();
        let windows = open
            .windows
            .iter()
            .map(|id| known.iter().find(|i| i.id == *id).cloned().unwrap_or_else(|| item(HWND(*id as *mut _))))
            .collect();
        let next = View { open: true, windows, step: open.step };
        let _ = self.app.emit("switcher", &next);
        *view = Some(next);
    }

    fn show(&self, focused: bool) {
        let Some(window) = self.app.get_webview_window("switcher") else { return };
        let Some(own) = handle(&window) else { return };
        let monitor = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) }.0 as isize;
        let screens = list::screens();
        let Some(screen) = screens.iter().find(|s| s.handle == monitor).or(screens.first()) else { return };
        // Прошлые заголовки и размеры не годятся.
        if let Ok(mut view) = VIEW.lock() {
            *view = None;
        }
        self.report();
        // Дважды: переход на монитор с другим масштабом меняет размер окна.
        put(own, screen.rect);
        put(own, screen.rect);
        let _ = window.show();
        if focused {
            // Показывает окно поток событий: фокус берётся, когда оно уже видно.
            for _ in 0..40 {
                if unsafe { IsWindowVisible(own) }.as_bool() {
                    break;
                }
                thread::sleep(Duration::from_millis(4));
            }
            list::claim_foreground();
            let _ = unsafe { SetForegroundWindow(own) };
        }
    }

    fn hide(&mut self) {
        let Some(open) = self.open.take() else { return };
        if !open.shown {
            return;
        }
        if let Ok(mut view) = VIEW.lock() {
            *view = None;
        }
        if let Some(window) = self.app.get_webview_window("switcher") {
            let _ = window.hide();
            if let Some(own) = handle(&window) {
                pictures::forget(own.0 as isize);
            }
        }
        let _ = self.app.emit("switcher", View::default());
    }

    fn finish(&mut self, window: Option<isize>) {
        // Сначала нужное окно, потом убирается ряд: рабочий стол между ними не мелькнёт.
        if let Some(window) = window {
            list::activate(HWND(window as *mut _));
        }
        self.hide();
    }
}

/// Перехват Alt+Tab. Отпустить его — вернуть Alt+Tab самой Windows.
struct Switcher(u32);

impl Drop for Switcher {
    fn drop(&mut self) {
        if let Ok(mut says) = SAYS.lock() {
            *says = None;
        }
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

static SWITCHER: Mutex<Option<Switcher>> = Mutex::new(None);

fn start(app: &AppHandle) -> Result<Switcher, String> {
    // Окно готовится заранее: по нажатию оно должно появиться сразу.
    if app.get_webview_window("switcher").is_none() {
        super::overlay(app, "switcher", crate::i18n::tr("CorpaIs — окна", "CorpaIs — Windows")).map_err(|e| e.to_string())?;
    }
    let (sender, said) = mpsc::channel();
    *SAYS.lock().map_err(|e| e.to_string())? = Some(sender);
    let worker = Worker { app: app.clone(), open: None };
    thread::spawn(move || worker.run(said));
    let (ready, started) = mpsc::channel();
    thread::spawn(move || unsafe {
        // Игра занимает весь процессор, а ответа Windows ждёт недолго.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let Ok(installed) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else {
            let _ = ready.send(None);
            return;
        };
        let _ = ready.send(Some(GetCurrentThreadId()));
        // Снимается само вместе с потоком.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(installed);
    });
    started.recv().ok().flatten().map(Switcher).ok_or(crate::i18n::tr("Windows не отдала Alt+Tab", "Windows did not pass through Alt+Tab").into())
}

/// Приводит переключатель к настройке.
pub fn apply(app: &AppHandle, dock: &Dock) -> Result<(), String> {
    let on = dock.alt_tab;
    if let Ok(mut options) = OPTIONS.lock() {
        *options = Options {
            delay: Duration::from_millis(dock.alt_delay.into()),
            minimized: dock.alt_minimized,
            own_screen: dock.alt_own_screen,
        };
    }
    let mut switcher = SWITCHER.lock().map_err(|e| e.to_string())?;
    if on && switcher.is_none() {
        *switcher = Some(start(app)?);
    } else if !on && switcher.take().is_some() {
        if let Some(window) = app.get_webview_window("switcher") {
            let _ = window.destroy();
        }
    }
    Ok(())
}

/// Перед выходом: ждать никого нельзя.
pub fn stop() {
    if let Ok(mut switcher) = SWITCHER.try_lock() {
        *switcher = None;
    }
}

/// Что показывать странице, которая только загрузилась.
#[tauri::command(async)]
pub fn switcher_view() -> View {
    VIEW.lock().ok().and_then(|v| v.clone()).unwrap_or_default()
}

/// Мышью: щелчок по карточке, крестик и колесо.
#[tauri::command(async)]
pub fn switcher_mouse(action: String, id: isize) {
    match action.as_str() {
        "pick" => tell(Says::Pick(id)),
        "close" => list::close(HWND(id as *mut _)),
        "next" => tell(Says::Next),
        "back" => tell(Says::Back),
        _ => {
            CLOSED.store(true, Ordering::Relaxed);
            tell(Says::Cancel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALT: Held = Held { alt: true, shift: false, other: false };

    #[test]
    fn tab_opens_only_with_alt_alone() {
        let mut keyboard = Keyboard::default();
        assert_eq!(keyboard.on_key(VK_TAB, false, Held::default()), Does::Pass);
        assert_eq!(keyboard.on_key(VK_TAB, false, Held { other: true, ..ALT }), Does::Pass);
        assert_eq!(keyboard.on_key(VK_TAB, false, ALT), Does::Take(Some(Says::Next)));
        assert_eq!(keyboard.on_key(VK_TAB, true, ALT), Does::Take(None));
        assert_eq!(keyboard.on_key(VK_TAB, false, Held { shift: true, ..ALT }), Does::Take(Some(Says::Back)));
        assert_eq!(keyboard.on_key(VK_LMENU, true, Held::default()), Does::PassAnd(Says::Done));
        // Второе отпускание уже ничего не выбирает.
        assert_eq!(keyboard.on_key(VK_LMENU, true, Held::default()), Does::Pass);
    }

    #[test]
    fn escape_leaves_and_a_lost_alt_closes() {
        let mut keyboard = Keyboard::default();
        keyboard.on_key(VK_TAB, false, ALT);
        assert_eq!(keyboard.on_key(VK_ESCAPE, false, ALT), Does::Take(Some(Says::Cancel)));
        assert_eq!(keyboard.on_key(VK_ESCAPE, true, ALT), Does::Take(None));
        keyboard.on_key(VK_TAB, false, ALT);
        // Alt отпустили там, где перехват не слышит: дальше клавиши обычные.
        assert_eq!(keyboard.on_key(VK_DELETE, false, Held::default()), Does::Pass);
    }

    #[test]
    fn steps_go_round() {
        assert_eq!(chosen(-1, 4), 3);
        assert_eq!(chosen(5, 4), 1);
        assert_eq!(chosen(1, 0), 0);
    }
}
