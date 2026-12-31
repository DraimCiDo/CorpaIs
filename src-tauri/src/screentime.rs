//! Экранное время: сколько какая программа была впереди.
//!
//! Раз в несколько секунд смотрится активное окно. Записывается только имя
//! программы и секунды, без заголовков окон, и дальше этого компьютера не уходит.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::data::DataDir;
use crate::settings::Current;

const STEP: Duration = Duration::from_secs(5);
/// Дольше этого без мыши и клавиш человек не за компьютером.
const AWAY: Duration = Duration::from_secs(180);
const DAYS: usize = 30;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Log {
    /// «2026-12-30» → программа → секунды.
    days: BTreeMap<String, BTreeMap<String, u64>>,
    /// Где лежит программа: по этому берутся имя и значок.
    paths: BTreeMap<String, String>,
}

impl Log {
    fn add(&mut self, day: &str, program: &str, path: String, seconds: u64) {
        *self.days.entry(day.into()).or_default().entry(program.into()).or_default() += seconds;
        if !path.is_empty() {
            self.paths.insert(program.into(), path);
        }
        while self.days.len() > DAYS {
            self.days.pop_first();
        }
    }
}

pub struct ScreenTime {
    path: PathBuf,
    log: OnceLock<Mutex<Log>>,
}

impl ScreenTime {
    fn new(dir: &Path) -> Self {
        Self { path: file(dir), log: OnceLock::new() }
    }

    fn log(&self) -> &Mutex<Log> {
        self.log.get_or_init(|| {
            let log = fs::read(&self.path).ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
            Mutex::new(log)
        })
    }
}

#[derive(Serialize)]
pub struct Used {
    name: String,
    path: String,
    seconds: u64,
}

#[derive(Serialize)]
pub struct Day {
    day: String,
    programs: Vec<Used>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("screen-time.json")
}

fn write(dir: &Path, log: &Log) {
    let place = file(dir);
    let temporary = place.with_extension("tmp");
    let done = serde_json::to_string(log)
        .map_err(std::io::Error::from)
        .and_then(|text| fs::write(&temporary, text))
        .and_then(|()| fs::rename(&temporary, &place));
    if let Err(e) = done {
        eprintln!("экранное время не сохранилось: {e}");
    }
}

/// Сегодняшняя дата по местному времени: «2026-12-30».
fn today() -> String {
    #[cfg(windows)]
    {
        let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
    }
    #[cfg(target_os = "linux")]
    crate::linux::capture::stamp(false).chars().take(10).collect()
}

pub fn watch(app: AppHandle) {
    let dir = app.state::<DataDir>().0.clone();
    app.manage(ScreenTime::new(&dir));
    thread::spawn(move || {
        let mut saved = Instant::now();
        let mut changed = false;
        loop {
            thread::sleep(STEP);
            let on = app.state::<Current>().0.lock().is_ok_and(|s| s.screen_time);
            if on && !system::away(AWAY) {
                if let Some((program, path)) = system::front() {
                    if let Ok(mut log) = app.state::<ScreenTime>().log().lock() {
                        log.add(&today(), &program, path, STEP.as_secs());
                        changed = true;
                    }
                }
            }
            if changed && saved.elapsed() > Duration::from_secs(60) {
                save(&app);
                (saved, changed) = (Instant::now(), false);
            }
        }
    });
}

/// Записывает накопленное: раз в минуту и при выходе.
pub fn save(app: &AppHandle) {
    let (Some(dir), Some(time)) = (app.try_state::<DataDir>(), app.try_state::<ScreenTime>()) else { return };
    // При раннем выходе не затираем ещё не прочитанный журнал пустым.
    let Some(loaded) = time.log.get() else { return };
    if let Ok(log) = loaded.lock() {
        write(&dir.0, &log);
    };
}

