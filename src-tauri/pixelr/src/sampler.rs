// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! The sampling thread: one reading of everything a second, for as long as
//! the window is there.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::calc::{self, AppRow, Counted, ProcId, ProcNow};
use super::parts::{self, Card, CardNow, DiskNow, Lists, NetNow, Power};
use super::parts::Metric;
use super::sys::{self, Known, Memory, Pdh, ProcReader};

const EVERY: Duration = Duration::from_secs(1);
/// The first comes sooner, so the window fills almost at once.
const FIRST: Duration = Duration::from_millis(300);

/// What the whole machine does.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub memory: Memory,
    pub read_bps: u64,
    pub write_bps: u64,
    pub down_bps: u64,
    pub up_bps: u64,
    /// None: this PC counts nothing for its graphics card.
    pub gpu: Option<f32>,
    pub uptime_s: u64,
    /// The processor's speed now.
    pub mhz: Option<f32>,
    /// How warm it is inside, in °C, where the PC says.
    pub warmth: Option<f32>,
    /// Each place in it that says so, with Windows' name for it.
    pub zones: Vec<(String, f32)>,
    /// The PC holds itself back to get cooler. None: it doesn't say.
    pub slowed: Option<bool>,
    /// What the processor uses.
    pub power: Option<Power>,
    /// None: Windows doesn't say.
    pub lists: Option<Lists>,
    /// How much memory what was squeezed takes.
    pub compressed: u64,
    /// The page files: in use, and how large they are.
    pub page_files: (u64, u64),
    pub disks: Vec<DiskNow>,
    pub nets: Vec<NetNow>,
    pub cards: Vec<CardNow>,
}

#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub totals: Totals,
    pub apps: Vec<AppRow>,
}

/// Runs until it is dropped.
pub struct Sampler {
    now: Sender<()>,
}

impl Sampler {
    /// `send` gets each reading, on the sampling thread.
    pub fn start(send: impl Fn(Reading) + Send + 'static) -> std::io::Result<Sampler> {
        let (now, asked) = channel::<()>();
        std::thread::Builder::new().name("sampler".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut state = State::new();
            let mut wait = FIRST;
            while asked.recv_timeout(wait) != Err(RecvTimeoutError::Disconnected) {
                send(state.read());
                wait = EVERY;
            }
        })?;
        Ok(Sampler { now })
    }

    /// Something has changed: reads now, not only when the second is over.
    pub fn read_now(&self) {
        let _ = self.now.send(());
    }
}

/// What the last reading counted, to compare the next one with.
struct Before {
    at: Instant,
    procs: HashMap<ProcId, Counted>,
    all: (u64, u64),
    cores: Vec<(u64, u64)>,
    nets: Vec<NetNow>,
}

pub struct State {
    procs: ProcReader,
    known: Known,
    pdh: Option<Pdh>,
    cards: Vec<Card>,
    mhz: Option<u32>,
    windows_dir: String,
    cpus: u32,
    before: Before,
}

impl State {
    pub fn new() -> State {
        let mut procs = ProcReader::default();
        let pdh = Pdh::open();
        if let Some(p) = &pdh {
            p.collect();
        }
        State {
            before: Before {
                at: Instant::now(),
                procs: procs.read().into_iter().map(|p| (p.id, p.counted)).collect(),
                all: sys::system_times().unwrap_or_default(),
                cores: sys::core_times(),
                nets: sys::nets(),
            },
            procs,
            known: Known::default(),
            pdh,
            cards: sys::cards(),
            mhz: sys::cpu_mhz(),
            windows_dir: sys::windows_dir(),
            cpus: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        }
    }

    pub fn read(&mut self) -> Reading {
        if let Some(p) = &self.pdh {
            p.collect();
        }
        let raw = self.procs.read();
        let now = Before {
            at: Instant::now(),
            procs: raw.iter().map(|p| (p.id, p.counted)).collect(),
            all: sys::system_times().unwrap_or(self.before.all),
            cores: sys::core_times(),
            nets: sys::nets(),
        };
        let elapsed = now.at - self.before.at;
        let engines = self.pdh.as_ref().map(Pdh::gpu_instances).unwrap_or_default();
        let squeezed = raw.iter().filter(|p| ["Memory Compression", "MemCompression"].contains(&p.image.as_str())).map(|p| p.mem).sum();
        let apps = self.apps(raw, &engines, elapsed);
        let totals = Totals { compressed: squeezed, ..self.totals(&now, &engines, elapsed) };
        self.known.keep(&now.procs.keys().copied().collect::<HashSet<_>>());
        self.before = now;
        Reading { totals, apps }
    }

    fn apps(&mut self, raw: Vec<sys::ProcRaw>, engines: &[(String, f64)], elapsed: Duration) -> Vec<AppRow> {
        let npus: Vec<u32> = self.cards.iter().filter(|c| c.npu).map(|c| c.luid.0).collect();
        let gpu = calc::gpu_by_pid(engines, &npus);
        let windowed = sys::windowed();
        let now: Vec<ProcNow> = raw
            .into_iter()
            .map(|p| {
                let (path, admin) = self.known.proc(p.id);
                ProcNow {
                    gpu: gpu.get(&p.id.pid).copied().unwrap_or(0.0),
                    windowed: windowed.contains(&p.id.pid),
                    id: p.id,
                    parent: p.parent,
                    image: p.image,
                    counted: p.counted,
                    mem: p.mem,
                    threads: p.threads,
                    handles: p.handles,
                    paused: p.paused,
                    path,
                    admin,
                }
            })
            .collect();
        calc::group(&self.before.procs, &now, elapsed.as_nanos() as u64 / 100, self.cpus, &self.windows_dir)
            .into_iter()
            .map(|a| {
                let name = a.path.as_deref().and_then(|p| self.known.name(p));
                AppRow { name: name.unwrap_or(a.name), ..a }
            })
            .collect()
    }

