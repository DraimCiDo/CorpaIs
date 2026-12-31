// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What every app used on each of the last 30 days (pure). Windows counts for a process from its start on, so
//! looking once a minute misses nothing but what lived shorter than that.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::AddAssign;

use serde::{Deserialize, Serialize};

use super::calc::{Counted, ProcId};

/// Days that are kept, with today.
pub const DAYS: i64 = 30;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;
/// What an app used.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Used {
    #[serde(rename = "c")]
    pub cpu_ms: u64,
    #[serde(rename = "i")]
    pub io: u64,
}

impl AddAssign for Used {
    fn add_assign(&mut self, o: Used) {
        self.cpu_ms += o.cpu_ms;
        self.io += o.io;
    }
}

/// A program, and what its processes have been counted for so far.
#[derive(Clone, Debug)]
pub struct Counts {
    pub key: String,
    pub name: String,
    pub procs: Vec<(ProcId, Counted)>,
}

/// One look at the PC.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// Milliseconds since 1970, and how far the clock on the wall is ahead.
    pub now_ms: i64,
    pub offset_ms: i64,
    pub apps: Vec<Counts>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Known {
    pub key: String,
    pub name: String,
}

/// Everything that is kept, as it is written to disk.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    /// The first look ever, and the last (0: none yet).
    pub first_ms: i64,
    last_ms: i64,
    offset_ms: i64,
    /// pid, start, processor time, bytes: what was counted at the last look.
    seen: Vec<(u32, u64, u64, u64)>,
    apps: Vec<Known>,
    /// By day since 1970, then by place in `apps`.
    days: BTreeMap<i64, BTreeMap<usize, Used>>,
}

/// An app with what it used in all the days.
#[derive(Clone, PartialEq, Debug)]
pub struct AppUse {
    pub key: String,
    pub name: String,
    pub used: Used,
}

/// `amount` spread evenly over the time from `from` to `to`: how much of it
/// falls on each day. Nothing gets lost to rounding.
fn spread(from_ms: i64, to_ms: i64, amount: Used) -> Vec<(i64, Used)> {
    let day = |ms: i64| ms.div_euclid(DAY_MS);
    let from_ms = from_ms.min(to_ms);
    let span = (to_ms - from_ms) as u128;
    if span == 0 {
        return vec![(day(to_ms), amount)];
    }
    // How much is used up by the time `ms`: the parts are its differences.
    let by = |ms: i64, all: u64| (u128::from(all) * (ms - from_ms) as u128 / span) as u64;
    let mut parts = Vec::new();
    let mut start = from_ms;
    while start < to_ms {
        let end = ((day(start) + 1) * DAY_MS).min(to_ms);
        let part = |all: u64| by(end, all) - by(start, all);
        parts.push((day(start), Used { cpu_ms: part(amount.cpu_ms), io: part(amount.io) }));
        start = end;
    }
    parts
}

/// When Windows says a process started, in milliseconds since 1970.
fn started_ms(create_time: u64) -> i64 {
    /// From 1601, where Windows' clock starts, to 1970.
    const TO_1970_MS: i64 = 11_644_473_600_000;
    (create_time / 10_000) as i64 - TO_1970_MS
}

impl Ledger {
    /// With what has happened up to this look.
    pub fn looked(&self, look: &Look) -> Ledger {
        let before: HashMap<ProcId, Used> =
            self.seen.iter().map(|&(pid, create_time, cpu_ms, io)| (ProcId { pid, create_time }, Used { cpu_ms, io })).collect();
        let mut l = Ledger {
            first_ms: if self.last_ms == 0 { look.now_ms } else { self.first_ms },
            last_ms: look.now_ms,
            offset_ms: look.offset_ms,
            seen: Vec::new(),
            ..self.clone()
        };
        let mut places: HashMap<String, usize> = l.apps.iter().enumerate().map(|(i, a)| (a.key.clone(), i)).collect();
        for app in &look.apps {
            for (id, counted) in &app.procs {
                let now = Used { cpu_ms: counted.cpu_100ns / 10_000, io: counted.io_bytes };
                l.seen.push((id.pid, id.create_time, now.cpu_ms, now.io));
                let (since, was) = match before.get(id) {
                    Some(was) => (self.last_ms, *was),
                    // Windows' own first processes don't say when they started.
                    None if id.create_time == 0 => (look.now_ms, Used::default()),
                    None => (started_ms(id.create_time), Used::default()),
                };
                let new = Used { cpu_ms: now.cpu_ms.saturating_sub(was.cpu_ms), io: now.io.saturating_sub(was.io) };
                if new == Used::default() {
                    continue;
                }
                let place = *places.entry(app.key.clone()).or_insert_with(|| {
                    l.apps.push(Known { key: app.key.clone(), name: app.name.clone() });
                    l.apps.len() - 1
                });
                for (day, part) in spread(since + look.offset_ms, look.now_ms + look.offset_ms, new) {
                    *l.days.entry(day).or_default().entry(place).or_default() += part;
                }
            }
        }
        l.pruned()
    }

