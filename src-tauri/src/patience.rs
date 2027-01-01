//! Терпение с Windows: её службы иногда замолкают навсегда, и ждущая команда
//! не должна отнимать потоки у остальных.
//!
//! Команды выполняет общий набор потоков, по одному на ядро. Если каждый займёт
//! вызов без ответа, перестанут работать и Пуск, и запуск программ.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Condvar, Mutex};
#[cfg(any(windows, test))]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Выполняет `work`, отдав на это время место в общем наборе другому потоку:
/// сколько бы команд ни ждало, новым есть где выполняться.
pub fn aside<R>(work: impl FnOnce() -> R) -> R {
    tokio::task::block_in_place(work)
}

/// Bounded workers that cannot be cancelled reliably (e.g. Shell images).
/// The worker itself owns the permit, even after the caller times out.
#[cfg(any(windows, test))]
pub struct Slots {
    limit: usize,
    active: AtomicUsize,
}

#[cfg(any(windows, test))]
impl Slots {
    pub const fn new(limit: usize) -> Self {
        Self { limit, active: AtomicUsize::new(0) }
    }

    pub fn try_take(&'static self) -> Option<Permit> {
        self.active.fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| {
            (active < self.limit).then_some(active + 1)
        }).ok()?;
        Some(Permit(self))
    }
}

#[cfg(any(windows, test))]
pub struct Permit(&'static Slots);

#[cfg(any(windows, test))]
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Запросы одного вида: одновременно идёт не больше одного, на своём потоке.
/// Замолчавший запрос держит только его, а следующие сразу получают отказ.
pub struct Lane {
    /// До какого времени ждут нынешний запрос.
    until: Mutex<Option<Instant>>,
    free: Condvar,
}

impl Lane {
    pub const fn new() -> Self {
        Self { until: Mutex::new(None), free: Condvar::new() }
    }

    /// `None`, если ответа нет дольше `limit` или всё ещё молчит прошлый запрос.
    pub fn ask<R: Send + 'static>(&'static self, limit: Duration, work: impl FnOnce() -> R + Send + 'static) -> Option<R> {
        aside(|| {
            let end = Instant::now() + limit;
            if !self.enter(end) {
                return None;
            }
            let (answer, wait) = mpsc::channel();
            let started = thread::Builder::new().spawn(move || {
                // An expired request must never begin new work.
                let found = (Instant::now() < end)
                    .then(|| catch_unwind(AssertUnwindSafe(work)));
                self.leave();
                if let Some(Ok(found)) = found {
                    let _ = answer.send(found);
                }
            });
            if started.is_err() {
                self.leave();
                return None;
            }
            wait.recv_timeout(end.saturating_duration_since(Instant::now())).ok()
        })
    }

    fn enter(&self, end: Instant) -> bool {
        let Ok(mut until) = self.until.lock() else { return false };
        while let Some(theirs) = *until {
            let now = Instant::now();
            let left = theirs.min(end).saturating_duration_since(now);
            if left.is_zero() {
                return false;
            }
            let Ok((next, _)) = self.free.wait_timeout(until, left) else { return false };
            until = next;
        }
        // The previous request may finish exactly as our deadline expires.
        if Instant::now() >= end {
            return false;
        }
        *until = Some(end);
        true
    }

    fn leave(&self) {
        if let Ok(mut until) = self.until.lock() {
            *until = None;
        }
        // A woken waiter might already be past its deadline. Wake all so a
        // still-live waiter need not wait for a notification that will never come.
        self.free.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const SHORT: Duration = Duration::from_millis(60);
    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn a_silent_request_is_not_repeated_and_later_lets_go() {
        static LANE: Lane = Lane::new();
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        let (finish, silent) = mpsc::channel::<()>();
        let ask = LANE.ask(SHORT, move || {
            STARTED.fetch_add(1, Ordering::SeqCst);
            let _ = silent.recv();
        });
        assert!(ask.is_none());
        let started = Instant::now();
        for _ in 0..200 {
            assert!(LANE.ask(LONG, || STARTED.fetch_add(1, Ordering::SeqCst)).is_none());
        }
        assert_eq!(STARTED.load(Ordering::SeqCst), 1);
        assert!(started.elapsed() < LONG, "отказ должен быть сразу");

        finish.send(()).unwrap();
        // Поток освобождает дорожку сам, чуть позже.
        let answer = (0..100).find_map(|_| {
            thread::sleep(Duration::from_millis(5));
            LANE.ask(LONG, || 7)
        });
        assert_eq!(answer, Some(7));
    }

    #[test]
    fn neighbours_wait_their_turn_and_a_panic_frees_it() {
        static LANE: Lane = Lane::new();
        assert!(LANE.ask(LONG, || panic!("проверка")).is_none());
        let asks: Vec<_> = (0..4)
            .map(|n| thread::spawn(move || LANE.ask(LONG, move || { thread::sleep(Duration::from_millis(10)); n })))
            .collect();
        let got: Vec<_> = asks.into_iter().map(|a| a.join().unwrap()).collect();
        assert_eq!(got, [Some(0), Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn expired_waiter_does_not_reserve_or_run() {
        static LANE: Lane = Lane::new();
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        assert!(LANE.ask(Duration::ZERO, || STARTED.fetch_add(1, Ordering::SeqCst)).is_none());
        assert_eq!(STARTED.load(Ordering::SeqCst), 0);
        assert_eq!(LANE.ask(LONG, || 9), Some(9));
    }

    #[test]
    fn slots_bound_in_flight_workers_even_before_timeout() {
        static SLOTS: Slots = Slots::new(8);
        let permits: Vec<_> = (0..8).map(|_| SLOTS.try_take().unwrap()).collect();
        assert!(SLOTS.try_take().is_none());
        let mut workers = Vec::new();
        let (finish, wait) = mpsc::channel::<()>();
        let wait = std::sync::Arc::new(Mutex::new(wait));
        for permit in permits {
            let wait = wait.clone();
            workers.push(thread::spawn(move || {
                let _permit = permit;
                let _ = wait.lock().unwrap().recv();
            }));
        }
        for _ in 0..200 {
            assert!(SLOTS.try_take().is_none());
        }
        drop(finish);
        for worker in workers {
            worker.join().unwrap();
        }
        assert!(SLOTS.try_take().is_some());
    }

    /// То самое зависание: ждущих команд больше, чем потоков.
    #[test]
    fn waiting_commands_leave_room_for_others() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let (finish, silent) = mpsc::channel::<()>();
        let silent = std::sync::Arc::new(Mutex::new(silent));
        for _ in 0..8 {
            let silent = silent.clone();
            runtime.spawn(async move { aside(|| drop(silent.lock().map(|s| s.recv()))) });
        }
        thread::sleep(SHORT);
        let (answer, wait) = mpsc::channel();
        runtime.spawn(async move { answer.send(1) });
        let got = wait.recv_timeout(LONG);
        drop(finish);
        assert_eq!(got, Ok(1));
    }
}
