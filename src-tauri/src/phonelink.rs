//! Уведомления Windows: телефона (из «Связи с Windows») и всех программ.
//!
//! Открытого доступа к звонкам и переписке у «Связи с Windows» нет. Её уведомления
//! читаются штатным способом Windows и только с разрешения человека: Windows
//! спрашивает о нём сама и даёт отозвать в «Конфиденциальность → Уведомления».

#[cfg(windows)]
use crate::patience::aside;
use serde::Serialize;
use tauri::AppHandle;

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Notice {
    id: u32,
    title: String,
    text: String,
    /// Миллисекунды с 1970 года.
    time: i64,
    /// Чьё оно: имя для людей и то, чем программа открывается.
    app: String,
    source: String,
}

#[derive(Serialize)]
pub struct Notices {
    allowed: bool,
    list: Vec<Notice>,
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
    use crate::patience::Lane;
    use crate::settings::Current;

    const FAMILY: &str = "Microsoft.YourPhone_8wekyb3d8bbwe";
    /// Свои сообщения остров и так показывает сам.
    const OWN: &str = "dev.corpais.island";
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

    pub fn is_phone(source: &str) -> bool {
        source.starts_with(FAMILY)
    }

    fn read(item: &UserNotification, all: bool) -> Result<Option<Notice>> {
        let info = item.AppInfo()?;
        let source = info.AppUserModelId()?.to_string();
        // Уведомления остальных программ, пока их не просили, дальше не читаются.
        if (!all && !is_phone(&source)) || source == OWN {
            return Ok(None);
        }
        let app = info.DisplayInfo().and_then(|i| i.DisplayName()).map(|n| n.to_string()).unwrap_or_default();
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
        Ok(split(lines).map(|(title, text)| Notice { id: item.Id().unwrap_or(0), title, text, time, app, source }))
    }

    /// Свежие сверху.
    pub fn notices(all: bool) -> Result<Vec<Notice>> {
        let list = UserNotificationListener::Current()?
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?;
        let mut found: Vec<Notice> = list
            .into_iter()
            .filter_map(|item| read(&item, all).ok().flatten())
            .collect();
        found.sort_by_key(|n| std::cmp::Reverse(n.time));
        found.truncate(if all { 60 } else { 30 });
        Ok(found)
    }

    /// Разрешено ли читать уведомления и, если они нужны, сами уведомления.
    pub fn read_within(all: bool, needed: bool) -> (bool, Vec<Notice>) {
        static LANE: Lane = Lane::new();
        LANE.ask(Duration::from_secs(4), move || {
            let allowed = allowed();
            (allowed, if allowed && needed { notices(all).unwrap_or_default() } else { Vec::new() })
        })
        .unwrap_or_default()
    }

    pub fn remove(ids: &[u32]) -> Result<()> {
        let listener = UserNotificationListener::Current()?;
        for id in ids {
            // Его могли уже убрать в самой Windows.
            let _ = listener.RemoveNotification(*id);
        }
        Ok(())
    }

    /// Нужны ли уведомления телефона и остальных программ.
    fn wanted(app: &AppHandle) -> (bool, bool) {
        app.state::<Current>().0.lock().map_or((false, false), |s| (s.phone_notices, s.ev_notices))
    }

    pub fn watch(app: AppHandle) {
        thread::spawn(move || {
            // `None` — ещё не смотрели: накопившееся не показывается как новое.
            let mut seen: Option<(bool, HashSet<u32>)> = None;
            loop {
                thread::sleep(Duration::from_secs(2));
                let (phone, all) = wanted(&app);
                if !(phone && installed() || all) || !allowed() {
                    seen = None;
                    continue;
                }
                let Ok(found) = notices(all) else { continue };
                let ids: HashSet<u32> = found.iter().map(|n| n.id).collect();
                if let Some((_, old)) = seen.as_ref().filter(|(before, _)| *before == all) {
                    // Старые вперёд: на острове останется самое свежее.
                    for notice in found.iter().rev().filter(|n| !old.contains(&n.id)) {
                        let name = if is_phone(&notice.source) { "phone-notice" } else { "app-notice" };
                        let _ = app.emit(name, notice);
                    }
                    if *old != ids && phone {
                        let _ = app.emit("phone-notices", found.iter().filter(|n| is_phone(&n.source)).collect::<Vec<_>>());
                    }
                }
                seen = Some((all, ids));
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
        let installed = windows_link::installed();
        let (allowed, notices) = windows_link::read_within(false, installed);
        PhoneLink { installed, allowed, notices }
    }
    #[cfg(not(windows))]
    PhoneLink { installed: false, allowed: false, notices: Vec::new() }
}

/// Уведомления всех программ: для вкладки острова.
#[tauri::command(async)]
pub fn notices() -> Notices {
    #[cfg(windows)]
    {
        let (allowed, list) = windows_link::read_within(true, true);
        Notices { allowed, list }
    }
    #[cfg(not(windows))]
    Notices { allowed: false, list: Vec::new() }
}

/// Убирает уведомления и с острова, и из центра уведомлений Windows.
#[tauri::command(async)]
pub fn notices_remove(ids: Vec<u32>) -> Result<(), String> {
    #[cfg(windows)]
    return windows_link::remove(&ids).map_err(|e| e.message().to_string());
    #[cfg(not(windows))]
    {
        let _ = ids;
        Ok(())
    }
}

/// Просит у Windows доступ к уведомлениям. Вызывается только кнопкой.
#[tauri::command(async)]
pub fn phone_link_ask() -> Result<bool, String> {
    #[cfg(windows)]
    return aside(windows_link::ask).map_err(|e| e.message().to_string());
    #[cfg(not(windows))]
    Err(crate::i18n::tr("«Связь с Windows» есть только в Windows", "Phone Link is available only on Windows").into())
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
