//! Фокус клавиатуры и вставка в окно пользователя (Linux).
//!
//! В X11 нажатие отправляется через XTest. В Wayland программам это запрещено:
//! остров просит разрешения у портала «удалённое управление» (спрашивает один
//! раз), а если портала нет, пробует wtype и ydotool.

use std::fs;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use ashpd::desktop::remote_desktop::{
    DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions,
};
use ashpd::desktop::{PersistMode, Session};
use tauri::{Manager, State, WebviewWindow};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};
use x11rb::protocol::xtest::ConnectionExt as _;

use crate::data::DataDir;
use crate::linux::{self, front::X11, island};

/// Окно X11, у которого остров забрал фокус. Слою Wayland помнить не нужно:
/// композитор сам возвращает клавиатуру.
#[derive(Default)]
pub struct Typing(Mutex<Option<u32>>);

fn activate(window: u32) {
    let Some(x) = X11::open() else { return };
    let Some(atom) = x.atom("_NET_ACTIVE_WINDOW") else { return };
    // 2 — просьба от инструмента пользователя: оконный менеджер её выполняет.
    let event = ClientMessageEvent::new(32, window, atom, [2, 0, 0, 0, 0]);
    let _ = x.connection.send_event(
        false,
        x.root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    );
    let _ = x.connection.flush();
}

fn restore(window: &WebviewWindow, typing: &Typing, give_back: bool) -> Result<(), String> {
    if island::layered() {
        return island::set_keyboard(window, false);
    }
    let previous = typing.0.lock().map_err(|e| e.to_string())?.take();
    if give_back && window.is_focused().unwrap_or(false) {
        if let Some(previous) = previous {
            activate(previous);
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
    give_back: bool,
    window: WebviewWindow,
    typing: State<'_, Typing>,
) -> Result<(), String> {
    if !on || !crate::settings::island_enabled(window.app_handle()) {
        return restore(&window, &typing, give_back);
    }
    if island::layered() {
        return island::set_keyboard(&window, true);
    }
    let own = island::xid(&window);
    let current = X11::open().and_then(|x| x.active_window());
    if current.is_some() && current != own {
        *typing.0.lock().map_err(|e| e.to_string())? = current;
    }
    window.set_focusable(true).map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    if !crate::settings::island_enabled(window.app_handle()) { restore(&window, &typing, true)?; }
    Ok(())
}

// Коды клавиш evdev.
const LEFT_CTRL: i32 = 29;
const V: i32 = 47;

fn paste_x11() -> Result<(), String> {
    let x = X11::open().ok_or(crate::i18n::tr("Нет связи с X11", "Cannot connect to X11"))?;
    // Коды X11 больше кодов evdev на 8.
    let send = |kind: u8, code: i32| {
        x.connection
            .xtest_fake_input(kind, (code + 8) as u8, 0, x.root, 0, 0, 0)
            .map(drop)
            .map_err(|e| e.to_string())
    };
    const PRESS: u8 = 2;
    const RELEASE: u8 = 3;
    send(PRESS, LEFT_CTRL)?;
    send(PRESS, V)?;
    send(RELEASE, V)?;
    send(RELEASE, LEFT_CTRL)?;
    x.connection.flush().map_err(|e| e.to_string())
}

struct Keyboard {
    proxy: RemoteDesktop,
    session: Session<RemoteDesktop>,
}

static KEYBOARD: tauri::async_runtime::Mutex<Option<Keyboard>> =
    tauri::async_runtime::Mutex::const_new(None);

async fn open_keyboard(token_file: std::path::PathBuf) -> ashpd::Result<Keyboard> {
    let proxy = RemoteDesktop::new().await?;
    let session = proxy.create_session(Default::default()).await?;
    let token = fs::read_to_string(&token_file).ok();
    proxy
        .select_devices(
            &session,
            SelectDevicesOptions::default()
                .set_devices(Some(DeviceType::KEYBOARD))
                .set_persist_mode(PersistMode::ExplicitlyRevoked)
                .set_restore_token(token.as_deref().map(str::trim)),
        )
        .await?
        .response()?;
    let selected = proxy.start(&session, None, Default::default()).await?.response()?;
    // По этому ключу портал в следующий раз не спрашивает.
    if let Some(token) = selected.restore_token() {
        let _ = fs::write(token_file, token);
    }
    Ok(Keyboard { proxy, session })
}

async fn press(keyboard: &Keyboard) -> ashpd::Result<()> {
    for (code, state) in [
        (LEFT_CTRL, KeyState::Pressed),
        (V, KeyState::Pressed),
        (V, KeyState::Released),
        (LEFT_CTRL, KeyState::Released),
    ] {
        keyboard
            .proxy
            .notify_keyboard_keycode(&keyboard.session, code, state, Default::default())
            .await?;
    }
    Ok(())
}

async fn paste_portal(token_file: std::path::PathBuf) -> ashpd::Result<()> {
    let mut slot = KEYBOARD.lock().await;
    if let Some(keyboard) = slot.as_ref() {
        if press(keyboard).await.is_ok() {
            return Ok(());
        }
        // Сеанс мог закрыться: открывается новый.
        *slot = None;
    }
    let keyboard = open_keyboard(token_file).await?;
    // Окно разрешения только что закрылось: фокус должен успеть вернуться.
    thread::sleep(Duration::from_millis(300));
    press(&keyboard).await?;
    *slot = Some(keyboard);
    Ok(())
}

fn paste_tool() -> Result<(), String> {
    if linux::has("wtype") {
        return linux::run("wtype", &["-M", "ctrl", "v", "-m", "ctrl"]);
    }
    if linux::has("ydotool") {
        return linux::run("ydotool", &["key", "29:1", "47:1", "47:0", "29:0"]);
    }
    Err(crate::i18n::tr("Текст в буфере. Вставить сам остров не смог: нажмите Ctrl+V", "Text is in the clipboard. The island could not paste it: press Ctrl+V").into())
}

/// Нажимает Ctrl+V в окне пользователя.
pub fn paste(window: &WebviewWindow, typing: &Typing) -> Result<(), String> {
    restore(window, typing, true)?;
    // Ещё не отпущенные клавиши сочетания исказили бы Ctrl+V.
    thread::sleep(Duration::from_millis(250));
    if !linux::wayland() {
        return paste_x11();
    }
    let token = window.state::<DataDir>().0.join("portal-keyboard.token");
    // Отдельный поток: вызвать могут и изнутри асинхронной команды.
    let portal = thread::spawn(move || tauri::async_runtime::block_on(paste_portal(token)))
        .join()
        .map_err(|_| crate::i18n::tr("Не удалось вставить", "Could not paste").to_string())?;
    portal.or_else(|error| {
        eprintln!("портал клавиатуры: {error}");
        paste_tool()
    })
}
