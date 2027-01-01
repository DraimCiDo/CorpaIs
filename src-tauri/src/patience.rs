//! Терпение с Windows: её службы иногда замолкают навсегда, и ждущая команда
//! не должна отнимать потоки у остальных.
//!
//! Команды выполняет общий набор потоков, по одному на ядро. Если каждый займёт
//! вызов без ответа, перестанут работать и Пуск, и запуск программ.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Выполняет `work`, отдав на это время место в общем наборе другому потоку:
/// сколько бы команд ни ждало, новым есть где выполняться.
pub fn aside<R>(work: impl FnOnce() -> R) -> R {
    tokio::task::block_in_place(work)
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
                let found = catch_unwind(AssertUnwindSafe(work));
                self.leave();
                if let Ok(found) = found {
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
        *until = Some(end);
        true
    }

    fn leave(&self) {
        if let Ok(mut until) = self.until.lock() {
            *until = None;
        }
        self.free.notify_one();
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
