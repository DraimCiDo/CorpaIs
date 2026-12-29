//! Значки рядом с часами. Программы шлют их первому окну класса `Shell_TrayWnd`.
//! Пока работает своя панель, первым стоит наше: значок запоминается, а само
//! сообщение уходит дальше, панели Windows, — у неё всё остаётся как было.
//!
//! Разбор сообщений и правила — из PixelPerch (MIT), см. THIRD_PARTY.md.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use super::{icons, shell, windows::{claim_foreground, exe_path}};
use crate::image;

const SIGNATURE: u32 = 0x3475_3423;
const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SET_FOCUS: u32 = 3;
const SET_VERSION: u32 = 4;
const HAS_MESSAGE: u32 = 0x1;
const HAS_ICON: u32 = 0x2;
const HAS_TIP: u32 = 0x4;
const HAS_STATE: u32 = 0x8;
const HAS_GUID: u32 = 0x20;
const HIDDEN: u32 = 0x1;

/// Одно обращение программы к значку.
#[derive(Clone, Debug, Default, PartialEq)]
struct Message {
    op: u32,
    flags: u32,
    window: u32,
    uid: u32,
    callback: u32,
    icon: u32,
    tip: String,
    state: u32,
    state_mask: u32,
    version: u32,
    guid: Option<u128>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u128_at(bytes: &[u8], at: usize) -> Option<u128> {
    Some(u128::from_le_bytes(bytes.get(at..at + 16)?.try_into().ok()?))
}

/// Подпись, действие и `NOTIFYICONDATAW` в 32-битном виде.
fn parse(bytes: &[u8]) -> Option<Message> {
    if u32_at(bytes, 0)? != SIGNATURE {
        return None;
    }
    let op = u32_at(bytes, 4)?;
    let block = bytes.get(8..)?;
    // Только то, что покрывают и заявленный размер, и сами данные.
    let data = &block[..(u32_at(block, 0)? as usize).min(block.len())];
    if data.len() < 24 {
        return None;
    }
    let field = |at| u32_at(data, at).unwrap_or(0);
    let flags = field(12);
    let tip: Vec<u16> = data
        .get(24..)
        .unwrap_or_default()
        .chunks_exact(2)
        .take(128)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|c| *c != 0)
        .collect();
    Some(Message {
        op,
        flags,
        window: field(4),
        uid: field(8),
        callback: field(16),
        icon: field(20),
        tip: String::from_utf16_lossy(&tip),
        state: field(280),
        state_mask: field(284),
        version: field(800),
        guid: if flags & HAS_GUID != 0 { u128_at(data, 936) } else { None },
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Id {
    Guid(u128),
    Window(u32, u32),
}

impl Message {
    fn id(&self) -> Id {
        self.guid.map_or(Id::Window(self.window, self.uid), Id::Guid)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Icon {
    id: Id,
    window: u32,
    uid: u32,
    callback: u32,
    picture: Option<String>,
    tip: String,
    hidden: bool,
    version: u32,
    exe: String,
}

impl Icon {
    /// По чему значок узнаётся в настройках: окно у программы каждый раз новое.
    fn key(&self) -> String {
        match self.id {
            Id::Guid(guid) => format!("{guid:032x}"),
            Id::Window(..) => {
                format!("{}|{}", self.exe.rsplit('\\').next().unwrap_or_default().to_lowercase(), self.uid)
            }
        }
    }
}

#[derive(Default)]
struct Icons(Vec<Icon>);

impl Icons {
    /// Возвращает, приняла бы Windows такое обращение и изменилось ли видимое.
    fn apply(&mut self, m: &Message, picture: Option<String>, exe: impl FnOnce() -> String) -> (bool, bool) {
        let id = m.id();
        let at = self.0.iter().position(|i| i.id == id);
        match (m.op, at) {
            (ADD, None) => {
                self.0.push(Icon {
                    id, window: m.window, uid: m.uid, callback: 0, picture: None, tip: String::new(),
                    hidden: false, version: 0, exe: exe(),
                });
                let last = self.0.len() - 1;
                self.change(last, m, picture);
                (true, true)
            }
            // Взятый из реестра значок программа наконец прислала сама.
            (ADD, Some(i)) if self.0[i].callback == 0 => {
                self.change(i, m, picture);
                (true, true)
            }
            (MODIFY, Some(i)) => (true, self.change(i, m, picture)),
            (DELETE, Some(i)) => {
                self.0.remove(i);
                (true, true)
            }
            (SET_FOCUS, _) => (true, false),
            (SET_VERSION, Some(i)) => {
                self.0[i].version = m.version;
                (true, false)
            }
            _ => (false, false),
        }
    }

    fn change(&mut self, at: usize, m: &Message, picture: Option<String>) -> bool {
        let before = self.0[at].clone();
        let icon = &mut self.0[at];
        let has = |flag| m.flags & flag != 0;
        if m.guid.is_some() && m.window != 0 {
            (icon.window, icon.uid) = (m.window, m.uid);
        }
        if has(HAS_MESSAGE) {
            icon.callback = m.callback;
        }
        // Нечитаемая картинка оставляет прежнюю, а не пустое место.
        if has(HAS_ICON) && (picture.is_some() || m.icon == 0) {
            icon.picture = picture;
        }
        if has(HAS_TIP) {
            icon.tip = m.tip.clone();
        }
        if has(HAS_STATE) && m.state_mask & HIDDEN != 0 {
            icon.hidden = m.state & HIDDEN != 0;
        }
        *icon != before
    }
}

/// Собственные знаки Windows идут как значки. Звук, сеть и батарея у панели свои.
const WINDOWS_SIGNS: u128 = 0x9c5b_7db6_1ce4_c182_4229_23e3;

fn replaced(id: Id) -> bool {
    matches!(id, Id::Guid(g) if g >> 32 == WINDOWS_SIGNS
        && matches!(g as u32, 0x7820_ae73 | 0x7820_ae74 | 0x7820_ae75 | 0x7820_ae83))
}

/// Микрофон и местоположение: видны всегда, пока их кто-то слушает.
fn privacy(id: Id) -> Option<&'static str> {
    match id {
        Id::Guid(g) if g >> 32 == WINDOWS_SIGNS => match g as u32 {
            0x7820_ae82 => Some("ms-settings:sound-defaultinputproperties"),
            0x7820_ae77 => Some("ms-settings:privacy-location"),
            _ => None,
        },
        _ => None,
    }
}

/// Значок, который помнит Windows.
struct Saved {
    guid: Option<u128>,
    uid: Option<u32>,
    exe: String,
    promoted: bool,
    tip: String,
    picture: Option<Vec<u8>>,
}

/// «{xxxxxxxx-…}» в том же виде, в каком GUID приходит от программы.
fn guid_from(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|c| !"{}-".contains(*c)).collect();
    let value = u128::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == 32)?;
    let mut bytes = value.to_be_bytes();
    bytes[0..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    Some(u128::from_le_bytes(bytes))
}

/// «{GUID папки}\…» — так реестр хранит пути в известных папках.
fn expand(path: &str) -> String {
    let known = |variable: &str| std::env::var(variable).unwrap_or_default();
    let folder = |guid: &str| match guid.to_uppercase().as_str() {
        "{6D809377-6AF0-444B-8957-A3773F02200E}" | "{905E63B6-C1BF-494E-B29C-65B732D3D21A}" => known("ProgramFiles"),
        "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}" => known("ProgramFiles(x86)"),
        "{F38BF404-1D43-42F2-9305-67DE0B28FC23}" => known("WINDIR"),
        "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}" => format!(r"{}\System32", known("WINDIR")),
        _ => String::new(),
    };
    match path.split_once('\\') {
        Some((guid, rest)) if guid.starts_with('{') && !folder(guid).is_empty() => format!(r"{}\{rest}", folder(guid)),
        _ => path.to_string(),
    }
}

/// `None` — такого раздела нет (Windows 10): тогда все значки на виду.
fn saved(pictures: bool) -> Option<Vec<Saved>> {
    let root = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\NotifyIconSettings").ok()?;
    Some(
        root.enum_keys()
            .flatten()
            .filter_map(|name| root.open_subkey(name).ok())
            .map(|key| Saved {
                guid: key.get_value::<String, _>("IconGuid").ok().and_then(|g| guid_from(&g)),
                uid: key.get_value("UID").ok(),
                exe: expand(&key.get_value::<String, _>("ExecutablePath").unwrap_or_default()),
                promoted: key.get_value::<u32, _>("IsPromoted").is_ok_and(|v| v != 0),
                tip: key.get_value("InitialTooltip").unwrap_or_default(),
                picture: pictures
                    .then(|| key.get_raw_value("IconSnapshot").ok().map(|v| v.bytes.to_vec()))
                    .flatten()
                    .filter(|png| png.starts_with(b"\x89PNG")),
            })
            .collect(),
    )
}

/// На виду ли значок по мнению самой Windows.
fn promoted(saved: Option<&[Saved]>, icon: &Icon) -> bool {
    let Some(saved) = saved else { return true };
    let guid = match icon.id {
        Id::Guid(g) => Some(g),
        Id::Window(..) => None,
    };
    guid.and_then(|g| saved.iter().find(|s| s.guid == Some(g)))
        .or_else(|| {
            saved.iter().find(|s| s.exe.eq_ignore_ascii_case(&icon.exe) && s.uid.is_none_or(|u| u == icon.uid))
        })
        .is_some_and(|s| s.promoted)
}

#[derive(Clone, PartialEq, Serialize)]
pub struct View {
    key: String,
    /// Кому слать щелчок; у одинаковых программ ключ общий.
    id: String,
    tip: String,
    picture: Option<String>,
    /// Показана рядом с часами самой Windows.
    promoted: bool,
}

struct Shared {
    app: AppHandle,
    icons: Mutex<Icons>,
    stopping: AtomicBool,
    dirty: AtomicBool,
}

static SHARED: OnceLock<Mutex<Option<Arc<Shared>>>> = OnceLock::new();

fn shared() -> Option<Arc<Shared>> {
    SHARED.get()?.lock().ok()?.clone()
}

/// Знаковое расширение: дескрипторы в сообщениях 32-битные.
fn wide(handle: u32) -> HWND {
    HWND(handle as i32 as isize as *mut _)
}

fn id_text(id: Id) -> String {
    match id {
        Id::Guid(g) => format!("{g:032x}"),
        Id::Window(w, u) => format!("{w}:{u}"),
    }
}

pub fn views() -> Vec<View> {
    let Some(shared) = shared() else { return Vec::new() };
    let icons = shared.icons.lock().map(|i| i.0.clone()).unwrap_or_default();
    let saved = saved(false);
    icons
        .into_iter()
        .filter(|i| !i.hidden && !replaced(i.id))
        .map(|i| View {
            promoted: privacy(i.id).is_some() || promoted(saved.as_deref(), &i),
            key: i.key(),
            id: id_text(i.id),
            tip: if i.tip.is_empty() {
                i.exe.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe").to_string()
            } else {
                i.tip
            },
            picture: i.picture,
        })
        .collect()
}

/// Перемены собираются: у некоторых программ значок мигает по много раз в секунду.
fn announce(shared: &Arc<Shared>) {
    if shared.dirty.swap(true, Ordering::Relaxed) {
        return;
    }
    let shared = shared.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(250));
        shared.dirty.store(false, Ordering::Relaxed);
        if !shared.stopping.load(Ordering::Relaxed) {
            let _ = shared.app.emit("dock-tray", views());
        }
    });
}

