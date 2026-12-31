// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Pure calculations for the task manager: from what Windows counted to the
//! rows the list shows.

use std::collections::HashMap;

/// A process: its number alone can be given to another one later.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ProcId {
    pub pid: u32,
    pub create_time: u64,
}

/// What Windows has counted for a process since it started.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counted {
    pub cpu_100ns: u64,
    /// Everything read and written: files, but also pipes and the network.
    pub io_bytes: u64,
}

/// A process as it is now.
#[derive(Clone, Debug, Default)]
pub struct ProcNow {
    pub id: ProcId,
    pub parent: u32,
    pub image: String,
    pub path: Option<String>,
    pub counted: Counted,
    pub mem: u64,
    pub gpu: f32,
    /// Ending it takes an administrator.
    pub admin: bool,
    /// It has a window the user can see.
    pub windowed: bool,
    pub threads: u32,
    pub handles: u32,
    pub paused: bool,
}

/// One process in the list.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProcRow {
    pub id: ProcId,
    pub parent: u32,
    pub counted: Counted,
    /// 0..=100, of the whole machine.
    pub cpu: f32,
    pub mem: u64,
    /// Bytes a second.
    pub io: u64,
    pub gpu: f32,
    /// Ending it takes an administrator.
    pub admin: bool,
    pub threads: u32,
    pub handles: u32,
    /// It stands still until somebody lets it go on.
    pub paused: bool,
    /// Bytes a second over the network, where that is known.
    pub net: u64,
}

/// One program in the list, with all its processes.
#[derive(Clone, Debug, PartialEq)]
pub struct AppRow {
    /// The program's path in small letters; its name where Windows won't tell.
    pub key: String,
    pub name: String,
    pub path: Option<String>,
    pub procs: Vec<ProcRow>,
    pub cpu: f32,
    pub mem: u64,
    pub io: u64,
    pub gpu: f32,
    /// Windows needs it to run.
    pub protected: bool,
    pub windowed: bool,
}

impl AppRow {
    /// None of its processes can be ended without an administrator.
    pub fn admin(&self) -> bool {
        !self.procs.is_empty() && self.procs.iter().all(|p| p.admin)
    }

    pub fn paused(&self) -> bool {
        !self.procs.is_empty() && self.procs.iter().all(|p| p.paused)
    }
}

/// Share of the whole machine (0..=100) used between two samples.
pub fn cpu_percent(prev: u64, cur: u64, elapsed_100ns: u64, cpus: u32) -> f32 {
    if cur < prev || elapsed_100ns == 0 || cpus == 0 {
        return 0.0;
    }
    let part = (cur - prev) as f64 * 100.0 / (elapsed_100ns as f64 * f64::from(cpus));
    part.min(100.0) as f32
}

/// `now` as programs. What a process used comes from the sample `before`; one
/// that wasn't there yet has used nothing.
pub fn group(before: &HashMap<ProcId, Counted>, now: &[ProcNow], elapsed_100ns: u64, cpus: u32, windows_dir: &str) -> Vec<AppRow> {
    let seconds = elapsed_100ns as f64 / 10_000_000.0;
    let mut by_key: HashMap<String, AppRow> = HashMap::new();
    for p in now {
        let was = before.get(&p.id).copied().unwrap_or(p.counted);
        let read = p.counted.io_bytes.saturating_sub(was.io_bytes);
        let row = ProcRow {
            net: 0,
            id: p.id,
            parent: p.parent,
            counted: p.counted,
            cpu: cpu_percent(was.cpu_100ns, p.counted.cpu_100ns, elapsed_100ns, cpus),
            mem: p.mem,
            io: if seconds > 0.0 { (read as f64 / seconds) as u64 } else { 0 },
            gpu: p.gpu,
            admin: p.admin,
            threads: p.threads,
            handles: p.handles,
            paused: p.paused,
        };
        let key = p.path.as_deref().unwrap_or(&p.image).to_lowercase();
        let app = by_key.entry(key.clone()).or_insert_with(|| AppRow {
            key,
            name: plain_name(&p.image),
            path: p.path.clone(),
            procs: Vec::new(),
            cpu: 0.0,
            mem: 0,
            io: 0,
            gpu: 0.0,
            protected: false,
            windowed: false,
        });
        app.cpu = (app.cpu + row.cpu).min(100.0);
        app.mem += row.mem;
        app.io += row.io;
        app.gpu = (app.gpu + row.gpu).min(100.0);
        app.protected |= is_protected(&p.image, p.path.as_deref(), windows_dir);
        app.windowed |= p.windowed;
        app.procs.push(row);
    }
    by_key.into_values().collect()
}