#[tauri::command(async)]
pub fn screen_time(time: State<'_, ScreenTime>) -> Result<Vec<Day>, String> {
    let log = time.log().lock().map_err(|e| e.to_string())?;
    let name = |program: &str| log.paths.get(program).map_or_else(|| program.to_string(), |path| crate::programs::title(path));
    Ok(log
        .days
        .iter()
        .map(|(day, programs)| {
            let mut programs: Vec<Used> = programs
                .iter()
                .map(|(program, seconds)| Used {
                    name: name(program),
                    path: log.paths.get(program).cloned().unwrap_or_default(),
                    seconds: *seconds,
                })
                .collect();
            programs.sort_by_key(|p| std::cmp::Reverse(p.seconds));
            Day { day: day.clone(), programs }
        })
        .collect())
}

#[tauri::command(async)]
pub fn screen_time_clear(app: AppHandle, time: State<'_, ScreenTime>) -> Result<(), String> {
    *time.log().lock().map_err(|e| e.to_string())? = Log::default();
    save(&app);
    Ok(())
}

#[cfg(windows)]
mod system {
    use std::time::Duration;

    use windows::core::w;
    use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId};

    use crate::taskbar::windows::{class_of, exe_path};

    /// Никто не трогает мышь и клавиши и ничего не смотрит: видео не даёт экрану погаснуть.
    pub fn away(limit: Duration) -> bool {
        const DISPLAY_REQUIRED: u32 = 2;
        unsafe {
            let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            if !GetLastInputInfo(&mut last).as_bool() || GetTickCount().wrapping_sub(last.dwTime) < limit.as_millis() as u32 {
                return false;
            }
            let mut state = 0u32;
            let asked = CallNtPowerInformation(SystemExecutionState, None, 0, Some((&raw mut state).cast()), 4);
            asked.is_err() || state & DISPLAY_REQUIRED == 0
        }
    }

    pub fn front() -> Option<(String, String)> {
        unsafe {
            let window = GetForegroundWindow();
            if window.0.is_null() || matches!(class_of(window).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let mut path = exe_path(pid)?;
            // Программы Магазина живут внутри общей рамки.
            if path.to_lowercase().ends_with("\\applicationframehost.exe") {
                let inner = FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None).ok()?;
                GetWindowThreadProcessId(inner, Some(&mut pid));
                path = exe_path(pid)?;
            }
            let name = path.rsplit('\\').next()?.to_lowercase();
            // Экран блокировки — не работа, а сам остров — не программа.
            (pid != std::process::id() && name != "lockapp.exe" && name != "logonui.exe").then_some((name, path))
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::time::Duration;

    use crate::linux::{front, session_bus};

    pub fn away(limit: Duration) -> bool {
        let Ok(bus) = session_bus() else { return false };
        let gnome = bus
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "GetIdletime",
                &(),
            )
            .ok()
            .and_then(|reply| reply.body().deserialize::<u64>().ok());
        let idle = gnome.or_else(|| {
            bus.call_method(
                Some("org.freedesktop.ScreenSaver"),
                "/org/freedesktop/ScreenSaver",
                Some("org.freedesktop.ScreenSaver"),
                "GetSessionIdleTime",
                &(),
            )
            .ok()
            .and_then(|reply| reply.body().deserialize::<u32>().ok())
            .map(u64::from)
        });
        // Не у кого спросить — считаем, что человек на месте.
        idle.is_some_and(|ms| u128::from(ms) > limit.as_millis())
    }

    pub fn front() -> Option<(String, String)> {
        let name = front::active_process();
        (!name.is_empty() && name != "corpais").then_some((name, String::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_adds_up_and_old_days_go() {
        let mut log = Log::default();
        for n in 0..40 {
            log.add(&format!("2026-01-{n:02}"), "a.exe", "C:\\a.exe".into(), 5);
        }
        log.add("2026-01-39", "a.exe", String::new(), 5);
        assert_eq!(log.days.len(), DAYS);
        assert_eq!(log.days["2026-01-39"]["a.exe"], 10);
        assert_eq!(log.paths["a.exe"], "C:\\a.exe");
        assert!(!log.days.contains_key("2026-01-09"));
    }
}
