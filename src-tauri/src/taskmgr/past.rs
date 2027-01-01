//! История за 30 дней: сколько каждая программа занимала процессор и диск.
//! Раз в минуту смотрится на все процессы (это миллисекунды), раз в пять минут
//! и при выходе итог пишется на диск. Сеть по программам считает сама Windows.

use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use pixelr::network::{self, AppNet};
use pixelr::tally::{self, Tally};
use pixelr::usage::{Ledger, DAYS};
use pixelr::kept;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::settings::Current;

const EVERY: Duration = Duration::from_secs(60);
const SAVE_EACH: Duration = Duration::from_secs(300);
const NEWS: &str = "tm-net";

#[derive(Default)]
pub struct Past(Mutex<Book>);

#[derive(Default)]
struct Book {
    /// `None`: ещё не прочитан. Не прочитанное нельзя и записывать поверх.
    ledger: Option<Ledger>,
    tally: Tally,
    saved: Option<Instant>,
}

fn file() -> std::path::PathBuf {
    kept::data_dir().join("usage.json")
}

impl Book {
    fn read(&mut self) -> Result<&Ledger, String> {
        if self.ledger.is_none() {
            self.ledger = Some(kept::load(&file()).map_err(|e| crate::trf!("История не читается: {e}", "History cannot be read: {e}"))?);
        }
        self.ledger.as_ref().ok_or_else(|| crate::i18n::tr("История не читается", "History cannot be read").into())
    }

    fn look(&mut self) -> Result<(), String> {
        self.read()?;
        let look = self.tally.look();
        self.ledger = self.ledger.as_ref().map(|l| l.looked(&look));
        if self.saved.is_none_or(|at| at.elapsed() >= SAVE_EACH) {
            self.save();
        }
        Ok(())
    }

    fn save(&mut self) {
        let Some(ledger) = &self.ledger else { return };
        if let Err(e) = kept::save(&file(), ledger) {
            eprintln!("история не сохранилась: {e}");
        }
        self.saved = Some(Instant::now());
    }
}

fn wanted(app: &AppHandle) -> bool {
    app.state::<Current>().0.lock().is_ok_and(|s| s.load_history)
}

pub fn watch(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(EVERY);
        if !wanted(&app) {
            continue;
        }
        if let Ok(mut book) = app.state::<Past>().0.lock() {
            if let Err(e) = book.look() {
                eprintln!("{e}");
            }
        };
    });
}

/// Записывает накопленное при выходе.
pub fn save(app: &AppHandle) {
    let Some(past) = app.try_state::<Past>() else { return };
    if let Ok(mut book) = past.0.lock() {
        // Ни разу не смотрели — записывать нечего.
        if book.saved.is_some() {
            book.save();
        }
    };
}

fn told(ledger: &Ledger) -> Value {
    let days: Vec<Vec<(usize, u64, u64)>> = ledger.by_day().into_iter().map(|day| day.into_iter().map(|(app, u)| (app, u.cpu_ms, u.io)).collect()).collect();
    let apps: Vec<Value> = ledger.known().iter().map(|a| json!({ "key": a.key, "name": a.name, "path": if a.key.contains(":\\") { &a.key } else { "" } })).collect();
    json!({
        "apps": apps, "days": days, "today": ledger.today(), "since": ledger.first_ms,
        "processors": thread::available_parallelism().map_or(1, |n| n.get()),
    })
}

/// Вся история сразу: по дням и программам. Перед ответом — свежий взгляд.
#[tauri::command(async)]
pub fn tm_history(app: AppHandle, past: State<'_, Past>) -> Result<Value, String> {
    let mut book = past.0.lock().map_err(|e| e.to_string())?;
    if wanted(&app) {
        book.look()?;
    }
    book.read().map(told)
}

/// Что ушло и пришло по сети: за все дни или за один. Windows отвечает
/// несколько секунд, поэтому каждая часть приходит событием.
#[tauri::command(async)]
pub fn tm_history_net(day: Option<usize>, window: WebviewWindow, past: State<'_, Past>) -> Result<(), String> {
    if day.is_some_and(|d| d >= DAYS as usize) {
        return Err(crate::i18n::tr("Такого дня в истории нет", "This date is not in the history").into());
    }
    let used = past.0.lock().map_err(|e| e.to_string())?.read()?.apps();
    let tell = |apps: &[AppNet], days: &[u64]| {
        let owners = network::owners(&used, apps);
        let apps: Vec<Value> = apps.iter().zip(owners).map(|(a, owner)| json!({ "key": owner.unwrap_or_else(|| a.id.clone()), "name": a.name, "bytes": a.bytes })).collect();
        let _ = window.emit_to(window.label(), NEWS, json!({ "day": day, "apps": apps, "days": days }));
    };
    let (now, offset) = (tally::now_ms(), tally::offset_ms());
    match day {
        None => network::ask(now, offset, |p| tell(&p.apps, &p.days)),
        Some(day) => network::on_day(day, now, offset, |apps| tell(&apps, &[])),
    }
    Ok(())
}

#[tauri::command(async)]
pub fn tm_history_clear(past: State<'_, Past>) -> Result<(), String> {
    let mut book = past.0.lock().map_err(|e| e.to_string())?;
    // Уже работающие процессы отсчитываются заново с этого взгляда.
    let look = book.tally.look();
    book.ledger = Some(Ledger::from_now(&look));
    book.save();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_gets_every_day_and_knows_whose_it_was() {
        let mut tally = Tally::default();
        let told = told(&Ledger::default().looked(&tally.look()));
        let days = told["days"].as_array().unwrap();
        let apps = told["apps"].as_array().unwrap();
        assert_eq!(days.len(), DAYS as usize);
        assert!(days.iter().flat_map(|d| d.as_array().unwrap()).all(|u| (u[0].as_u64().unwrap() as usize) < apps.len()));
        assert!(!apps.is_empty() && told["since"].as_i64().unwrap() > 0);
    }

    #[test]
    fn after_clearing_only_what_is_new_counts() {
        let mut tally = Tally::default();
        let look = tally.look();
        let sum = |l: &Ledger| l.apps().iter().map(|a| a.used.cpu_ms).sum::<u64>();
        let clear = Ledger::from_now(&look);
        assert_eq!(sum(&clear), 0);
        assert_eq!(sum(&clear.looked(&look)), 0, "уже посчитанное не вернулось");
    }
}
