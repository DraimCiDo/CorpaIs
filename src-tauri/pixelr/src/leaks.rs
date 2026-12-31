// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Finds processes that only ever take more (pure): their memory or their open
//! handles rise for minutes and never come down again. It is a hint, no proof.

use std::collections::HashMap;

use super::calc::{AppRow, ProcId};

/// How often one is written down, and how many are kept: ten minutes.
const EVERY_MS: u64 = 30_000;
const KEPT: usize = 20;
/// So many are needed before anything is said.
const LEAST: usize = 14;
/// How much more it has to be than at the beginning, at least.
const MEMORY: u64 = 200 << 20;
const HANDLES: u64 = 2_000;
/// And how much more in proportion.
const GROWN: f64 = 1.3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leak {
    Memory { from: u64, to: u64 },
    Handles { from: u64, to: u64 },
}

#[derive(Clone, Debug, Default)]
pub struct Leaks {
    seen: HashMap<ProcId, Vec<(u64, u64)>>,
    last_ms: Option<u64>,
    found: HashMap<ProcId, Leak>,
}

/// Whether these only go up: the least of each third is more than the most of
/// the one before.
fn climbs(all: &[u64], least: u64) -> Option<(u64, u64)> {
    let third = all.len() / 3;
    let parts = [&all[..third], &all[third..2 * third], &all[2 * third..]];
    let low = |p: &[u64]| p.iter().copied().min().unwrap_or(0);
    let high = |p: &[u64]| p.iter().copied().max().unwrap_or(0);
    let (from, to) = (all.first().copied()?, all.last().copied()?);
    let up = high(parts[0]) < low(parts[1]) && high(parts[1]) < low(parts[2]);
    (up && to >= from + least && to as f64 >= from as f64 * GROWN).then_some((from, to))
}

impl Leaks {
    /// With another look at all processes; most of the time there is nothing to do yet.
    pub fn with(self, apps: &[AppRow], now_ms: u64) -> Leaks {
        if self.last_ms.is_some_and(|t| now_ms.saturating_sub(t) < EVERY_MS) {
            return self;
        }
        let mut before = self.seen;
        let seen: HashMap<ProcId, Vec<(u64, u64)>> = apps
            .iter()
            .flat_map(|a| &a.procs)
            .map(|p| {
                let mut all = before.remove(&p.id).unwrap_or_default();
                all.push((p.mem, p.handles.into()));
                let gone = all.len().saturating_sub(KEPT);
                all.drain(..gone);
                (p.id, all)
            })
            .collect();
        let leak = |all: &Vec<(u64, u64)>| {
            if all.len() < LEAST {
                return None;
            }
            let of = |f: fn(&(u64, u64)) -> u64| all.iter().map(f).collect::<Vec<_>>();
            climbs(&of(|s| s.1), HANDLES).map(|(from, to)| Leak::Handles { from, to }).or_else(|| climbs(&of(|s| s.0), MEMORY).map(|(from, to)| Leak::Memory { from, to }))
        };
        let found = seen.iter().filter_map(|(id, all)| Some((*id, leak(all)?))).collect();
        Leaks { seen, last_ms: Some(now_ms), found }
    }

    pub fn of(&self, id: ProcId) -> Option<Leak> {
        self.found.get(&id).copied()
    }

    /// The first of an app's processes that does.
    pub fn of_app(&self, app: &AppRow) -> Option<Leak> {
        if self.found.is_empty() { None } else { app.procs.iter().find_map(|p| self.of(p.id)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::ProcRow;

    fn proc(pid: u32, cpu: f32, mem_mb: u64) -> ProcRow {
        ProcRow { id: ProcId { pid, create_time: 1 }, cpu, mem: mem_mb << 20, ..ProcRow::default() }
    }

    fn app(name: &str, windowed: bool, procs: Vec<ProcRow>) -> AppRow {
        AppRow { key: name.into(), name: name.into(), path: None, cpu: 0.0, mem: 0, io: 0, gpu: 0.0, protected: false, windowed, procs }
    }

    fn after(mem_mb: impl Fn(u64) -> u64, handles: impl Fn(u64) -> u32, looks: u64) -> Leaks {
        (0..looks).fold(Leaks::default(), |l, i| l.with(&[app("A", true, vec![ProcRow { handles: handles(i), ..proc(1, 0.0, mem_mb(i)) }])], i * EVERY_MS))
    }

    fn found(l: &Leaks) -> Option<Leak> {
        l.of(ProcId { pid: 1, create_time: 1 })
    }

    #[test]
    fn one_that_only_grows_is_named_and_one_that_breathes_is_not() {
        assert_eq!(found(&after(|i| 300 + 30 * i, |_| 500, 20)), Some(Leak::Memory { from: 300 << 20, to: 870 << 20 }));
        assert_eq!(found(&after(|_| 300, |i| 1_000 + 400 * i as u32, 15)), Some(Leak::Handles { from: 1_000, to: 6_600 }));
        assert_eq!(found(&after(|i| 300 + 30 * i, |_| 500, 10)), None, "too soon to say");
        assert_eq!(found(&after(|i| 300 + 200 * (i % 5), |_| 500, 20)), None, "it comes down again");
        assert_eq!(found(&after(|i| 9_000 + 15 * i, |_| 500, 20)), None, "little for one so large");
        assert_eq!(found(&after(|i| if i < 8 { 300 } else { 900 }, |_| 500, 20)), None, "a file was opened, once");
    }

    #[test]
    fn it_looks_only_twice_a_minute_and_forgets_who_is_gone() {
        let l = after(|i| 300 + 30 * i, |_| 500, 20);
        let soon = l.clone().with(&[], 19 * EVERY_MS + 5_000);
        assert!(found(&soon).is_some(), "nothing was looked at");
        assert!(found(&l.with(&[], 20 * EVERY_MS)).is_none());
    }
}
