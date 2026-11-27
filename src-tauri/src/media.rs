//! Плеер: то, что Windows знает о проигрываемом сейчас.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager as _};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::core::HSTRING;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

use crate::image;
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
        "Плеер".into()
    } else {
        name.into()
    }
}

fn friendly(id: &str) -> String {
    shell_name(id).unwrap_or_else(|| tidy_name(id))
}

/// Выбранный плеер; иначе текущий по мнению Windows; скрытые пропускаются.
fn session(app: &AppHandle) -> windows::core::Result<Session> {
    let manager = Manager::RequestAsync()?.join()?;
    let (preferred, hidden) = preferences(app);
    let visible: Vec<Session> = manager
        .GetSessions()?
        .into_iter()
        .filter(|s| !hidden.contains(&source_of(s)))
        .collect();
    if let Some(found) = visible.iter().find(|s| source_of(s) == preferred) {
        return Ok(found.clone());
    }
    match manager.GetCurrentSession() {
        Ok(current) if !hidden.contains(&source_of(&current)) => Ok(current),
        _ => visible
            .into_iter()
            .next()
            .ok_or_else(windows::core::Error::empty),
    }
}

/// Все плееры, о которых знает Windows, вместе со скрытыми.
#[tauri::command(async)]
pub fn media_players() -> Vec<Player> {
    let list = || -> windows::core::Result<Vec<String>> {
        let mut found: Vec<String> = Manager::RequestAsync()?
            .join()?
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
    use super::tidy_name;

    #[test]
    fn identifiers_become_readable_names() {
        assert_eq!(tidy_name("chrome.exe"), "chrome");
        assert_eq!(tidy_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "SpotifyMusic");
        assert_eq!(tidy_name("308046B0AF4A39CB"), "Плеер");
    }
}

fn read_art(reference: IRandomAccessStreamReference) -> windows::core::Result<String> {
    let stream = reference.OpenReadAsync()?.join()?;
    let size = stream.Size()?.min(4_000_000) as u32;
    let mime = stream.ContentType()?.to_string();
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(image::data_url(&mime, &bytes))
}

/// Windows отсчитывает время в сотнях наносекунд от 1601 года.
fn windows_now() -> i64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn read(app: &AppHandle, known: &str) -> windows::core::Result<Track> {
    let session = session(app)?;
    let source = source_of(&session);
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = properties.Title()?.to_string();
    let artist = properties.Artist()?.to_string();
    let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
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
    let key = format!("{title}\u{1f}{artist}");
    let art = if key == known {
        None
    } else {
        properties.Thumbnail().and_then(read_art).ok()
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

/// `None`, если ни один плеер не сообщает о себе.
#[tauri::command(async)]
pub fn media(known: String, app: AppHandle) -> Option<Track> {
    read(&app, &known).ok().filter(|t| !t.title.is_empty())
}

#[tauri::command(async)]
pub fn media_control(action: String, app: AppHandle) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let session = session(&app)?;
        match action.as_str() {
            "toggle" => session.TryTogglePlayPauseAsync()?.join()?,
            "next" => session.TrySkipNextAsync()?.join()?,
            "previous" => session.TrySkipPreviousAsync()?.join()?,
            _ => false,
        };
        Ok(())
    };
    run().map_err(|e| e.message())
}
