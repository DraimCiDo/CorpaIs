//! Окно острова на Linux.
//!
//! В Wayland обычное окно не может само встать у края экрана, поэтому там, где
//! есть layer-shell (KDE, Hyprland, Sway и другие на wlroots), остров — слой
//! поверх рабочего стола. В X11 и XWayland это обычное окно без рамки.
//! Клики мимо острова пропускаются областью ввода: курсор опрашивать не нужно,
//! окно получает события мыши только над самим островом.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use gtk::cairo::{RectangleInt, Region};
use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
use x11rb::wrapper::ConnectionExt as _;

use crate::island::{horizontal_origin, Cursor, HitArea, Shell, HEIGHT, WIDTH};

/// Куда встал остров, в логических пикселях всего рабочего стола.
#[derive(Clone, Copy, Default, Debug)]
pub struct Spot {
    /// Левый верхний угол монитора и его размер.
    pub monitor: (i32, i32, i32, i32),
    /// Левый верхний угол окна острова.
    pub x: i32,
    pub y: i32,
    pub zoom: f64,
}

static SPOT: Mutex<Spot> = Mutex::new(Spot {
    monitor: (0, 0, 0, 0),
    x: 0,
    y: 0,
    zoom: 1.0,
});

pub fn spot() -> Spot {
    SPOT.lock().map(|s| *s).unwrap_or_default()
}

static LAYERED: OnceLock<bool> = OnceLock::new();

/// Доступен ли layer-shell. Известно после `init`.
pub fn layered() -> bool {
    LAYERED.get().copied().unwrap_or(false)
}

/// Превращает ещё не показанное окно в слой. Только из потока GTK.
pub fn make_layer(window: &gtk::ApplicationWindow, layer: Layer, namespace: &str) {
    let visible = window.is_visible();
    if window.is_realized() {
        window.hide();
        window.unrealize();
    }
    window.init_layer_shell();
    window.set_namespace(namespace);
    window.set_layer(layer);
    window.set_keyboard_mode(KeyboardMode::None);
    if visible {
        window.show();
    }
}

/// Вызывается из `setup` до первого показа острова.
pub fn init(window: &WebviewWindow) -> tauri::Result<()> {
    let supported = gtk_layer_shell::is_supported();
    let _ = LAYERED.set(supported);
    if supported {
        let gtk = window.gtk_window()?;
        make_layer(&gtk, Layer::Top, "corpais");
        gtk.set_anchor(Edge::Top, true);
        gtk.set_anchor(Edge::Left, true);
    }
    Ok(())
}

/// Номер монитора GDK под тем же номером, что и в списке Tauri.
pub fn gdk_monitor(index: usize) -> Option<gtk::gdk::Monitor> {
    gtk::gdk::Display::default()?.monitor(index as i32)
}

