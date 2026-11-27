//! Плеер: то, что Windows знает о проигрываемом сейчас.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

use crate::image;

#[derive(Serialize)]
pub struct Track {
    key: String,
    title: String,
    artist: String,
    playing: bool,
    /// Секунды.
    position: f64,
    duration: f64,
    /// Обложка. Присылается только когда сменился трек.
    art: Option<String>,
}

fn session() -> windows::core::Result<Session> {
    Manager::RequestAsync()?.join()?.GetCurrentSession()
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

fn read(known: &str) -> windows::core::Result<Track> {
    let session = session()?;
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
pub fn media(known: String) -> Option<Track> {
    read(&known).ok().filter(|t| !t.title.is_empty())
}

#[tauri::command(async)]
pub fn media_control(action: String) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let session = session()?;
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
