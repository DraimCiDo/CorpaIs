//! Значки рядом с часами. Программы шлют их первому окну класса `Shell_TrayWnd`.
//! Пока работает своя панель, первым стоит наше: значок запоминается, а само
//! сообщение уходит дальше, панели Windows, — у неё всё остаётся как было.
//!
//! Разбор сообщений и правила — из PixelPerch (MIT), см. THIRD_PARTY.md.
//! Настоящие NIM-запросы идут Explorer; результат оболочки не подменяем.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use super::{icons, shell, windows::{birth_stamp, claim_foreground, exe_path, restore_tray_window}};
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
        guid: if flags & HAS_GUID != 0 { u128_at(data, 936).filter(|g| *g != 0) } else { None },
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
    token: u64,
    birth: u64,
    registered_at: Instant,
    window: u32,
    pid: u32,
    uid: u32,
    callback: u32,
    picture: Option<String>,
    tip: String,
    hidden: bool,
    /// NIM_MODIFY сам по себе не сообщает схему уведомления.
    version: Option<u32>,
    // Если приложение не запросит версию, начальная схема становится доступна
    // после ответа на настоящий ADD и короткой паузы на NIM_SETVERSION.
    legacy_ready_at: Option<Instant>,
    exe: String,
    /// Найден в памяти Windows или через MODIFY до регистрации NIM_ADD.
    adopted: bool,
    refreshed_at: Option<Instant>,
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

fn next_token() -> u64 { NEXT_TOKEN.fetch_add(1, Ordering::Relaxed) }

impl Icon {
    fn same_process(&self, other: &Self) -> bool {
        self.pid == other.pid && self.birth == other.birth && self.birth != 0
    }

    fn click_version_at(&self, now: Instant) -> Option<u32> {
        self.version.or_else(|| self.legacy_ready_at.filter(|at| now >= *at).map(|_| 0))
    }

    fn ready(&self) -> bool {
        (0x400..=0xffff).contains(&self.callback) && self.click_version_at(Instant::now()).is_some()
    }

    /// Legacy basename identity only for reading old settings.
    fn legacy_key(&self) -> String {
        match self.id {
            Id::Guid(guid) => format!("{guid:032x}"),
            Id::Window(..) => format!("{}|{}", self.exe.rsplit('\\').next().unwrap_or_default().to_lowercase(), self.uid),
        }
    }

    fn path_key(&self) -> Option<String> {
        std::path::Path::new(&self.exe).is_absolute().then(|| {
            format!("exe:{}|{}", self.exe.replace('/', "\\").to_lowercase(), self.uid)
        })
    }

    /// Persistent identity never contains the callback HWND or registration token.
    fn key(&self) -> Option<String> {
        match self.id {
            Id::Guid(guid) => Some(format!("{guid:032x}")),
            Id::Window(..) => self.path_key(),
        }
    }
}

#[derive(Default)]
struct Icons(Vec<Icon>);

impl Icons {
    fn learn(&mut self, explorer_accepted: bool, m: &Message, picture: Option<String>,
        pid: u32, birth: u64, exe: impl FnOnce() -> String) -> bool {
        if !explorer_accepted {
            // Failure is not a registration. If a previously tracked icon is
            // now rejected by Explorer, stop trusting its old callback. A
            // DELETE for an already absent native icon also cleans our view.
            let matches = |i: &Icon| i.pid == pid && i.birth == birth && birth != 0
                && (i.id == m.id() || (m.guid.is_none() && i.window == m.window && i.uid == m.uid));
            if m.op == DELETE {
                let before = self.0.len();
                self.0.retain(|i| !matches(i));
                return before != self.0.len();
            }
            if m.op == MODIFY {
                let mut candidates = self.0.iter_mut().filter(|i| matches(i));
                if let Some(icon) = candidates.next() {
                    if candidates.next().is_none() {
                        icon.adopted = true;
                        icon.callback = 0;
                        icon.version = None;
                        icon.legacy_ready_at = None;
                        icon.refreshed_at = None;
                    }
                }
            }
            return false;
        }
        let (accepted, changed) = self.apply(m, picture, pid, birth, exe);
        if accepted && m.op == ADD {
            self.finish_add(m, pid, birth, Instant::now());
        }
        changed
    }

    /// Explorer can address an existing icon by GUID without repeating HWND.
    /// Its successful DELETE is authoritative; other updates require the
    /// tracked owner to remain live. Never invent/reassign a callback HWND.
    fn learn_guid_only(&mut self, accepted: bool, m: &Message, picture: Option<String>,
        live: impl FnOnce(&Icon) -> bool) -> bool {
        let Some(guid) = m.guid.filter(|g| *g != 0) else { return false; };
        if !accepted || m.window != 0 { return false; }
        let Some(at) = self.0.iter().position(|i| i.id == Id::Guid(guid)) else { return false; };
        if m.op == DELETE {
            self.0.remove(at);
            return true;
        }
        if !live(&self.0[at]) { return false; }
        match m.op {
            SET_VERSION if m.version <= 4 => {
                self.0[at].version = Some(m.version);
                self.0[at].legacy_ready_at = None;
                false
            }
            MODIFY => {
                let mut metadata = m.clone();
                metadata.flags &= !HAS_MESSAGE;
                self.change(at, &metadata, picture)
            }
            _ => false,
        }
    }

