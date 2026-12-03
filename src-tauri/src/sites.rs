//! Сайты ИИ: прямо на вкладке «Чат» (окно без рамки поверх острова) или отдельным
//! окном. Эти окна не входят в capabilities, а страницы в них чужие, поэтому
//! команды CorpaIs им недоступны.

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
#[cfg(windows)]
use tauri::{PhysicalPosition, PhysicalSize};
#[cfg(target_os = "linux")]
use crate::linux::sites::{self as os, present};
#[cfg(windows)]
use webview2_com::{
    Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler,
};
#[cfg(windows)]
use windows::core::Interface;
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

const SITES: [(&str, &str, &str); 10] = [
    ("chatgpt", "ChatGPT", "https://chatgpt.com/"),
    ("gemini", "Gemini", "https://gemini.google.com/"),
    ("duckai", "Duck.ai", "https://duck.ai/"),
    ("perplexity", "Perplexity", "https://www.perplexity.ai/"),
    ("qwen", "Qwen", "https://chat.qwen.ai/"),
    ("grok", "Grok", "https://grok.com/"),
    ("deepseek", "DeepSeek", "https://chat.deepseek.com/"),
    ("claude", "Claude", "https://claude.ai/"),
    ("copilot", "Copilot", "https://copilot.microsoft.com/"),
    ("mistral", "Mistral", "https://chat.mistral.ai/chat"),
];

/// Какой сайт сейчас должен быть на экране. Окно сайта создаётся не мгновенно,
/// и без этой отметки оно могло появиться уже после того, как остров закрыли.
#[derive(Default)]
pub struct Wanted(Mutex<Option<String>>);

fn known(site: &str) -> Result<(&'static str, &'static str, tauri::Url), String> {
    let (id, title, address) = SITES
        .into_iter()
        .find(|(id, ..)| *id == site)
        .ok_or("Неизвестный сайт")?;
    let url = address.parse().map_err(|_| "Неверный адрес".to_string())?;
    Ok((id, title, url))
}

fn embedded(app: &AppHandle, site: &str) -> Result<WebviewWindow, String> {
    let (id, title, url) = known(site)?;
    let label = format!("view-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        return Ok(window);
    }
    let island = app.get_webview_window("island").ok_or("Нет окна острова")?;
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url)).title(title);
    #[cfg(windows)]
    let builder = builder.owner(&island).map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    let _ = &island;
    let window = builder
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .content_protected(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    os::forward_cursor(&window);
    // Пока человек печатает на сайте, остров не должен закрываться.
    let app = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Focused(focused) = event {
            let _ = app.emit_to("island", "site-focus", *focused);
        }
    });
    Ok(window)
}

#[cfg(windows)]
/// HWND показывается без активации. Отдельно меняется видимость контроллера,
/// чтобы скрытая страница перестала работать в фоне и сохранила свой сеанс.
fn present(window: &WebviewWindow, visible: bool) -> Result<(), String> {
    let handle = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    window
        .with_webview(move |webview| unsafe {
            let controller = webview.controller();
            if visible {
                let _ = controller.SetIsVisible(true);
                let _ = ShowWindow(HWND(handle as _), SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(HWND(handle as _), SW_HIDE);
                if controller.SetIsVisible(false).is_ok() {
                    if let Ok(page) = controller
                        .CoreWebView2()
                        .and_then(|page| page.cast::<ICoreWebView2_3>())
                    {
                        let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                        let _ = page.TrySuspend(&done);
                    }
                }
            }
        })
        .map_err(|e| e.to_string())
}

fn hide_views(app: &AppHandle, keep: &str) {
    for (id, ..) in SITES {
        if id != keep {
            if let Some(window) = app.get_webview_window(&format!("view-{id}")) {
                let _ = present(&window, false);
            }
        }
    }
}

/// Показывает сайт на месте вкладки. Прямоугольник — в точках экрана
/// относительно окна острова.
#[tauri::command(async)]
pub fn site_show(
    site: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    window: WebviewWindow,
    app: AppHandle,
    wanted: State<'_, Wanted>,
) -> Result<(), String> {
    *wanted.0.lock().map_err(|e| e.to_string())? = Some(site.clone());
    let view = embedded(&app, &site)?;
    #[cfg(windows)]
    {
        let origin = window.inner_position().map_err(|e| e.to_string())?;
        view.set_size(PhysicalSize::new(width.max(1), height.max(1)))
            .map_err(|e| e.to_string())?;
        view.set_position(PhysicalPosition::new(origin.x + x, origin.y + y))
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    os::put(&view, &window, os::Place { x, y, width, height })?;
    // Место на вкладке небольшое: страница показывается чуть мельче.
    let _ = view.set_zoom(0.85);
    // Без захвата фокуса: человек мог только навести курсор на остров.
    // Пока окно готовилось, могли переключить вкладку или закрыть остров.
    let current = wanted.0.lock().map_err(|e| e.to_string())?;
    if current.as_deref() != Some(site.as_str()) {
        return Ok(());
    }
    hide_views(&app, &site);
    present(&view, true)
}


#[tauri::command(async)]
pub fn site_hide(app: AppHandle, wanted: State<'_, Wanted>) {
    let Ok(mut current) = wanted.0.lock() else {
        return;
    };
    *current = None;
    hide_views(&app, "");
    let _ = app.emit_to("island", "site-focus", false);
}

#[tauri::command(async)]
pub fn site_reload(site: String, app: AppHandle) -> Result<(), String> {
    let (_, _, url) = known(&site)?;
    embedded(&app, &site)?.navigate(url).map_err(|e| e.to_string())
}

/// Тот же сайт в обычном окне.
#[tauri::command(async)]
pub fn open_ai_site(site: String, app: AppHandle) -> Result<(), String> {
    let (id, title, url) = known(&site)?;
    let label = format!("site-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, label, WebviewUrl::External(url))
        .title(title)
        .inner_size(520.0, 760.0)
        .build()
        .map(drop)
        .map_err(|e| e.to_string())
}