    fn totals(&self, now: &Before, engines: &[(String, f64)], elapsed: Duration) -> Totals {
        let a_second = |was: u64, is: u64| (is.saturating_sub(was) as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
        let counts = self.pdh.as_ref().map(Pdh::disks).unwrap_or_default();
        let of_all = |i: usize| counts[i].iter().find(|c| c.0 == "_Total").map_or(0, |c| c.1.max(0.0) as u64);
        let nets: Vec<NetNow> = now
            .nets
            .iter()
            .map(|n| {
                // One that is new has done nothing yet that is known.
                let was = self.before.nets.iter().find(|b| b.luid == n.luid).unwrap_or(n);
                NetNow { down_bps: a_second(was.received, n.received), up_bps: a_second(was.sent, n.sent), ..n.clone() }
            })
            .collect();
        let (own, shared) = self.pdh.as_ref().map(Pdh::card_memory).unwrap_or_default();
        let mut cards = parts::cards(&self.cards, engines, &own, &shared);
        for (now, card) in cards.iter_mut().zip(&self.cards) {
            // Only a card that is awake is asked how warm it is: asking would
            // wake a laptop's sleeping one.
            if !card.npu && calc::luid_busy(engines, card.luid.0) {
                now.sensors = sys::sensors(card);
            }
        }
        let zones = self.pdh.as_ref().map(Pdh::zones).unwrap_or_default();
        let busiest = |kind| cards.iter().filter(|c| c.part.kind == kind).map(|c| c.busy).reduce(f32::max);
        Totals {
            cpu: calc::cores_percent(&[self.before.all], &[now.all])[0],
            cores: calc::cores_percent(&self.before.cores, &now.cores),
            memory: sys::memory(),
            read_bps: of_all(1),
            write_bps: of_all(2),
            down_bps: nets.iter().map(|n| n.down_bps).sum(),
            up_bps: nets.iter().map(|n| n.up_bps).sum(),
            gpu: busiest(Metric::Gpu),
            uptime_s: sys::uptime(),
            mhz: self.pdh.as_ref().and_then(Pdh::speed).zip(self.mhz).map(|(share, mhz)| share * mhz as f32),
            warmth: zones.iter().map(|z| z.1).reduce(f32::max),
            zones,
            slowed: self.pdh.as_ref().and_then(Pdh::slowed),
            power: self.pdh.as_ref().and_then(|p| parts::power(&p.meters())),
            lists: self.pdh.as_ref().and_then(Pdh::lists),
            compressed: 0,
            page_files: sys::page_files(),
            disks: parts::disks(&counts),
            nets,
            cards,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a reading takes; prints only numbers.
    #[test]
    #[ignore]
    fn live_reading() {
        let mut state = State::new();
        std::thread::sleep(EVERY);
        state.read();
        let times: Vec<u128> = (0..6)
            .map(|_| {
                std::thread::sleep(Duration::from_millis(400));
                let t = Instant::now();
                state.read();
                t.elapsed().as_micros()
            })
            .collect();
        println!("a reading takes {times:?} µs");
    }

    #[test]
    fn a_reading_has_this_program_and_the_machine_and_stops_when_dropped() {
        let (tx, rx) = channel();
        let sampler = Sampler::start(move |r| drop(tx.send(r))).unwrap();
        let r = rx.recv_timeout(Duration::from_secs(20)).expect("a reading");
        let mine = r.apps.iter().find(|a| a.procs.iter().any(|p| p.id.pid == std::process::id())).expect("this program");
        assert!(mine.mem > 0 && !mine.protected && !mine.admin());
        assert!(r.apps.iter().any(|a| a.protected), "Windows' own are there and protected");
        assert!(r.totals.memory.total > 0 && !r.totals.cores.is_empty() && (0.0..=100.0).contains(&r.totals.cpu));
        let t = &r.totals;
        assert!(!t.disks.is_empty() && t.disks.iter().any(|d| d.letters.contains(&sys::windows_dir()[..2])), "{:?}", t.disks);
        assert!(t.memory.paged_pool > 0 && t.memory.fixed_pool > 0 && t.lists.is_some_and(|l| l.standby + l.modified + l.free < t.memory.total));
        assert!(t.mhz.is_none_or(|m| (100.0..10_000.0).contains(&m)), "{:?}", t.mhz);
        println!("{} disks, {} networks, {} cards", t.disks.len(), t.nets.len(), t.cards.len());
        drop(sampler);
        // The thread ends, and its sender with it.
        while rx.recv_timeout(Duration::from_secs(20)).is_ok() {}
        assert_eq!(rx.try_recv().err(), Some(std::sync::mpsc::TryRecvError::Disconnected));
    }
}