    /// Updates are learned only when Explorer accepted the original request.
    /// A rejected unknown MODIFY must remain false so the client tries NIM_ADD.
    fn apply(&mut self, m: &Message, picture: Option<String>, pid: u32, birth: u64, exe: impl FnOnce() -> String) -> (bool, bool) {
        if pid == 0 || birth == 0 { return (false, false); }
        let now = Instant::now();
        let id = m.id();
        let owns = |i: &Icon| i.pid == pid && i.birth == birth;
        let registering = matches!(m.op, ADD | MODIFY) && m.window != 0;
        let before = self.0.len();
        if registering {
            self.0.retain(|i| i.window != m.window || owns(i));
        }
        let mut owner_changed = before != self.0.len();
        let mut at = self.0.iter().position(|i| i.id == id);
        // GUID is Windows' identity; don't require HWND/UID to stay unchanged.
        // The same process can legitimately re-create its callback window.
        if let Some(i) = at {
            if !owns(&self.0[i]) {
                // A stale local entry of a GUID may survive until notification
                // cleanup. Explorer's accepted ADD establishes its new owner.
                if m.op != ADD { return (false, owner_changed); }
                self.0.remove(i);
                owner_changed = true;
                at = None;
            } else if m.op != ADD && m.window != 0 && self.0[i].window != m.window {
                return (false, owner_changed);
            }
        }
        // Some apps omit NIF_GUID in later requests. A GUID migration or a
        // GUID-less update is allowed only for a unique exact owner/HWND/UID.
        if at.is_none() && m.window != 0 {
            let mut candidates = self.0.iter().enumerate().filter(|(_, i)| {
                owns(i) && i.window == m.window && i.uid == m.uid
                    && (i.adopted || m.guid.is_none())
            });
            if let Some((i, _)) = candidates.next() {
                if candidates.next().is_none() {
                    at = Some(i);
                    if let Some(guid) = m.guid {
                        self.0[i].id = Id::Guid(guid);
                        owner_changed = true;
                    }
                }
            }
        }
        let (accepted, changed) = match (m.op, at) {
            (ADD, None) | (MODIFY, None) if registering && (m.op == ADD || m.flags & HAS_MESSAGE != 0) => {
                self.0.push(Icon {
                    id, token: next_token(), birth, registered_at: now,
                    window: m.window, pid, uid: m.uid, callback: 0, picture: None, tip: String::new(),
                    hidden: false, version: None, legacy_ready_at: None, exe: exe(),
                    adopted: m.op != ADD, refreshed_at: None,
                });
                let last = self.0.len() - 1;
                self.change(last, m, picture);
                (true, true)
            }
            // Accepted re-ADD replaces the previous registration, including
            // callback window and version. Keep our view token for this lineage.
            (ADD, Some(i)) => {
                let entry = &mut self.0[i];
                entry.window = m.window;
                entry.uid = m.uid;
                entry.callback = 0;
                entry.version = None;
                entry.legacy_ready_at = None;
                entry.hidden = false;
                entry.adopted = false;
                entry.registered_at = now;
                self.change(i, m, picture);
                (true, true)
            }
            (MODIFY, Some(i)) => {
                self.0[i].registered_at = now;
                (true, self.change(i, m, picture))
            }
            (DELETE, Some(i)) => {
                self.0.remove(i);
                (true, true)
            }
            (SET_FOCUS, _) => (true, false),
            (SET_VERSION, Some(i)) if m.version <= 4 => {
                self.0[i].version = Some(m.version);
                self.0[i].legacy_ready_at = None;
                (true, false)
            }
            _ => (false, false),
        };
        (accepted, changed || owner_changed)
    }

    fn finish_add(&mut self, m: &Message, pid: u32, birth: u64, at: Instant) {
        if let Some(icon) = self.0.iter_mut().find(|i| i.pid == pid && i.birth == birth &&
            i.window == m.window && i.uid == m.uid && (m.guid.is_none() || i.id == m.id())) {
            if icon.version.is_none() {
                icon.legacy_ready_at = Some(at + Duration::from_millis(100));
            }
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
#[serde(rename_all = "camelCase")]
pub struct View {
    key: String,
    /// Fallback for settings written before full-path identities.
    legacy_key: Option<String>,
    /// A snapshot can acquire its GUID later. Bridge that transition only
    /// through a unique executable + UID, not its ephemeral callback HWND.
    alias_key: Option<String>,
    movable: bool,
    /// Live token for callbacks, never persisted.
    id: String,
    tip: String,
    picture: Option<String>,
    /// Показана рядом с часами самой Windows.
    promoted: bool,
}

struct Shared {
    app: AppHandle,
    capture: AtomicIsize,
    routing: Mutex<()>,
    gestures: Mutex<()>,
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

pub fn views() -> Vec<View> {
    let Some(shared) = shared() else { return Vec::new() };
    let icons = shared.icons.lock().map(|i| i.0.clone()).unwrap_or_default();
    let saved = saved(false);
    let icons: Vec<_> = icons.into_iter().filter(|i| !i.hidden && !replaced(i.id)).collect();
    let mut keys = HashMap::new();
    let mut legacy_keys = HashMap::new();
    let mut path_keys = HashMap::new();
    for icon in &icons {
        if let Some(key) = icon.key() {
            *keys.entry(key).or_insert(0usize) += 1;
        }
        *legacy_keys.entry(icon.legacy_key()).or_insert(0usize) += 1;
        if let Some(path) = icon.path_key() {
            *path_keys.entry(path).or_insert(0usize) += 1;
        }
    }
    icons.into_iter().map(|i| {
        let key = i.key().unwrap_or_default();
        let legacy = i.legacy_key();
        View {
            promoted: privacy(i.id).is_some() || promoted(saved.as_deref(), &i),
            movable: keys.get(&key) == Some(&1) &&
                (!matches!(i.id, Id::Window(..)) || path_keys.get(&key) == Some(&1)),
            legacy_key: (key != legacy && !key.is_empty() && legacy_keys.get(&legacy) == Some(&1)).then_some(legacy),
            alias_key: i.path_key().filter(|path| path != &key && path_keys.get(path) == Some(&1)),
            key,
            id: i.token.to_string(),
            tip: if i.tip.is_empty() {
                i.exe.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe").to_string()
            } else {
                i.tip
            },
            picture: i.picture,
        }
    }).collect()
}

/// Confirm a live, unique durable identity. Re-registration/disappeared or
/// ambiguous same-exe/UID icons do not silently change a different icon.
pub fn placement_keys(id: &str, expected: &str) -> Result<Vec<String>, String> {
    let shared = shared().ok_or(crate::i18n::tr("Значки не подключены", "Tray icons are not connected"))?;
    let token: u64 = id.parse().map_err(|_| crate::i18n::tr("Неверный значок", "Invalid tray icon"))?;
    let icons = shared.icons.lock().map_err(|e| e.to_string())?;
    let visible = |i: &&Icon| !i.hidden && !replaced(i.id);
    let icon = icons.0.iter().filter(visible)
        .find(|i| i.token == token).ok_or(crate::i18n::tr("Значок изменился или исчез", "The tray icon has changed or disappeared"))?;
    let key = icon.key().filter(|s| s == expected).ok_or(crate::i18n::tr("Значок изменился или не имеет постоянного идентификатора", "The tray icon has changed or lacks a persistent identifier"))?;
    if checked_pid(icon).is_none() {
        return Err(crate::i18n::tr("Значок изменился или исчез", "The tray icon has changed or disappeared").into());
    }
    if icons.0.iter().filter(visible).filter(|i| i.key().as_ref() == Some(&key) ||
        (matches!(icon.id, Id::Window(..)) && i.path_key().as_ref() == Some(&key))).count() != 1 {
        return Err(crate::i18n::tr("У нескольких значков один идентификатор; их нельзя переместить отдельно", "Multiple icons share an identifier; they cannot be moved separately").into());
    }
    let mut keys = vec![key.clone()];
    if let Some(alias) = icon.path_key().filter(|p| p != &key) {
        if icons.0.iter().filter(visible).filter(|i| i.path_key().as_ref() == Some(&alias)).count() == 1 {
            keys.push(alias);
        }
    }
    Ok(keys)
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
    let sent = unsafe { SendMessageTimeoutW(tray, message, wparam, lparam, SMTO_ABORTIFHUNG | SMTO_BLOCK, 2000, Some(&mut answer)) };
    LRESULT(if sent.0 == 0 { 0 } else { answer as isize })
}

fn on_icon(m: &Message, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(shared) = shared() else { return forward(WM_COPYDATA, wparam, lparam) };
    // Capture HICON before the sending app can destroy it.
    let picture = (m.flags & HAS_ICON != 0 && m.icon != 0)
        .then(|| icons::icon_url(HICON(wide(m.icon).0))).flatten();
    let owner = if m.window != 0 { wide(m.window) } else { HWND(wparam.0 as *mut _) };
    let pid = shell::pid_of(owner);
    let birth = birth_stamp(pid);
    let answer = forward(WM_COPYDATA, wparam, lparam);
    if m.window == 0 && m.guid.is_some() {
        let changed = shared.icons.lock().is_ok_and(|mut icons|
            icons.learn_guid_only(answer.0 != 0, m, picture, |i| checked_pid(i).is_some()));
        if changed { announce(&shared); }
        return answer;
    }
    // Especially for unknown NIM_MODIFY, do not claim success merely
    // because we saw a tray request: SDKs use false to retry with ADD.
    let Some(birth) = birth else { return answer };
    if shell::pid_of(owner) != pid || birth_stamp(pid) != Some(birth) { return answer; }
    let changed = shared.icons.lock().is_ok_and(|mut icons|
        icons.learn(answer.0 != 0, m, picture, pid, birth, || exe_path(pid).unwrap_or_default()));
    if changed { announce(&shared); }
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

/// Message-only owner windows are not returned by EnumWindows. Bound the
/// enumeration; don't read Explorer memory or guess private window messages.
fn owner_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> windows::core::BOOL {
        let windows = &mut *(list.0 as *mut Vec<HWND>);
        if windows.len() >= 8192 { return false.into(); }
        windows.push(window);
        true.into()
    }
    let mut windows = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut windows as *mut _ as isize));
        let mut after = None;
        for _ in 0..8192 {
            let Ok(window) = FindWindowExW(Some(HWND_MESSAGE), after, None, None) else { break };
            if window.is_invalid() || after == Some(window) { break; }
            windows.push(window);
            after = Some(window);
        }
    }
    windows
}

/// The public Shell API proves the current native icon identity and rectangle;
/// it does not expose a callback message or notification version.
fn holds(window: HWND, uid: u32) -> bool {
    let identity = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: window, uID: uid,
        ..Default::default()
    };
    unsafe { Shell_NotifyIconGetRect(&identity) }.is_ok()
}

