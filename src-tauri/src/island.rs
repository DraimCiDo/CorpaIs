//! Окно острова: место у верхнего края и слежение за курсором.
//!
//! Окно всегда одного размера и в основном прозрачное. Клики оно принимает,
//! только пока курсор внутри области, которую прислал интерфейс.

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, PhysicalPosition, State, WebviewWindow};

#[derive(Clone, Copy, Default, Deserialize)]
pub struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

#[derive(Default)]
pub struct HitArea(Mutex<Rect>);

#[derive(Clone, Copy, PartialEq, Serialize)]
struct Cursor {
    x: f64,
    y: f64,
}

#[tauri::command]
pub fn set_hit_area(area: Rect, state: State<'_, HitArea>) {
    if let Ok(mut current) = state.0.lock() {
        *current = area;
    }
}

/// Ставит окно по центру верхнего края основного монитора (под панель задач, если она сверху).
pub fn place(window: &WebviewWindow) -> tauri::Result<()> {
    let Some(monitor) = window.primary_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    // Перенос на монитор до расчёта ширины: у него может быть свой масштаб.
    window.set_position(area.position)?;
    let width = window.outer_size()?.width as i32;
    window.set_position(PhysicalPosition::new(
        area.position.x + (area.size.width as i32 - width) / 2,
        area.position.y,
    ))
}

/// Опрашивает курсор: окно без фокуса и с пропуском кликов само событий мыши не получает.
pub fn watch_cursor(window: WebviewWindow) {
    thread::spawn(move || {
        let mut last: Option<Cursor> = None;
        let mut interactive = false;
        loop {
            thread::sleep(Duration::from_millis(16));
            let (Ok(mouse), Ok(origin), Ok(scale)) = (
                window.cursor_position(),
                window.outer_position(),
                window.scale_factor(),
            ) else {
                continue;
            };
            let cursor = Cursor {
                x: (mouse.x - origin.x as f64) / scale,
                y: (mouse.y - origin.y as f64) / scale,
            };
            // Проверяется каждый раз: область меняется и при неподвижном курсоре.
            let inside = hit(&window, cursor);
            if inside != interactive && window.set_ignore_cursor_events(!inside).is_ok() {
                interactive = inside;
            }
            if last != Some(cursor) {
                last = Some(cursor);
                let _ = window.emit("cursor", cursor);
            }
        }
    });
}

fn hit(window: &WebviewWindow, cursor: Cursor) -> bool {
    window
        .state::<HitArea>()
        .0
        .lock()
        .map(|area| area.contains(cursor.x, cursor.y))
        .unwrap_or(false)
}
