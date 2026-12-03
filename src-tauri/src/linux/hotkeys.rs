//! Горячие клавиши. В X11 их занимает сам остров, в Wayland — только портал
//! «глобальные сочетания» (KDE, Hyprland, GNOME 48+). Там, где портала нет,
//! действия назначаются в настройках системы командой `corpais --action …`.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::future::{AbortHandle, Abortable};
use futures_util::StreamExt;
use tauri::{AppHandle, Emitter};

use super::APP_ID;

/// Подписи действий для системного окна и параметров клавиш.
fn title(action: &str) -> &'static str {
    match action {
        "toggle" => "Открыть или закрыть остров",
        "command" => "Командная строка",
        "history" => "История буфера",
        "paste-plain" => "Вставить без форматирования",
        "shot" => "Снимок области",
        "screen" => "Снимок экрана",
        "color" => "Пипетка",
        "qr" => "QR-код с экрана",
        "mic" => "Выключить и включить микрофон",
        "ocr" => "Текст с экрана",
        "voice" => "Голос в текст",
        "record" => "Запись экрана",
        "through" => "Сквозной режим",
        "auto-hide" => "Автоскрытие",
        "chat" => "Чат",
        "voice-command" => "Голосовая команда",
        "pill-style" => "Вид пилюли",
        "theme" => "Тема острова",
        "fullscreen-hide" => "Прятать в полноэкранных программах",
        "web-ai" => "Сайт ИИ в браузере",
        _ => "CorpaIs",
    }
}

/// «ctrl+alt+shift+v» → «CTRL+ALT+SHIFT+v» по правилам XDG: имя клавиши — как в xkb.
pub fn trigger(keys: &str) -> String {
    keys.split('+')
        .map(|part| match part.trim().to_lowercase().as_str() {
            "ctrl" | "control" => "CTRL".into(),
            "alt" => "ALT".into(),
            "shift" => "SHIFT".into(),
            "super" | "meta" | "win" | "cmd" => "LOGO".into(),
            "space" => "space".into(),
            "enter" => "Return".into(),
            "escape" => "Escape".into(),
            "tab" => "Tab".into(),
            "backspace" => "BackSpace".into(),
            "delete" => "Delete".into(),
            "insert" => "Insert".into(),
            "home" => "Home".into(),
            "end" => "End".into(),
            "pageup" => "Page_Up".into(),
            "pagedown" => "Page_Down".into(),
            "up" | "arrowup" => "Up".into(),
            "down" | "arrowdown" => "Down".into(),
            "left" | "arrowleft" => "Left".into(),
            "right" | "arrowright" => "Right".into(),
            "-" => "minus".into(),
            "=" => "equal".into(),
            "[" => "bracketleft".into(),
            "]" => "bracketright".into(),
            ";" => "semicolon".into(),
            "'" => "apostrophe".into(),
            "," => "comma".into(),
            "." => "period".into(),
            "/" => "slash".into(),
            "\\" => "backslash".into(),
            "`" => "grave".into(),
            key if key.len() > 1 && key.starts_with('f') => key.to_uppercase(),
            key => key.to_string(),
        })
        .collect::<Vec<String>>()
        .join("+")
}

type Wanted = Vec<(String, String)>;

struct Bound {
    wanted: Wanted,
    stop: AbortHandle,
}

static BOUND: Mutex<Option<Bound>> = Mutex::new(None);

pub fn unregister() {
    if let Some(bound) = BOUND.lock().ok().and_then(|mut b| b.take()) {
        bound.stop.abort();
    }
}

async fn listen(
    app: AppHandle,
    wanted: Wanted,
    run: fn(&AppHandle, String),
    registration: futures_util::future::AbortRegistration,
) -> ashpd::Result<()> {
    // Порталу нужно знать, чьи это клавиши.
    static REGISTERED: tauri::async_runtime::Mutex<bool> = tauri::async_runtime::Mutex::const_new(false);
    {
        let mut registered = REGISTERED.lock().await;
        if !*registered {
            if let Ok(id) = APP_ID.try_into() {
                match ashpd::register_host_app(id).await {
                    Ok(()) => *registered = true,
                    Err(error) => eprintln!("регистрация в портале: {error}"),
                }
            }
        }
    }
    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let events = async {
        let mut pressed = portal.receive_activated().await?;
        let shortcuts: Vec<NewShortcut> = wanted
            .iter()
            .map(|(action, keys)| {
                NewShortcut::new(action.clone(), title(action))
                    .preferred_trigger(trigger(keys).as_str())
            })
            .collect();
        portal
            .bind_shortcuts(&session, &shortcuts, None, Default::default())
            .await?
            .response()?;
        while let Some(event) = pressed.next().await {
            run(&app, event.shortcut_id().to_string());
        }
        Ok::<_, ashpd::Error>(())
    };
    let result = Abortable::new(events, registration).await;
    let _ = session.close().await;
    result.unwrap_or(Ok(()))
}

/// Привязывает клавиши через портал. Ошибки приходят позже карточкой на острове.
pub fn register(app: &AppHandle, hotkeys: &BTreeMap<String, String>, run: fn(&AppHandle, String)) {
    let wanted: Wanted = hotkeys
        .iter()
        .filter(|(_, keys)| !keys.is_empty())
        .map(|(action, keys)| (action.clone(), keys.clone()))
        .collect();
    let Ok(mut bound) = BOUND.lock() else { return };
    // Настройки сохраняются часто: без изменений портал не тревожится.
    if bound.as_ref().is_some_and(|b| b.wanted == wanted) {
        return;
    }
    if let Some(old) = bound.take() {
        old.stop.abort();
    }
    if wanted.is_empty() {
        return;
    }
    let (stop, registration) = AbortHandle::new_pair();
    *bound = Some(Bound { wanted: wanted.clone(), stop });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = listen(app.clone(), wanted, run, registration).await {
            eprintln!("глобальные клавиши: {error}");
            let _ = app.emit(
                "failure",
                "Система не дала занять клавиши. Назначьте их в её настройках: corpais --action toggle",
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::trigger;

    #[test]
    fn writes_triggers_the_portal_way() {
        assert_eq!(trigger("ctrl+alt+shift+v"), "CTRL+ALT+SHIFT+v");
        assert_eq!(trigger("alt+space"), "ALT+space");
        assert_eq!(trigger("super+f5"), "LOGO+F5");
        assert_eq!(trigger("ctrl+f"), "CTRL+f");
    }
}
