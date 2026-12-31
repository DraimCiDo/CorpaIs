// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What the Performance page is about (pure): the processor, the memory, and
//! every disk, network and graphics card by itself, each with what it does now.

use super::calc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
    Heat,
    Disk,
    Network,
    Gpu,
    Npu,
}

/// One of them. The number tells two disks or two cards apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Part {
    pub kind: Metric,
    pub id: u64,
}

pub const CPU: Part = Part { kind: Metric::Cpu, id: 0 };
pub const MEMORY: Part = Part { kind: Metric::Memory, id: 0 };
pub const HEAT: Part = Part { kind: Metric::Heat, id: 0 };

/// One line in a part's graphs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Line {
    /// In percent.
    Busy,
    Read,
    Written,
    Received,
    Sent,
    /// A graphics card's own memory in use, and what it borrows of the PC's.
    Own,
    Shared,
    /// One of `ENGINES`.
    Engine(usize),
}

/// What a graphics card's engines are for: Windows' word for them, and ours.
pub const ENGINES: [(&str, &str); 6] = [("3d", "3D"), ("copy", "Копирование"), ("videoencode", "Кодирование видео"), ("videodecode", "Декодирование видео"), ("videoprocessing", "Обработка видео"), ("compute", "Вычисления")];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct DiskNow {
    pub number: u32,
    /// "C: D:"
    pub letters: String,
    pub busy: f32,
    pub read_bps: u64,
    pub write_bps: u64,
    /// Reads and writes a second.
    pub reads: f32,
    pub writes: f32,
    /// How long one takes, on average.
    pub wait_ms: f32,
    /// How many wait for their turn.
    pub queue: u32,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct NetNow {
    pub luid: u64,
    pub name: String,
    pub wifi: bool,
    pub down_bps: u64,
    pub up_bps: u64,
    /// Since Windows started.
    pub received: u64,
    pub sent: u64,
}

/// What a card's own meters say; None is what it doesn't tell.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sensors {
    pub celsius: Option<u32>,
    /// The warmest it may get.
    pub limit: Option<u32>,
    pub fan_rpm: Option<u32>,
    /// Of what it may use, in percent.
    pub power: Option<f32>,
    pub memory_mhz: Option<u32>,
}

/// A graphics card or an NPU of this PC.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Card {
    /// Windows' number for it, until the next start; both halves.
    pub luid: (u32, i32),
    pub name: String,
    pub npu: bool,
    pub own: u64,
    pub shared: u64,
    pub vendor: u32,
    pub device: u32,
}

impl Card {
    pub fn part(&self) -> Part {
        Part { kind: if self.npu { Metric::Npu } else { Metric::Gpu }, id: self.luid.0.into() }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct CardNow {
    pub part: Part,
    pub busy: f32,
    /// How busy each of `ENGINES` is. None: it has none of that kind.
    pub engines: [Option<f32>; ENGINES.len()],
    /// Memory in use.
    pub own: u64,
    pub shared: u64,
    pub sensors: Sensors,
}

/// What the processor uses, in watts.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Power {
    pub all: f32,
    pub cores: Option<f32>,
}

/// From what Windows' energy meters count, in thousandths of a watt, for each
/// processor (`rapl_package0_pkg`) and its cores (`..._pp0`).
pub fn power(meters: &[(String, f64)]) -> Option<Power> {
    let sum = |end: &str| {
        let all: Vec<f64> = meters.iter().filter(|(n, v)| n.to_lowercase().ends_with(end) && *v > 0.0).map(|m| m.1 / 1000.0).collect();
        // More than this no processor takes: a meter that has just started.
        (!all.is_empty()).then(|| all.iter().sum::<f64>()).filter(|w| *w < 2000.0).map(|w| w as f32)
    };
    Some(Power { all: sum("_pkg")?, cores: sum("_pp0") })
}

/// Where the memory is that isn't free or used by programs.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Lists {
    /// Has to be written to the disk before it can be used again.
    pub modified: u64,
    /// Kept in case it is needed once more; can be used at once.
    pub standby: u64,
    pub free: u64,
}

/// What Windows counts under one name, for each thing it counts.
pub type Counts = Vec<(String, f64)>;

/// What is counted for each disk, in this order.
pub const DISK_COUNTERS: usize = 7;

