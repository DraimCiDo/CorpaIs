//! Живые картинки окон (миниатюры DWM): их рисует сама Windows поверх страницы.
//! Страница говорит, где и какие, — для своего Alt+Tab и для окошек на панели.

use std::sync::Mutex;

use serde::Deserialize;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWMWA_EXTENDED_FRAME_BOUNDS, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_RECTSOURCE, DWM_TNP_VISIBLE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic};

use super::{handle, switcher};
use crate::island::Rect;

struct Picture {
    /// Окно, на котором нарисована.
    host: isize,
    source: isize,
    thumb: isize,
}

static PICTURES: Mutex<Vec<Picture>> = Mutex::new(Vec::new());

/// Видимая часть окна внутри него самого: без невидимых рамок для мыши.
fn visible_part(window: HWND) -> Option<RECT> {
    unsafe {
        if IsIconic(window).as_bool() {
            return None;
        }
        let (mut whole, mut seen) = (RECT::default(), RECT::default());
        GetWindowRect(window, &mut whole).ok()?;
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut seen as *mut RECT).cast(), size).ok()?;
        (seen.right > seen.left && seen.bottom > seen.top).then_some(RECT {
            left: seen.left - whole.left,
            top: seen.top - whole.top,
            right: seen.right - whole.left,
            bottom: seen.bottom - whole.top,
        })
    }
}

/// Отношение ширины окна к высоте; 0 — свёрнуто, живой картинки нет.
pub fn ratio(window: HWND) -> f64 {
    visible_part(window).map_or(0.0, |r| f64::from(r.right - r.left) / f64::from(r.bottom - r.top))
}

/// Убирает все картинки окна `host`.
pub fn forget(host: isize) {
    if let Ok(mut pictures) = PICTURES.lock() {
        keep(&mut pictures, |p| p.host != host);
    }
}

fn keep(pictures: &mut Vec<Picture>, wanted: impl Fn(&Picture) -> bool) {
    pictures.retain(|p| {
        let stays = wanted(p);
        if !stays {
            let _ = unsafe { DwmUnregisterThumbnail(p.thumb) };
        }
        stays
    });
}

/// Место картинки на странице.
#[derive(Deserialize)]
pub struct Place {
    id: isize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    opacity: f64,
}

/// Что от картинки видно внутри `clip` и какая это часть окна. `None` — ничего.
fn cut(place: (f64, f64, f64, f64), part: RECT, clip: Option<(f64, f64, f64, f64)>) -> Option<((f64, f64, f64, f64), RECT)> {
    let (left, top, right, bottom) = place;
    let Some(clip) = clip else { return Some((place, part)) };
    let seen = (left.max(clip.0), top.max(clip.1), right.min(clip.2), bottom.min(clip.3));
    if seen.2 - seen.0 < 1.0 || seen.3 - seen.1 < 1.0 {
        return None;
    }
    let along = |v: f64| part.left + ((v - left) / (right - left) * f64::from(part.right - part.left)).round() as i32;
    let down = |v: f64| part.top + ((v - top) / (bottom - top) * f64::from(part.bottom - part.top)).round() as i32;
    Some((seen, RECT { left: along(seen.0), top: down(seen.1), right: along(seen.2), bottom: down(seen.3) }))
}

/// Ставит живые картинки на места; не названные убирает.
#[tauri::command(async)]
pub fn pictures_place(places: Vec<Place>, clip: Option<Rect>, window: WebviewWindow) -> Result<(), String> {
    // Переключатель мог закрыться, пока просьба шла.
    if window.label() == "switcher" && !switcher::is_open() {
        return Ok(());
    }
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let own = handle(&window).ok_or(crate::i18n::tr("Нет окна", "Window unavailable"))?;
    let host = own.0 as isize;
    let clip = clip.map(|c| (c.x, c.y, c.x + c.width, c.y + c.height));
    let mut pictures = PICTURES.lock().map_err(|e| e.to_string())?;
    keep(&mut pictures, |p| p.host != host || places.iter().any(|place| place.id == p.source));
    for place in places {
        let source = HWND(place.id as *mut _);
        let Some(part) = visible_part(source) else { continue };
        let known = pictures.iter().find(|p| p.host == host && p.source == place.id).map(|p| p.thumb);
        let Some(thumb) = known.or_else(|| {
            let thumb = unsafe { DwmRegisterThumbnail(own, source) }.ok()?;
            pictures.push(Picture { host, source: place.id, thumb });
            Some(thumb)
        }) else {
            continue;
        };
        let whole = (place.x, place.y, place.x + place.width, place.y + place.height);
        let seen = cut(whole, part, clip);
        let (area, part) = seen.unwrap_or((whole, part));
        let px = |v: f64| (v * scale).round() as i32;
        let look = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: RECT { left: px(area.0), top: px(area.1), right: px(area.2), bottom: px(area.3) },
            rcSource: part,
            opacity: (place.opacity.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: seen.is_some().into(),
            ..Default::default()
        };
        let _ = unsafe { DwmUpdateThumbnailProperties(thumb, &look) };
    }
    Ok(())
}

/// Пропорции окон: по ним страница готовит места.
#[tauri::command(async)]
pub fn pictures_ratio(ids: Vec<isize>) -> Vec<f64> {
    ids.into_iter().map(|id| ratio(HWND(id as *mut _))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_scrolled_picture_shows_half_of_the_window() {
        let part = RECT { left: 8, top: 0, right: 1008, bottom: 500 };
        let place = (-100.0, 10.0, 100.0, 110.0);
        let (seen, source) = cut(place, part, Some((0.0, 0.0, 300.0, 200.0))).unwrap();
        assert_eq!(seen, (0.0, 10.0, 100.0, 110.0));
        assert_eq!((source.left, source.top, source.right, source.bottom), (508, 0, 1008, 500));
        assert!(cut(place, part, Some((150.0, 0.0, 300.0, 200.0))).is_none());
    }
}
