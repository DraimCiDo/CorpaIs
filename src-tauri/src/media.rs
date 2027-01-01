//! Плеер: то, что Windows знает о проигрываемом сейчас.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager as _};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::core::{Error, Interface, Result, RuntimeType, HSTRING};
use windows_future::{AsyncStatus, IAsyncOperation};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference, IRandomAccessStreamWithContentType};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

use crate::image;
use crate::patience::Lane;
use crate::settings::Current;

#[derive(Serialize)]
pub struct Track {
    key: String,
    source: String,
    title: String,
    artist: String,
    playing: bool,
    /// Секунды.
    position: f64,
    duration: f64,
    /// Обложка. Присылается только когда сменился трек.
    art: Option<String>,
}

/// Столько ждём ответа плеера. Бывает, что он не отвечает никогда.
const PATIENCE: Duration = Duration::from_millis(1500);
/// Столько — всех вместе.
const ALL: Duration = Duration::from_secs(6);

static LANE: Lane = Lane::new();

type Unanswered = Box<dyn Fn() -> bool + Send>;
/// Запросы, на которые ещё не ответили. Отмена их не останавливает: поток Windows
/// так и ждёт внутри, а новый запрос занял бы ещё один — и так до последнего.
static SILENT: Mutex<BTreeMap<String, Unanswered>> = Mutex::new(BTreeMap::new());

/// Ждёт ответ Windows, но не вечно, и не спрашивает снова, пока молчит прошлый запрос.
fn wait<T: RuntimeType + 'static>(what: &str, start: impl FnOnce() -> Result<IAsyncOperation<T>>) -> Result<T> {
    let silence = || Error::new(E_ABORT, crate::i18n::tr("Плеер не отвечает", "The player is not responding"));
    {
        let mut silent = SILENT.lock().map_err(|_| silence())?;
        if silent.get(what).is_some_and(|unanswered| unanswered()) {
            return Err(silence());
        }
        silent.remove(what);
    }
    let operation = start()?;
    let started = Instant::now();
    while operation.Status()? == AsyncStatus::Started {
        if started.elapsed() > PATIENCE {
            if let Ok(mut silent) = SILENT.lock() {
                silent.insert(what.into(), Box::new(move || operation.Status().map_or(true, |status| status == AsyncStatus::Started)));
            }
            return Err(silence());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    operation.GetResults()
}

fn manager() -> Result<Manager> {
    wait("плееры", Manager::RequestAsync)
}

fn preferences(app: &AppHandle) -> (String, Vec<String>) {
    app.state::<Current>()
        .0
        .lock()
        .map(|s| (s.player.clone(), s.hidden_players.clone()))
        .unwrap_or_default()
}

fn source_of(session: &Session) -> String {
    session
        .SourceAppUserModelId()
        .map(|id| id.to_string())
        .unwrap_or_default()
}

#[derive(Serialize)]
pub struct Player {
    id: String,
    name: String,
}

/// Имя приложения из папки «Приложения»: так его называет сама Windows.
fn shell_name(id: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None)
                .ok()?;
        let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        name.filter(|n| !n.is_empty())
    }
}

/// Запасной вариант: «chrome.exe» → «chrome», «Maker.App_hash!App» → «App».
fn tidy_name(id: &str) -> String {
    let id = id.split('!').next().unwrap_or(id);
    let id = id.split('_').next().unwrap_or(id);
    let id = id.trim_end_matches(".exe").trim_end_matches(".EXE");
    let name = id.rsplit(['.', '\\']).next().unwrap_or(id);
    // Одни шестнадцатеричные знаки человеку ничего не говорят.
    if name.len() >= 8 && name.chars().all(|c| c.is_ascii_hexdigit()) {
        crate::i18n::tr("Плеер", "Player").into()
    } else {
        name.into()
    }
}

fn friendly(id: &str) -> String {
    shell_name(id).unwrap_or_else(|| tidy_name(id))
}

/// Плеер, показанный в прошлый раз: на паузе остров не перескакивает на другой.
static SHOWN: Mutex<String> = Mutex::new(String::new());

/// Чем меньше, тем раньше: сначала то, что звучит, и среди равных — выбранный
/// в настройках, показанный в прошлый раз и текущий по мнению Windows.
fn rank(playing: bool, preferred: bool, shown: bool, current: bool) -> u8 {
    let order = if preferred { 0 } else if shown { 1 } else if current { 2 } else { 3 };
    if playing { order } else { order + 4 }
}

fn is_playing(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| status == Status::Playing)
}

/// Все видимые плееры, первый — самый подходящий.
fn sessions(app: &AppHandle) -> Result<Vec<Session>> {
    let manager = manager()?;
    let (preferred, hidden) = preferences(app);
    let shown = SHOWN.lock().map(|s| s.clone()).unwrap_or_default();
    let current = manager.GetCurrentSession().map(|s| source_of(&s)).unwrap_or_default();
    let mut visible: Vec<(u8, Session)> = manager
        .GetSessions()?
        .into_iter()
        .filter_map(|s| {
            let id = source_of(&s);
            (!hidden.contains(&id)).then(|| {
                (rank(is_playing(&s), id == preferred, id == shown, id == current), s)
            })
        })
        .collect();
    visible.sort_by_key(|(rank, _)| *rank);
    Ok(visible.into_iter().map(|(_, session)| session).collect())
}

