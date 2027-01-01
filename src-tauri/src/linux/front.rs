//! Что сейчас впереди. Общего способа в Linux нет: в KDE об этом сообщает
//! небольшой сценарий KWin, в Hyprland и Sway — их собственные команды,
//! в X11 — свойства окон. В GNOME Wayland видны только окна XWayland.

use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

use super::{desktop, wayland, Desktop};

/// Активное окно в логических пикселях рабочего стола.
#[derive(Clone, Default, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct Active {
    /// Имя программы маленькими буквами.
    pub process: String,
    pub pid: u32,
    pub desktop: bool,
    pub fullscreen: bool,
    /// x, y, ширина, высота.
    pub area: (i32, i32, i32, i32),
}

#[derive(Clone, Default, Debug, Deserialize)]
#[serde(default)]
pub struct Report {
    pub active: Option<Active>,
    pub programs: Vec<String>,
}

static KWIN: Mutex<Option<Report>> = Mutex::new(None);

struct Receiver;

#[zbus::interface(name = "dev.corpais.Front")]
impl Receiver {
    // Без явного имени zbus назвал бы метод «Report», а сценарий зовёт «report».
    #[zbus(name = "report")]
    fn report(&self, data: &str) {
        if let (Ok(report), Ok(mut slot)) = (serde_json::from_str::<Report>(data), KWIN.lock()) {
            *slot = Some(report);
        }
    }

    #[zbus(name = "pointer")]
    fn pointer(&self, data: &str) {
        if let Ok(pointer) = serde_json::from_str::<Pointer>(data) {
            super::island::pointer_at(pointer.x, pointer.y, pointer.own);
        }
    }
}

/// Курсор где угодно на экране и угол окна острова, если KWin его нашёл.
#[derive(Deserialize)]
struct Pointer {
    x: f64,
    y: f64,
    own: Option<(f64, f64)>,
}

const SERVICE: &str = "dev.corpais.island.Front";
const PLUGIN: &str = "corpais-front";

const SCRIPT: &str = r#"
function name(w) {
    return String(w.resourceClass || w.resourceName || "").toLowerCase();
}
function report() {
    const w = workspace.activeWindow;
    let active = null;
    if (w) {
        const g = w.frameGeometry;
        active = {
            process: name(w), pid: w.pid || 0,
            desktop: !!(w.desktopWindow || w.dock),
            fullscreen: !!w.fullScreen,
            area: [Math.round(g.x), Math.round(g.y), Math.round(g.width), Math.round(g.height)]
        };
    }
    const programs = [];
    for (const other of workspace.windowList()) {
        const n = name(other);
        if (other.normalWindow && n && programs.indexOf(n) < 0) programs.push(n);
    }
    callDBus("dev.corpais.island.Front", "/front", "dev.corpais.Front", "report",
             JSON.stringify({ active: active, programs: programs }));
}
const watched = new Set();
function watch(w) {
    if (!w || watched.has(w)) return;
    watched.add(w);
    w.fullScreenChanged.connect(report);
    w.interactiveMoveResizeFinished.connect(report);
    w.maximizedChanged.connect(report);
}
workspace.windowActivated.connect(function (w) { watch(w); report(); });
workspace.windowRemoved.connect(report);
watch(workspace.activeWindow);
report();

// Курсор: над чужими окнами сам остров его не видит.
function island() {
    for (const w of workspace.windowList()) {
        const g = w.frameGeometry;
        // Окно острова отличается от остальных наших пропорциями 1000 × 460.
        if (w.pid === OWN && !w.normalWindow && Math.abs(g.width * 460 - g.height * 1000) < g.width * 8)
            return [g.x, g.y];
    }
    return null;
}
let sent = 0;
function pointer() {
    sent = Date.now();
    const p = workspace.cursorPos;
    callDBus("dev.corpais.island.Front", "/front", "dev.corpais.Front", "pointer",
             JSON.stringify({ x: p.x, y: p.y, own: island() }));
}
// Мышь шлёт сотни движений в секунду: передаётся не больше 25, и всегда последнее.
const later = new QTimer();
later.singleShot = true;
later.interval = 40;
later.timeout.connect(pointer);
workspace.cursorPosChanged.connect(function () {
    if (Date.now() - sent >= 40) pointer();
    else if (!later.active) later.start();
});
"#;

