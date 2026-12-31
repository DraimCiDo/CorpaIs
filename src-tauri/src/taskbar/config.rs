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
    /// Цвета: кнопок «Пуск» и «Поиск» и самих окон. Пусто — обычный.
    pub start_tint: String,
    pub search_tint: String,
    pub start_color: String,
    pub search_color: String,
    /// Размер Пуска и его значков, проценты.
    pub start_size: u32,
    pub start_icon: u32,
    pub start_columns: u32,
    /// Значки без цветной плитки под ними.
    pub start_plain: bool,
    pub start_names: bool,
    /// С чего открывается Пуск: «pins» или «all».
    pub start_first: String,
    /// Все программы: «list» или «grid».
    pub start_apps: String,
    pub start_hero: bool,
    pub start_player: bool,
    pub start_aside: bool,
    pub start_fresh: bool,
    pub search_width: u32,
    /// Отступ Поиска от верха экрана, проценты.
    pub search_top: u32,
    pub search_count: u32,
    pub search_icon: u32,
    pub search_buttons: bool,
    pub search_strip: bool,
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
    /// «row», «grid», «list» или «icons».
    pub alt_look: String,
    pub alt_size: u32,
    /// Затемнение экрана, проценты.
    pub alt_dim: u32,
    /// «app» — цвет выбранного от значка, «accent» — цвет выделения.
    pub alt_tone: String,
    pub alt_minimized: bool,
    /// Только окна монитора, на котором работают.
    pub alt_own_screen: bool,
    /// Сколько держать Alt+Tab до появления, миллисекунды.
    pub alt_delay: u32,
    /// Окна одной программы: «pictures» или «list».
    pub group_look: String,
    /// Показывать их уже по наведению.
    pub group_hover: bool,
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
            start_tint: String::new(),
            search_tint: String::new(),
            start_color: String::new(),
            search_color: String::new(),
            start_size: 100,
            start_icon: 100,
            start_columns: 5,
            start_plain: false,
            start_names: true,
            start_first: "pins".into(),
            start_apps: "list".into(),
            start_hero: true,
            start_player: true,
            start_aside: true,
            start_fresh: true,
            search_width: 560,
            search_top: 20,
            search_count: 9,
            search_icon: 100,
            search_buttons: true,
            search_strip: true,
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
            alt_look: "row".into(),
            alt_size: 100,
            alt_dim: 67,
            alt_tone: "app".into(),
            alt_minimized: true,
            alt_own_screen: false,
            alt_delay: 90,
            group_look: "pictures".into(),
            group_hover: false,
            zoom: true,
            middle_closes: true,
            pins: Vec::new(),
            start_pins: Vec::new(),
            recent: true,
            imported: false,
        }
    }
}

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl Dock {
    pub fn sanitize(&mut self) {
        self.offset = if self.offset.is_finite() { self.offset.clamp(-50.0, 50.0) } else { 0.0 };
        self.gap = self.gap.min(40);
        self.size = self.size.clamp(32, 72);
        self.icon = self.icon.clamp(50, 150);
        self.opacity = self.opacity.clamp(20, 100);
        self.start_size = self.start_size.clamp(80, 130);
        self.start_icon = self.start_icon.clamp(60, 150);
        self.start_columns = self.start_columns.clamp(3, 8);
        self.search_width = self.search_width.clamp(420, 900);
        self.search_top = self.search_top.clamp(3, 60);
        self.search_count = self.search_count.clamp(4, 14);
        self.search_icon = self.search_icon.clamp(70, 160);
        self.alt_size = self.alt_size.clamp(60, 130);
        self.alt_dim = self.alt_dim.min(95);
        self.alt_delay = self.alt_delay.min(500);
        for color in [&mut self.start_tint, &mut self.search_tint, &mut self.start_color, &mut self.search_color] {
            if !is_color(color) {
                color.clear();
            }
        }
        self.pins.truncate(60);
        self.start_pins.truncate(60);
        // Картинка кнопки — маленькая; остальное раздуло бы файл настроек.
        if self.start_image.len() > 300_000 || !self.start_image.starts_with("data:image/") {
            self.start_image.clear();
        }
    }

    /// An explicit placement survives a change in the Windows promotion hint.
    pub fn place_tray(&mut self, key: String, shown: bool) {
        self.tray_shown.retain(|k| k != &key);
        self.tray_hidden.retain(|k| k != &key);
        if shown {
            self.tray_shown.push(key);
        } else {
            self.tray_hidden.push(key);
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
            serde_json::from_str(r##"{"size": 900, "gap": 77, "offset": -90, "startImage": "http://x", "startTint": "red", "searchTint": "#12abEF", "altSize": 5}"##).unwrap();
        dock.sanitize();
        assert_eq!((dock.size, dock.gap, dock.offset), (72, 40, -50.0));
        assert!(dock.start_image.is_empty() && dock.start_tint.is_empty());
        assert_eq!((dock.search_tint.as_str(), dock.alt_size), ("#12abEF", 60));
    }

    #[test]
    fn tray_placement_is_explicit_and_survives_reload() {
        let mut dock = Dock::default();
        let key = r"exe:c:\apps\steam.exe|5".to_string();
        dock.place_tray(key.clone(), true);
        dock.place_tray(key.clone(), true);
        assert_eq!(dock.tray_shown, vec![key.clone()]);
        dock.place_tray(key.clone(), false);
        assert!(dock.tray_shown.is_empty());
        let reload: Dock = serde_json::from_str(&serde_json::to_string(&dock).unwrap()).unwrap();
        assert_eq!(reload.tray_hidden, vec![key]);
    }

    #[test]
    fn only_a_fixed_bar_takes_space() {
        let dock = Dock { auto_hide: "off".into(), size: 40, gap: 10, ..Default::default() };
        assert_eq!(dock.reserve(), 60);
        assert_eq!(Dock { shape: "edge".into(), ..dock.clone() }.reserve(), 40);
        assert_eq!(Dock { auto_hide: "always".into(), ..dock }.reserve(), 0);
    }
}
