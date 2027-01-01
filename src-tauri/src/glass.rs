//! Размытый фон окон: то, что под окном, размывает сама Windows, а мы кладём
//! готовый слой под страницу и обрезаем его по нарисованной форме.
//!
//! Страница присылает прямоугольники со скруглениями в пикселях экрана. Слой
//! живёт в DWM: пока форма не меняется, программа ничего не делает.
//!
//! Всё — в главном потоке: там созданы окна, и там же выполняются команды без `async`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use tauri::webview::Color;
use tauri::{AppHandle, Emitter, WebviewWindow};
use windows::core::{Interface, Result};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionBrush, Compositor, ContainerVisual, RectangleClip, SpriteVisual};
use windows::UI::ViewManagement::UISettings;
use windows_numerics::{Vector2, Vector3};

/// Сколько слой проявляется, в сотнях наносекунд.
const APPEARS: i64 = 180 * 10_000;
/// Больше фигур в одном окне не бывает: панель, список и подсказка.
const MOST: usize = 12;

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Shape {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    /// Скругления: левое верхнее и дальше по часовой стрелке.
    radius: [f32; 4],
}

impl Shape {
    fn is_sound(&self) -> bool {
        [self.x, self.y, self.width, self.height].iter().chain(&self.radius).all(|v| v.is_finite()) && self.width >= 1.0 && self.height >= 1.0
    }
}

struct Piece {
    visual: SpriteVisual,
    clip: RectangleClip,
}

struct Pane {
    /// Держит дерево слоёв на окне.
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    pieces: Vec<Piece>,
}

struct Shop {
    /// Без очереди слои не создаются. `None`: у потока уже была своя.
    _queue: Option<DispatcherQueueController>,
    compositor: Compositor,
    brush: CompositionBrush,
    panes: HashMap<isize, Pane>,
    // Register the destroy handler only once, even after disabling/re-enabling.
    watched: HashSet<isize>,
}

thread_local! {
    static SHOP: RefCell<Option<Shop>> = const { RefCell::new(None) };
}

impl Shop {
    fn open() -> Result<Self> {
        let queue = match DispatcherQueue::GetForCurrentThread() {
            Ok(_) => None,
            Err(_) => Some(unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                })?
            }),
        };
        let compositor = Compositor::new()?;
        let brush = compositor.CreateHostBackdropBrush()?.cast()?;
        Ok(Self { _queue: queue, compositor, brush, panes: HashMap::new(), watched: HashSet::new() })
    }

    fn pane(&mut self, window: HWND) -> Result<&mut Pane> {
        let key = window.0 as isize;
        if !self.panes.contains_key(&key) {
            // Без этого разрешения Windows 11 отдаёт вместо фона пустоту.
            let on = windows::core::BOOL(1);
            unsafe { DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size_of_val(&on) as u32)? };
            let desktop: ICompositorDesktopInterop = self.compositor.cast()?;
            // Не поверх, а под дочерними окнами: страница рисуется над слоем.
            let target = unsafe { desktop.CreateDesktopWindowTarget(window, false)? };
            let root = self.compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            target.SetRoot(&root)?;
            self.panes.insert(key, Pane { _target: target, root, pieces: Vec::new() });
        }
        Ok(self.panes.get_mut(&key).expect("только что положили"))
    }

    fn piece(&self) -> Result<Piece> {
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.brush)?;
        let show = self.compositor.CreateScalarKeyFrameAnimation()?;
        show.InsertKeyFrame(0.0, 0.0)?;
        show.InsertKeyFrame(1.0, 1.0)?;
        show.SetDuration(TimeSpan { Duration: APPEARS })?;
        visual.StartAnimation(&"Opacity".into(), &show)?;
        Ok(Piece { visual, clip: self.compositor.CreateRectangleClip()? })
    }

    fn draw(&mut self, window: HWND, shapes: &[Shape], fill: bool) -> Result<()> {
        let wanted = if fill { 1 } else { shapes.len() };
        self.pane(window)?;
        while self.panes[&(window.0 as isize)].pieces.len() < wanted {
            let piece = self.piece()?;
            let pane = self.pane(window)?;
            pane.root.Children()?.InsertAtTop(&piece.visual)?;
            pane.pieces.push(piece);
        }
        let pane = self.pane(window)?;
        for gone in pane.pieces.drain(wanted..) {
            pane.root.Children()?.Remove(&gone.visual)?;
        }
        if fill {
            let visual = &pane.pieces[0].visual;
            visual.SetClip(None)?;
            // Размер следует за окном без нас.
            visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            return visual.SetSize(Vector2 { X: 0.0, Y: 0.0 });
        }
        for (Piece { visual, clip }, s) in pane.pieces.iter().zip(shapes) {
            visual.SetOffset(Vector3 { X: s.x, Y: s.y, Z: 0.0 })?;
            visual.SetSize(Vector2 { X: s.width, Y: s.height })?;
            clip.SetRight(s.width)?;
            clip.SetBottom(s.height)?;
            let round = |r: f32| Vector2 { X: r.max(0.0), Y: r.max(0.0) };
            clip.SetTopLeftRadius(round(s.radius[0]))?;
            clip.SetTopRightRadius(round(s.radius[1]))?;
            clip.SetBottomRightRadius(round(s.radius[2]))?;
            clip.SetBottomLeftRadius(round(s.radius[3]))?;
            visual.SetClip(clip)?;
        }
        Ok(())
    }
}

