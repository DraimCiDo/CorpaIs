//! Клавиша Windows открывает свой Пуск, Win+S — свой Поиск, Win+цифра — программу
//! с панели. Остальные сочетания с Win достаются Windows как обычно.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, OnceLock};
use std::thread;

use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

/// Метка своих нажатий: их обработчик пропускает.
pub const OWN: usize = 0x434F_5250;
/// Клавиша, которой нет: Windows видит, что с Win нажали ещё что-то, и Пуск не открывает.
pub const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

static HELD: AtomicBool = AtomicBool::new(false);
static ALONE: AtomicBool = AtomicBool::new(false);
static START: AtomicBool = AtomicBool::new(false);
static SEARCH: AtomicBool = AtomicBool::new(false);
/// Клавиша, нажатие которой забрали: отпускание тоже не должно дойти.
static TAKEN: AtomicU32 = AtomicU32::new(0);
static ACTIONS: OnceLock<mpsc::Sender<String>> = OnceLock::new();

fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    let extended = if code == VK_LWIN || code == VK_RWIN { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: extended | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                dwExtraInfo: OWN,
                ..Default::default()
            },
        },
    }
}

pub fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let list: Vec<INPUT> = keys.iter().map(|(code, up)| key(*code, *up)).collect();
    unsafe { SendInput(&list, size_of::<INPUT>() as i32) };
}

/// Нажимает сочетание с клавишей Windows за человека.
pub fn with_win(code: u16) {
    let code = VIRTUAL_KEY(code);
    send(&[(VK_LWIN, false), (code, false), (code, true), (VK_LWIN, true)]);
}

/// Клавиша Windows сама по себе: открывает системный Пуск.
pub fn win() {
    send(&[(VK_LWIN, false), (VK_LWIN, true)]);
}

fn act(action: &str) {
    if let Some(sender) = ACTIONS.get() {
        let _ = sender.send(action.into());
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pressed = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if code < 0 || pressed.dwExtraInfo == OWN {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let this = VIRTUAL_KEY(pressed.vkCode as u16);
    if this == VK_LWIN || this == VK_RWIN {
        if down {
            if !HELD.swap(true, Ordering::Relaxed) {
                ALONE.store(true, Ordering::Relaxed);
            }
        } else {
            HELD.store(false, Ordering::Relaxed);
            if ALONE.swap(false, Ordering::Relaxed) && START.load(Ordering::Relaxed) {
                // Отпускание повторяется следом за пустым нажатием.
                send(&[(NOTHING, false), (NOTHING, true), (this, true)]);
                act("start");
                return LRESULT(1);
            }
        }
    } else if down {
        let alone = ALONE.swap(false, Ordering::Relaxed);
        if HELD.load(Ordering::Relaxed) {
            let digit = (0x31..=0x39).contains(&this.0);
            let search = this.0 == u16::from(b'S') && SEARCH.load(Ordering::Relaxed);
            // Win+Shift+S и подобные — чужие: Shift уже нажали до буквы.
            if (alone || TAKEN.load(Ordering::Relaxed) == pressed.vkCode) && (digit || search) {
                if TAKEN.swap(pressed.vkCode, Ordering::Relaxed) != pressed.vkCode {
                    send(&[(NOTHING, false), (NOTHING, true)]);
                    act(&if digit { format!("number:{}", this.0 - 0x31) } else { "search".into() });
                }
                return LRESULT(1);
            }
        }
    } else if TAKEN.compare_exchange(pressed.vkCode, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        return LRESULT(1);
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Перехват, пока он нужен; без панели его нет вовсе.
pub struct Keys(u32);

impl Keys {
    pub fn start(app: &AppHandle) -> Option<Self> {
        ACTIONS.get_or_init(|| {
            let (sender, actions) = mpsc::channel::<String>();
            let app = app.clone();
            thread::spawn(move || {
                for action in actions {
                    let _ = app.emit("dock-key", action);
                }
            });
            sender
        });
        let (ready, started) = mpsc::channel();
        thread::spawn(move || unsafe {
            let Ok(installed) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else {
                let _ = ready.send(0);
                return;
            };
            let _ = ready.send(GetCurrentThreadId());
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(installed);
        });
        started.recv().ok().filter(|id| *id != 0).map(Self)
    }

    pub fn set(&self, start: bool, search: bool) {
        START.store(start, Ordering::Relaxed);
        SEARCH.store(search, Ordering::Relaxed);
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        HELD.store(false, Ordering::Relaxed);
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