pub fn place(
    window: &WebviewWindow,
    monitor: usize,
    offset: f64,
    zoom: f64,
    at_edge: bool,
) -> tauri::Result<()> {
    let monitors = window.available_monitors()?;
    let primary = window.primary_monitor()?;
    let index = match monitor.checked_sub(1).filter(|i| *i < monitors.len()) {
        Some(index) => index,
        None => primary
            .as_ref()
            .and_then(|p| monitors.iter().position(|m| m.position() == p.position()))
            .unwrap_or(0),
    };
    let Some(chosen) = monitors.get(index) else {
        return Ok(());
    };
    window.state::<Shell>().store_zoom(zoom);
    let scale = chosen.scale_factor();
    let logical = |v: i32| (f64::from(v) / scale).round() as i32;
    let area = (
        logical(chosen.position().x),
        logical(chosen.position().y),
        logical(chosen.size().width as i32),
        logical(chosen.size().height as i32),
    );
    let (width, height) = ((WIDTH * zoom).round() as i32, (HEIGHT * zoom).round() as i32);
    window.set_zoom(zoom)?;

    if layered() {
        let work = chosen.work_area();
        let (origin, available) = if at_edge {
            (area.0, area.2)
        } else {
            (logical(work.position.x), logical(work.size.width as i32))
        };
        let left = horizontal_origin(available, zoom, offset);
        let target = window.clone();
        super::on_main(window.app_handle(), move || -> tauri::Result<()> {
            let gtk = target.gtk_window()?;
            if let Some(monitor) = gdk_monitor(index) {
                gtk.set_monitor(&monitor);
            }
            gtk.set_layer_shell_margin(Edge::Left, left);
            // -1 — не считаться с панелями, 0 — встать под ними.
            gtk.set_exclusive_zone(if at_edge { -1 } else { 0 });
            gtk.set_size_request(width, height);
            gtk.resize(width, height);
            Ok(())
        })
        .map_err(|e| tauri::Error::Io(std::io::Error::other(e)))??;
        if let Ok(mut spot) = SPOT.lock() {
            let top = if at_edge { 0 } else { logical(chosen.work_area().position.y) - area.1 };
            *spot = Spot { monitor: area, x: origin + left, y: area.1 + top, zoom };
        }
    } else {
        let work = chosen.work_area();
        let top = if at_edge { chosen.position().y } else { work.position.y };
        window.set_size(LogicalSize::new(WIDTH * zoom, HEIGHT * zoom))?;
        let left = horizontal_origin(work.size.width as i32, zoom * scale, offset);
        window.set_position(PhysicalPosition::new(work.position.x + left, top))?;
        if let Ok(mut spot) = SPOT.lock() {
            *spot = Spot { monitor: area, x: logical(work.position.x + left), y: logical(top), zoom };
        }
    }
    REGION_DIRTY.store(true, Ordering::SeqCst);
    Ok(())
}

static REGION_DIRTY: AtomicBool = AtomicBool::new(true);

fn region_of(area: crate::island::Rect, zoom: f64) -> Region {
    if area.width <= 0.0 || area.height <= 0.0 {
        return Region::create();
    }
    let left = (area.x * zoom).floor() as i32;
    let top = (area.y * zoom).floor() as i32;
    let right = ((area.x + area.width) * zoom).ceil() as i32;
    let bottom = ((area.y + area.height) * zoom).ceil() as i32;
    Region::create_rectangle(&RectangleInt::new(left, top, right - left, bottom - top))
}

/// Окно острова для сообщений о курсоре извне.
static TARGET: OnceLock<WebviewWindow> = OnceLock::new();
static GLOBAL: AtomicBool = AtomicBool::new(false);

/// Сообщает ли композитор курсор по всему экрану. Тогда события самого окна
/// не нужны: «курсор ушёл» от них спорил бы с настоящим положением.
pub fn global_pointer() -> bool {
    GLOBAL.load(Ordering::Relaxed)
}

/// Курсор в логических пикселях рабочего стола; `own` — угол окна острова.
pub fn pointer_at(x: f64, y: f64, own: Option<(f64, f64)>) {
    let Some(window) = TARGET.get() else { return };
    GLOBAL.store(true, Ordering::Relaxed);
    if !crate::settings::island_enabled(window.app_handle()) { return; }
    let spot = spot();
    let (left, top) = own.unwrap_or((spot.x.into(), spot.y.into()));
    let zoom = window.state::<Shell>().zoom();
    let _ = window.emit("cursor", Cursor { x: (x - left) / zoom, y: (y - top) / zoom });
}

fn moved_over(window: &WebviewWindow, (x, y): (f64, f64)) {
    if !global_pointer() && crate::settings::island_enabled(window.app_handle()) {
        let zoom = window.state::<Shell>().zoom();
        let _ = window.emit("cursor", Cursor { x: x / zoom, y: y / zoom });
    }
}

