//! Фокус клавиатуры и вставка в окно пользователя.
//!
//! Остров не берёт фокус сам. Он получает его только на время ввода в своё поле
//! и затем возвращает окну, в котором человек работал.

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tauri::{Manager, State, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

/// Окно, у которого остров забрал фокус.
#[derive(Default)]
pub struct Typing(Mutex<Option<isize>>);

fn own_handle(window: &WebviewWindow) -> Result<isize, String> {
    window
        .hwnd()
        .map(|h| h.0 as isize)
        .map_err(|e| e.to_string())
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

fn restore(window: &WebviewWindow, typing: &Typing, give_back: bool) -> Result<(), String> {
    let previous = typing.0.lock().map_err(|e| e.to_string())?.take();
    // Если человек уже сам ушёл в другое окно, его выбор не перебивается.
    if give_back && foreground() == own_handle(window)? {
        if let Some(previous) = previous {
            unsafe {
                let _ = SetForegroundWindow(HWND(previous as *mut _));
            }
        }
    }
    window.set_focusable(false).map_err(|e| e.to_string())
}

/// Disabling the island must immediately return keyboard focus to the prior app.
pub fn release_island_typing(window: &WebviewWindow) -> Result<(), String> {
    restore(window, &window.state::<Typing>(), true)
}

#[tauri::command(async)]
pub fn set_typing(
    on: bool,
    // `false`, когда только что запущена программа: фокус достанется ей.
    give_back: bool,
    window: WebviewWindow,
    typing: State<'_, Typing>,
) -> Result<(), String> {
    if !on || !crate::settings::island_enabled(window.app_handle()) {
        return restore(&window, &typing, give_back);
    }
    let current = foreground();
    if current != own_handle(&window)? {
        *typing.0.lock().map_err(|e| e.to_string())? = Some(current);
    }
    window.set_focusable(true).map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    if !crate::settings::island_enabled(window.app_handle()) { restore(&window, &typing, true)?; }
    Ok(())
}

/// Нажимает Ctrl+V в окне пользователя.
pub fn paste(window: &WebviewWindow, typing: &Typing) -> Result<(), String> {
    if foreground() == own_handle(window)? {
        restore(window, typing, true)?;
        thread::sleep(Duration::from_millis(80));
        if foreground() == own_handle(window)? {
            return Err(crate::i18n::tr("Некуда вставить: нет окна для вставки", "Cannot paste: no target window").into());
        }
    }
    let key = |code: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [
        key(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(crate::i18n::tr("Windows не приняла нажатие", "Windows did not accept the keystroke").into());
    }
    Ok(())
}