    /// An empty one that begins with this look: what ran before it doesn't count.
    pub fn from_now(look: &Look) -> Ledger {
        Ledger { apps: Vec::new(), days: BTreeMap::new(), ..Ledger::default().looked(look) }
    }

    /// Without the days that are too old, and the apps only they knew. A clock
    /// that was ahead for a while leaves nothing behind either.
    fn pruned(self) -> Ledger {
        let kept = self.today() - DAYS + 1..=self.today() + 1;
        let days: BTreeMap<i64, BTreeMap<usize, Used>> = self.days.into_iter().filter(|(d, _)| kept.contains(d)).collect();
        let used: HashSet<usize> = days.values().flat_map(BTreeMap::keys).copied().collect();
        let stay: Vec<usize> = (0..self.apps.len()).filter(|i| used.contains(i)).collect();
        let place: HashMap<usize, usize> = stay.iter().enumerate().map(|(new, &old)| (old, new)).collect();
        Ledger {
            apps: stay.iter().map(|&i| self.apps[i].clone()).collect(),
            days: days.into_iter().map(|(d, apps)| (d, apps.into_iter().filter_map(|(p, u)| Some((*place.get(&p)?, u))).collect())).collect(),
            ..self
        }
    }

    /// The day it is, by the clock on the wall.
    pub fn today(&self) -> i64 {
        (self.last_ms + self.offset_ms).div_euclid(DAY_MS)
    }

    /// What every app used in the days kept.
    pub fn apps(&self) -> Vec<AppUse> {
        let mut sums = vec![Used::default(); self.apps.len()];
        for (&place, &used) in self.days.values().flatten() {
            if let Some(sum) = sums.get_mut(place) {
                *sum += used;
            }
        }
        self.apps.iter().zip(sums).map(|(a, used)| AppUse { key: a.key.clone(), name: a.name.clone(), used }).collect()
    }

    /// Which of `known` used what on each of the last `DAYS`, oldest first.
    pub fn by_day(&self) -> Vec<Vec<(usize, Used)>> {
        let today = self.today();
        (today - DAYS + 1..=today).map(|d| self.days.get(&d).into_iter().flatten().filter(|(p, _)| **p < self.apps.len()).map(|(p, u)| (*p, *u)).collect()).collect()
    }

    /// The apps that `by_day` speaks of, by their place.
    pub fn known(&self) -> &[Known] {
        &self.apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    /// Noon on a day in December 2026.
    const NOON: i64 = 20_800 * DAY_MS + 12 * HOUR_MS;

    /// Windows' clock starts in 1601.
    fn windows_time(ms: i64) -> u64 {
        ((ms + 11_644_473_600_000) * 10_000) as u64
    }

    fn proc(pid: u32, started: i64, cpu_ms: u64, io: u64) -> (ProcId, Counted) {
        (ProcId { pid, create_time: windows_time(started) }, Counted { cpu_100ns: cpu_ms * 10_000, io_bytes: io })
    }

    fn look(now_ms: i64, apps: &[(&str, Vec<(ProcId, Counted)>)]) -> Look {
        let apps = apps.iter().map(|(n, procs)| Counts { key: n.to_lowercase(), name: n.to_string(), procs: procs.clone() }).collect();
        Look { now_ms, apps, ..Look::default() }
    }

    fn used(cpu_ms: u64, io: u64) -> Used {
        Used { cpu_ms, io }
    }

    /// The sum of each day, by all apps or by one.
    fn sums(l: &Ledger, key: Option<&str>) -> Vec<Used> {
        let sum = |day: Vec<(usize, Used)>| day.into_iter().filter(|(p, _)| key.is_none_or(|k| l.known()[*p].key == k)).fold(Used::default(), |mut s, (_, u)| { s += u; s });
        l.by_day().into_iter().map(sum).collect()
    }

    #[test]
    fn what_is_used_between_two_looks_is_added_once() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let l = l.looked(&look(NOON + MIN, &[("A", vec![proc(1, NOON - MIN, 150, 30)])]));
        let l = l.looked(&look(NOON + 2 * MIN, &[("A", vec![proc(1, NOON - MIN, 150, 30)])]));
        assert_eq!(l.apps(), [AppUse { key: "a".into(), name: "A".into(), used: used(150, 30) }]);
        assert_eq!(sums(&l, None).last(), Some(&used(150, 30)));
    }