/// `roots` and everything they started, and what those started. A process
/// older than its parent had another one, whose number was used again.
pub fn tree_of(apps: &[AppRow], roots: &[ProcId]) -> Vec<ProcId> {
    let all: Vec<&ProcRow> = apps.iter().flat_map(|a| &a.procs).collect();
    let mut tree: Vec<ProcId> = roots.to_vec();
    let mut at = 0;
    while let Some(&parent) = tree.get(at) {
        let children = all.iter().filter(|p| p.parent == parent.pid && p.id.create_time >= parent.create_time && !tree.contains(&p.id));
        let children: Vec<ProcId> = children.map(|p| p.id).collect();
        tree.extend(children);
        at += 1;
    }
    tree
}

/// "Chrome.exe" is shown as "Chrome", until its own name for itself is known.
pub fn plain_name(image: &str) -> String {
    let stem = image.len().saturating_sub(4);
    match image.get(stem..) {
        Some(end) if stem > 0 && end.eq_ignore_ascii_case(".exe") => image[..stem].to_string(),
        _ => image.to_string(),
    }
}

/// Without these Windows stops, restarts, or loses its desktop.
const PROTECTED: [&str; 17] = [
    "system",
    "registry",
    "secure system",
    "memcompression",
    "memory compression",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "explorer.exe",
];

/// Whether Windows stops or restarts without this one. A program that only
/// borrows such a name lies elsewhere, and can be ended.
pub fn is_protected(image: &str, path: Option<&str>, windows_dir: &str) -> bool {
    let known = PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(image));
    let in_windows = |path: &str| {
        path.get(..windows_dir.len()).is_some_and(|d| d.eq_ignore_ascii_case(windows_dir)) && path[windows_dir.len()..].starts_with('\\')
    };
    known && path.is_none_or(in_windows)
}

/// One engine of a graphics card, from the name Windows counts it under:
/// `pid_4_luid_0x00000000_0x0000C8A1_phys_0_eng_0_engtype_3D`.
#[derive(PartialEq, Eq, Hash)]
struct Engine<'a> {
    adapter: Option<(u32, u32)>,
    /// Which one on the card, with its kind.
    which: &'a str,
}

impl Engine<'_> {
    fn of(name: &str) -> Option<Engine<'_>> {
        let kind = name.rsplit_once("_engtype_").map(|(_, t)| t).filter(|t| !t.trim().is_empty())?;
        let which = name.split_once("_phys_").map_or(kind, |(_, rest)| rest);
        Some(Engine { adapter: adapter(name), which })
    }
}

/// The two halves of the adapter's LUID.
fn adapter(name: &str) -> Option<(u32, u32)> {
    let hex = |s: &str| u32::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?, 16).ok();
    let mut fields = name.split_once("luid_")?.1.split('_');
    Some((hex(fields.next()?)?, hex(fields.next()?)?))
}

/// The low half of the number of the card a count is about.
pub fn adapter_of(name: &str) -> Option<u32> {
    adapter(name).map(|(_, low)| low)
}

/// What an engine is for, in small letters: `videodecode`.
pub fn engine_kind(name: &str) -> Option<String> {
    name.rsplit_once("_engtype_").map(|(_, kind)| kind.trim().to_lowercase()).filter(|k| !k.is_empty())
}

fn pid_of(name: &str) -> Option<u32> {
    name.strip_prefix("pid_")?.split('_').next()?.parse().ok()
}

/// How busy each process keeps the graphics card: its busiest engine, as
/// Windows' own Task Manager counts. `npu` are adapters that are none.
pub fn gpu_by_pid(instances: &[(String, f64)], npu: &[u32]) -> HashMap<u32, f32> {
    let mut engines: HashMap<(u32, Engine), f64> = HashMap::new();
    for (name, v) in instances.iter().filter(|(_, v)| v.is_finite() && *v > 0.0) {
        let (Some(pid), Some(engine)) = (pid_of(name), Engine::of(name)) else { continue };
        if !engine.adapter.is_some_and(|(_, low)| npu.contains(&low)) {
            *engines.entry((pid, engine)).or_insert(0.0) += v;
        }
    }
    engines.into_iter().fold(HashMap::new(), |mut by, ((pid, _), v)| {
        let most = by.entry(pid).or_insert(0.0f32);
        *most = most.max(v.min(100.0) as f32);
        by
    })
}

/// All processes together, engine by engine; then the busiest engine. Only
/// adapters whose low LUID part `keep` accepts. None: nothing is counted.
pub fn engines_percent(instances: &[(String, f64)], keep: impl Fn(Option<u32>) -> bool) -> Option<f32> {
    let mut engines: HashMap<Engine, f64> = HashMap::new();
    for (name, v) in instances.iter().filter(|(_, v)| v.is_finite() && *v >= 0.0) {
        if let Some(engine) = Engine::of(name).filter(|e| keep(e.adapter.map(|(_, low)| low))) {
            *engines.entry(engine).or_insert(0.0) += v;
        }
    }
    let busiest = engines.values().copied().reduce(f64::max)?;
    Some(busiest.min(100.0) as f32)
}