/// `0 C: D:` is disk 0 with two letters on it.
fn disk_of(name: &str) -> Option<(u32, String)> {
    let (number, letters) = name.split_once(' ').unwrap_or((name, ""));
    Some((number.parse().ok()?, letters.to_uppercase()))
}

/// The disks from what was counted: idle time in percent, bytes read and
/// written, reads and writes, seconds for one of them, and how many wait.
pub fn disks(counts: &[Counts; DISK_COUNTERS]) -> Vec<DiskNow> {
    let of = |i: usize, name: &str| counts[i].iter().find(|c| c.0 == name).map_or(0.0, |c| c.1.max(0.0));
    let mut all: Vec<DiskNow> = counts[0]
        .iter()
        .filter_map(|(name, idle)| {
            let (number, letters) = disk_of(name)?;
            Some(DiskNow {
                number,
                letters,
                busy: (100.0 - idle.clamp(0.0, 100.0)) as f32,
                read_bps: of(1, name) as u64,
                write_bps: of(2, name) as u64,
                reads: of(3, name) as f32,
                writes: of(4, name) as f32,
                wait_ms: (of(5, name) * 1000.0) as f32,
                queue: of(6, name) as u32,
            })
        })
        .collect();
    all.sort_by_key(|d| d.number);
    all
}

/// What each card does. `engines`, `own` and `shared` are counted by Windows
/// for each process or card, with the card's number in the name.
pub fn cards(cards: &[Card], engines: &[(String, f64)], own: &[(String, f64)], shared: &[(String, f64)]) -> Vec<CardNow> {
    let is = |name: &str, card: &Card| calc::adapter_of(name) == Some(card.luid.0);
    let bytes = |all: &[(String, f64)], card: &Card| all.iter().filter(|(n, _)| is(n, card)).map(|(_, v)| v.max(0.0)).sum::<f64>() as u64;
    cards
        .iter()
        .map(|card| {
            let mine: Vec<(String, f64)> = engines.iter().filter(|(n, _)| is(n, card)).cloned().collect();
            let of_kind = |kind: &str| -> Vec<(String, f64)> { mine.iter().filter(|(n, _)| calc::engine_kind(n).is_some_and(|k| k.starts_with(kind) || (kind == "compute" && k.starts_with("cuda")))).cloned().collect() };
            CardNow {
                part: card.part(),
                busy: calc::engines_percent(&mine, |_| true).unwrap_or(0.0),
                engines: ENGINES.map(|(kind, _)| calc::engines_percent(&of_kind(kind), |_| true)),
                own: bytes(own, card),
                shared: bytes(shared, card),
                sensors: Sensors::default(),
            }
        })
        .collect()
}

/// Each line of every part, with its newest value.
pub fn lines(t: &super::sampler::Totals) -> Vec<((Part, Line), f32)> {
    let share = |part: u64, all: u64| if all > 0 { (part as f64 * 100.0 / all as f64) as f32 } else { 0.0 };
    let mut all = vec![((CPU, Line::Busy), t.cpu), ((MEMORY, Line::Busy), share(t.memory.used, t.memory.total))];
    all.extend(t.warmth.map(|c| ((HEAT, Line::Busy), c)));
    for d in &t.disks {
        let part = Part { kind: Metric::Disk, id: d.number.into() };
        all.extend([((part, Line::Busy), d.busy), ((part, Line::Read), d.read_bps as f32), ((part, Line::Written), d.write_bps as f32)]);
    }
    for n in &t.nets {
        let part = Part { kind: Metric::Network, id: n.luid };
        all.extend([((part, Line::Received), n.down_bps as f32), ((part, Line::Sent), n.up_bps as f32)]);
    }
    for c in &t.cards {
        all.extend([((c.part, Line::Busy), c.busy), ((c.part, Line::Own), c.own as f32), ((c.part, Line::Shared), c.shared as f32)]);
        all.extend(c.engines.iter().enumerate().filter_map(|(i, v)| Some(((c.part, Line::Engine(i)), (*v)?))));
    }
    all
}

