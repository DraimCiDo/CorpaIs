//! Всё, что нужно только на Linux: определение сеанса и общие помощники.

pub mod ai;
pub mod audio;
pub mod capture;
pub mod clipboard;
pub mod events;
pub mod files;
pub mod front;
pub mod hotkeys;
pub mod island;
pub mod launcher;
pub mod settings;

use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::AppHandle;

pub const APP_ID: &str = "dev.corpais.island";

/// Рабочая среда: от неё зависит, у кого спрашивать об окнах, теме и раскладке.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Desktop {
    Kde,
    Gnome,
    Hyprland,
    Sway,
    Other,
}

fn desktop_from(current: &str, hyprland: bool, sway: bool) -> Desktop {
    if hyprland {
        return Desktop::Hyprland;
    }
    if sway {
        return Desktop::Sway;
    }
    let names: Vec<String> = current.split(':').map(str::to_lowercase).collect();
    if names.iter().any(|n| n == "kde") {
        Desktop::Kde
    } else if names.iter().any(|n| n == "gnome") {
        Desktop::Gnome
    } else {
        Desktop::Other
    }
}

pub fn desktop() -> Desktop {
    static FOUND: OnceLock<Desktop> = OnceLock::new();
    *FOUND.get_or_init(|| {
        desktop_from(
            &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some(),
            std::env::var_os("SWAYSOCK").is_some(),
        )
    })
}

/// Сеанс Wayland, даже если само приложение рисуется через XWayland.
pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// Вызывается до запуска GTK: переменные читаются при его инициализации.
pub fn prepare_environment() {
    // В GNOME нет layer-shell: поставить остров у края можно только через XWayland.
    let x11_available = std::env::var_os("DISPLAY").is_some();
    if std::env::var_os("GDK_BACKEND").is_none() {
        match std::env::var("CORPAIS_BACKEND").as_deref() {
            Ok(backend @ ("x11" | "wayland")) => std::env::set_var("GDK_BACKEND", backend),
            _ if wayland() && desktop() == Desktop::Gnome && x11_available => {
                std::env::set_var("GDK_BACKEND", "x11")
            }
            _ => {}
        }
    }
    // С закрытым драйвером NVIDIA окно WebKitGTK падает с «Error 71» из-за явной
    // синхронизации. Отключать DMABUF нельзя: прозрачное окно после этого
    // перерисовывается только кусками.
    if std::path::Path::new("/proc/driver/nvidia/version").exists()
        && std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none()
    {
        std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
    }
    if !crate::settings::gpu_wanted() {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
}

/// Выполняет действие в потоке GTK и ждёт ответа. Из самого этого потока вызывать нельзя.
pub fn on_main<T: Send + 'static>(
    app: &AppHandle,
    action: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    if gtk::is_initialized_main_thread() {
        return Ok(action());
    }
    let (sender, result) = channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(action());
    })
    .map_err(|e| e.to_string())?;
    result
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| crate::i18n::tr("Окно не отвечает", "The window is not responding").to_string())
}

/// Команда с разбираемым выводом: язык сообщений не зависит от системы.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    // LC_ALL перекрыл бы остальные, а запятая в дробях ломает JSON у pactl.
    command
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .env("LC_NUMERIC", "C")
        .stdin(Stdio::null());
    command
}

/// Вывод программы, если она есть и завершилась успешно.
pub fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program).args(args).stderr(Stdio::null()).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Как [`output`], но не ждёт дольше `limit`: зависшая программа завершается.
pub fn output_within(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = command(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    // Читает отдельный поток: переполненный канал остановил бы программу.
    let (sender, text) = channel();
    std::thread::spawn(move || {
        let mut data = Vec::new();
        if std::io::Read::read_to_end(&mut pipe, &mut data).is_ok() {
            let _ = sender.send(data);
        }
    });
    let until = Instant::now() + limit;
    let data = text.recv_timeout(limit).ok();
    // Закрыть вывод и не завершиться тоже можно: срок общий.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if data.is_some() && Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    data.filter(|_| status.is_some_and(|s| s.success()))
        .map(|d| String::from_utf8_lossy(&d).into_owned())
}

/// Выполняет и объясняет по-русски, если не вышло.
pub fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let out = command(program).args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            crate::trf!("Не найдена программа «{program}»", "Program “{program}” not found")
        } else {
            e.to_string()
        }
    })?;
    if out.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&out.stderr);
    let detail = detail.lines().next().unwrap_or_default().trim();
    Err(format!("{program}: {}", if detail.is_empty() { crate::i18n::tr("команда не выполнена", "command failed") } else { detail }))
}

/// Запускает программу и не ждёт её. Поток ожидания не даёт копиться «зомби».
pub fn spawn(mut command: Command) -> std::io::Result<()> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Есть ли программа в PATH.
pub fn has(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

pub fn session_bus() -> zbus::Result<zbus::blocking::Connection> {
    static BUS: OnceLock<zbus::blocking::Connection> = OnceLock::new();
    if let Some(bus) = BUS.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::blocking::connection::Builder::session()?
        .method_timeout(Duration::from_secs(5))
        .build()?;
    Ok(BUS.get_or_init(|| bus).clone())
}

pub fn system_bus() -> zbus::Result<zbus::blocking::Connection> {
    static BUS: OnceLock<zbus::blocking::Connection> = OnceLock::new();
    if let Some(bus) = BUS.get() {
        return Ok(bus.clone());
    }
    let bus = zbus::blocking::connection::Builder::system()?
        .method_timeout(Duration::from_secs(5))
        .build()?;
    Ok(BUS.get_or_init(|| bus).clone())
}

/// Свойство объекта D-Bus.
pub fn property<T>(
    bus: &zbus::blocking::Connection,
    service: &str,
    path: &str,
    interface: &str,
    name: &str,
) -> Option<T>
where
    T: TryFrom<zbus::zvariant::OwnedValue>,
{
    let reply = bus
        .call_method(
            Some(service),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(interface, name),
        )
        .ok()?;
    let value: zbus::zvariant::OwnedValue = reply.body().deserialize().ok()?;
    T::try_from(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_desktops_apart() {
        assert_eq!(desktop_from("KDE", false, false), Desktop::Kde);
        assert_eq!(desktop_from("ubuntu:GNOME", false, false), Desktop::Gnome);
        assert_eq!(desktop_from("Hyprland", true, false), Desktop::Hyprland);
        assert_eq!(desktop_from("", false, false), Desktop::Other);
    }
}

#[cfg(test)]
mod waiting_tests {
    use super::*;

    #[test]
    fn stuck_program_is_not_waited_for() {
        let limit = Duration::from_millis(300);
        assert_eq!(output_within("echo", &["ok"], limit).as_deref(), Some("ok\n"));
        let started = std::time::Instant::now();
        assert!(output_within("sleep", &["20"], limit).is_none());
        assert!(output_within("sh", &["-c", "exec 1>&-; exec sleep 20"], limit).is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
