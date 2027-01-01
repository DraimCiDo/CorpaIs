//! Что показывает диспетчер: процессы, железо, автозагрузка, службы, задания,
//! соединения, диски и кто держит файл.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use pixelr::calc::{AppRow, ProcId, ProcRow};
use pixelr::leaks::{Leak, Leaks};
use pixelr::parts::{Card, Metric, Part, ENGINES};
use pixelr::sampler::{Reading, State as Sampler, Totals};
use pixelr::{about, details, disks, holding, services, signed, sockets, startup, sys, tasks, threads};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{State, WebviewWindow};

use crate::programs;

/// Живёт, пока открыто окно диспетчера.
#[derive(Default)]
pub struct Watch(Mutex<Option<Eye>>);

struct Eye {
    sampler: Sampler,
    leaks: Leaks,
}

// SAFETY: указатели внутри — счётчики Windows (PDH). К потоку они не привязаны,
// а вдвоём к ним не подойти: замер идёт под замком.
unsafe impl Send for Eye {}

impl Watch {
    pub fn stop(&self) {
        if let Ok(mut eye) = self.0.lock() {
            *eye = None;
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, Option<Eye>>, String> {
        self.0.lock().map_err(|e| e.to_string())
    }
}

/// Время создания в число JavaScript не помещается, поэтому номер — строка.
pub fn id_text(id: ProcId) -> String {
    format!("{}:{}", id.pid, id.create_time)
}

pub fn id_from(text: &str) -> Result<ProcId, String> {
    let read = || {
        let (pid, time) = text.split_once(':')?;
        Some(ProcId { pid: pid.parse().ok()?, create_time: time.parse().ok()? })
    };
    read().ok_or_else(|| crate::i18n::tr("Неверный номер процесса", "Invalid process ID").into())
}

fn part_text(part: Part) -> String {
    let kind = match part.kind {
        Metric::Cpu => return "cpu".into(),
        Metric::Memory => return "memory".into(),
        Metric::Heat => return "heat".into(),
        Metric::Disk => "disk",
        Metric::Network => "net",
        Metric::Gpu => "gpu",
        Metric::Npu => "npu",
    };
    format!("{kind}:{}", part.id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proc {
    id: String,
    pid: u32,
    /// Кто запустил, если он ещё работает.
    parent: Option<String>,
    cpu: f32,
    memory: u64,
    io: u64,
    gpu: f32,
    admin: bool,
    paused: bool,
    threads: u32,
    handles: u32,
    /// Память или дескрипторы только растут: что, с какого числа и до какого.
    leak: Option<(&'static str, u64, u64)>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    key: String,
    name: String,
    path: String,
    kind: &'static str,
    vital: bool,
    cpu: f32,
    memory: u64,
    io: u64,
    gpu: f32,
    procs: Vec<Proc>,
}

/// Номер родителя мог достаться другому процессу: настоящий родитель старше.
fn parent_of(row: &ProcRow, born: &HashMap<u32, u64>) -> Option<String> {
    let create_time = *born.get(&row.parent)?;
    (row.parent != row.id.pid && create_time <= row.id.create_time).then(|| id_text(ProcId { pid: row.parent, create_time }))
}

fn apps(rows: Vec<AppRow>, leaks: &Leaks) -> Vec<App> {
    let born: HashMap<u32, u64> = rows.iter().flat_map(|a| &a.procs).map(|p| (p.id.pid, p.id.create_time)).collect();
    let kinds = programs::system::kinds(rows.iter().map(|a| (a.path.as_deref().unwrap_or(""), a.protected)));
    rows.into_iter()
        .zip(kinds)
        // «Простой системы» — не программа: это то, что осталось свободным.
        .filter(|(a, _)| a.procs.iter().any(|p| p.id.pid != 0))
        .map(|(a, kind)| App {
            procs: a
                .procs
                .iter()
                .map(|p| Proc {
                    id: id_text(p.id),
                    pid: p.id.pid,
                    parent: parent_of(p, &born),
                    cpu: p.cpu,
                    memory: p.mem,
                    io: p.io,
                    gpu: p.gpu,
                    admin: p.admin,
                    paused: p.paused,
                    threads: p.threads,
                    handles: p.handles,
                    leak: leaks.of(p.id).map(|leak| match leak {
                        Leak::Memory { from, to } => ("memory", from, to),
                        Leak::Handles { from, to } => ("handles", from, to),
                    }),
                })
                .collect(),
            key: a.key,
            name: a.name,
            path: a.path.unwrap_or_default(),
            kind,
            vital: a.protected,
            cpu: a.cpu,
            memory: a.mem,
            io: a.io,
            gpu: a.gpu,
        })
        .collect()
}

fn totals(t: &Totals) -> Value {
    let m = &t.memory;
    json!({
        "cpu": t.cpu, "cores": t.cores, "gpu": t.gpu, "mhz": t.mhz, "uptime": t.uptime_s,
        "read": t.read_bps, "write": t.write_bps, "down": t.down_bps, "up": t.up_bps,
        "processes": m.processes, "threads": m.threads, "handles": m.handles,
        "memory": {
            "used": m.used, "total": m.total, "cached": m.cached, "committed": m.committed, "limit": m.commit_limit,
            "paged": m.paged_pool, "fixed": m.fixed_pool, "compressed": t.compressed, "pageFile": t.page_files,
            "modified": t.lists.map(|l| l.modified), "standby": t.lists.map(|l| l.standby), "free": t.lists.map(|l| l.free),
        },
        "warmth": t.warmth, "slowed": t.slowed, "watts": t.power.map(|p| p.all),
        "disks": t.disks.iter().map(|d| json!({
            "part": part_text(Part { kind: Metric::Disk, id: d.number.into() }), "letters": d.letters, "busy": d.busy,
            "read": d.read_bps, "write": d.write_bps, "wait": d.wait_ms, "queue": d.queue,
        })).collect::<Vec<_>>(),
        "nets": t.nets.iter().map(|n| json!({
            "part": part_text(Part { kind: Metric::Network, id: n.luid }), "name": n.name, "wifi": n.wifi,
            "down": n.down_bps, "up": n.up_bps, "received": n.received, "sent": n.sent,
        })).collect::<Vec<_>>(),
        "cards": t.cards.iter().map(|c| json!({
            "part": part_text(c.part), "busy": c.busy, "own": c.own, "shared": c.shared,
            "engines": ENGINES.iter().zip(c.engines).filter_map(|((_, name), v)| Some((name, v?))).collect::<Vec<_>>(),
            "celsius": c.sensors.celsius, "fan": c.sensors.fan_rpm, "power": c.sensors.power,
        })).collect::<Vec<_>>(),
    })
}

/// Замер. `None` — окно свёрнуто, и мерить незачем.
#[tauri::command(async)]
pub fn tm_read(window: WebviewWindow, watch: State<'_, Watch>) -> Result<Option<Value>, String> {
    if window.is_minimized().unwrap_or(false) {
        return Ok(None);
    }
    let mut guard = watch.lock()?;
    let eye = guard.get_or_insert_with(|| {
        let eye = Eye { sampler: Sampler::new(), leaks: Leaks::default() };
        // Первый замер сравнивается с точкой отсчёта: ей нужно чуть отстоять.
        std::thread::sleep(Duration::from_millis(300));
        eye
    });
    let Reading { totals: all, apps: rows } = eye.sampler.read();
    let now = all.uptime_s * 1000;
    eye.leaks = std::mem::take(&mut eye.leaks).with(&rows, now);
    let apps = apps(rows, &eye.leaks);
    Ok(Some(json!({ "totals": totals(&all), "apps": apps })))
}

/// Что за железо. Меняется редко, поэтому спрашивается один раз.
#[tauri::command(async)]
pub fn tm_about() -> Value {
    let machine = sys::Machine { cards: sys::cards(), ..sys::machine() };
    let facts: BTreeMap<String, Value> = about::ask(&machine)
        .into_iter()
        .map(|(part, facts)| (part_text(part), facts.iter().map(|f| json!({ "name": f.name, "value": f.value, "wide": f.wide })).collect()))
        .collect();
    let card = |c: &Card| json!({ "part": part_text(c.part()), "name": c.name, "own": c.own, "shared": c.shared });
    json!({
        "cpu": machine.cpu, "logical": machine.logical, "facts": facts,
        "cards": machine.cards.iter().map(card).collect::<Vec<_>>(),
    })
}

#[tauri::command(async)]
pub fn tm_details(id: String) -> Result<Value, String> {
    let id = id_from(&id)?;
    let d = details::read(id.pid);
    let path = sys::exe_path(id.pid);
    Ok(json!({
        "command": d.command, "user": d.user, "priority": d.priority, "efficient": d.efficient,
        // Маски до 64 бит — строками.
        "cores": d.cores.map(|(own, all)| (own.to_string(), all.to_string())),
        "signed": path.map(|p| signed::of(Path::new(&p)).words()).unwrap_or_default(),
    }))
}

#[tauri::command(async)]
pub fn tm_threads(id: String) -> Result<Value, String> {
    let id = id_from(&id)?;
    let modules = threads::modules(id.pid);
    let list = threads::threads(id.pid, modules.as_deref().unwrap_or_default());
    Ok(json!({
        "threads": list.iter().map(|t| json!({ "id": t.id, "cpu": t.cpu / 10_000, "priority": t.priority, "state": match t.state {
            "Работает" => crate::i18n::tr("Работает", "Running"),
            "Остановлен" => crate::i18n::tr("Остановлен", "Suspended"),
            "Ждёт" => crate::i18n::tr("Ждёт", "Waiting"),
            "Завершён" => crate::i18n::tr("Завершён", "Terminated"),
            "Готов" => crate::i18n::tr("Готов", "Ready"),
            other => other,
        }, "from": t.from })).collect::<Vec<_>>(),
        "modules": modules.map(|all| all.into_iter().map(|m| m.path).collect::<Vec<_>>()),
    }))
}

/// Открытые файлы. `None` — Windows не даёт заглянуть.
#[tauri::command(async)]
pub fn tm_files(id: String) -> Result<Option<Vec<String>>, String> {
    let mut files = holding::files_of(id_from(&id)?.pid);
    if let Some(files) = &mut files {
        files.sort_by_key(|f| f.to_lowercase());
        files.dedup();
    }
    Ok(files)
}

#[tauri::command(async)]
pub fn tm_signed(path: String) -> String {
    signed::of(Path::new(&path)).words()
}

const PLACES: [(startup::Place, &str); 5] = [
    (startup::Place::Mine, "mine"),
    (startup::Place::All, "all"),
    (startup::Place::All32, "all32"),
    (startup::Place::MyFolder, "myFolder"),
    (startup::Place::AllFolder, "allFolder"),
];

pub fn place_from(text: &str) -> Result<startup::Place, String> {
    PLACES.iter().find(|p| p.1 == text).map(|p| p.0).ok_or_else(|| crate::i18n::tr("Неизвестное место автозагрузки", "Unknown startup location").into())
}

#[tauri::command(async)]
pub fn tm_startup() -> Vec<Value> {
    startup::entries()
        .into_iter()
        .map(|e| {
            let program = startup::unfolded(&startup::answers_for(&e.command).unwrap_or_else(|| startup::program_of(&e.command)));
            let known = Path::new(&program).is_file();
            json!({
                "place": PLACES.iter().find(|p| p.0 == e.place).map(|p| p.1), "mine": e.place.is_mine(), "name": e.name,
                "title": if known { programs::title(&program) } else { e.name.clone() },
                "program": program, "missing": !known, "command": e.command, "on": e.on,
            })
        })
        .collect()
}

#[tauri::command(async)]
pub fn tm_services() -> Vec<Value> {
    services::all()
        .into_iter()
        .map(|s| {
            let state = match s.state {
                services::State::Running => "running",
                services::State::Stopped => "stopped",
                services::State::Between => "between",
            };
            json!({ "needed": services::is_needed(&s.name), "name": s.name, "title": s.title, "state": state, "pid": s.pid, "start": s.start })
        })
        .collect()
}

#[tauri::command(async)]
pub fn tm_tasks() -> Vec<Value> {
    super::act::com();
    tasks::all()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name(), "windows": t.is_windows(), "path": t.path, "on": t.on, "runs": t.runs,
                "last": t.last, "next": t.next, "result": t.result, "program": t.program,
            })
        })
        .collect()
}

/// Все, кто сейчас работает, по номеру.
fn running() -> HashMap<u32, sys::ProcRaw> {
    sys::ProcReader::default().read().into_iter().map(|p| (p.id.pid, p)).collect()
}

/// Имя и файл процесса. Путь к защищённым Windows не говорит: остаётся имя файла.
fn owner(pid: u32, all: &HashMap<u32, sys::ProcRaw>) -> (String, String) {
    let path = sys::exe_path(pid).unwrap_or_default();
    let name = match all.get(&pid) {
        _ if pid == 4 => crate::i18n::tr("Система", "System").into(),
        _ if !path.is_empty() => programs::title(&path),
        Some(p) => pixelr::calc::plain_name(&p.image),
        None => crate::trf!("Процесс {pid}", "Process {pid}"),
    };
    (name, path)
}

#[tauri::command(async)]
pub fn tm_sockets() -> Vec<Value> {
    let running = running();
    let mut known: HashMap<u32, (String, String)> = HashMap::new();
    sockets::all()
        .into_iter()
        // Уже закрытые, без хозяина: Windows ещё минуту держит их номера.
        .filter(|s| s.pid != 0)
        .map(|s| {
            let state = match s.state {
                sockets::State::Listening => "listening",
                sockets::State::Connected => "connected",
                sockets::State::Passing => "passing",
                sockets::State::Open => "open",
            };
            let (name, path) = known.entry(s.pid).or_insert_with(|| owner(s.pid, &running)).clone();
            json!({ "tcp": s.tcp, "local": s.local, "remote": s.remote, "state": state, "pid": s.pid, "name": name, "path": path })
        })
        .collect()
}

#[tauri::command(async)]
pub fn tm_disks() -> Vec<Value> {
    disks::all()
        .into_iter()
        .map(|d| {
            let rooms: Vec<_> = d.letters.split(' ').filter(|l| !l.is_empty()).filter_map(|l| about::room(l).map(|(free, all)| (l, free, all))).collect();
            json!({
                "number": d.number, "name": d.name, "kind": d.kind, "size": d.size, "rooms": rooms, "failing": d.failing,
                "left": d.health.and_then(|h| h.left), "celsius": d.health.and_then(|h| h.celsius), "state": d.state(), "about": d.about(),
            })
        })
        .collect()
}

/// Больше одному человеку не просмотреть.
const MOST: usize = 400;

/// Кто держит файл или папку. Если такого пути нет, ищет слово среди всего открытого.
#[tauri::command(async)]
pub fn tm_holders(query: String) -> Result<Value, String> {
    let wanted = query.trim().trim_matches('"').to_string();
    if wanted.chars().count() < 2 {
        return Err(crate::i18n::tr("Введите путь или хотя бы два знака имени", "Enter a path or at least two characters of a name").into());
    }
    let running = running();
    let mut found: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut cut = false;
    let path = Path::new(&wanted);
    if path.is_absolute() && path.exists() {
        holding::who_holds(path, &AtomicBool::new(false), |all, looked| {
            found = all.iter().map(|(pid, files)| (*pid, files.iter().map(|f| f.display().to_string()).collect())).collect();
            cut = looked == holding::Looked::Most;
        });
    } else {
        let word = wanted.to_lowercase();
        let all: Vec<_> = running.values().map(|p| (p.id, sys::exe_path(p.id.pid))).collect();
        let (held, _) = holding::everything(&all);
        let mut some = held.into_iter().filter(|h| h.path.to_lowercase().contains(&word));
        for h in some.by_ref().take(MOST) {
            found.entry(h.id.pid).or_default().push(h.path);
        }
        cut = some.next().is_some();
    }
    let rows: Vec<Value> = found
        .into_iter()
        .filter_map(|(pid, mut files)| {
            files.sort();
            files.dedup();
            let (name, path) = owner(pid, &running);
            let process = running.get(&pid)?;
            let place = Some(path.as_str()).filter(|p| !p.is_empty());
            let vital = pid == 4 || pixelr::calc::is_protected(&process.image, place, &sys::windows_dir());
            Some(json!({ "id": id_text(process.id), "pid": pid, "name": name, "path": path, "vital": vital, "files": files }))
        })
        .collect();
    Ok(json!({ "rows": rows, "cut": cut }))
}

#[tauri::command(async)]
pub fn tm_pick(app: tauri::AppHandle, folder: bool) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().file().set_title(crate::i18n::tr("Кто это держит", "Find the process using this file"));
    let picked = if folder { dialog.blocking_pick_folder() } else { dialog.blocking_pick_file() };
    Some(picked?.into_path().ok()?.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_survive_the_way_to_the_window_and_back() {
        let id = ProcId { pid: 42, create_time: 134_100_000_000_000_001 };
        assert_eq!(id_from(&id_text(id)), Ok(id));
        assert!(id_from("42").is_err() && id_from("a:b").is_err());
    }

    #[test]
    fn a_parent_is_older_than_its_child() {
        let row = |pid, parent, create_time| ProcRow { id: ProcId { pid, create_time }, parent, ..Default::default() };
        let born = HashMap::from([(1, 10), (2, 50)]);
        assert_eq!(parent_of(&row(3, 1, 20), &born).as_deref(), Some("1:10"));
        assert_eq!(parent_of(&row(3, 2, 20), &born), None, "номер уже у другого");
        assert_eq!((parent_of(&row(3, 9, 20), &born), parent_of(&row(1, 1, 10), &born)), (None, None));
    }

    #[test]
    fn a_reading_becomes_what_the_window_draws() {
        let mut sampler = Sampler::new();
        std::thread::sleep(Duration::from_millis(100));
        let r = sampler.read();
        let rows = apps(r.apps, &Leaks::default());
        let me = std::process::id();
        assert!(rows.iter().any(|a| a.procs.iter().any(|p| p.pid == me)) && rows.iter().all(|a| a.procs.iter().all(|p| p.pid != 0)));
        assert!(rows.iter().any(|a| a.vital && a.kind == "system"));
        let t = totals(&r.totals);
        assert!(t["memory"]["total"].as_u64().unwrap() > 0 && t["disks"][0]["part"].as_str().unwrap().starts_with("disk:"));
    }
}