/// The parts there are, in the order they are shown.
pub fn all(t: &super::sampler::Totals) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for ((part, _), _) in lines(t) {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    // Also when only a drive or a card tells how warm it is.
    if !parts.contains(&HEAT) {
        parts.insert(2, HEAT);
    }
    // NPUs come last, wherever Windows lists them.
    parts.sort_by_key(|p| p.kind == Metric::Npu);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::Totals;

    fn counts(all: &[(&str, f64)]) -> Counts {
        all.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn every_disk_stands_for_itself() {
        let all = [
            counts(&[("1 E:", 100.2), ("_Total", 90.0), ("0 C: D:", 75.0), ("2", 40.0)]),
            counts(&[("0 C: D:", 5000.0), ("1 E:", 0.0), ("_Total", 5000.0)]),
            counts(&[("0 C: D:", 700.0)]),
            counts(&[("0 C: D:", 12.0)]),
            counts(&[("0 C: D:", 3.0)]),
            counts(&[("0 C: D:", 0.0025)]),
            counts(&[("0 C: D:", 2.0)]),
        ];
        let d = disks(&all);
        assert_eq!(d.iter().map(|d| (d.number, d.letters.as_str(), d.busy)).collect::<Vec<_>>(), [(0, "C: D:", 25.0), (1, "E:", 0.0), (2, "", 60.0)]);
        assert_eq!((d[0].read_bps, d[0].write_bps, d[0].reads, d[0].writes, d[0].wait_ms, d[0].queue), (5000, 700, 12.0, 3.0, 2.5, 2));
    }

    fn card(luid: u32, npu: bool) -> Card {
        Card { luid: (luid, 0), npu, ..Card::default() }
    }

    fn engine(pid: u32, luid: u32, n: u32, kind: &str, v: f64) -> (String, f64) {
        (format!("pid_{pid}_luid_0x00000000_0x{luid:08X}_phys_0_eng_{n}_engtype_{kind}"), v)
    }

    #[test]
    fn a_card_has_its_own_engines_and_memory() {
        let engines = [engine(1, 7, 0, "3D", 20.0), engine(2, 7, 0, "3D", 15.0), engine(1, 7, 3, "VideoDecode", 30.0), engine(1, 7, 4, "Compute_1", 5.0), engine(1, 8, 0, "3D", 90.0), engine(1, 7, 9, "", 99.0)];
        let own = [("luid_0x00000000_0x00000007_phys_0".to_string(), 1000.0), ("luid_0x00000000_0x00000008_phys_0".to_string(), 5.0)];
        let all = cards(&[card(7, false), card(9, true)], &engines, &own, &[]);
        assert_eq!((all[0].busy, all[0].own, all[0].shared), (35.0, 1000, 0));
        assert_eq!(all[0].engines, [Some(35.0), None, None, Some(30.0), None, Some(5.0)]);
        assert_eq!((all[1].part.kind, all[1].busy, all[1].engines[0]), (Metric::Npu, 0.0, None), "it sleeps");
    }

    #[test]
    fn what_all_processors_use_is_added_up() {
        let m = counts(&[("RAPL_Package0_PKG", 26_500.0), ("RAPL_Package1_PKG", 3_500.0), ("RAPL_Package0_PP0", 21_000.0), ("RAPL_Package0_DRAM", 0.0), ("_Total", 0.0)]);
        assert_eq!(power(&m), Some(Power { all: 30.0, cores: Some(21.0) }));
        assert_eq!((power(&counts(&[("_Total", 5.0)])), power(&counts(&[("RAPL_Package0_PKG", 9e12)]))), (None, None));
    }

    #[test]
    fn the_parts_come_in_the_order_windows_has_them() {
        let t = Totals {
            disks: vec![DiskNow { number: 0, ..Default::default() }, DiskNow { number: 1, busy: 9.0, ..Default::default() }],
            nets: vec![NetNow { luid: 55, down_bps: 3, ..Default::default() }],
            cards: cards(&[card(9, true), card(7, false)], &[], &[], &[]),
            ..Totals::default()
        };
        assert_eq!(all(&t).iter().map(|p| (p.kind, p.id)).collect::<Vec<_>>(), [(Metric::Cpu, 0), (Metric::Memory, 0), (Metric::Heat, 0), (Metric::Disk, 0), (Metric::Disk, 1), (Metric::Network, 55), (Metric::Gpu, 7), (Metric::Npu, 9)]);
        let lines = lines(&t);
        assert!(lines.contains(&((Part { kind: Metric::Disk, id: 1 }, Line::Busy), 9.0)) && lines.contains(&((Part { kind: Metric::Network, id: 55 }, Line::Received), 3.0)));
        assert!(!lines.iter().any(|l| matches!(l.0.1, Line::Engine(_))), "what it hasn't isn't drawn");
    }
}