/// Принимает сообщения сценария и загружает его в KWin.
fn start_kwin() -> Result<(), Box<dyn std::error::Error>> {
    static SERVER: OnceLock<zbus::blocking::Connection> = OnceLock::new();
    let connection = zbus::blocking::connection::Builder::session()?
        .name(SERVICE)?
        .serve_at("/front", Receiver)?
        .build()?;
    let connection = SERVER.get_or_init(|| connection);
    let folder = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir);
    let path = folder.join("corpais-front.js");
    std::fs::write(&path, format!("const OWN = {};\n{SCRIPT}", std::process::id()))?;
    let scripting = zbus::blocking::Proxy::new(
        connection,
        "org.kde.KWin",
        "/Scripting",
        "org.kde.kwin.Scripting",
    )?;
    let _: Result<bool, _> = scripting.call("unloadScript", &(PLUGIN,));
    let id: i32 = scripting.call("loadScript", &(path.to_string_lossy().as_ref(), PLUGIN))?;
    if id < 0 {
        return Err(crate::i18n::tr("KWin не загрузил сценарий", "KWin did not load the script").into());
    }
    scripting.call::<_, _, ()>("start", &())?;
    Ok(())
}

pub fn start() {
    if desktop() == Desktop::Kde && wayland() {
        thread::spawn(|| {
            if let Err(error) = start_kwin() {
                eprintln!("слежение за окнами KWin: {error}");
            }
        });
    }
}

/// Убирает сценарий из KWin при выходе.
pub fn stop() {
    if desktop() == Desktop::Kde && wayland() {
        if let Ok(bus) = super::session_bus() {
            let _ = bus.call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "unloadScript",
                &(PLUGIN,),
            );
        }
    }
}

fn json(program: &str, args: &[&str]) -> Option<Value> {
    serde_json::from_str(&super::output(program, args)?).ok()
}

fn hypr_window(w: &Value) -> Option<Active> {
    let pair = |key: &str| Some((w[key][0].as_i64()? as i32, w[key][1].as_i64()? as i32));
    let (x, y) = pair("at")?;
    let (width, height) = pair("size")?;
    Some(Active {
        process: w["class"].as_str()?.to_lowercase(),
        pid: w["pid"].as_u64().unwrap_or(0) as u32,
        desktop: false,
        // Число в новых версиях, логическое значение в старых.
        fullscreen: w["fullscreen"].as_u64().is_some_and(|f| f >= 2)
            || w["fullscreen"].as_bool() == Some(true),
        area: (x, y, width, height),
    })
}

fn hyprland() -> Report {
    let active = json("hyprctl", &["-j", "activewindow"]);
    let clients = json("hyprctl", &["-j", "clients"]);
    Report {
        active: Some(
            active
                .as_ref()
                .and_then(hypr_window)
                .unwrap_or(Active { desktop: true, ..Default::default() }),
        ),
        programs: clients
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|w| w["class"].as_str().map(str::to_lowercase))
            .collect(),
    }
}

/// Обходит дерево Sway: окна — это листья с именем программы. `covering` —
/// прямоугольник развёрнутого на весь экран предка: развернуть можно и целую
/// группу окон, а у самого окна внутри неё признака нет.
fn sway_tree(node: &Value, covering: Option<(i32, i32, i32, i32)>, report: &mut Report) {
    let rect = || {
        let side = |key| node["rect"][key].as_i64().unwrap_or(0) as i32;
        (side("x"), side("y"), side("width"), side("height"))
    };
    // Рабочие столы Sway тоже помечает fullscreen_mode, но это не окна.
    let container = !matches!(node["type"].as_str(), Some("root" | "output" | "workspace"));
    let full = container && node["fullscreen_mode"].as_u64().is_some_and(|f| f > 0);
    let covering = covering.or_else(|| full.then(rect));
    let process = node["app_id"]
        .as_str()
        .or_else(|| node["window_properties"]["class"].as_str());
    if let Some(process) = process {
        let process = process.to_lowercase();
        if node["focused"].as_bool() == Some(true) {
            report.active = Some(Active {
                process: process.clone(),
                pid: node["pid"].as_u64().unwrap_or(0) as u32,
                desktop: false,
                fullscreen: covering.is_some(),
                area: covering.unwrap_or_else(rect),
            });
        }
        report.programs.push(process);
    }
    for key in ["nodes", "floating_nodes"] {
        for child in node[key].as_array().into_iter().flatten() {
            sway_tree(child, covering, report);
        }
    }
}