/// Управляется тот плеер, который сейчас виден на острове.
fn session(app: &AppHandle) -> Result<Session> {
    let shown = SHOWN.lock().map(|s| s.clone()).unwrap_or_default();
    let all = sessions(app)?;
    all.iter()
        .find(|s| source_of(s) == shown)
        .or_else(|| all.first())
        .cloned()
        .ok_or_else(Error::empty)
}

/// Все плееры, о которых знает Windows, вместе со скрытыми.
#[tauri::command(async)]
pub fn media_players() -> Vec<Player> {
    LANE.ask(ALL, players).unwrap_or_default()
}

fn players() -> Vec<Player> {
    let list = || -> Result<Vec<String>> {
        let mut found: Vec<String> = manager()?
            .GetSessions()?
            .into_iter()
            .map(|s| source_of(&s))
            .filter(|id| !id.is_empty())
            .collect();
        found.dedup();
        Ok(found)
    };
    list()
        .unwrap_or_default()
        .into_iter()
        .map(|id| Player {
            name: friendly(&id),
            id,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{rank, tidy_name};

    #[test]
    fn what_plays_comes_before_the_chosen_player_on_pause() {
        let chosen_on_pause = rank(false, true, true, true);
        assert!(rank(true, false, false, false) < chosen_on_pause);
        assert!(rank(true, true, false, false) < rank(true, false, true, true));
        // Всё на паузе: остаётся выбранный, без выбора — показанный.
        assert!(chosen_on_pause < rank(false, false, true, false));
        assert!(rank(false, false, true, false) < rank(false, false, false, true));
    }

    #[test]
    fn identifiers_become_readable_names() {
        assert_eq!(tidy_name("chrome.exe"), "chrome");
        assert_eq!(tidy_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "SpotifyMusic");
        assert_eq!(tidy_name("308046B0AF4A39CB"), "Плеер");
    }
}

fn read_art(source: &str, reference: IRandomAccessStreamReference) -> Result<String> {
    let stream = wait(&format!("обложка {source}"), || reference.OpenReadAsync()?.cast::<IAsyncOperation<IRandomAccessStreamWithContentType>>())?;
    let size = stream.Size()?.min(4_000_000) as u32;
    let mime = stream.ContentType()?.to_string();
    let reader = DataReader::CreateDataReader(&stream)?;
    wait(&format!("картинка {source}"), || reader.LoadAsync(size)?.cast::<IAsyncOperation<u32>>())?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(image::data_url(&mime, &bytes))
}

/// Место в треке и его длина, секунды.
fn timeline(session: &Session, playing: bool) -> Result<(f64, f64)> {
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.Duration;
    let duration = (timeline.EndTime()?.Duration - start) as f64 / 1e7;
    let mut position = (timeline.Position()?.Duration - start) as f64 / 1e7;
    if playing {
        // Положение обновляется редко: добавляем прошедшее с тех пор время.
        let updated = timeline.LastUpdatedTime()?.UniversalTime;
        if updated > 0 {
            position += (windows_now() - updated).max(0) as f64 / 1e7;
        }
    }
    Ok((position, duration))
}

/// Windows отсчитывает время в сотнях наносекунд от 1601 года.
fn windows_now() -> i64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn read(session: &Session, known: &str) -> Result<Track> {
    let source = source_of(session);
    let properties = wait(&format!("трек {source}"), || session.TryGetMediaPropertiesAsync())?;
    let title = properties.Title()?.to_string();
    let artist = properties.Artist().map(|a| a.to_string()).unwrap_or_default();
    let playing = is_playing(session);
    // Без времени трек всё равно показывается: его сообщают не все плееры.
    let (position, duration) = timeline(session, playing).unwrap_or_default();
    let key = format!("{title}\u{1f}{artist}");
    let art = if key == known {
        None
    } else {
        properties.Thumbnail().and_then(|picture| read_art(&source, picture)).ok()
    };
    Ok(Track {
        key,
        source,
        title,
        artist,
        playing,
        position: position.clamp(0.0, duration.max(0.0)),
        duration,
        art,
    })
}

/// `None`, если ни один плеер не сообщает о себе. Плеер без названия (вкладка
/// браузера, ещё не загруженный трек) не закрывает собой остальные.
#[tauri::command(async)]
pub fn media(known: String, app: AppHandle) -> Option<Track> {
    LANE.ask(ALL, move || {
        let track = sessions(&app)
            .ok()?
            .iter()
            .filter_map(|session| read(session, &known).ok())
            .find(|track| !track.title.is_empty())?;
        if let Ok(mut shown) = SHOWN.lock() {
            shown.clone_from(&track.source);
        }
        Some(track)
    })?
}

#[tauri::command(async)]
pub fn media_control(action: String, app: AppHandle) -> std::result::Result<(), String> {
    // As before, unknown actions must not change playback.
    if !matches!(action.as_str(), "toggle" | "next" | "previous") {
        return Ok(());
    }
    let deadline = Instant::now() + ALL;
    let run = move || -> Result<()> {
        let session = session(&app)?;
        if Instant::now() >= deadline {
            return Err(Error::new(E_ABORT, crate::i18n::tr("Плеер не отвечает", "The player is not responding")));
        }
        wait(&format!("кнопка {}", source_of(&session)), || match action.as_str() {
            "next" => session.TrySkipNextAsync(),
            "previous" => session.TrySkipPreviousAsync(),
            "toggle" => session.TryTogglePlayPauseAsync(),
            _ => unreachable!(),
        })?;
        Ok(())
    };
    LANE.ask(ALL, run).ok_or(crate::i18n::tr("Плеер не отвечает", "The player is not responding"))?.map_err(|e| e.message())
}