    #[test]
    fn a_process_that_already_ran_counts_for_the_days_it_ran_on() {
        // Two days and a half, 100 ms on each half day.
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - 2 * DAY_MS - 12 * HOUR_MS, 500, 0)])]));
        let days: Vec<u64> = sums(&l, Some("a")).iter().rev().take(4).map(|u| u.cpu_ms).collect();
        assert_eq!(days, [100, 200, 200, 0]);
    }

    #[test]
    fn what_went_on_while_nobody_looked_is_spread_over_that_time() {
        let run = |cpu| ("A", vec![proc(1, NOON - MIN, cpu, 0)]);
        let l = Ledger::default().looked(&look(NOON, &[run(100)])).looked(&look(NOON + DAY_MS, &[run(300)]));
        let days: Vec<u64> = sums(&l, None).iter().rev().take(2).map(|u| u.cpu_ms).collect();
        assert_eq!(days, [100, 200], "half of the new 200 on each day");
    }

    #[test]
    fn a_number_used_again_is_a_new_process() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 0)])]));
        let l = l.looked(&look(NOON + MIN, &[("B", vec![proc(1, NOON + 1000, 40, 0)])]));
        assert_eq!(l.apps().iter().map(|a| (a.name.as_str(), a.used.cpu_ms)).collect::<Vec<_>>(), [("A", 100), ("B", 40)]);
    }

    #[test]
    fn thirty_days_are_kept_and_no_more() {
        let mut l = Ledger::default();
        for d in 0..40 {
            let at = NOON + d * DAY_MS;
            let name = if d < 5 { "Old" } else { "New" };
            for later in [0, MIN] {
                l = l.looked(&look(at + later, &[(name, vec![proc(d as u32, at - MIN, 10, 1)])]));
            }
        }
        assert_eq!(sums(&l, None), vec![used(10, 1); DAYS as usize]);
        assert_eq!(l.apps().iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["New"], "an app of no kept day is forgotten");
        assert_eq!((l.days.len(), l.apps.len()), (30, 1));
        // The places in the list were moved along with it.
        assert_eq!(sums(&l, Some("new")), vec![used(10, 1); DAYS as usize]);
    }

    #[test]
    fn a_clock_that_is_put_back_breaks_nothing() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 0)])]));
        let l = l.looked(&look(NOON - 5 * HOUR_MS, &[("A", vec![proc(1, NOON - MIN, 130, 0)])]));
        assert_eq!(l.apps()[0].used.cpu_ms, 130);
    }

    #[test]
    fn a_day_starts_at_midnight_on_the_wall() {
        // 20:00 in London is already tomorrow in India.
        let evening = NOON + 8 * HOUR_MS;
        let at = |offset_ms| Ledger::default().looked(&Look { offset_ms, ..look(evening, &[]) }).today();
        assert_eq!(at(5 * HOUR_MS + 30 * MIN), at(0) + 1);
    }

    #[test]
    fn nothing_is_lost_to_rounding() {
        let parts = spread(NOON - 7 * DAY_MS - 1234, NOON, used(1001, 7));
        assert_eq!(parts.len(), 8);
        assert_eq!(parts.iter().map(|p| p.1.cpu_ms).sum::<u64>(), 1001);
        assert_eq!(parts.iter().map(|p| p.1.io).sum::<u64>(), 7);
        assert_eq!(spread(NOON, NOON, used(5, 5)), [(20_800, used(5, 5))], "no time at all");
    }





    #[test]
    fn a_file_that_names_apps_it_doesnt_have_is_read_all_the_same() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let text = serde_json::to_string(&l).unwrap().replace(r#"{"0":"#, r#"{"77":"#);
        let l = serde_json::from_str::<Ledger>(&text).unwrap().looked(&look(NOON + MIN, &[]));
        assert!(l.apps().is_empty());
    }

    #[test]
    fn it_comes_back_from_disk_as_it_was() {
        let l = Ledger::default().looked(&look(NOON, &[("A", vec![proc(1, NOON - MIN, 100, 10)])]));
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Ledger>(&text).unwrap(), l);
        assert_eq!(serde_json::from_str::<Ledger>("{}").unwrap(), Ledger::default());
    }
}