fn sway() -> Report {
    let mut report = Report::default();
    if let Some(tree) = json("swaymsg", &["-t", "get_tree", "-r"]) {
        sway_tree(&tree, None, &mut report);
        report.active.get_or_insert(Active { desktop: true, ..Default::default() });
    }
    report
}

pub struct X11 {
    pub connection: RustConnection,
    pub root: Window,
}

impl X11 {
    pub fn open() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        Some(Self { connection, root })
    }

    pub fn atom(&self, name: &str) -> Option<Atom> {
        Some(self.connection.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
    }

    pub fn numbers(&self, window: Window, name: &str) -> Vec<u32> {
        let read = || {
            let reply = self
                .connection
                .get_property(false, window, self.atom(name)?, AtomEnum::ANY, 0, 4096)
                .ok()?
                .reply()
                .ok()?;
            let values = reply.value32()?.collect::<Vec<_>>();
            Some(values)
        };
        read().unwrap_or_default()
    }

    /// Вторая часть WM_CLASS — имя программы.
    pub fn class(&self, window: Window) -> String {
        let read = || {
            let reply = self
                .connection
                .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
                .ok()?
                .reply()
                .ok()?;
            let parts: Vec<&[u8]> = reply.value.split(|&b| b == 0).filter(|p| !p.is_empty()).collect();
            let name = String::from_utf8_lossy(parts.last()?).to_lowercase();
            Some(name)
        };
        read().unwrap_or_default()
    }

    fn describe(&self, window: Window, scale: f64) -> Active {
        let has = |property: &str, value: &str| {
            self.atom(value)
                .is_some_and(|atom| self.numbers(window, property).contains(&atom))
        };
        let area = || {
            let size = self.connection.get_geometry(window).ok()?.reply().ok()?;
            let at = self
                .connection
                .translate_coordinates(window, self.root, 0, 0)
                .ok()?
                .reply()
                .ok()?;
            let logical = |v: f64| (v / scale).round() as i32;
            Some((
                logical(f64::from(at.dst_x)),
                logical(f64::from(at.dst_y)),
                logical(f64::from(size.width)),
                logical(f64::from(size.height)),
            ))
        };
        Active {
            process: self.class(window),
            pid: self.numbers(window, "_NET_WM_PID").first().copied().unwrap_or(0),
            desktop: has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP")
                || has("_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DOCK"),
            fullscreen: has("_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN"),
            area: area().unwrap_or_default(),
        }
    }

    pub fn active_window(&self) -> Option<Window> {
        self.numbers(self.root, "_NET_ACTIVE_WINDOW").first().copied().filter(|&w| w != 0)
    }
}

fn x11() -> Report {
    let Some(x) = X11::open() else {
        return Report::default();
    };
    // В XWayland без активного окна X впереди может быть окно Wayland: оно неизвестно.
    let active = match x.active_window() {
        Some(window) => Some(x.describe(window, 1.0)),
        None if wayland() => None,
        None => Some(Active { desktop: true, ..Default::default() }),
    };
    let mut programs: Vec<String> = x
        .numbers(x.root, "_NET_CLIENT_LIST")
        .into_iter()
        .map(|w| x.class(w))
        .collect();
    programs.retain(|p| !p.is_empty());
    Report { active, programs }
}

fn read() -> Report {
    match desktop() {
        Desktop::Hyprland => hyprland(),
        Desktop::Sway => sway(),
        Desktop::Kde if wayland() => KWIN.lock().ok().and_then(|r| r.clone()).unwrap_or_default(),
        _ => x11(),
    }
}

/// Спрашивают из нескольких мест: ответ запоминается ненадолго.
pub fn report() -> Report {
    static CACHE: Mutex<Option<(Instant, Report)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else {
        return read();
    };
    match cache.as_ref() {
        Some((at, report)) if at.elapsed() < Duration::from_millis(250) => report.clone(),
        _ => {
            let next = read();
            *cache = Some((Instant::now(), next.clone()));
            next
        }
    }
}

