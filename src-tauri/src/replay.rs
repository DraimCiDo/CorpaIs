use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(windows)]
use winreg::enums::HKEY_CURRENT_USER;
#[cfg(windows)]
use winreg::RegKey;

use crate::image;
use crate::settings::Current;

const FRAMES: u32 = 10;
const GIF_SECONDS: f64 = 15.0;

static OWN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WATCHER: OnceLock<Thread> = OnceLock::new();

/// ReplayLite сообщил о новом клипе: папка проверяется сразу.
#[cfg(windows)]
pub fn look_now() {
    if let Some(watcher) = WATCHER.get() {
        watcher.unpark();
    }
}

#[derive(Clone, Serialize)]
struct Replay {
    path: String,
    preview: Option<String>,
}

#[derive(Serialize)]
pub struct Reel {
    duration: f64,
    strip: Option<String>,
}

#[cfg(windows)]
fn installed() -> Option<PathBuf> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ReplayLite")
        .and_then(|key| key.get_value::<String, _>("InstallLocation"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(not(windows))]
fn installed() -> Option<PathBuf> {
    None
}

fn app_folder(chosen: &str) -> Option<PathBuf> {
    if chosen.is_empty() {
        installed()
    } else {
        Some(chosen.into())
    }
}

fn clip_folder(app: &Path, local: &Path, videos: &Path) -> PathBuf {
    let portable = app.join("portable.flag").exists();
    let home = if portable { app.join("data") } else { local.join("ReplayLite") };
    let saved = fs::read_to_string(home.join("settings.txt")).unwrap_or_default();
    let folder = saved
        .lines()
        .find_map(|line| line.trim_start_matches('\u{feff}').strip_prefix("Folder="))
        .filter(|folder| !folder.is_empty());
    match folder {
        Some(folder) if portable => app.join(folder),
        Some(folder) => folder.into(),
        None if portable => app.join("Replays"),
        None => videos.join("ReplayLite"),
    }
}

fn is_clip(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    (name.ends_with(".mp4") || name.ends_with(".mkv")) && !name.contains(".partial.")
}

fn clips(folder: &Path) -> Option<HashSet<PathBuf>> {
    let entries = fs::read_dir(folder).ok()?;
    Some(entries.flatten().map(|e| e.path()).filter(|p| is_clip(p)).collect())
}

#[derive(Default)]
struct Watched {
    folder: PathBuf,
    seen: HashSet<PathBuf>,
}

impl Watched {
    fn poll(&mut self, folder: PathBuf) -> Option<PathBuf> {
        let found = clips(&folder);
        if folder != self.folder {
            self.folder = folder;
            self.seen = found.unwrap_or_default();
            return None;
        }
        let found = found?;
        let own = OWN.lock().map(|own| own.clone()).unwrap_or_default();
        let newest = found
            .difference(&self.seen)
            .filter(|path| !own.contains(path))
            .max_by_key(|path| fs::metadata(path).and_then(|m| m.modified()).ok())
            .cloned();
        self.seen = found;
        newest
    }
}

fn tool(app: &Path, name: &str) -> Command {
    let mut command = Command::new(app.join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX)));
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let output = command.output().map_err(|e| crate::trf!("Не удалось запустить FFmpeg из ReplayLite: {e}", "Could not start FFmpeg from ReplayLite: {e}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let log = String::from_utf8_lossy(&output.stderr);
    Err(format!("FFmpeg: {}", log.lines().last().unwrap_or(crate::i18n::tr("неизвестная ошибка", "unknown error"))))
}

fn duration(app: &Path, path: &Path) -> Result<f64, String> {
    let out = run(tool(app, "ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path))?;
    String::from_utf8_lossy(&out)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
        .ok_or_else(|| crate::i18n::tr("Не удалось узнать длительность клипа", "Could not determine clip duration").into())
}

fn strip(app: &Path, path: &Path, duration: f64, frames: u32) -> Option<String> {
    let mut command = tool(app, "ffmpeg");
    command.args(["-v", "error"]);
    for i in 0..frames {
        let at = duration * (f64::from(i) + 0.5) / f64::from(frames);
        command.args(["-ss", &format!("{at:.3}"), "-i"]).arg(path);
    }
    let mut graph: String = (0..frames)
        .map(|i| format!("[{i}:v:0]scale=168:104:force_original_aspect_ratio=increase,crop=168:104,setsar=1[f{i}];"))
        .collect();
    if frames > 1 {
        graph.extend((0..frames).map(|i| format!("[f{i}]")));
        graph.push_str(&format!("hstack=inputs={frames}[out]"));
    } else {
        graph.push_str("[f0]null[out]");
    }
    command.args(["-filter_complex", &graph, "-map", "[out]", "-frames:v", "1"]);
    command.args(["-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"]);
    let jpeg = run(&mut command).ok()?;
    (!jpeg.is_empty()).then(|| image::data_url("image/jpeg", &jpeg))
}

fn free_name(source: &Path, suffix: &str, extension: &str) -> PathBuf {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|i| match i {
            1 => source.with_file_name(format!("{stem}{suffix}.{extension}")),
            _ => source.with_file_name(format!("{stem}{suffix}-{i}.{extension}")),
        })
        .find(|path| !path.exists())
        .unwrap_or_default()
}

fn cut(app: &Path, source: &Path, from: f64, to: f64, gif: bool) -> Result<PathBuf, String> {
    let length = to - from;
    if !(from >= 0.0 && length > 0.0 && length.is_finite()) {
        return Err(crate::i18n::tr("Неверные границы фрагмента", "Invalid clip range").into());
    }
    if gif && length > GIF_SECONDS + 0.01 {
        return Err(crate::trf!("GIF — не длиннее {GIF_SECONDS} секунд", "GIFs cannot exceed {GIF_SECONDS} seconds"));
    }
    let extension = source.extension().unwrap_or_default().to_string_lossy().into_owned();
    let output = if gif {
        free_name(source, "", "gif")
    } else {
        free_name(source, "-cut", &extension)
    };
    let kind = if gif { "gif" } else { &extension };
    let partial = output.with_extension(format!("partial.{kind}"));
    let mut command = tool(app, "ffmpeg");
    command.args(["-v", "error", "-y", "-ss", &format!("{from:.3}"), "-t", &format!("{length:.3}"), "-i"]);
    command.arg(source);
    if gif {
        command.args([
            "-filter_complex",
            "[0:v:0]fps=12,scale=480:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer",
        ]);
    } else {
        command.args(["-map", "0", "-c", "copy"]);
        if extension.eq_ignore_ascii_case("mp4") {
            command.args(["-movflags", "+faststart"]);
        }
    }
    let done = run(command.arg(&partial)).and_then(|_| {
        if let Ok(mut own) = OWN.lock() {
            own.push(output.clone());
        }
        fs::rename(&partial, &output).map_err(|e| e.to_string())
    });
    if done.is_err() {
        let _ = fs::remove_file(&partial);
    }
    done.map(|()| output)
}

fn chosen(current: &Current) -> (bool, String) {
    current
        .0
        .lock()
        .map(|s| (s.ev_replays, s.replay_app.clone()))
        .unwrap_or_default()
}

fn found_app(current: &Current) -> Result<PathBuf, String> {
    app_folder(&chosen(current).1).ok_or_else(|| crate::i18n::tr("ReplayLite не найден: укажите его папку в настройках", "ReplayLite not found: select its directory in settings").into())
}

pub fn watch(app: AppHandle) {
    let (Ok(local), Ok(videos)) = (app.path().local_data_dir(), app.path().video_dir()) else {
        return;
    };
    thread::spawn(move || {
        let _ = WATCHER.set(thread::current());
        let mut watched = Watched::default();
        loop {
            thread::park_timeout(Duration::from_millis(1500));
            let (on, folder) = chosen(&app.state::<Current>());
            let Some(replay_app) = app_folder(&folder).filter(|_| on) else {
                watched = Watched::default();
                continue;
            };
            if let Some(path) = watched.poll(clip_folder(&replay_app, &local, &videos)) {
                let preview = duration(&replay_app, &path)
                    .ok()
                    .and_then(|length| strip(&replay_app, &path, length, 1));
                let path = path.to_string_lossy().into_owned();
                let _ = app.emit("replay", Replay { path, preview });
            }
        }
    });
}

#[tauri::command(async)]
pub fn replay_open(path: String, current: State<'_, Current>) -> Result<Reel, String> {
    let app = found_app(&current)?;
    let path = Path::new(&path);
    let duration = duration(&app, path)?;
    Ok(Reel { duration, strip: strip(&app, path, duration, FRAMES) })
}

#[tauri::command(async)]
pub fn replay_cut(path: String, from: f64, to: f64, gif: bool, current: State<'_, Current>) -> Result<String, String> {
    let app = found_app(&current)?;
    cut(&app, Path::new(&path), from, to, gif).map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("corpais-replay-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn clip_folder_follows_replaylite_settings() {
        let root = sandbox("settings");
        let (app, local, videos) = (root.join("app"), root.join("local"), root.join("videos"));
        fs::create_dir_all(app.join("data")).unwrap();
        fs::create_dir_all(local.join("ReplayLite")).unwrap();
        assert_eq!(clip_folder(&app, &local, &videos), videos.join("ReplayLite"));
        let chosen = root.join("clips");
        fs::write(
            local.join("ReplayLite/settings.txt"),
            format!("\u{feff}Seconds=60\r\nFolder={}\r\nBufferFolder=\r\n", chosen.display()),
        )
        .unwrap();
        assert_eq!(clip_folder(&app, &local, &videos), chosen);
        fs::write(app.join("portable.flag"), "").unwrap();
        assert_eq!(clip_folder(&app, &local, &videos), app.join("Replays"));
        fs::write(app.join("data/settings.txt"), "Folder=Mine\r\n").unwrap();
        assert_eq!(clip_folder(&app, &local, &videos), app.join("Mine"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_new_finished_clips_are_reported() {
        let dir = sandbox("watch");
        let add = |name: &str| fs::write(dir.join(name), "").unwrap();
        add("old.mp4");
        let mut watched = Watched::default();
        assert_eq!(watched.poll(dir.clone()), None);
        add("new.mp4.partial.mp4");
        add("note.txt");
        assert_eq!(watched.poll(dir.clone()), None);
        fs::rename(dir.join("new.mp4.partial.mp4"), dir.join("new.mp4")).unwrap();
        assert_eq!(watched.poll(dir.clone()), Some(dir.join("new.mp4")));
        assert_eq!(watched.poll(dir.clone()), None);
        OWN.lock().unwrap().push(dir.join("new-cut.mp4"));
        add("new-cut.mp4");
        assert_eq!(watched.poll(dir.clone()), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let dir = sandbox("names");
        let source = dir.join("a.b.mp4");
        assert_eq!(free_name(&source, "-cut", "mp4"), dir.join("a.b-cut.mp4"));
        fs::write(dir.join("a.b-cut.mp4"), "").unwrap();
        assert_eq!(free_name(&source, "-cut", "mp4"), dir.join("a.b-cut-2.mp4"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn wrong_ranges_are_rejected() {
        let nowhere = Path::new("nowhere");
        for (from, to, gif) in [(5.0, 5.0, false), (-1.0, 2.0, false), (f64::NAN, 2.0, false), (0.0, 16.0, true)] {
            assert!(cut(nowhere, Path::new("a.mp4"), from, to, gif).is_err());
        }
    }
}