fn forward(message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(tray) = shell::main_tray() else { return LRESULT(0) };
    let mut answer = 0;
    let sent = unsafe { SendMessageTimeoutW(tray, message, wparam, lparam, SMTO_ABORTIFHUNG, 2000, Some(&mut answer)) };
    LRESULT(if sent.0 == 0 { 0 } else { answer as isize })
}

fn on_icon(m: &Message, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let answer = |accepted: bool| {
        let theirs = forward(WM_COPYDATA, wparam, lparam);
        LRESULT(isize::from(accepted || theirs.0 != 0))
    };
    let Some(shared) = shared() else { return answer(false) };
    // Картинка снимается до ответа: после него программа вправе её уничтожить.
    let picture = (m.flags & HAS_ICON != 0 && m.icon != 0)
        .then(|| icons::icon_url(HICON(wide(m.icon).0)))
        .flatten();
    // Значок, добавленный до нас, программа только меняет: он берётся отсюда.
    let known = shared.icons.lock().is_ok_and(|i| i.0.iter().any(|i| i.id == m.id()));
    let missed = m.op == MODIFY && !known && m.flags & HAS_MESSAGE != 0;
    let m = &Message { op: if missed { ADD } else { m.op }, ..m.clone() };
    let (accepted, changed) = shared
        .icons
        .lock()
        .map(|mut icons| icons.apply(m, picture, || exe_path(shell::pid_of(wide(m.window))).unwrap_or_default()))
        .unwrap_or_default();
    let answer = answer(accepted);
    if changed {
        announce(&shared);
    }
    answer
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COPYDATA if lparam.0 != 0 => {
            let data = &*(lparam.0 as *const COPYDATASTRUCT);
            let bytes = if data.lpData.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
            };
            match (data.dwData, parse(bytes)) {
                (1, Some(m)) => on_icon(&m, wparam, lparam),
                _ => forward(message, wparam, lparam),
            }
        }
        WM_CLOSE => {
            if shared().is_none_or(|s| s.stopping.load(Ordering::Relaxed)) {
                let _ = DestroyWindow(window);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = RemovePropW(window, w!("TaskbandHWND"));
            PostQuitMessage(0);
            LRESULT(0)
        }
        // Остальное предназначено панели Windows. Объявления для всех она получит и сама.
        m if m == WM_COMMAND || (WM_USER..0xC000).contains(&m) => {
            if InSendMessage().as_bool() {
                forward(m, wparam, lparam)
            } else {
                if let Some(tray) = shell::main_tray() {
                    let _ = PostMessageW(Some(tray), m, wparam, lparam);
                }
                LRESULT(0)
            }
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

unsafe extern "system" fn plain(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(window, message, wparam, lparam)
}

/// Через первую панель программы убирают и возвращают кнопки своих окон: наше
/// окно указывает им на список кнопок Windows.
unsafe fn link_buttons(window: HWND) {
    if let Some(tray) = shell::main_tray() {
        let buttons = GetPropW(tray, w!("TaskbandHWND"));
        if !buttons.is_invalid() {
            let _ = SetPropW(window, w!("TaskbandHWND"), Some(buttons));
        }
    }
}

unsafe fn put(window: HWND, after: HWND) {
    let _ = SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

fn is_first(window: HWND) -> bool {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(|first| first == window)
}

/// Значки, которые программы не прислали заново: берутся из памяти Windows, если
/// программа запущена. Работают они со следующего обращения самой программы.
fn adopt(shared: &Arc<Shared>) {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> windows::core::BOOL {
        (*(list.0 as *mut Vec<HWND>)).push(window);
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut windows as *mut _ as isize));
    }
    let Some(saved) = saved(true) else { return };
    let mut paths: HashMap<u32, String> = HashMap::new();
    let owners: Vec<(HWND, String)> = windows
        .into_iter()
        .map(|w| {
            let pid = shell::pid_of(w);
            (w, paths.entry(pid).or_insert_with(|| exe_path(pid).unwrap_or_default().to_lowercase()).clone())
        })
        .collect();
    let mut found = Vec::new();
    for item in saved {
        let Some(uid) = item.uid else { continue };
        let exe = item.exe.to_lowercase();
        let known = shared.icons.lock().is_ok_and(|i| {
            i.0.iter().any(|i| i.uid == uid && i.exe.eq_ignore_ascii_case(&item.exe))
        });
        if known || exe.is_empty() {
            continue;
        }
        // Чьё из окон программы завело значок, знает только сама панель Windows.
        let Some((window, _)) = owners.iter().find(|(w, path)| *path == exe && holds(*w, uid)) else { continue };
        let handle = window.0 as isize as u32;
        found.push(Icon {
            id: Id::Window(handle, uid),
            window: handle,
            uid,
            callback: 0,
            picture: item.picture.map(|png| image::data_url("image/png", &png)),
            tip: item.tip,
            hidden: false,
            version: 3,
            exe: item.exe,
        });
    }
    if found.is_empty() {
        return;
    }
    if let Ok(mut icons) = shared.icons.lock() {
        for icon in found {
            if !icons.0.iter().any(|i| i.id == icon.id) {
                icons.0.push(icon);
            }
        }
    }
    announce(shared);
}

/// Есть ли у панели Windows значок этого окна: вопрос «где он на экране».
fn holds(window: HWND, uid: u32) -> bool {
    let Some(tray) = shell::main_tray() else { return false };
    let query: Vec<u8> = [SIGNATURE, 2, 32, 0, window.0 as isize as u32, uid, 0, 0, 0, 0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let data = COPYDATASTRUCT { dwData: 3, cbData: query.len() as u32, lpData: query.as_ptr() as *mut _ };
    let mut answer = 0;
    unsafe {
        SendMessageTimeoutW(
            tray, WM_COPYDATA, WPARAM(window.0 as usize), LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG, 500, Some(&mut answer),
        );
    }
    answer != 0
}

pub struct Tray {
    window: isize,
    shared: Arc<Shared>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Tray {
    pub fn start(app: AppHandle) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            app,
            icons: Mutex::default(),
            stopping: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
        });
        *SHARED.get_or_init(Mutex::default).lock().map_err(|e| e.to_string())? = Some(shared.clone());
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            for (class, proc) in [
                (w!("Shell_TrayWnd"), procedure as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT),
                (w!("TrayNotifyWnd"), plain),
            ] {
                RegisterClassExW(&WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(proc),
                    hInstance: instance.into(),
                    lpszClassName: class,
                    ..Default::default()
                });
            }
            let made = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("Shell_TrayWnd"), w!(""), WS_POPUP,
                0, 0, 0, 0, None, None, Some(instance.into()), None,
            );
            let window = match made {
                Ok(window) => window,
                Err(e) => return drop(ready.send(Err(e.to_string()))),
            };
            // Его ищут внутри панели некоторые программы.
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("TrayNotifyWnd"), w!(""), WS_CHILD,
                0, 0, 0, 0, Some(window), None, Some(instance.into()), None,
            );
            link_buttons(window);
            put(window, HWND_TOPMOST);
            let _ = ready.send(Ok(window.0 as isize));
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        });
        let window = started.recv().map_err(|e| e.to_string())??;
        let tray = Self { window, shared: shared.clone(), thread: Some(thread) };
        thread::spawn(move || {
            let window = HWND(window as *mut _);
            // Как после перезапуска Проводника: программы присылают значки заново.
            unsafe {
                let created = RegisterWindowMessageW(w!("TaskbarCreated"));
                let _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
            }
            for (second, _) in (1u32..).zip(std::iter::repeat(())) {
                thread::sleep(Duration::from_secs(1));
                if shared.stopping.load(Ordering::Relaxed) {
                    return;
                }
                if matches!(second, 3 | 10 | 40) {
                    adopt(&shared);
                }
                if second % 3 != 0 {
                    continue;
                }
                unsafe {
                    if !is_first(window) {
                        link_buttons(window);
                        put(window, HWND_TOPMOST);
                    }
                }
                // Программа могла закончиться, не убрав значок.
                let gone = shared.icons.lock().is_ok_and(|mut icons| {
                    let before = icons.0.len();
                    icons.0.retain(|i| i.window == 0 || unsafe { IsWindow(Some(wide(i.window))) }.as_bool());
                    icons.0.len() != before
                });
                if gone {
                    announce(&shared);
                }
            }
        });
        Ok(tray)
    }

    /// Выполняет `ask`, пока первой стоит панель Windows: место на экране она
    /// раздаёт сама, через нас просьба теряет данные.
    pub fn aside<R>(&self, ask: impl FnOnce() -> R) -> R {
        let window = HWND(self.window as *mut _);
        unsafe { put(window, HWND_BOTTOM) };
        let answer = ask();
        unsafe { put(window, HWND_TOPMOST) };
        answer
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Relaxed);
        unsafe {
            let _ = PostMessageW(Some(HWND(self.window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Some(Ok(mut shared)) = SHARED.get().map(Mutex::lock) {
            *shared = None;
        }
    }
}

/// Сообщения, которыми Windows рассказывает программе о щелчке.
fn click_messages(version: u32, kind: &str, uid: u32, x: i32, y: i32) -> Vec<(usize, isize)> {
    let mut list = match kind {
        "right" => vec![WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        "double" => vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        // 0x400 — NIN_SELECT.
        _ => vec![WM_LBUTTONDOWN, WM_LBUTTONUP, 0x400],
    };
    if version < 3 {
        list.retain(|m| *m != 0x400 && *m != WM_CONTEXTMENU);
    }
    let point = (x as u16 as usize) | ((y as u16 as usize) << 16);
    list.into_iter()
        .map(|m| match version >= 4 {
            true => (point, (m as usize | ((uid as u16 as usize) << 16)) as isize),
            false => (uid as usize, m as isize),
        })
        .collect()
}

pub fn click(id: &str, kind: &str) -> Result<(), String> {
    let shared = shared().ok_or("Значки не подключены")?;
    let icon = shared
        .icons
        .lock()
        .map_err(|e| e.to_string())?
        .0
        .iter()
        .find(|i| id_text(i.id) == id)
        .cloned()
        .ok_or("Значка уже нет")?;
    if let Some(page) = privacy(icon.id) {
        return crate::launcher::open(page);
    }
    if icon.callback == 0 {
        return Err("Программа ещё не ответила этой панели. Перезапустите её, и значок заработает".into());
    }
    let window = wide(icon.window);
    unsafe {
        let mut at = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut at);
        // Меню или окно программы должны выйти вперёд.
        claim_foreground();
        let _ = AllowSetForegroundWindow(shell::pid_of(window));
        for (wparam, lparam) in click_messages(icon.version, kind, icon.uid, at.x, at.y) {
            PostMessageW(Some(window), icon.callback, WPARAM(wparam), LPARAM(lparam))
                .map_err(|_| "Программа запущена от имени администратора: щелчок до неё не доходит")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(op: u32, flags: u32) -> Vec<u8> {
        let mut data = vec![0u8; 8 + 956];
        let mut put = |at: usize, value: u32| data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        put(0, SIGNATURE);
        put(4, op);
        put(8, 956);
        put(12, 77);
        put(16, 5);
        put(20, flags);
        put(24, 0x8001);
        for (i, unit) in "Привет".encode_utf16().enumerate() {
            data[32 + i * 2..34 + i * 2].copy_from_slice(&unit.to_le_bytes());
        }
        data
    }

    #[test]
    fn reads_what_programs_send() {
        let m = parse(&message(ADD, HAS_MESSAGE | HAS_TIP)).unwrap();
        assert_eq!((m.window, m.uid, m.callback, m.tip.as_str()), (77, 5, 0x8001, "Привет"));
        assert_eq!(m.id(), Id::Window(77, 5));
        assert!(parse(&[1, 2, 3]).is_none());
        assert!(parse(&message(ADD, 0)[..20]).is_none());
    }

    #[test]
    fn keeps_icons_by_windows_rules() {
        let mut icons = Icons::default();
        let add = parse(&message(ADD, HAS_MESSAGE | HAS_TIP)).unwrap();
        let exe = || r"C:\Apps\Telegram.exe".to_string();
        assert_eq!(icons.apply(&add, None, exe), (true, true));
        // Второй раз такой же не добавляется.
        assert_eq!(icons.apply(&add, None, exe), (false, false));
        assert_eq!(icons.0[0].key(), "telegram.exe|5");
        let same = Message { op: MODIFY, ..add.clone() };
        assert_eq!(icons.apply(&same, None, exe), (true, false));
        let hide = Message { op: MODIFY, flags: HAS_STATE, state: HIDDEN, state_mask: HIDDEN, ..add.clone() };
        assert_eq!(icons.apply(&hide, None, exe), (true, true));
        assert!(icons.0[0].hidden);
        assert_eq!(icons.apply(&Message { op: DELETE, ..add.clone() }, None, exe), (true, true));
        assert_eq!(icons.apply(&Message { op: DELETE, ..add }, None, exe), (false, false));
    }

    #[test]
    fn clicks_depend_on_the_version() {
        assert_eq!(click_messages(0, "left", 9, 1, 2), [(9, 0x201), (9, 0x202)]);
        assert_eq!(click_messages(4, "right", 9, 1, 2)[2], (0x20001, 0x9007B));
    }

    #[test]
    fn guid_matches_the_message_form() {
        let text = guid_from("{7820AE82-23E3-4229-82C1-E41CB67D5B9C}").unwrap();
        assert!(privacy(Id::Guid(text)).is_some());
        assert!(guid_from("{12}").is_none());
    }
}
