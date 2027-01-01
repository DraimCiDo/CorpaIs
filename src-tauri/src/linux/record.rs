//! Запись экрана на Linux внешней программой: gpu-screen-recorder (любая
//! среда), wf-recorder (wlroots) или ffmpeg (X11).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, State};

use crate::data::DataDir;
use crate::linux::{self, capture, desktop, has, output, wayland, Desktop};
use crate::settings::Current;

struct Active {
    program: &'static str,
    child: Child,
    path: PathBuf,
}

impl Active {
    /// Программа ещё работает: она могла упасть уже после запуска.
    fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

/// Удачно ли дописан файл. ffmpeg, остановленный сигналом, выходит с кодом 255.
fn finished_well(program: &str, status: ExitStatus) -> bool {
    status.success() || program == "ffmpeg" && status.code() == Some(255)
}

#[derive(Default)]
pub struct Recorder(Mutex<Option<Active>>);

impl Recorder {
    /// Идёт ли запись прямо сейчас.
    pub fn active(&self) -> bool {
        self.0.lock().is_ok_and(|mut a| a.as_mut().is_some_and(Active::running))
    }

    /// При выходе запись надо закончить, иначе файл останется испорченным.
    pub fn finish(&self) {
        if let Some(active) = self.0.lock().ok().and_then(|mut a| a.take()) {
            let _ = stop(active);
        }
    }
}

struct Wishes {
    fps: u32,
    high: bool,
    sound: bool,
    folder: String,
}

fn wishes(app: &AppHandle) -> Wishes {
    app.state::<Current>()
        .0
        .lock()
        .map(|s| Wishes { fps: s.record_fps, high: s.record_high, sound: s.record_sound, folder: s.record_folder.clone() })
        .unwrap_or(Wishes { fps: 30, high: false, sound: true, folder: String::new() })
}

fn folder(app: &AppHandle, chosen: &str) -> Result<PathBuf, String> {
    if !chosen.is_empty() {
        return Ok(chosen.into());
    }
    if std::env::var_os("CORPAIS_DATA_DIR").is_some() {
        return Ok(app.state::<DataDir>().0.join("videos"));
    }
    let videos = app.path().video_dir().map_err(|e| e.to_string())?;
    Ok(videos.join("CorpaIs"))
}

/// Звук компьютера — «монитор» устройства вывода.
fn monitor_source() -> Option<String> {
    let sink = output("pactl", &["get-default-sink"])?;
    Some(format!("{}.monitor", sink.trim()))
}

/// Программа записи и её параметры.
fn plan(app: &AppHandle, wishes: &Wishes, path: &Path) -> Result<(&'static str, Vec<String>), String> {
    let file = path.to_string_lossy().into_owned();
    let fps = wishes.fps.to_string();
    let text = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if has("gpu-screen-recorder") {
        let quality = if wishes.high { "ultra" } else { "very_high" };
        let target = if wayland() { "portal" } else { "screen" };
        let mut args = text(&["-w", target, "-f", &fps, "-q", quality, "-k", "h264", "-o", &file]);
        if wayland() {
            // Выбор монитора в портале запоминается.
            args.extend(text(&["-restore-portal-session", "yes"]));
        }
        if wishes.sound {
            args.extend(text(&["-a", "default_output"]));
        }
        return Ok(("gpu-screen-recorder", args));
    }
    if wayland() && matches!(desktop(), Desktop::Hyprland | Desktop::Sway | Desktop::Other) && has("wf-recorder") {
        let mut args = text(&["-f", &file, "-r", &fps, "-c", "libx264", "-x", "yuv420p"]);
        if let Some(source) = monitor_source().filter(|_| wishes.sound) {
            args.push(format!("--audio={source}"));
        }
        return Ok(("wf-recorder", args));
    }
    if !wayland() && has("ffmpeg") {
        let monitor = app
            .primary_monitor()
            .map_err(|e| e.to_string())?
            .ok_or(crate::i18n::tr("Монитор не найден", "Monitor not found"))?;
        // Кодировщику нужны чётные стороны.
        let size = format!("{}x{}", monitor.size().width & !1, monitor.size().height & !1);
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        let input = format!("{display}+{},{}", monitor.position().x, monitor.position().y);
        let mut args = text(&["-y", "-loglevel", "error", "-f", "x11grab", "-framerate", &fps, "-video_size", &size, "-i", &input]);
        if let Some(source) = monitor_source().filter(|_| wishes.sound) {
            args.extend(text(&["-f", "pulse", "-i", &source, "-c:a", "aac"]));
        }
        let crf = if wishes.high { "18" } else { "23" };
        args.extend(text(&["-c:v", "libx264", "-preset", "veryfast", "-crf", crf, "-pix_fmt", "yuv420p", &file]));
        return Ok(("ffmpeg", args));
    }
    Err(crate::i18n::tr("Для записи экрана установите gpu-screen-recorder", "Install gpu-screen-recorder for screen recording").into())
}

#[tauri::command(async)]
pub fn record_start(app: AppHandle, recorder: State<'_, Recorder>) -> Result<(), String> {
    let mut active = recorder.0.lock().map_err(|e| e.to_string())?;
    if active.as_mut().is_some_and(Active::running) {
        return Ok(());
    }
    let wishes = wishes(&app);
    let folder = folder(&app, &wishes.folder)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!("Запись {}.mp4", capture::stamp(false)));
    let (program, args) = plan(&app, &wishes, &path)?;
    let mut child = linux::command(program)
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Сообщения читаются всё время: полный канал остановил бы запись.
    let errors = std::sync::Arc::new(Mutex::new(String::new()));
    if let Some(mut stderr) = child.stderr.take() {
        let errors = errors.clone();
        thread::spawn(move || {
            let mut buffer = [0u8; 1024];
            while let Ok(n @ 1..) = stderr.read(&mut buffer) {
                if let Ok(mut text) = errors.lock() {
                    text.push_str(&String::from_utf8_lossy(&buffer[..n]));
                    while text.len() > 4000 {
                        text.remove(0);
                    }
                }
            }
        });
    }
    // Ошибки параметров и доступа видны сразу.
    thread::sleep(Duration::from_millis(800));
    if child.try_wait().map_err(|e| e.to_string())?.is_some() {
        let text = errors.lock().map(|t| t.clone()).unwrap_or_default();
        let last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(crate::i18n::tr("причина неизвестна", "unknown reason"));
        return Err(crate::trf!("{program} не начал запись: {last}", "{program} did not start recording: {last}"));
    }
    *active = Some(Active { program, child, path });
    Ok(())
}

