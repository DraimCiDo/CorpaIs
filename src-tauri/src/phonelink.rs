//! «Связь с Windows»: уведомления телефона, которые показывает это приложение.
//!
//! Открытого доступа к звонкам и переписке у «Связи с Windows» нет. Её уведомления
//! читаются штатным способом Windows и только с разрешения человека: Windows
//! спрашивает о нём сама и даёт отозвать в «Конфиденциальность → Уведомления».

use serde::Serialize;
use tauri::AppHandle;

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Notice {
    id: u32,
    title: String,
    text: String,
    /// Миллисекунды с 1970 года.
    time: i64,
}

#[derive(Serialize)]
pub struct PhoneLink {
    installed: bool,
    /// Windows разрешила читать уведомления.
    allowed: bool,
    notices: Vec<Notice>,
}

/// Первая строка уведомления — заголовок, остальное — текст.
#[cfg_attr(not(windows), allow(dead_code))]
fn split(lines: Vec<String>) -> Option<(String, String)> {
    let mut lines = lines.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    let title = lines.next()?;
    let text = lines.collect::<Vec<_>>().join("\n").chars().take(500).collect();
    Some((title.chars().take(120).collect(), text))
}

#[cfg(windows)]
mod windows_link {
    use std::collections::HashSet;
    use std::thread;
    use std::time::Duration;

    use tauri::{AppHandle, Emitter, Manager};
    use windows::core::Result;
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus as Access,
    };
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

    use super::{split, Notice};
    use crate::settings::Current;

    const FAMILY: &str = "Microsoft.YourPhone_8wekyb3d8bbwe";
    /// Между 1601 и 1970 годами, в сотнях наносекунд.
    const EPOCH: i64 = 116_444_736_000_000_000;

    pub fn installed() -> bool {
        std::env::var_os("LOCALAPPDATA")
            .is_some_and(|dir| std::path::Path::new(&dir).join("Packages").join(FAMILY).is_dir())
    }

    pub fn allowed() -> bool {
        UserNotificationListener::Current()
            .and_then(|l| l.GetAccessStatus())
            .is_ok_and(|status| status == Access::Allowed)
    }

    pub fn ask() -> Result<bool> {
        Ok(UserNotificationListener::Current()?.RequestAccessAsync()?.join()? == Access::Allowed)
    }

    fn read(item: &UserNotification) -> Result<Option<Notice>> {
        // Уведомления остальных программ острову не нужны: дальше они не читаются.
        if !item.AppInfo()?.AppUserModelId()?.to_string().starts_with(FAMILY) {
            return Ok(None);
        }
        let binding = item
            .Notification()?
            .Visual()?
            .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
        let lines = binding
            .GetTextElements()?
            .into_iter()
            .filter_map(|line| line.Text().ok().map(|t| t.to_string()))
            .collect();
        let time = (item.CreationTime()?.UniversalTime - EPOCH) / 10_000;
        Ok(split(lines).map(|(title, text)| Notice { id: item.Id().unwrap_or(0), title, text, time }))
    }

    /// Свежие сверху.
    pub fn notices() -> Result<Vec<Notice>> {
        let list = UserNotificationListener::Current()?
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?;
        let mut found: Vec<Notice> = list
            .into_iter()
            .filter_map(|item| read(&item).ok().flatten())
            .collect();
        found.sort_by_key(|n| std::cmp::Reverse(n.time));
        found.truncate(30);
        Ok(found)
    }

    fn wanted(app: &AppHandle) -> bool {
        app.state::<Current>().0.lock().is_ok_and(|s| s.phone_notices)
    }

    pub fn watch(app: AppHandle) {
        thread::spawn(move || {
            // `None` — ещё не смотрели: накопившееся не показывается как новое.
            let mut seen: Option<HashSet<u32>> = None;
            loop {
                thread::sleep(Duration::from_secs(2));
                if !wanted(&app) || !installed() || !allowed() {
                    seen = None;
                    continue;
                }
                let Ok(found) = notices() else { continue };
                let ids: HashSet<u32> = found.iter().map(|n| n.id).collect();
                if let Some(seen) = &seen {
                    // Старые вперёд: на острове останется самое свежее.
                    for notice in found.iter().rev().filter(|n| !seen.contains(&n.id)) {
                        let _ = app.emit("phone-notice", notice);
                    }
                    if *seen != ids {
                        let _ = app.emit("phone-notices", &found);
                    }
                }
                seen = Some(ids);
            }
        });
    }
}

#[cfg(windows)]
pub fn watch(app: AppHandle) {
    windows_link::watch(app);
}

#[cfg(not(windows))]
pub fn watch(_app: AppHandle) {}

#[tauri::command(async)]
pub fn phone_link() -> PhoneLink {
    #[cfg(windows)]
    {
        let (installed, allowed) = (windows_link::installed(), windows_link::allowed());
        let notices = if installed && allowed { windows_link::notices().unwrap_or_default() } else { Vec::new() };
        PhoneLink { installed, allowed, notices }
    }
    #[cfg(not(windows))]
    PhoneLink { installed: false, allowed: false, notices: Vec::new() }
}

/// Просит у Windows доступ к уведомлениям. Вызывается только кнопкой.
#[tauri::command(async)]
pub fn phone_link_ask() -> Result<bool, String> {
    #[cfg(windows)]
    return windows_link::ask().map_err(|e| e.message().to_string());
    #[cfg(not(windows))]
    Err("«Связь с Windows» есть только в Windows".into())
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn the_first_line_is_the_title() {
        let lines = ["  ", "Мама", "Купи хлеба", "и молока"].map(String::from).to_vec();
        assert_eq!(split(lines), Some(("Мама".into(), "Купи хлеба\nи молока".into())));
        assert_eq!(split(vec![" ".into()]), None);
    }
}
