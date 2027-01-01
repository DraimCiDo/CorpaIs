//! Автозапуск, формат часов, окно снега и ярлык приложения на Linux.

use std::fs;
use std::path::PathBuf;

use gtk::prelude::*;
use gtk_layer_shell::{Edge, Layer, LayerShell};
use tauri::WebviewWindow;

use super::{island, output, APP_ID};

/// Что запускать: у AppImage сам файл образа, а не распакованная программа.
pub fn executable() -> Result<PathBuf, String> {
    match std::env::var_os("APPIMAGE") {
        Some(image) => Ok(image.into()),
        None => std::env::current_exe().map_err(|e| e.to_string()),
    }
}

/// Аргумент строки Exec по правилам файлов .desktop.
fn quoted(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn entry(exe: &str, extra: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=CorpaIs\nComment=Dynamic island\nComment[ru]=Динамический остров\nExec={}\nIcon=corpais\nTerminal=false\n{extra}",
        quoted(exe)
    )
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let folder = dirs::config_dir().ok_or(crate::i18n::tr("Не найдена папка настроек", "Settings directory not found"))?.join("autostart");
    let file = folder.join(format!("{APP_ID}.desktop"));
    if !on {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let exe = executable()?;
    fs::write(file, entry(&exe.to_string_lossy(), "")).map_err(|e| e.to_string())
}

/// Порталы узнают программу по файлу .desktop с её идентификатором. Пакет
/// ставит файл под другим именем, а у AppImage и сборки из исходников его нет.
pub fn ensure_desktop_entry() {
    let Some(folder) = dirs::data_dir().map(|d| d.join("applications")) else {
        return;
    };
    let Ok(exe) = executable() else { return };
    let text = entry(&exe.to_string_lossy(), "NoDisplay=true\n");
    let file = folder.join(format!("{APP_ID}.desktop"));
    if fs::read_to_string(&file).is_ok_and(|old| old == text) {
        return;
    }
    if fs::create_dir_all(&folder).is_ok() {
        let _ = fs::write(file, text);
    }
}

pub fn system_24h() -> bool {
    // %I и %l — двенадцатичасовые часы.
    let format = std::process::Command::new("locale")
        .arg("t_fmt")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .ok()
        .or_else(|| output("locale", &["t_fmt"]))
        .unwrap_or_default();
    !["%I", "%l", "%r"].iter().any(|mark| format.contains(mark))
}

/// Окно на весь монитор, пропускающее клики: для снега. Только из потока GTK.
pub fn make_overlay(window: &WebviewWindow) -> tauri::Result<()> {
    let gtk = window.gtk_window()?;
    if island::layered() {
        island::make_layer(&gtk, Layer::Overlay, "corpais-snow");
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            gtk.set_anchor(edge, true);
        }
        gtk.set_exclusive_zone(-1);
    }
    gtk.realize();
    gtk.input_shape_combine_region(Some(&gtk::cairo::Region::create()));
    gtk.show();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn paths_survive_the_exec_line() {
        assert_eq!(quoted("/opt/My App/corpais"), "\"/opt/My App/corpais\"");
        assert_eq!(quoted("/a$b%"), "\"/a\\\\$b%%\"");
    }
}