fn native_has(icon: &Icon) -> bool {
    let Id::Guid(guid) = icon.id else { return holds(wide(icon.window), icon.uid); };
    let bytes = guid.to_le_bytes();
    let identity = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: wide(icon.window), uID: icon.uid,
        guidItem: windows::core::GUID::from_values(
            u32::from_le_bytes(bytes[..4].try_into().unwrap()),
            u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
            u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
            bytes[8..].try_into().unwrap(),
        ),
    };
    unsafe { Shell_NotifyIconGetRect(&identity) }.is_ok()
}

/// Recover only uniquely confirmed native HWND+UID icons from the registry.
fn adopt(shared: &Arc<Shared>) {
    let Some(saved) = saved(true) else { return };
    let mut paths: HashMap<u32, (String, Option<u64>)> = HashMap::new();
    let owners: Vec<(HWND, u32, String, u64)> = owner_windows().into_iter()
        .filter_map(|window| {
            let pid = shell::pid_of(window);
            let (path, birth) = paths.entry(pid).or_insert_with(|| (
                exe_path(pid).unwrap_or_default().to_lowercase(), birth_stamp(pid),
            ));
            Some((window, pid, path.clone(), (*birth)?))
        }).collect();
    let known = shared.icons.lock().map(|icons| icons.0.clone()).unwrap_or_default();
    let mut found = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut probes = 0;
    for item in saved {
        if shared.stopping.load(Ordering::Relaxed) { return; }
        if Instant::now() >= deadline || probes >= 256 { break; }
        let Some(uid) = item.uid else { continue };
        let exe = item.exe.to_lowercase();
        if exe.is_empty() { continue; }
        let mut candidates = owners.iter().filter(|(w, pid, path, birth)| {
            *pid != 0 && *path == exe && shell::pid_of(*w) == *pid &&
            // Known entries do not need a potentially expensive native query.
            (known.iter().any(|i| i.window == w.0 as isize as u32 && i.uid == uid
                && i.pid == *pid && i.birth == *birth && !i.adopted) ||
                (probes < 256 && Instant::now() < deadline && {
                    probes += 1;
                    holds(*w, uid)
                }))
        });
        let first = candidates.next();
        let ambiguous = candidates.next().is_some();
        drop(candidates);
        if Instant::now() >= deadline || probes >= 256 { break; }
        let Some((window, pid, _, birth)) = first else { continue };
        if ambiguous || birth_stamp(*pid) != Some(*birth) { continue; }
        let handle = window.0 as isize as u32;
        if known.iter().any(|i| i.window == handle && i.uid == uid && i.pid == *pid && i.birth == *birth) {
            continue;
        }
        found.push(Icon {
            id: Id::Window(handle, uid), token: next_token(), birth: *birth, registered_at: Instant::now(),
            window: handle, pid: *pid, uid, callback: 0,
            picture: item.picture.map(|png| image::data_url("image/png", &png)),
            tip: item.tip, hidden: false, version: None, legacy_ready_at: None,
            exe: item.exe, adopted: true, refreshed_at: None,
        });
    }
    if found.is_empty() { return; }
    if let Ok(mut icons) = shared.icons.lock() {
        for icon in found {
            // The real NIM_ADD may have arrived while the registry was read.
            if !icons.0.iter().any(|i| i.window == icon.window && i.uid == icon.uid)
                && checked_pid(&icon).is_some() {
                icons.0.push(icon);
            }
        }
    }
    announce(shared);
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
            capture: AtomicIsize::new(0),
            routing: Mutex::new(()),
            gestures: Mutex::new(()),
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
        shared.capture.store(window, Ordering::Release);
        let tray = Self { window, shared: shared.clone(), thread: Some(thread) };
        thread::spawn(move || {
            let window = HWND(window as *mut _);
            // Make the capture window first before asking programs to register.
            if let Ok(_guard) = shared.routing.lock() {
                unsafe {
                    link_buttons(window);
                    put(window, HWND_TOPMOST);
                    let created = RegisterWindowMessageW(w!("TaskbarCreated"));
                    if created != 0 {
                        let _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
                    }
                }
            }
            let mut explorer = shell::main_tray().map(|w| w.0 as isize);
            for second in 1u32.. {
                thread::sleep(Duration::from_secs(1));
                if shared.stopping.load(Ordering::Relaxed) { return; }
                let native = shell::main_tray().map(|w| w.0 as isize);
                let recreated = native.is_some() && native != explorer;
                explorer = native;
                if let Ok(_guard) = shared.routing.lock() {
                    if recreated || !is_first(window) {
                        unsafe { link_buttons(window); put(window, HWND_TOPMOST); }
                    }
                }
                // Retry a bounded registry snapshot after Explorer starts late,
                // or after a program registered during the brief appbar aside.
                if recreated || matches!(second, 3 | 10 | 40) || second % 30 == 0 {
                    adopt(&shared);
                }
                if second % 3 != 0 { continue; }
                // Программа могла закончиться, не убрав значок.
                let gone = shared.icons.lock().is_ok_and(|mut icons| {
                    let before = icons.0.len();
                    icons.0.retain(|i| checked_pid(i).is_some());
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
        let _guard = self.shared.routing.lock().unwrap_or_else(|e| e.into_inner());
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
        "double" => vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP, 0x400],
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

/// HWND and PID alone are reusable. Check the actual process creation stamp.
fn process_alive(icon: &Icon) -> bool {
    icon.pid != 0 && icon.birth != 0 && birth_stamp(icon.pid) == Some(icon.birth)
}

fn checked_pid(icon: &Icon) -> Option<u32> {
    let window = wide(icon.window);
    (unsafe { IsWindow(Some(window)) }.as_bool() && shell::pid_of(window) == icon.pid
        && process_alive(icon)).then_some(icon.pid)
}

/// A view token is independent of the protocol GUID/HWND/UID and survives
/// exact re-registration within the same process, but not a new process.
fn current_icon(icons: &Icons, before: &Icon) -> Option<Icon> {
    let mut matching = icons.0.iter().filter(|i| {
        i.same_process(before) && (i.token == before.token ||
            (matches!(before.id, Id::Guid(_)) && i.id == before.id) ||
            (before.adopted && i.window == before.window && i.uid == before.uid))
    });
    let found = matching.next()?;
    (matching.next().is_none() && !found.hidden).then(|| found.clone())
}

/// Some apps destroy their callback window and create a fresh non-GUID icon
/// in response to TaskbarCreated. During this one recovery only, a new icon
/// may replace the old one if the verified process owned exactly one before
/// the request and owns exactly one freshly registered, visible icon now.
fn recovered_icon(icons: &Icons, before: &Icon, since: Instant, single: bool) -> Option<Icon> {
    if let Some(current) = current_icon(icons, before) { return Some(current); }
    if !single || matches!(before.id, Id::Guid(_)) { return None; }
    let mut candidates = icons.0.iter().filter(|i| i.same_process(before));
    let found = candidates.next()?;
    (candidates.next().is_none() && !found.hidden && found.callback != 0 &&
        found.registered_at >= since && found.token != before.token).then(|| found.clone())
}

/// A live HWND alone does not mean Explorer still has the old snapshot.
/// Prepare a unique replacement only for a single-owner bounded refresh.
fn retired_pair(icons: &Icons, before: &Icon, since: Instant, single: bool) -> Option<(Icon, Icon)> {
    if !single || !before.adopted || !matches!(before.id, Id::Window(..)) { return None; }
    let old = current_icon(icons, before)?;
    if old.token != before.token || old.hidden || !old.adopted || old.callback != 0 { return None; }
    let mut others = icons.0.iter().filter(|i| i.same_process(before) && i.token != old.token);
    let new = others.next()?;
    if others.next().is_some() || new.hidden || new.adopted ||
        !new.ready() || new.registered_at < since { return None; }
    Some((old, new.clone()))
}

/// Commit the replacement only if nothing changed while querying Explorer.
/// Carry the old view token to the genuine new registration, remove the ghost.
fn transfer_retired(icons: &mut Icons, before: &Icon, since: Instant, single: bool,
    observed: &(Icon, Icon), retired_confirmed: bool) -> Option<Icon> {
    if !retired_confirmed { return None; }
    let (old, mut new) = retired_pair(icons, before, since, single)?;
    if old != observed.0 || new != observed.1 { return None; }
    let fresh_token = new.token;
    new.token = old.token;
    icons.0.retain(|i| i.token != old.token);
    let entry = icons.0.iter_mut().find(|i| i.token == fresh_token)?;
    *entry = new.clone();
    Some(new)
}

/// Two negative checks of the old native identity while the real new one is
/// present, with the same live Explorer and owner. No native probe while
/// holding the local mutex (Shell_NotifyIconGetRect can enter our proxy).
fn native_retired(old: &Icon, new: &Icon) -> bool {
    let Some(shell) = shell::main_tray() else { return false; };
    let shell_pid = shell::pid_of(shell);
    shell_pid != 0 && checked_pid(old).is_some() && checked_pid(new).is_some() &&
        !native_has(old) && native_has(new) && !native_has(old) &&
        shell::main_tray() == Some(shell) && shell::pid_of(shell) == shell_pid &&
        checked_pid(old).is_some() && checked_pid(new).is_some()
}

fn registered(icons: &Icons, before: &Icon) -> Option<Icon> {
    current_icon(icons, before).filter(Icon::ready)
}

const REFRESH_WAIT: Duration = Duration::from_millis(1200);
const REFRESH_COOLDOWN: Duration = Duration::from_secs(10);

fn refresh_request(entry: &mut Icon, now: Instant) -> (bool, Duration) {
    match entry.refreshed_at {
        Some(at) if now.saturating_duration_since(at) < REFRESH_COOLDOWN => {
            (false, REFRESH_WAIT.saturating_sub(now.saturating_duration_since(at)))
        }
        _ => {
            entry.refreshed_at = Some(now);
            (true, REFRESH_WAIT)
        }
    }
}

/// TaskbarCreated normally goes to all top-level windows. The callback
/// owner may be a separate or message-only HWND (Steam, Qt, etc). Notify
/// only windows of this verified process, not all other programs.
fn post_refresh(shared: &Shared, icon: &Icon) -> bool {
    let mut targets = vec![wide(icon.window)];
    targets.extend(owner_windows().into_iter().filter(|w| shell::pid_of(*w) == icon.pid));
    targets.truncate(128);
    let Ok(_guard) = shared.routing.lock() else { return false };
    if shared.stopping.load(Ordering::Relaxed) || !process_alive(icon) { return false; }
    let proxy = HWND(shared.capture.load(Ordering::Acquire) as *mut _);
    unsafe {
        if !is_first(proxy) {
            link_buttons(proxy);
            put(proxy, HWND_TOPMOST);
        }
        if !is_first(proxy) { return false; }
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        if created == 0 { return false; }
        let mut sent = false;
        let mut seen = Vec::new();
        for window in targets {
            if seen.contains(&window) || shell::pid_of(window) != icon.pid || !process_alive(icon) { continue; }
            seen.push(window);
            sent |= PostMessageW(Some(window), created, WPARAM(0), LPARAM(0)).is_ok();
        }
        sent
    }
}

fn reconnect(shared: &Arc<Shared>, icon: &Icon) -> Result<Option<Icon>, String> {
    if !process_alive(icon) { return Ok(None); }
    let now = Instant::now();
    let (refresh, wait, single, since, original) = {
        let mut icons = shared.icons.lock().map_err(|e| e.to_string())?;
        if let Some(known) = registered(&icons, icon) {
            if checked_pid(&known).is_some() { return Ok(Some(known)); }
        }
        let single = icons.0.iter().filter(|i| i.same_process(icon)).count() == 1;
        let Some(current) = current_icon(&icons, icon) else { return Ok(None); };
        let Some(entry) = icons.0.iter_mut().find(|i| i.token == current.token) else { return Ok(None); };
        let (refresh, wait) = refresh_request(entry, now);
        (refresh, wait, single, entry.refreshed_at.unwrap_or(now), current)
    };
    if original.adopted && original.callback == 0 && checked_pid(&original).is_some()
        && !holds(wide(original.window), original.uid) {
        // The native icon may change during recovery. Don't invent a callback.
        eprintln!("[tray] native identity not found; checking real re-registration");
    }
    if refresh && !post_refresh(shared, &original) {
        if let Ok(mut icons) = shared.icons.lock() {
            if let Some(entry) = icons.0.iter_mut().find(|i| i.token == original.token) {
                entry.refreshed_at = None; // a later click may retry a failed request
            }
        }
        eprintln!("[tray] TaskbarCreated could not be delivered");
        return Ok(None);
    }
    let deadline = Instant::now() + wait;
    let mut probed_replacement = false;
    loop {
        if shared.stopping.load(Ordering::Relaxed) || !process_alive(icon) { return Ok(None); }
        let current = {
            let icons = shared.icons.lock().map_err(|e| e.to_string())?;
            let live = Icons(icons.0.iter().filter(|i| i.same_process(&original) && checked_pid(i).is_some()).cloned().collect());
            recovered_icon(&live, &original, since, single)
        };
        if let Some(current) = current {
            if current.ready() && checked_pid(&current).is_some() {
                return Ok(Some(current));
            }
        }
        if !probed_replacement {
            let pair = shared.icons.lock().ok().and_then(|icons| retired_pair(&icons, &original, since, single));
            if let Some(pair) = pair {
                probed_replacement = true; // bounded: at most three native queries per recovery
                let confirmed = native_retired(&pair.0, &pair.1);
                let replacement = shared.icons.lock().ok().and_then(|mut icons|
                    transfer_retired(&mut icons, &original, since, single, &pair, confirmed));
                if let Some(known) = replacement {
                    announce(shared);
                    return Ok(Some(known));
                }
            }
        }
        if Instant::now() >= deadline { break; }
        thread::sleep(Duration::from_millis(25));
    }
    eprintln!("[tray] no confirmed callback after TaskbarCreated");
    Ok(None)
}

/// Queue an entire native gesture against one verified registration. Holding
/// the icon lock across nonblocking PostMessage calls prevents a normal
/// callback-induced re-registration from invalidating the second event.
/// Stop if the owner itself disappears. Never replay a partially queued click.
fn send_click(shared: &Shared, icon: &Icon, kind: &str, at: POINT) -> Result<bool, String> {
    // The WebView owns the last input; give foreground permission to the
    // real callback process, within Windows' ordinary foreground/UIPI rules.
    claim_foreground();
    let icons = shared.icons.lock().map_err(|e| e.to_string())?;
    let Some(current) = registered(&icons, icon) else { return Ok(false); };
    let Some(version) = current.click_version_at(Instant::now()) else { return Ok(false); };
    let Some(pid) = checked_pid(&current) else { return Ok(false); };
    let window = wide(current.window);
    unsafe { let _ = AllowSetForegroundWindow(pid); }
    let mut queued = 0;
    for (wparam, lparam) in click_messages(version, kind, current.uid, at.x, at.y) {
        if checked_pid(&current).is_none() {
            if queued > 0 { eprintln!("[tray] callback owner disappeared after partial gesture"); }
            return Ok(queued > 0);
        }
        if unsafe { PostMessageW(Some(window), current.callback, WPARAM(wparam), LPARAM(lparam)) }.is_err() {
            if queued > 0 {
                eprintln!("[tray] Windows rejected a later callback event; not replaying gesture");
                return Ok(true);
            }
            return Err(crate::i18n::tr("Windows не передала щелчок приложению (проверьте права доступа)", "Windows did not send the click to the app (check access permissions)").into());
        }
        queued += 1;
    }
    Ok(queued > 0)
}

/// False from send means no callback event was queued and recovery is safe.
/// An actual sent/partially sent gesture is never retried.
fn activate_icon(
    icon: &Icon,
    kind: &str,
    repair: impl FnOnce(&Icon) -> Result<Option<Icon>, String>,
    restore: impl FnOnce(&Icon) -> bool,
    mut send: impl FnMut(&Icon, &str) -> Result<bool, String>,
) -> Result<(), String> {
    if icon.ready() && send(icon, kind)? { return Ok(()); }
    if let Some(known) = repair(icon)? {
        if send(&known, kind)? { return Ok(()); }
    }
    if kind != "right" && restore(icon) { return Ok(()); }
    Err(if kind == "right" {
        crate::i18n::tr("Приложение не зарегистрировало правое меню в этой панели. Откройте его меню из приложения", "The app has not registered a right-click menu on this bar. Open its menu from the app")
    } else {
        crate::i18n::tr("Не удалось восстановить значок и однозначно определить окно приложения", "Could not recover the icon and uniquely identify the application window")
    }.into())
}

pub fn click(id: &str, kind: &str) -> Result<(), String> {
    if !matches!(kind, "left" | "right" | "double") { return Err(crate::i18n::tr("Неизвестный щелчок", "Unknown click").into()); }
    let shared = shared().ok_or(crate::i18n::tr("Значки не подключены", "Tray icons are not connected"))?;
    let token: u64 = id.parse().map_err(|_| crate::i18n::tr("Неверный значок", "Invalid tray icon"))?;
    // Capture physical screen coordinates before recovery or another gesture.
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.map_err(|_| crate::i18n::tr("Не удалось получить координаты щелчка", "Could not get the click coordinates"))?;
    let _gesture = shared.gestures.lock().map_err(|e| e.to_string())?;
    let icon = shared.icons.lock().map_err(|e| e.to_string())?.0.iter()
        .find(|i| i.token == token && !i.hidden).cloned().ok_or(crate::i18n::tr("Значок больше не отображается", "The tray icon is no longer visible"))?;
    if let Some(page) = privacy(icon.id) { return crate::launcher::open(page); }
    let is_single = shared.icons.lock().is_ok_and(|icons| icons.0.iter().filter(|i| i.same_process(&icon)).count() == 1);
    let since = Instant::now();
    activate_icon(&icon, kind, |i| reconnect(&shared, i), |i| {
        // The same verified process must still own an unambiguous icon.
        let current = shared.icons.lock().ok().and_then(|icons| {
            let live = Icons(icons.0.iter().filter(|row| row.same_process(i) && checked_pid(row).is_some()).cloned().collect());
            recovered_icon(&live, i, since, is_single)
        });
        current.is_some_and(|current| process_alive(&current) &&
            checked_pid(&current).is_some() && restore_tray_window(current.pid, current.birth, &current.exe))
    }, |i, kind| send_click(&shared, i, kind, at))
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
        assert_eq!(icons.apply(&add, None, 42, 100, exe), (true, true));
        // Реально принятый повторный ADD обновляет регистрацию, но не делает дубль.
        assert_eq!(icons.apply(&add, None, 42, 100, exe), (true, true));
        assert_eq!(icons.0[0].legacy_key(), "telegram.exe|5");
        assert_eq!(icons.0[0].key().as_deref(), Some(r"exe:c:\apps\telegram.exe|5"));
        let same = Message { op: MODIFY, ..add.clone() };
        assert_eq!(icons.apply(&same, None, 42, 100, exe), (true, false));
        let hide = Message { op: MODIFY, flags: HAS_STATE, state: HIDDEN, state_mask: HIDDEN, ..add.clone() };
        assert_eq!(icons.apply(&hide, None, 42, 100, exe), (true, true));
        assert!(icons.0[0].hidden);
        assert_eq!(icons.apply(&Message { op: DELETE, ..add.clone() }, None, 42, 100, exe), (true, true));
        assert_eq!(icons.apply(&Message { op: DELETE, ..add }, None, 42, 100, exe), (false, false));
    }

    #[test]
    fn clicks_depend_on_the_version() {
        assert_eq!(click_messages(0, "left", 9, 1, 2), [(9, 0x201), (9, 0x202)]);
        assert_eq!(click_messages(4, "right", 9, 1, 2)[2], (0x20001, 0x9007B));
        // Qt очищает ignoreNextMouseRelease именно по NIN_SELECT.
        assert_eq!(click_messages(4, "double", 9, 1, 2)[2], (0x20001, 0x90400));
        assert_eq!(click_messages(0, "double", 9, 1, 2), [(9, 0x203), (9, 0x202)]);
    }

    fn snapshot() -> Icon {
        Icon {
            id: Id::Window(77, 5), token: next_token(), birth: 100, registered_at: Instant::now(),
            window: 77, pid: 42, uid: 5, callback: 0,
            picture: None, tip: "qBittorrent".into(), hidden: false, version: None, legacy_ready_at: None,
            exe: r"C:\Apps\qbittorrent.exe".into(), adopted: true, refreshed_at: None,
        }
    }

    #[test]
    fn placement_identity_is_stable_across_callback_windows() {
        let old = snapshot();
        let mut next = old.clone();
        next.window = 88;
        next.token = next_token();
        next.id = Id::Window(next.window, next.uid);
        next.exe = r"c:/Apps/QBITTORRENT.exe".into();
        assert_eq!(next.key(), old.key());
        next.id = Id::Guid(123);
        assert_ne!(next.key(), old.key());
        assert_eq!(next.path_key(), old.key());
        next.id = Id::Window(next.window, next.uid);
        next.exe = r"D:\other\qbittorrent.exe".into();
        assert_ne!(next.key(), old.key());
        next.exe.clear();
        assert!(next.key().is_none());
    }

    #[test]
    fn refresh_accepts_actual_registration_and_replaces_snapshot() {
        let old = snapshot();
        let mut icons = Icons(vec![old.clone()]);
        let new = Message {
            op: ADD, window: old.window, uid: old.uid, callback: 0x8002,
            flags: HAS_MESSAGE | HAS_GUID, guid: Some(123), ..Default::default()
        };
        assert_eq!(icons.apply(&new, None, 42, 100, || panic!("duplicate icon")), (true, true));
        assert_eq!(icons.0.len(), 1);
        assert_eq!(icons.0[0].id, Id::Guid(123));
        assert_eq!(icons.0[0].version, None);
        assert!(!icons.0[0].ready());
        let version = Message { op: SET_VERSION, version: 4, ..new };
        assert_eq!(icons.apply(&version, None, 42, 100, String::new), (true, false));
        let known = registered(&icons, &old).unwrap();
        assert_eq!((known.callback, known.version), (0x8002, Some(4)));
        assert!(!known.adopted);
    }

    #[test]
    fn qt_style_refresh_modifies_then_adds_and_sets_version() {
        let old = snapshot();
        let mut icons = Icons(vec![old.clone()]);
        let modify = Message {
            op: MODIFY, window: old.window, uid: old.uid, callback: 0x8002,
            flags: HAS_MESSAGE | HAS_GUID, guid: Some(123), ..Default::default()
        };
        assert_eq!(icons.apply(&modify, None, 42, 100, || panic!("duplicate icon")), (true, true));
        // Номер callback уже известен, но старый формат LPARAM/WPARAM не угадываем.
        assert!(registered(&icons, &old).is_none());
        let add = Message { op: ADD, ..modify.clone() };
        // Qt должен получить true на NIM_ADD, чтобы прислать NIM_SETVERSION.
        assert_eq!(icons.apply(&add, None, 42, 100, || panic!("duplicate icon")), (true, true));
        assert!(!icons.0[0].ready());
        let at = Instant::now();
        icons.finish_add(&add, 42, 100, at);
        assert_eq!(icons.0[0].click_version_at(at), None);
        assert_eq!(icons.0[0].click_version_at(at + Duration::from_millis(100)), Some(0));
        let version = Message { op: SET_VERSION, version: 4, ..modify };
        assert_eq!(icons.apply(&version, None, 42, 100, String::new), (true, false));
        assert_eq!(registered(&icons, &old).unwrap().version, Some(4));
        assert_eq!(icons.0.len(), 1);
    }

    #[test]
    fn modify_before_adoption_keeps_the_version_unknown() {
        let mut icons = Icons::default();
        let modify = parse(&message(MODIFY, HAS_MESSAGE)).unwrap();
        assert_eq!(icons.apply(&modify, None, 42, 100, String::new), (true, true));
        assert!(!icons.0[0].ready());
        let add = Message { op: ADD, ..modify };
        assert_eq!(icons.apply(&add, None, 42, 100, String::new), (true, true));
        assert!(!icons.0[0].ready());
        let at = Instant::now();
        icons.finish_add(&add, 42, 100, at);
        assert_eq!(icons.0[0].click_version_at(at + Duration::from_millis(100)), Some(0));
    }

    #[test]
    fn reused_handle_from_a_new_process_does_not_keep_old_callback_or_version() {
        let mut icons = Icons::default();
        let add = parse(&message(ADD, HAS_MESSAGE)).unwrap();
        let exe = || r"C:\Apps\qbittorrent.exe".into();
        assert_eq!(icons.apply(&add, None, 42, 100, exe), (true, true));
        let old = icons.0[0].clone();
        let modify = Message { op: MODIFY, callback: 0x8002, ..add.clone() };
        // Та же программа запущена заново и получила такой же HWND/UID.
        assert_eq!(icons.apply(&modify, None, 43, 100, exe), (true, true));
        assert_eq!(icons.0.len(), 1);
        assert_eq!((icons.0[0].pid, icons.0[0].callback, icons.0[0].version), (43, 0x8002, None));
        assert!(registered(&icons, &old).is_none());
        // Старая регистрация версии/удаления не относится к новому владельцу.
        assert_eq!(icons.apply(&Message { op: SET_VERSION, version: 4, ..add.clone() }, None, 42, 100, exe), (false, false));
        assert_eq!(icons.apply(&Message { op: DELETE, ..add.clone() }, None, 42, 100, exe), (false, false));
        assert_eq!(icons.apply(&add, None, 43, 100, exe), (true, true));
        assert_eq!(icons.0[0].version, None);
        assert!(!icons.0[0].ready());
    }

    #[test]
    fn refresh_does_not_guess_when_more_than_one_registration_matches() {
        let old = snapshot();
        let a = Icon { adopted: false, callback: 0x8001, version: Some(4), id: Id::Guid(1), ..old.clone() };
        let b = Icon { adopted: false, callback: 0, id: Id::Guid(2), ..old.clone() };
        assert!(registered(&Icons(vec![a, b]), &old).is_none());
    }

    #[test]
    fn hidden_or_removed_icons_do_not_allow_a_fallback_window() {
        let old = snapshot();
        assert!(current_icon(&Icons(vec![]), &old).is_none());
        let hidden = Icon { hidden: true, ..old.clone() };
        assert!(current_icon(&Icons(vec![hidden]), &old).is_none());
        let a = Icon { id: Id::Guid(1), ..old.clone() };
        let b = Icon { id: Id::Guid(2), ..old.clone() };
        assert!(current_icon(&Icons(vec![a, b]), &old).is_none());
    }

    #[test]
    fn repeated_clicks_share_a_refresh_and_have_a_cooldown() {
        let mut icon = snapshot();
        let at = Instant::now();
        assert_eq!(refresh_request(&mut icon, at), (true, REFRESH_WAIT));
        assert_eq!(refresh_request(&mut icon, at + Duration::from_millis(100)),
            (false, Duration::from_millis(1100)));
        assert_eq!(refresh_request(&mut icon, at + Duration::from_secs(2)), (false, Duration::ZERO));
        assert_eq!(refresh_request(&mut icon, at + REFRESH_COOLDOWN), (true, REFRESH_WAIT));
    }

    #[test]
    fn click_uses_an_existing_callback_without_restoring_a_window() {
        let icon = Icon { callback: 0x8001, version: Some(0), adopted: false, ..snapshot() };
        for kind in ["left", "right", "double"] {
            assert!(activate_icon(&icon, kind, |_| panic!("unexpected refresh"), |_| panic!("unexpected restore"),
                |i, k| { assert_eq!(i.callback, 0x8001); assert_eq!(k, kind); Ok(true) }).is_ok());
        }
    }

    #[test]
    fn click_uses_a_reconnected_callback_including_the_menu() {
        let icon = snapshot();
        let known = Icon { callback: 0x8002, version: Some(4), id: Id::Guid(123), adopted: false, ..icon.clone() };
        assert!(activate_icon(&icon, "right", |_| Ok(Some(known)), |_| panic!("unexpected restore"), |i, k| {
            assert_eq!(i.callback, 0x8002);
            assert_eq!(click_messages(i.version.unwrap(), k, i.uid, 1, 2)[2], (0x20001, 0x5007B));
            Ok(true)
        }).is_ok());
    }

    #[test]
    fn click_without_callback_only_restores_an_unambiguous_existing_window() {
        let icon = snapshot();
        for kind in ["left", "double"] {
            assert!(activate_icon(&icon, kind, |_| Ok(None), |_| true, |_, _| panic!("invented callback")).is_ok());
        }
        assert!(activate_icon(&icon, "right", |_| Ok(None), |_| panic!("not a menu"), |_, _| panic!("invented callback")).is_err());
        assert!(activate_icon(&icon, "left", |_| Ok(None), |_| false, |_, _| panic!("invented callback")).is_err());
        assert!(activate_icon(&icon, "left", |_| Err("gone".into()), |_| panic!("stale owner"), |_, _| panic!("invented callback")).is_err());
    }

    #[test]
    fn native_failure_does_not_invent_a_modify_registration() {
        let mut icons = Icons::default();
        let modify = parse(&message(MODIFY, HAS_MESSAGE)).unwrap();
        assert!(!icons.learn(false, &modify, None, 42, 100, || panic!("not registered")));
        assert!(icons.0.is_empty());
        let add = Message { op: ADD, ..modify };
        assert!(icons.learn(true, &add, None, 42, 100, String::new));
        let version = Message { op: SET_VERSION, version: 4, ..add };
        icons.learn(true, &version, None, 42, 100, String::new);
        assert!(icons.0[0].ready());
    }

    #[test]
    fn rejected_modify_invalidates_an_old_callback_and_reused_pid_has_no_lineage() {
        let before = Icon { adopted: false, callback: 0x8001, version: Some(4), ..snapshot() };
        let mut icons = Icons(vec![before.clone()]);
        let modify = Message { op: MODIFY, flags: HAS_MESSAGE, window: before.window,
            uid: before.uid, callback: 0x8001, ..Default::default() };
        icons.learn(false, &modify, None, 42, 100, String::new);
        assert!(registered(&icons, &before).is_none());
        let add = Message { op: ADD, ..modify };
        assert!(icons.learn(true, &add, None, 42, 101, String::new));
        assert!(current_icon(&icons, &before).is_none());
        assert_ne!(icons.0[0].token, before.token);
    }

    #[test]
    fn genuine_readd_can_change_callback_window_without_changing_view_token() {
        let before = Icon { id: Id::Guid(11), callback: 0x8001, version: Some(4),
            adopted: false, ..snapshot() };
        let mut icons = Icons(vec![before.clone()]);
        let add = Message { op: ADD, flags: HAS_GUID | HAS_MESSAGE, guid: Some(11),
            window: 200, uid: 9, callback: 0x8002, ..Default::default() };
        assert!(icons.learn(true, &add, None, 42, 100, String::new));
        assert_eq!(icons.0.len(), 1);
        assert_eq!(icons.0[0].token, before.token);
        assert_eq!(icons.0[0].window, 200);
        assert!(!icons.0[0].ready());
        icons.learn(true, &Message { op: SET_VERSION, version: 4, ..add }, None, 42, 100, String::new);
        assert_eq!(registered(&icons, &before).unwrap().callback, 0x8002);
    }

    #[test]
    fn bounded_recovery_accepts_only_one_new_icon_of_the_same_process_birth() {
        let before = snapshot();
        let at = Instant::now();
        let fresh = Icon { id: Id::Window(200, 8), window: 200, uid: 8, token: next_token(),
            adopted: false, callback: 0x8002, version: Some(4), registered_at: at, ..before.clone() };
        assert_eq!(recovered_icon(&Icons(vec![fresh.clone()]), &before, at, true).unwrap().window, 200);
        assert!(recovered_icon(&Icons(vec![fresh.clone()]), &before, at, false).is_none());
        let same_exe_new_process = Icon { birth: 101, ..fresh.clone() };
        assert!(recovered_icon(&Icons(vec![same_exe_new_process]), &before, at, true).is_none());
        let old_registration = Icon { registered_at: at - Duration::from_secs(1), ..fresh.clone() };
        assert!(recovered_icon(&Icons(vec![old_registration]), &before, at, true).is_none());
        let unrelated = Icon { id: Id::Window(201, 9), token: next_token(), ..fresh.clone() };
        assert!(recovered_icon(&Icons(vec![fresh, unrelated]), &before, at, true).is_none());
    }

    #[test]
    fn stale_route_recovers_before_dispatch_and_never_replays_a_queued_gesture() {
        let before = Icon { callback: 0x8001, version: Some(4), adopted: false, ..snapshot() };
        let after = Icon { callback: 0x8002, ..before.clone() };
        let mut sends = 0;
        assert!(activate_icon(&before, "right", |_| Ok(Some(after)), |_| panic!("fake menu"), |_, _| {
            sends += 1;
            Ok(sends == 2)
        }).is_ok());
        assert_eq!(sends, 2);
        assert!(activate_icon(&before, "left", |_| panic!("a queued gesture is not replayed"), |_| panic!("fallback"), |_, _| Ok(true)).is_ok());
    }

    #[test]
    fn old_live_window_can_retire_only_after_native_confirmation_and_unique_fresh_registration() {
        let before = snapshot();
        let since = Instant::now();
        let new = Icon { id: Id::Window(200, 8), window: 200, uid: 8, token: next_token(),
            adopted: false, callback: 0x8002, version: Some(4), registered_at: since, ..before.clone() };
        let mut icons = Icons(vec![before.clone(), new.clone()]);
        let pair = retired_pair(&icons, &before, since, true).unwrap();
        assert!(transfer_retired(&mut icons, &before, since, true, &pair, false).is_none());
        assert_eq!(icons.0.len(), 2);
        // Ambiguity or a changed callback during the native probe cannot transfer.
        let another = Icon { token: next_token(), window: 201, ..new.clone() };
        icons.0.push(another);
        assert!(transfer_retired(&mut icons, &before, since, true, &pair, true).is_none());
        icons.0.pop();
        assert!(retired_pair(&icons, &before, since, false).is_none());
        let known = transfer_retired(&mut icons, &before, since, true, &pair, true).unwrap();
        assert_eq!(icons.0.len(), 1);
        assert_eq!((known.token, known.window, known.callback), (before.token, 200, 0x8002));
    }

    #[test]
    fn accepted_guid_only_updates_existing_live_registration_but_never_redirects_callback() {
        let before = Icon { id: Id::Guid(11), callback: 0x8001, adopted: false, ..snapshot() };
        let mut icons = Icons(vec![before.clone()]);
        let version = Message { op: SET_VERSION, flags: HAS_GUID, guid: Some(11), version: 4, ..Default::default() };
        icons.learn_guid_only(false, &version, None, |_| true);
        icons.learn_guid_only(true, &version, None, |_| false);
        assert_eq!(icons.0[0].version, None);
        icons.learn_guid_only(true, &version, None, |_| true);
        assert_eq!(icons.0[0].version, Some(4));
        let metadata = Message { op: MODIFY, flags: HAS_GUID | HAS_TIP | HAS_MESSAGE,
            guid: Some(11), callback: 0x8002, tip: "new".into(), ..Default::default() };
        assert!(icons.learn_guid_only(true, &metadata, None, |_| true));
        assert_eq!((icons.0[0].window, icons.0[0].uid, icons.0[0].callback), (before.window, before.uid, before.callback));
        let delete = Message { op: DELETE, ..version };
        assert!(!icons.learn_guid_only(false, &delete, None, |_| false));
        assert!(icons.learn_guid_only(true, &delete, None, |_| false));
        assert!(icons.0.is_empty());
    }

    #[test]
    fn guid_matches_the_message_form() {
        let text = guid_from("{7820AE82-23E3-4229-82C1-E41CB67D5B9C}").unwrap();
        assert!(privacy(Id::Guid(text)).is_some());
        assert!(guid_from("{12}").is_none());
    }
}