/// Имя программы впереди: годится как «откуда скопировали».
pub fn active_process() -> String {
    report().active.map(|a| a.process).unwrap_or_default()
}

/// `own` — монитор острова и левый край, верх и масштаб его окна.
pub fn judge(active: &Active, own: super::island::Spot) -> (bool, bool) {
    let (mx, my, mw, mh) = own.monitor;
    let (x, y, w, h) = active.area;
    let (cx, cy) = (x + w / 2, y + h / 2);
    if active.desktop || mw == 0 || cx < mx || cx >= mx + mw || cy < my || cy >= my + mh {
        return (false, false);
    }
    // Только признак от самой среды: на мониторе без панели окно, просто
    // развёрнутое на всю ширину, занимает столько же места.
    let fullscreen = active.fullscreen;
    // Свёрнутый остров: полоса около 150 точек в обе стороны от середины окна.
    let middle = own.x + (crate::island::WIDTH * own.zoom / 2.0) as i32;
    let half = (150.0 * own.zoom) as i32;
    let covering = y <= own.y + (38.0 * own.zoom) as i32 && x < middle + half && x + w > middle - half;
    (fullscreen, covering)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::island::Spot;

    fn own() -> Spot {
        Spot { monitor: (0, 0, 1920, 1080), x: 580, y: 0, zoom: 1.0 }
    }

    fn window(x: i32, y: i32, w: i32, h: i32) -> Active {
        Active { area: (x, y, w, h), ..Default::default() }
    }

    #[test]
    fn script_calls_the_names_the_service_offers() {
        use zbus::object_server::Interface;
        let mut xml = String::new();
        Receiver.introspect_to_writer(&mut xml, 0);
        for name in ["report", "pointer"] {
            assert!(xml.contains(&format!("<method name=\"{name}\"")), "{xml}");
            assert!(SCRIPT.contains(&format!("\"dev.corpais.Front\", \"{name}\"")));
        }
    }

    #[test]
    fn judges_fullscreen_and_covering() {
        let full = |x| Active { fullscreen: true, ..window(x, 0, 1920, 1080) };
        assert_eq!(judge(&full(0), own()), (true, true));
        // Развёрнутое окно на мониторе без панели — не полноэкранное.
        assert_eq!(judge(&window(0, 0, 1920, 1080), own()), (false, true));
        assert_eq!(judge(&window(0, 40, 1920, 1000), own()), (false, false));
        assert_eq!(judge(&window(800, 10, 300, 300), own()), (false, true));
        assert_eq!(judge(&window(0, 0, 400, 400), own()), (false, false));
        // Соседний монитор острову не мешает.
        assert_eq!(judge(&full(1920), own()), (false, false));
    }

    #[test]
    fn reads_reports_and_trees() {
        let report: Report = serde_json::from_str(
            r#"{"active":{"process":"kate","pid":7,"desktop":false,"fullscreen":true,"area":[0,0,10,10]},"programs":["kate"]}"#,
        )
        .unwrap();
        assert_eq!(report.active.unwrap().process, "kate");
        let tree = serde_json::json!({"nodes":[{"nodes":[{"app_id":"Foot","focused":true,"fullscreen_mode":1,"rect":{"x":1,"y":2,"width":3,"height":4}}]}]});
        let mut found = Report::default();
        sway_tree(&tree, None, &mut found);
        assert_eq!(found.programs, ["foot"]);
        assert!(found.active.unwrap().fullscreen);

        let group = serde_json::json!({"type":"workspace","fullscreen_mode":1,"nodes":[
            {"type":"con","fullscreen_mode":1,"rect":{"x":0,"y":0,"width":1920,"height":1080},"nodes":[
                {"type":"con","app_id":"kate","focused":true,"fullscreen_mode":0,"rect":{"x":0,"y":0,"width":960,"height":1080}}]}]});
        let mut found = Report::default();
        sway_tree(&group, None, &mut found);
        let active = found.active.unwrap();
        assert!(active.fullscreen);
        assert_eq!(active.area, (0, 0, 1920, 1080));

        let plain = serde_json::json!({"type":"workspace","fullscreen_mode":1,"nodes":[{"type":"con","app_id":"kate","focused":true,"fullscreen_mode":0}]});
        let mut found = Report::default();
        sway_tree(&plain, None, &mut found);
        assert!(!found.active.unwrap().fullscreen);
    }
}
