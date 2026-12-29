//! Настройки своей панели задач. Общие для Windows и Linux: файл настроек один.

use serde::{Deserialize, Serialize};

/// Закреплённая программа.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub name: String,
    /// Что открыть.
    pub target: String,
    /// По чему узнаются её окна.
    pub app: String,
    pub exe: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Dock {
    pub enabled: bool,
    /// «island» — парит над краем, «edge» — прижата к нему.
    pub shape: String,
    /// «fit» — по содержимому, «full» — во всю ширину.
    pub width: String,
    /// «bottom» или «top».
    pub edge: String,
    /// Сдвиг от середины, проценты свободного места: от -50 до 50.
    pub offset: f64,
    pub gap: u32,
    pub size: u32,
    /// Все значки панели, проценты.
    pub icon: u32,
    pub opacity: u32,
    /// «off», «maximized» или «always».
    pub auto_hide: String,
    /// «primary» или «all».
    pub screens: String,
    /// Только окна своего монитора.
    pub own_windows: bool,
    /// «off», «primary» или «all».
    pub tray: String,
    pub tray_shown: Vec<String>,
    pub tray_hidden: Vec<String>,
    pub start: bool,
    /// «windows», «accent», «island», «dots» или «custom».
    pub start_look: String,
    pub start_image: String,
    /// «own» или «windows».
    pub start_opens: String,
    pub search: bool,
    pub search_opens: String,
    pub win_key: bool,
    pub network: bool,
    pub sound: bool,
    pub battery: bool,
    pub layout: bool,
    pub clock: bool,
    pub show_desktop: bool,
    /// Свой переключатель окон; работает и без своей панели.
    pub alt_tab: bool,
    pub zoom: bool,
    pub middle_closes: bool,
    pub pins: Vec<Pin>,
    pub start_pins: Vec<Pin>,
    pub recent: bool,
    /// Закреплённое в Windows уже перенесено.
    pub imported: bool,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            enabled: false,
            shape: "island".into(),
            width: "fit".into(),
            edge: "bottom".into(),
            offset: 0.0,
            gap: 8,
            size: 48,
            icon: 100,
            opacity: 88,
            auto_hide: "maximized".into(),
            screens: "primary".into(),
            own_windows: false,
            tray: "primary".into(),
            tray_shown: Vec::new(),
            tray_hidden: Vec::new(),
            start: true,
            start_look: "windows".into(),
            start_image: String::new(),
            start_opens: "own".into(),
            search: true,
            search_opens: "own".into(),
            win_key: true,
            network: true,
            sound: true,
            battery: true,
            layout: true,
            clock: true,
            show_desktop: false,
            alt_tab: false,
            zoom: true,
            middle_closes: true,
            pins: Vec::new(),
            start_pins: Vec::new(),
            recent: true,
            imported: false,
        }
    }
}

impl Dock {
    pub fn sanitize(&mut self) {
        self.offset = if self.offset.is_finite() { self.offset.clamp(-50.0, 50.0) } else { 0.0 };
        self.gap = self.gap.min(40);
        self.size = self.size.clamp(32, 72);
        self.icon = self.icon.clamp(50, 150);
        self.opacity = self.opacity.clamp(20, 100);
        self.pins.truncate(60);
        self.start_pins.truncate(60);
        // Картинка кнопки — маленькая; остальное раздуло бы файл настроек.
        if self.start_image.len() > 300_000 || !self.start_image.starts_with("data:image/") {
            self.start_image.clear();
        }
    }

    /// Сколько места держит у края: столько же не займут развёрнутые окна.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn reserve(&self) -> u32 {
        match self.auto_hide.as_str() {
            "off" if self.shape == "island" => self.size + self.gap * 2,
            "off" => self.size,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stay_in_range() {
        let mut dock: Dock =
            serde_json::from_str(r#"{"size": 900, "gap": 77, "offset": -90, "startImage": "http://x"}"#).unwrap();
        dock.sanitize();
        assert_eq!((dock.size, dock.gap, dock.offset), (72, 40, -50.0));
        assert!(dock.start_image.is_empty());
    }

    #[test]
    fn only_a_fixed_bar_takes_space() {
        let dock = Dock { auto_hide: "off".into(), size: 40, gap: 10, ..Default::default() };
        assert_eq!(dock.reserve(), 60);
        assert_eq!(Dock { shape: "edge".into(), ..dock.clone() }.reserve(), 40);
        assert_eq!(Dock { auto_hide: "always".into(), ..dock }.reserve(), 0);
    }
}