/// Сообщает интерфейсу о курсоре и держит область ввода равной присланной им.
pub fn watch_cursor(window: WebviewWindow) {
    let _ = TARGET.set(window.clone());
    let moved = window.clone();
    let _ = window.with_webview(move |webview| {
        let view = webview.inner();
        let target = moved.clone();
        view.connect_motion_notify_event(move |_, event| {
            moved_over(&target, event.position());
            gtk::glib::Propagation::Proceed
        });
        // Прижатый к краю курсор входит в окно и дальше не движется.
        let target = moved.clone();
        view.connect_enter_notify_event(move |_, event| {
            moved_over(&target, event.position());
            gtk::glib::Propagation::Proceed
        });
        let target = moved.clone();
        view.connect_leave_notify_event(move |_, _| {
            if !global_pointer() && crate::settings::island_enabled(target.app_handle()) {
                let _ = target.emit("cursor", Cursor { x: -999.0, y: -999.0 });
            }
            gtk::glib::Propagation::Proceed
        });
    });
    thread::spawn(move || {
        let mut last = None;
        loop {
            thread::sleep(Duration::from_millis(30));
            let Some(area) = window.state::<HitArea>().get() else {
                continue;
            };
            let zoom = window.state::<Shell>().zoom();
            let next = (area, zoom);
            let dirty = REGION_DIRTY.swap(false, Ordering::SeqCst);
            if !dirty && last == Some(next) {
                continue;
            }
            last = Some(next);
            let target = window.clone();
            let _ = window.app_handle().run_on_main_thread(move || {
                if let Ok(gtk) = target.gtk_window() {
                    let area = if crate::settings::island_enabled(target.app_handle()) {
                        target.state::<HitArea>().get().unwrap_or_default()
                    } else { crate::island::Rect::default() };
                    gtk.input_shape_combine_region(Some(&region_of(area, zoom)));
                    // В Wayland новая область вступает в силу вместе с кадром.
                    gtk.queue_draw();
                }
            });
        }
    });
}

/// Прячет или показывает остров. Слой над полноэкранной программой и так не виден,
/// но окно убирается совсем, чтобы не мешать ей рисовать.
pub fn set_visible(window: &WebviewWindow, on: bool) -> Result<(), String> {
    let target = window.clone();
    super::on_main(window.app_handle(), move || {
        let gtk = target.gtk_window().map_err(|e| e.to_string())?;
        let on = on && (target.label() != "island" || crate::settings::island_enabled(target.app_handle()));
        if !on && target.label() == "island" && !crate::settings::island_enabled(target.app_handle()) {
            gtk.input_shape_combine_region(Some(&Region::create()));
        }
        if gtk.is_visible() != on {
            if on {
                gtk.show();
                REGION_DIRTY.store(true, Ordering::SeqCst);
            } else {
                gtk.hide();
            }
        }
        Ok(())
    })?
}

/// Слой «поверх всего» нужен, только пока остров вызван над полноэкранной программой.
pub fn set_above_fullscreen(window: &WebviewWindow, on: bool) {
    if !layered() {
        return;
    }
    let target = window.clone();
    let _ = window.app_handle().run_on_main_thread(move || {
        if let Ok(gtk) = target.gtk_window() {
            gtk.set_layer(if on && crate::settings::island_enabled(target.app_handle()) { Layer::Overlay } else { Layer::Top });
        }
    });
}

/// XID окна GTK, если оно рисуется через X11.
pub fn xid(window: &WebviewWindow) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        _ => None,
    }
}

/// Клавиатура для слоя: забирается на время ввода и затем отпускается.
pub fn set_keyboard(window: &WebviewWindow, on: bool) -> Result<(), String> {
    let target = window.clone();
    super::on_main(window.app_handle(), move || {
        let gtk = target.gtk_window().map_err(|e| e.to_string())?;
        // Exclusive отдаёт клавиатуру сразу, без щелчка по острову.
        gtk.set_keyboard_mode(if on && crate::settings::island_enabled(target.app_handle()) { KeyboardMode::Exclusive } else { KeyboardMode::None });
        gtk.queue_draw();
        Ok::<_, String>(())
    })??;
    if on {
        // Дальше достаточно обычного фокуса: щелчок в другое окно его заберёт.
        let target = window.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            let inner = target.clone();
            let _ = target.app_handle().run_on_main_thread(move || {
                if !crate::settings::island_enabled(inner.app_handle()) { return; }
                if let Ok(gtk) = inner.gtk_window() {
                    if gtk.keyboard_mode() == KeyboardMode::Exclusive {
                        gtk.set_keyboard_mode(KeyboardMode::OnDemand);
                        gtk.queue_draw();
                    }
                    if let Ok(view) = inner.default_vbox() {
                        if let Some(child) = view.children().first() {
                            child.grab_focus();
                        }
                    }
                }
            });
        });
    }
    Ok(())
}
