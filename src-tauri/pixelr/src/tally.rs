//! Взгляд на все процессы раз в минуту — для истории за 30 дней. Берёт только
//! то, что Windows и так считает для каждого процесса: ни счётчиков
//! производительности, ни видеокарты. Поэтому стоит миллисекунды.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

use crate::calc::{self, ProcNow};
use crate::sys::{self, Known, ProcReader};
use crate::usage::{Counts, Look};

#[derive(Default)]
pub struct Tally {
    procs: ProcReader,
    known: Known,
}

impl Tally {
    pub fn look(&mut self) -> Look {
        let now: Vec<ProcNow> = self
            .procs
            .read()
            .into_iter()
            .map(|p| {
                let (path, admin) = self.known.proc(p.id);
                ProcNow { id: p.id, parent: p.parent, image: p.image, counted: p.counted, path, admin, ..Default::default() }
            })
            .collect();
        self.known.keep(&now.iter().map(|p| p.id).collect::<HashSet<_>>());
        let apps = calc::group(&HashMap::new(), &now, 1, 1, &sys::windows_dir())
            .into_iter()
            // «Простой системы» — это незанятое время, а не программа.
            .filter(|a| a.procs.iter().any(|p| p.id.pid != 0))
            .map(|a| Counts {
                name: a.path.as_deref().and_then(|p| self.known.name(p)).unwrap_or(a.name),
                key: a.key,
                procs: a.procs.iter().map(|p| (p.id, p.counted)).collect(),
            })
            .collect();
        Look { now_ms: now_ms(), offset_ms: offset_ms(), apps }
    }
}

/// Миллисекунды с 1970 года.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Насколько часы на стене впереди UTC.
pub fn offset_ms() -> i64 {
    const SUMMER: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    let extra = if unsafe { GetTimeZoneInformation(&mut zone) } == SUMMER { zone.DaylightBias } else { zone.StandardBias };
    -i64::from(zone.Bias + extra) * 60_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Ledger;

    #[test]
    fn a_look_finds_this_program_and_counts_nothing_twice() {
        let mut tally = Tally::default();
        let first = tally.look();
        assert!(first.now_ms > 1_700_000_000_000 && first.offset_ms.abs() <= 14 * 3_600_000 && first.offset_ms % 900_000 == 0);
        let mine = |l: &Look| l.apps.iter().any(|a| a.procs.iter().any(|p| p.0.pid == std::process::id()));
        assert!(mine(&first) && first.apps.iter().all(|a| a.procs.iter().all(|p| p.0.pid != 0)));
        let sum = |l: &Ledger| l.apps().iter().map(|a| a.used.cpu_ms).sum::<u64>();
        let one = Ledger::default().looked(&first);
        let two = one.looked(&tally.look());
        assert!(sum(&one) > 0 && (sum(&one)..sum(&one) + 600_000).contains(&sum(&two)));
    }

    /// Сколько стоит один взгляд: cargo test live_tally -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_tally() {
        let mut tally = Tally::default();
        let mut ledger = Ledger::default();
        for _ in 0..5 {
            let t = std::time::Instant::now();
            ledger = ledger.looked(&tally.look());
            println!("{} программ, {:?}, {} байт", ledger.apps().len(), t.elapsed(), serde_json::to_vec(&ledger).unwrap().len());
        }
    }
}
