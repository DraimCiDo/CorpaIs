//! Окна сайтов ИИ поверх острова на Linux.

use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use super::island;
use crate::island::{Cursor, Shell};

/// Прямоугольник в физических точках относительно окна острова.
#[derive(Clone, Copy)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Сообщает острову место мыши над окном сайта.
fn point(view: &WebviewWindow, (x, y): (f64, f64)) {
    if island::global_pointer() {
        return;
    }
    let app = view.app_handle();
    if let Some(island) = app.get_webview_window("island") {
        let zoom = island.state::<Shell>().zoom();
        if let Some(offset) = offset_of(view.label()) {
            let _ = island.emit("cursor", Cursor { x: (offset.0 + x) / zoom, y: (offset.1 + y) / zoom });
        }
    }
}

/// Над сайтом остров не получает событий мыши и закрылся бы: их передаёт окно сайта.
pub fn forward_cursor(view: &WebviewWindow) {
    let source = view.clone();
    let _ = view.with_webview(move |webview| {
        let page = webview.inner();
        let target = source.clone();
        page.connect_motion_notify_event(move |_, event| {
            point(&target, event.position());
            gtk::glib::Propagation::Proceed
        });
        // Окно могло появиться под неподвижной мышью: движения тогда не будет.
        let target = source.clone();
        page.connect_enter_notify_event(move |_, event| {
            point(&target, event.position());
            gtk::glib::Propagation::Proceed
        });
        let target = source.clone();
        page.connect_leave_notify_event(move |_, _| {
            if !island::global_pointer() {
                let _ = target.app_handle().emit_to("island", "cursor", Cursor { x: -999.0, y: -999.0 });
            }
            gtk::glib::Propagation::Proceed
        });
    });
}

static OFFSETS: std::sync::Mutex<Vec<(String, (f64, f64))>> = std::sync::Mutex::new(Vec::new());

fn offset_of(label: &str) -> Option<(f64, f64)> {
    OFFSETS.lock().ok()?.iter().find(|(l, _)| l == label).map(|(_, o)| *o)
}

/// Кладёт окно сайта точно на место вкладки.
pub fn put(view: &WebviewWindow, owner: &WebviewWindow, place: Place) -> Result<(), String> {
    let scale = owner.scale_factor().map_err(|e| e.to_string())?;
    let logical = |v: f64| (v / scale).round() as i32;
    let (x, y) = (logical(place.x.into()), logical(place.y.into()));
    let (width, height) = (logical(place.width.max(1).into()), logical(place.height.max(1).into()));
    if let Ok(mut offsets) = OFFSETS.lock() {
        offsets.retain(|(l, _)| l != view.label());
        offsets.push((view.label().to_string(), (x.into(), y.into())));
    }
    if !island::layered() {
        let origin = owner.inner_position().map_err(|e| e.to_string())?;
        view.set_size(PhysicalSize::new(place.width.max(1), place.height.max(1)))
            .map_err(|e| e.to_string())?;
        return view
            .set_position(PhysicalPosition::new(origin.x + place.x, origin.y + place.y))
            .map_err(|e| e.to_string());
    }
    let spot = island::spot();
    let (target, owner) = (view.clone(), owner.clone());
    super::on_main(view.app_handle(), move || {
        let gtk = target.gtk_window().map_err(|e| e.to_string())?;
        if !gtk.is_layer_window() {
            island::make_layer(&gtk, Layer::Overlay, "corpais-site");
            gtk.set_anchor(Edge::Top, true);
            gtk.set_anchor(Edge::Left, true);
            gtk.set_exclusive_zone(-1);
            // Клавиатура — по щелчку: наведение не должно её забирать.
            gtk.set_keyboard_mode(KeyboardMode::OnDemand);
        }
        let island = owner.gtk_window().map_err(|e| e.to_string())?;
        if let Some(monitor) = island.monitor() {
            gtk.set_monitor(&monitor);
        }
        gtk.set_layer_shell_margin(Edge::Left, spot.x - spot.monitor.0 + x);
        gtk.set_layer_shell_margin(Edge::Top, spot.y - spot.monitor.1 + y);
        gtk.set_size_request(width, height);
        gtk.resize(width, height);
        Ok::<_, String>(())
    })?
}

pub fn present(window: &WebviewWindow, visible: bool) -> Result<(), String> {
    let target = window.clone();
    super::on_main(window.app_handle(), move || {
        let gtk = target.gtk_window().map_err(|e| e.to_string())?;
        if visible {
            gtk.show_all();
        } else {
            gtk.hide();
        }
        Ok::<_, String>(())
    })?
}
