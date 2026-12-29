//! В Linux панель задач принадлежит рабочей среде: свою остров не ставит.
//! Настройки хранятся те же, а команды отвечают пустотой.

#[path = "../taskbar/config.rs"]
pub mod config;

pub use config::Dock;
use tauri::AppHandle;

pub fn start(_: &AppHandle) {}
pub fn stop(_: &AppHandle) {}
pub fn changed(_: &AppHandle) {}