fn build() -> u32 {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Может ли эта Windows размывать: нужна одиннадцатая и включённые в ней эффекты прозрачности.
#[tauri::command]
pub fn glass_ready() -> bool {
    build() >= 22_000 && UISettings::new().and_then(|s| s.AdvancedEffectsEnabled()).unwrap_or(false)
}

/// Remove any partially-built native target as well as a finished backdrop.
/// The caller still owns a live HWND here; destruction itself only forgets it.
fn discard(window: HWND) {
    if let Some(pane) = SHOP.with_borrow_mut(|shop| shop.as_mut().and_then(|s| s.panes.remove(&(window.0 as isize)))) {
        if let Ok(children) = pane.root.Children() {
            for piece in pane.pieces { let _ = children.Remove(&piece.visual); }
        }
    }
    let off = windows::core::BOOL(0);
    let _ = unsafe { DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const off).cast(), size_of_val(&off) as u32) };
}

/// Ставит слой под нарисованные фигуры. `fill` — под всё окно, пустой список убирает.
#[tauri::command]
pub fn glass_set(shapes: Vec<Shape>, fill: bool, window: WebviewWindow) -> std::result::Result<(), String> {
    let handle = HWND(window.hwnd().map_err(|e| e.to_string())?.0);
    let key = handle.0 as isize;
    let shapes: Vec<Shape> = shapes.into_iter().filter(Shape::is_sound).take(MOST).collect();
    if shapes.is_empty() && !fill {
        // Removing the visuals clears the layer immediately. Keep the empty
        // target for this live HWND: auto-hide/reveal need not recreate DWM.
        let result: Result<()> = SHOP.with_borrow_mut(|slot| {
            match slot.as_mut().filter(|shop| shop.panes.contains_key(&key)) {
                Some(shop) => shop.draw(handle, &[], false),
                None => Ok(()),
            }
        });
        if let Err(error) = result {
            discard(handle);
            return Err(error.message());
        }
        return Ok(());
    }

    let result: Result<(bool, bool)> = SHOP.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Shop::open()?);
        }
        let shop = slot.as_mut().expect("открыт строкой выше");
        let first = !shop.panes.contains_key(&key);
        shop.draw(handle, &shapes, fill)?;
        let watch = shop.watched.insert(key);
        Ok((first, watch))
    });
    let (first, watch) = match result {
        Ok(value) => value,
        Err(error) => {
            discard(handle);
            return Err(error.message());
        }
    };
    if watch {
        // Shaped windows (dock, island, Start) have the same HWND lifecycle as
        // full panes. Windows may reuse the HWND after an actual destruction.
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::Destroyed = event {
                forget(key);
            }
        });
    }
    if fill && first {
        // Do not acknowledge successful glass while the WebView still has its
        // own background; the frontend must keep its normal opaque fallback.
        if let Err(error) = window.set_background_color(Some(Color(0, 0, 0, 0))) {
            discard(handle);
            return Err(error.to_string());
        }
    }
    Ok(())
}

/// Окна больше нет, а его номер Windows может отдать другому.
fn forget(key: isize) {
    SHOP.with_borrow_mut(|shop| {
        if let Some(shop) = shop.as_mut() {
            shop.panes.remove(&key);
            shop.watched.remove(&key);
        }
    });
}

/// Сообщает окнам, когда эффекты прозрачности включили или выключили.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    if let Ok(settings) = UISettings::new() {
        let _ = settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
            let _ = app.emit("glass", ());
            Ok(())
        }));
        // Подписка живёт, пока жив объект; нужна она до выхода из программы.
        std::mem::forget(settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_shapes_are_left_out() {
        let good = Shape { x: 1.0, y: 0.0, width: 10.0, height: 5.0, radius: [0.0; 4] };
        assert!(good.is_sound());
        assert!(!Shape { width: 0.0, ..good }.is_sound());
        assert!(!Shape { x: f32::NAN, ..good }.is_sound());
        assert!(!Shape { radius: [0.0, f32::INFINITY, 0.0, 0.0], ..good }.is_sound());
    }
}
