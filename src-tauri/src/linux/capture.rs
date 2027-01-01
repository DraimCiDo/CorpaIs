//! Снимок экрана на Linux. В Wayland экран отдаёт только рабочая среда:
//! по очереди пробуются grim (wlroots), spectacle (KDE) и портал; в X11
//! кадр читается напрямую.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use ashpd::desktop::screenshot::Screenshot;
use gtk::prelude::*;
use tauri::{AppHandle, Manager, WebviewWindow};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

use super::front::X11;
use super::{desktop, has, island, output, wayland, Desktop};
use crate::capture::Area;
use crate::image;
use crate::settings::Current;

fn x11_grab(area: &Area) -> Option<Vec<u8>> {
    let x = X11::open()?;
    let reply = x
        .connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            x.root,
            area.x as i16,
            area.y as i16,
            area.width as u16,
            area.height as u16,
            !0,
        )
        .ok()?
        .reply()
        .ok()?;
    let mut pixels = reply.data;
    if pixels.len() != area.width as usize * area.height as usize * 4 {
        return None;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    image::encode_png(area.width, area.height, &pixels)
}

/// Своя закрытая папка на каждый снимок; удаляется вместе с содержимым.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(|e| e.to_string())?;
        let path = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir).join(format!(
            "corpais-shot-{}-{}-{:016x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            u64::from_ne_bytes(random)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }

    fn file(&self) -> PathBuf {
        self.0.join("screen.png")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Читает снимок, сделанный другой программой, и приводит его к своему виду PNG.
fn read_png(path: &PathBuf) -> Option<(u32, u32, Vec<u8>)> {
    let data = fs::read(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::GrayscaleAlpha => buffer.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

fn tool(program: &str, args: &[&str], path: &PathBuf) -> Option<(u32, u32, Vec<u8>)> {
    let _ = fs::remove_file(path);
    output(program, args)?;
    read_png(path)
}

fn grim(path: &PathBuf, monitor: &str) -> Option<(u32, u32, Vec<u8>)> {
    tool("grim", &["-o", monitor, &path.to_string_lossy()], path)
}

/// Выход (монитор) в Hyprland и Sway: имя и место на рабочем столе.
struct Output {
    name: String,
    x: i32,
    y: i32,
}

/// Выход под курсором из ответа `hyprctl monitors` или `swaymsg -t get_outputs`.
fn pick_focused(list: &serde_json::Value) -> Option<Output> {
    let output = list.as_array()?.iter().find(|o| o["focused"].as_bool() == Some(true))?;
    // Sway кладёт место в «rect», Hyprland — прямо в запись.
    let place = if output["rect"].is_object() { &output["rect"] } else { output };
    Some(Output {
        name: output["name"].as_str()?.to_string(),
        x: i32::try_from(place["x"].as_i64()?).ok()?,
        y: i32::try_from(place["y"].as_i64()?).ok()?,
    })
}

fn focused_output() -> Option<Output> {
    let read = |program: &str, args: &[&str]| pick_focused(&serde_json::from_str(&output(program, args)?).ok()?);
    match desktop() {
        Desktop::Hyprland => read("hyprctl", &["-j", "monitors"]),
        Desktop::Sway => read("swaymsg", &["-t", "get_outputs", "-r"]),
        _ => None,
    }
}

/// Монитор, на котором находится названный выход.
fn monitor_for(app: &AppHandle, output: &Output) -> Option<Area> {
    app.available_monitors().ok()?.into_iter().find_map(|m| {
        let logical = |v: i32| (f64::from(v) / m.scale_factor()).round() as i32;
        let (position, size) = (m.position(), m.size());
        ((logical(position.x), logical(position.y)) == (output.x, output.y))
            .then(|| Area { x: position.x, y: position.y, width: size.width, height: size.height })
    })
}

fn portal() -> Result<PathBuf, String> {
    // Отдельный поток: вызвать могут и изнутри асинхронной команды.
    thread::spawn(|| {
        tauri::async_runtime::block_on(async {
            let shot = Screenshot::request().interactive(false).send().await?.response()?;
            Ok::<_, ashpd::Error>(shot.uri().as_str().to_string())
        })
    })
    .join()
    .map_err(|_| crate::i18n::tr("Портал не ответил", "The portal did not respond").to_string())?
    .map_err(|e| crate::trf!("Не удалось снять экран: {e}", "Could not capture the screen: {e}"))
    .and_then(|uri| {
        reqwest::Url::parse(&uri)
            .ok()
            .and_then(|u| u.to_file_path().ok())
            .ok_or_else(|| crate::i18n::tr("Портал вернул непонятный адрес", "The portal returned an unexpected address").into())
    })
}

/// Монитор того же размера, что и кадр; из одинаковых — тот, где остров.
fn monitor_of(app: &AppHandle, width: u32, height: u32) -> Result<Area, String> {
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    let own = app
        .get_webview_window("island")
        .and_then(|w| w.current_monitor().ok().flatten());
    let fits = |m: &&tauri::Monitor| m.size().width == width && m.size().height == height;
    let found = own
        .as_ref()
        .filter(|m| fits(m))
        .or_else(|| monitors.iter().find(fits))
        .or(own.as_ref())
        .or_else(|| monitors.first())
        .ok_or(crate::i18n::tr("Монитор не найден", "Monitor not found"))?;
    Ok(Area { x: found.position().x, y: found.position().y, width, height })
}

/// Вырезает из снимка всего рабочего стола монитор, на котором остров.
fn crop_to_island(app: &AppHandle, width: u32, height: u32, rgba: Vec<u8>) -> Result<(Area, Vec<u8>), String> {
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    let own = app
        .get_webview_window("island")
        .and_then(|w| w.current_monitor().ok().flatten());
    let left = monitors.iter().map(|m| m.position().x).min().unwrap_or(0);
    let top = monitors.iter().map(|m| m.position().y).min().unwrap_or(0);
    let whole = |m: &tauri::Monitor| (m.size().width, m.size().height) == (width, height);
    if let Some(m) = own.filter(|m| !whole(m) && monitors.len() > 1) {
        let (x, y) = ((m.position().x - left) as u32, (m.position().y - top) as u32);
        let (w, h) = (m.size().width, m.size().height);
        if x + w <= width && y + h <= height {
            let png = image::encode_png(w, h, &crop(width, &rgba, x, y, w, h)).ok_or(crate::i18n::tr("Не удалось снять экран", "Could not capture the screen"))?;
            return Ok((Area { x: m.position().x, y: m.position().y, width: w, height: h }, png));
        }
    }
    let png = image::encode_png(width, height, &rgba).ok_or(crate::i18n::tr("Не удалось снять экран", "Could not capture the screen"))?;
    Ok((monitor_of(app, width, height)?, png))
}

fn crop(stride: u32, rgba: &[u8], x: u32, y: u32, width: u32, height: u32) -> Vec<u8> {
    (y..y + height)
        .flat_map(|row| {
            let from = ((row * stride + x) * 4) as usize;
            rgba[from..from + width as usize * 4].iter().copied()
        })
        .collect()
}

fn wayland_shot(app: &AppHandle) -> Result<(Area, Vec<u8>), String> {
    let scratch = Scratch::new()?;
    let path = scratch.file();
    let encoded = |w: u32, h: u32, rgba: &[u8]| image::encode_png(w, h, rgba).ok_or(crate::i18n::tr("Не удалось снять экран", "Could not capture the screen"));
    if matches!(desktop(), Desktop::Hyprland | Desktop::Sway | Desktop::Other) && has("grim") {
        let Some(focused) = focused_output() else {
            // Выход под курсором неизвестен: снимается монитор острова.
            let area = island_monitor(app)?;
            if let Some((w, h, rgba)) = tool("grim", &["-g", &area.1, &path.to_string_lossy()], &path) {
                return Ok((Area { width: w, height: h, ..area.0 }, encoded(w, h, &rgba)?));
            }
            return portal_shot(app);
        };
        if let Some((w, h, rgba)) = grim(&path, &focused.name) {
            // Монитор известен по выходу: по одному размеру одинаковые не различить.
            let area = match monitor_for(app, &focused) {
                Some(found) => Area { width: w, height: h, ..found },
                None => monitor_of(app, w, h)?,
            };
            return Ok((area, encoded(w, h, &rgba)?));
        }
    }
    if desktop() == Desktop::Kde && has("spectacle") {
        // -m: монитор под курсором, без окна и уведомления.
        let target = path.to_string_lossy().into_owned();
        if let Some((w, h, rgba)) = tool("spectacle", &["-b", "-n", "-m", "-o", &target], &path) {
            return Ok((monitor_of(app, w, h)?, encoded(w, h, &rgba)?));
        }
    }
    portal_shot(app)
}

/// Монитор острова и его прямоугольник в записи, понятной `grim -g`.
fn island_monitor(app: &AppHandle) -> Result<(Area, String), String> {
    let monitor = app
        .get_webview_window("island")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.available_monitors().ok()?.into_iter().next())
        .ok_or(crate::i18n::tr("Монитор не найден", "Monitor not found"))?;
    let (position, size) = (*monitor.position(), *monitor.size());
    let area = Area { x: position.x, y: position.y, width: size.width, height: size.height };
    let region = grim_region(&area, monitor.scale_factor());
    Ok((area, region))
}

/// grim считает в логических точках, окна — в физических.
fn grim_region(area: &Area, scale: f64) -> String {
    let logical = |v: f64| (v / scale).round() as i64;
    format!(
        "{},{} {}x{}",
        logical(area.x.into()),
        logical(area.y.into()),
        logical(area.width.into()),
        logical(area.height.into())
    )
}

fn portal_shot(app: &AppHandle) -> Result<(Area, Vec<u8>), String> {
    let file = portal()?;
    let shot = read_png(&file).ok_or(crate::i18n::tr("Не удалось прочитать снимок портала", "Could not read the portal screenshot"));
    // Портал оставляет файл в «Изображениях»: он не нужен.
    let _ = fs::remove_file(&file);
    let (width, height, rgba) = shot?;
    crop_to_island(app, width, height, rgba)
}

fn set_opacity(app: &AppHandle, value: f64) {
    if let Some(island) = app.get_webview_window("island") {
        let _ = super::on_main(app, move || {
            if let Ok(window) = island.gtk_window() {
                window.set_opacity(value);
                window.queue_draw();
            }
        });
    }
}

/// Кадр монитора под курсором (в Wayland — как его выберет рабочая среда).
pub fn snapshot(app: &AppHandle) -> Result<(Area, Vec<u8>), String> {
    let hide = !app
        .state::<Current>()
        .0
        .lock()
        .is_ok_and(|s| s.show_in_capture);
    // Спрятать окно от записи в Linux нельзя, поэтому остров на миг прозрачен.
    if hide {
        set_opacity(app, 0.0);
        thread::sleep(Duration::from_millis(120));
    }
    let result = if wayland() {
        wayland_shot(app)
    } else {
        crate::capture::monitor_under_cursor(app).and_then(|area| {
            let png = x11_grab(&area).ok_or(crate::i18n::tr("Не удалось снять экран", "Could not capture the screen"))?;
            Ok((area, png))
        })
    };
    if hide {
        set_opacity(app, 1.0);
    }
    result
}

/// В Wayland окно не может выбрать себе место, зато может развернуться на монитор.
pub fn cover(app: &AppHandle, window: &WebviewWindow, area: &Area) {
    if !island::layered() && !wayland() {
        return;
    }
    let index = app.available_monitors().ok().and_then(|list| {
        list.iter()
            .position(|m| (m.position().x, m.position().y) == (area.x, area.y))
    });
    let target = window.clone();
    let _ = super::on_main(app, move || {
        let Ok(gtk) = target.gtk_window() else { return };
        match (index, gtk::prelude::WidgetExt::screen(&gtk)) {
            (Some(index), Some(screen)) => gtk.fullscreen_on_monitor(&screen, index as i32),
            _ => gtk.fullscreen(),
        }
    });
}

/// «2026-12-03 14-05-09» по местному времени.
pub fn stamp(milliseconds: bool) -> String {
    let Ok(now) = gtk::glib::DateTime::now_local() else {
        return crate::i18n::tr("без даты", "no date").into();
    };
    let base = now.format("%Y-%m-%d %H-%M-%S").map(|s| s.to_string()).unwrap_or_default();
    if milliseconds {
        format!("{base}-{:03}", now.microsecond() / 1000)
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crops_a_rectangle() {
        let image: Vec<u8> = (0..4 * 2 * 4).collect();
        assert_eq!(super::crop(4, &image, 1, 1, 2, 1), (20..28).collect::<Vec<u8>>());
    }
}