/// Whether any engine on the adapter with this low LUID part is working.
pub fn luid_busy(instances: &[(String, f64)], luid_low: u32) -> bool {
    instances
        .iter()
        .any(|(name, v)| v.is_finite() && *v > 0.0 && Engine::of(name).and_then(|e| e.adapter).is_some_and(|(_, low)| low == luid_low))
}

/// How busy each processor was between two readings of (idle, all) time.
pub fn cores_percent(before: &[(u64, u64)], now: &[(u64, u64)]) -> Vec<f32> {
    before
        .iter()
        .zip(now)
        .map(|(a, b)| {
            let (idle, all) = (b.0.saturating_sub(a.0) as f32, b.1.saturating_sub(a.1) as f32);
            if all > 0.0 { ((1.0 - idle / all) * 100.0).clamp(0.0, 100.0) } else { 0.0 }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: &str = r"C:\Windows";

    fn id(pid: u32) -> ProcId {
        ProcId { pid, create_time: 1 }
    }

    fn now(pid: u32, path: &str) -> ProcNow {
        ProcNow {
            id: id(pid),
            parent: 0,
            image: path.rsplit('\\').next().unwrap().into(),
            path: path.contains('\\').then(|| path.into()),
            counted: Counted::default(),
            mem: 0,
            gpu: 0.0,
            admin: false,
            windowed: false,
            ..ProcNow::default()
        }
    }

    #[test]
    fn cpu_is_a_share_of_all_processors() {
        // Half a second of work in one second, on 4 processors.
        assert_eq!(cpu_percent(0, 5_000_000, 10_000_000, 4), 12.5);
        assert_eq!(cpu_percent(100, 50, 10_000_000, 4), 0.0, "a counter that went back");
        assert_eq!(cpu_percent(0, 5, 0, 4), 0.0, "no time has passed");
    }

    #[test]
    fn a_programs_processes_are_one_row_with_their_sums() {
        let chrome = r"C:\Program Files\Chrome\chrome.exe";
        let before = HashMap::from([(id(1), Counted { cpu_100ns: 0, io_bytes: 1000 }), (id(2), Counted::default())]);
        let rows = group(
            &before,
            &[
                ProcNow { counted: Counted { cpu_100ns: 1_000_000, io_bytes: 3000 }, mem: 10, gpu: 5.0, windowed: true, ..now(1, chrome) },
                ProcNow { counted: Counted { cpu_100ns: 3_000_000, io_bytes: 500 }, mem: 20, gpu: 2.0, admin: true, ..now(2, &chrome.to_uppercase()) },
            ],
            10_000_000,
            1,
            WIN,
        );
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!((r.name.as_str(), r.procs.len(), r.mem), ("chrome", 2, 30));
        assert_eq!((r.cpu, r.io, r.gpu), (40.0, 2500, 7.0));
        assert_eq!((r.procs[0].cpu, r.procs[0].io, r.procs[1].cpu), (10.0, 2000, 30.0));
        assert!(r.windowed && !r.protected);
        assert!(r.procs[1].admin && !r.admin(), "one of the two can still be ended");
    }

    #[test]
    fn two_programs_with_the_same_file_name_stay_apart() {
        let rows = group(&HashMap::new(), &[now(1, r"C:\A\update.exe"), now(2, r"C:\B\update.exe")], 10_000_000, 1, WIN);
        assert_eq!(rows.len(), 2, "ending one must not end the other");
    }

    #[test]
    fn a_process_seen_for_the_first_time_has_used_nothing_yet() {
        let new = ProcNow { counted: Counted { cpu_100ns: 9_000_000, io_bytes: 9000 }, ..now(1, "new.exe") };
        let rows = group(&HashMap::new(), &[new], 10_000_000, 1, WIN);
        assert_eq!((rows[0].cpu, rows[0].io), (0.0, 0));
    }

    #[test]
    fn a_number_used_again_is_another_process() {
        let before = HashMap::from([(ProcId { pid: 1, create_time: 1 }, Counted::default())]);
        let again = ProcNow { id: ProcId { pid: 1, create_time: 2 }, counted: Counted { cpu_100ns: 5_000_000, io_bytes: 0 }, ..now(1, "a.exe") };
        assert_eq!(group(&before, &[again], 10_000_000, 1, WIN)[0].cpu, 0.0);
    }

    #[test]
    fn io_is_counted_by_the_second() {
        let before = HashMap::from([(id(1), Counted::default())]);
        let p = ProcNow { counted: Counted { cpu_100ns: 0, io_bytes: 3000 }, ..now(1, "a.exe") };
        assert_eq!(group(&before, &[p], 20_000_000, 1, WIN)[0].io, 1500, "3000 bytes in two seconds");
    }

    #[test]
    fn what_windows_needs_is_protected_and_a_borrowed_name_is_not() {
        assert!(is_protected("LSASS.exe", None, WIN));
        assert!(is_protected("svchost.exe", Some(r"c:\windows\System32\svchost.exe"), WIN));
        assert!(!is_protected("svchost.exe", Some(r"C:\Users\me\Downloads\svchost.exe"), WIN));
        assert!(!is_protected("svchost.exe", Some(r"C:\WindowsFake\svchost.exe"), WIN));
        assert!(!is_protected("notepad.exe", Some(r"C:\Windows\notepad.exe"), WIN));
        assert!(is_protected("explorer.exe", Some(r"C:\Windows\explorer.exe"), WIN), "the desktop and the taskbar");
    }

    #[test]
    fn a_tree_is_all_a_process_started_but_not_what_only_looks_like_it() {
        let started = |pid, create_time, parent| ProcNow { id: ProcId { pid, create_time }, parent, ..now(pid, "a.exe") };
        let all = [started(1, 10, 0), started(2, 20, 1), started(3, 30, 2), started(4, 5, 1), started(5, 40, 9)];
        let apps = group(&HashMap::new(), &all, 1, 1, WIN);
        let tree: Vec<u32> = tree_of(&apps, &[ProcId { pid: 1, create_time: 10 }]).iter().map(|p| p.pid).collect();
        assert_eq!(tree, [1, 2, 3], "4 is older than 1, so 1 can't have started it");
    }

    #[test]
    fn a_name_is_shown_without_its_ending() {
        assert_eq!(plain_name("Spotify.EXE"), "Spotify");
        assert_eq!(plain_name("Registry"), "Registry");
        assert_eq!(plain_name(".exe"), ".exe", "nothing would be left");
    }

    fn engine(pid: u32, luid: u32, eng: u32, kind: &str, v: f64) -> (String, f64) {
        (format!("pid_{pid}_luid_0x00000000_0x{luid:08X}_phys_0_eng_{eng}_engtype_{kind}"), v)
    }

    #[test]
    fn the_graphics_card_is_as_busy_as_its_busiest_engine() {
        let all = [engine(1, 7, 0, "3D", 20.0), engine(2, 7, 0, "3D", 15.0), engine(1, 7, 3, "VideoDecode", 30.0)];
        assert_eq!(engines_percent(&all, |_| true), Some(35.0));
        assert_eq!(engines_percent(&[], |_| true), None);
        assert_eq!(engines_percent(&[engine(1, 7, 0, "3D", 80.0), engine(2, 7, 0, "3D", 80.0)], |_| true), Some(100.0));
        assert_eq!(engines_percent(&all, |low| low != Some(7)), None, "left out");
        assert_eq!(engines_percent(&[("odd".into(), 5.0), engine(1, 7, 0, "3D", f64::NAN)], |_| true), None);
    }

    #[test]
    fn two_cards_dont_share_an_engine() {
        assert_eq!(engines_percent(&[engine(1, 7, 0, "3D", 40.0), engine(1, 8, 0, "3D", 50.0)], |_| true), Some(50.0));
    }

    #[test]
    fn a_process_has_its_own_busiest_engine() {
        let all = [engine(1, 7, 0, "3D", 20.0), engine(1, 7, 3, "VideoDecode", 30.0), engine(12, 7, 0, "3D", 5.0), engine(1, 9, 0, "Compute", 90.0)];
        let by = gpu_by_pid(&all, &[9]);
        assert_eq!((by.get(&1), by.get(&12), by.get(&2)), (Some(&30.0), Some(&5.0), None));
    }

    #[test]
    fn a_card_is_awake_only_while_one_of_its_engines_works() {
        let all = [engine(1, 7, 0, "3D", 0.0), engine(1, 8, 0, "3D", 0.4)];
        assert!(luid_busy(&all, 8) && !luid_busy(&all, 7) && !luid_busy(&all, 1));
    }

    #[test]
    fn each_processor_has_its_own_share() {
        assert_eq!(cores_percent(&[(0, 0), (100, 100)], &[(25, 100), (200, 200)]), vec![75.0, 0.0]);
        assert_eq!(cores_percent(&[(0, 0)], &[(0, 0)]), vec![0.0], "no time has passed");
        assert!(cores_percent(&[], &[(1, 2)]).is_empty(), "nothing to compare with yet");
    }
}