/// Просит программу закончить файл и ждёт этого.
fn stop(mut active: Active) -> Result<PathBuf, String> {
    if active.running() {
        // SIGINT, а не SIGKILL: все три программы по нему дописывают файл.
        linux::run("kill", &["-INT", &active.child.id().to_string()])?;
    }
    let until = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = active.child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > until {
            let _ = active.child.kill();
            let _ = active.child.wait();
            return Err(crate::i18n::tr("Запись не завершилась вовремя", "Recording did not finish in time").into());
        }
        thread::sleep(Duration::from_millis(100));
    };
    if std::fs::metadata(&active.path).map_or(0, |m| m.len()) == 0 {
        return Err(crate::i18n::tr("Файл записи не появился", "Recording file was not created").into());
    }
    if !finished_well(active.program, status) {
        return Err(format!(
            crate::i18n::tr("{} завершился с ошибкой, запись может быть повреждена: {}", "{} exited with an error; the recording may be corrupted: {}"),
            active.program,
            active.path.display()
        ));
    }
    Ok(active.path)
}

/// Возвращает путь к готовому файлу.
#[tauri::command(async)]
pub fn record_stop(recorder: State<'_, Recorder>) -> Result<String, String> {
    let active = recorder.0.lock().map_err(|e| e.to_string())?.take();
    let path = stop(active.ok_or(crate::i18n::tr("Запись не идёт", "No recording in progress"))?)?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn failed_recorder_is_not_a_finished_file() {
        let exit = |code: i32| ExitStatus::from_raw(code << 8);
        assert!(finished_well("gpu-screen-recorder", exit(0)));
        assert!(finished_well("ffmpeg", exit(255)));
        assert!(!finished_well("wf-recorder", exit(255)));
        assert!(!finished_well("ffmpeg", exit(1)));
    }
}
