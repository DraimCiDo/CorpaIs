//! Клавиши громкости. Пока остров сам показывает громкость вместо Windows, он
//! забирает эти три клавиши и меняет звук сам: тогда системная полоска не
//! появляется. Остальные клавиши проходят дальше нетронутыми.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::thread;

use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::audio;

static ENABLED: AtomicBool = AtomicBool::new(false);
static PRESSED: OnceLock<Sender<Key>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Mute,
}

fn volume_key(code: VIRTUAL_KEY) -> Option<Key> {
    match code {
        VK_VOLUME_UP => Some(Key::Up),
        VK_VOLUME_DOWN => Some(Key::Down),
        VK_VOLUME_MUTE => Some(Key::Mute),
        _ => None,
    }
}

/// Что станет со звуком, как это делает Windows: шаг 2 %, а клавиши громкости
/// заодно включают выключенный звук.
pub fn next(level: u8, muted: bool, key: Key) -> (u8, bool) {
    // Сначала к чётному значению: так шаги совпадают с системными.
    let even = level.min(100) / 2 * 2;
    match key {
        Key::Up => ((even + 2).min(100), false),
        Key::Down => (if level > even { even } else { even.saturating_sub(2) }, false),
        Key::Mute => (level, !muted),
    }
}

/// Перехватывать ли клавиши. Выключено — их, как обычно, получает Windows.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && ENABLED.load(Ordering::Relaxed) {
        let pressed = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if let Some(key) = volume_key(VIRTUAL_KEY(pressed.vkCode as u16)) {
            if matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                // Обработчик обязан вернуться сразу: звук меняется в другом потоке.
                if let Some(sender) = PRESSED.get() {
                    let _ = sender.send(key);
                }
            }
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn watch(app: AppHandle) {
    let (sender, keys) = channel();
    if PRESSED.set(sender).is_err() {
        return;
    }
    thread::spawn(move || {
        for key in keys {
            match audio::press(key) {
                Ok(volume) => {
                    let _ = app.emit("volume-key", volume);
                }
                // Звук поменять не вышло: пусть клавиши снова работают сами.
                Err(_) => set_enabled(false),
            }
        }
    });
    // Хуку нужен свой поток с очередью сообщений.
    thread::spawn(|| unsafe {
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).is_err() {
            return;
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_like_windows() {
        assert_eq!(next(50, false, Key::Up), (52, false));
        assert_eq!(next(99, true, Key::Up), (100, false));
        assert_eq!(next(100, false, Key::Up), (100, false));
        assert_eq!(next(51, false, Key::Down), (50, false));
        assert_eq!(next(1, false, Key::Down), (0, false));
        assert_eq!(next(0, false, Key::Down), (0, false));
        assert_eq!(next(40, false, Key::Mute), (40, true));
        assert_eq!(next(40, true, Key::Mute), (40, false));
    }

    #[test]
    fn takes_only_volume_keys() {
        assert_eq!(volume_key(VK_VOLUME_MUTE), Some(Key::Mute));
        assert_eq!(volume_key(VIRTUAL_KEY(0x41)), None);
    }
}
