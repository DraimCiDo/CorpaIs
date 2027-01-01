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
    /// Optional proven game launch URI; keep the original Shell target for its icon/identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_url: Option<String>,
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
    /// Independent explicit groups. An empty list is deliberately empty.
    pub pins: Vec<Pin>,
    pub start_pins: Vec<Pin>,
    pub search_pins: Vec<Pin>,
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
            search_pins: Vec::new(),
            recent: true,
            imported: false,
        }
    }
}

const MAX_PINS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinScope {
    Taskbar,
    Start,
    Search,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PinOperation {
    Add { pin: Pin },
    Remove { target: String },
    Move { target: String, before: Option<String> },
    /// Read native taskbar pins only when first enabling it.
    Import,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinError {
    InvalidTarget,
    Full,
    Missing,
    Ambiguous,
    ImportScope,
    ImportUnavailable,
}

fn valid_target(target: &str) -> bool {
    !target.trim().is_empty() && target.len() <= 131_072 && !target.chars().any(char::is_control)
}

// Only canonicalize unambiguous shell/drive identifiers; arbitrary URLs, shortcut
// arguments and opaque targets are compared byte-for-byte, never by exe/name.
fn target_key(target: &str) -> Option<String> {
    const APPS: &str = r"shell:AppsFolder\";
    if let Some(prefix) = target.get(..APPS.len()) {
        if prefix.eq_ignore_ascii_case(APPS) {
            let id = &target[APPS.len()..];
            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._!-~{}".contains(&b)) {
                return Some(format!("app:{}", id.to_ascii_lowercase()));
            }
        }
    }
    let bytes = target.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || !matches!(bytes[2], b'\\' | b'/') {
        return None;
    }
    let rest = &target[3..];
    if rest.chars().any(|c| c.is_control() || "<>:|\"?*".contains(c))
        || [" -", " /", " @"].iter().any(|mark| target.contains(mark))
    {
        return None;
    }
    let normalized = target.replace('/', r"\").to_ascii_lowercase();
    [".exe", ".lnk", ".url"].iter().any(|ext| normalized.ends_with(ext))
        .then(|| format!("path:{normalized}"))
}

fn pin_position(pins: &[Pin], target: &str) -> Result<Option<usize>, PinError> {
    if let Some(exact) = pins.iter().position(|pin| pin.target == target) {
        return Ok(Some(exact));
    }
    let Some(key) = target_key(target) else { return Ok(None) };
    let mut matching = pins.iter().enumerate()
        .filter(|(_, pin)| target_key(&pin.target).as_ref() == Some(&key));
    let first = matching.next().map(|(index, _)| index);
    if matching.next().is_some() {
        // Old configurations may already contain case/alias duplicates.
        // Never silently remove or reorder the wrong one.
        return Err(PinError::Ambiguous);
    }
    Ok(first)
}

fn valid_game_url(url: &str) -> bool {
    if let Some((scheme, rest)) = url.split_once("://") {
        if scheme.eq_ignore_ascii_case("steam") {
            let Some((action, path)) = rest.split_once('/') else { return false };
            let id = path.strip_suffix('/').unwrap_or(path);
            return (action.eq_ignore_ascii_case("run") || action.eq_ignore_ascii_case("rungameid"))
                && !id.is_empty() && !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit())
                && id.parse::<u32>().is_ok();
        }
    }
    let Some(path) = url.strip_prefix("com.epicgames.launcher://apps/") else { return false };
    let Some((path, query)) = path.split_once('?') else { return false };
    let ids = path.replace("%3A", ":").replace("%3a", ":");
    let ids: Vec<_> = ids.split(':').collect();
    if !matches!(ids.len(), 1 | 3) || !ids.iter().all(|id| {
        !matches!(*id, "." | "..") && (1..=128).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b))
    }) {
        return false;
    }
    let mut action = false;
    let mut silent = false;
    for parameter in query.split('&') {
        match parameter {
            "action=launch" if !action => action = true,
            "silent=true" if !silent => silent = true,
            _ => return false,
        }
    }
    action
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
        for list in [&mut self.pins, &mut self.start_pins, &mut self.search_pins] {
            list.truncate(MAX_PINS);
            for pin in list.iter_mut() {
                pin.game_url = pin.game_url.take().filter(|url| valid_game_url(url));
            }
        }
        // Картинка кнопки — маленькая; остальное раздуло бы файл настроек.
        if self.start_image.len() > 300_000 || !self.start_image.starts_with("data:image/") {
            self.start_image.clear();
        }
    }

    /// Full settings snapshots from other windows may predate a pin edit.
    pub fn keep_pin_groups(&mut self, current: &Self) {
        self.pins.clone_from(&current.pins);
        self.start_pins.clone_from(&current.start_pins);
        self.search_pins.clone_from(&current.search_pins);
        self.imported = current.imported;
    }

    fn pins_mut(&mut self, scope: PinScope) -> &mut Vec<Pin> {
        match scope {
            PinScope::Taskbar => &mut self.pins,
            PinScope::Start => &mut self.start_pins,
            PinScope::Search => &mut self.search_pins,
        }
    }

    /// Edit only one authoritative group. Reordering uses an identity anchor,
    /// not a stale index/full-array overwrite from another monitor.
    pub fn edit_pins(&mut self, scope: PinScope, operation: PinOperation, native: Option<Vec<Pin>>) -> Result<bool, PinError> {
        if matches!(operation, PinOperation::Import) {
            if scope != PinScope::Taskbar { return Err(PinError::ImportScope); }
            if self.imported { return Ok(false); }
            if self.pins.is_empty() {
                let read = native.ok_or(PinError::ImportUnavailable)?;
                // These entries are read from Windows itself, never a renderer snapshot.
                let mut imported = Vec::new();
                for mut pin in read {
                    if imported.len() == MAX_PINS { break; }
                    if valid_target(&pin.target) && pin_position(&imported, &pin.target)?.is_none() {
                        pin.game_url = pin.game_url.take().filter(|url| valid_game_url(url));
                        imported.push(pin);
                    }
                }
                self.pins = imported;
            }
            self.imported = true;
            return Ok(true);
        }
        let pins = self.pins_mut(scope);
        match operation {
            PinOperation::Add { mut pin } => {
                if !valid_target(&pin.target) || pin.name.len() > 131_072 || pin.app.len() > 131_072 || pin.exe.len() > 131_072 {
                    return Err(PinError::InvalidTarget);
                }
                if pin_position(pins, &pin.target)?.is_some() { return Ok(false); }
                if pins.len() >= MAX_PINS { return Err(PinError::Full); }
                pin.game_url = pin.game_url.take().filter(|url| valid_game_url(url));
                pins.push(pin);
            }
            PinOperation::Remove { target } => {
                if !valid_target(&target) { return Err(PinError::InvalidTarget); }
                let Some(index) = pin_position(pins, &target)? else { return Ok(false) };
                pins.remove(index);
            }
            PinOperation::Move { target, before } => {
                if !valid_target(&target) || before.as_deref().is_some_and(|target| !valid_target(target)) {
                    return Err(PinError::InvalidTarget);
                }
                let index = pin_position(pins, &target)?.ok_or(PinError::Missing)?;
                let position = match before {
                    Some(anchor) => pin_position(pins, &anchor)?.ok_or(PinError::Missing)?,
                    None => pins.len(),
                };
                if position == index || position == index + 1 { return Ok(false); }
                let pin = pins.remove(index);
                pins.insert(if position > index { position - 1 } else { position }, pin);
            }
            PinOperation::Import => unreachable!(),
        }
        Ok(true)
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

    fn pin(target: &str) -> Pin {
        Pin { name: target.into(), target: target.into(), app: "shared-app".into(), exe: r"C:\same.exe".into(), game_url: None }
    }

    fn targets(pins: &[Pin]) -> Vec<&str> {
        pins.iter().map(|pin| pin.target.as_str()).collect()
    }

    fn add(dock: &mut Dock, scope: PinScope, target: &str) -> Result<bool, PinError> {
        dock.edit_pins(scope, PinOperation::Add { pin: pin(target) }, None)
    }

    #[test]
    fn pin_ipc_shape_matches_the_three_frontend_scopes() {
        let scope: PinScope = serde_json::from_str(r#""search""#).unwrap();
        let operation: PinOperation = serde_json::from_str(r#"{"kind":"add","pin":{"name":"Game","target":"catalog","game_url":"steam://rungameid/123"}}"#).unwrap();
        let mut dock = Dock::default();
        assert_eq!(dock.edit_pins(scope, operation, None), Ok(true));
        assert_eq!(dock.search_pins[0].game_url.as_deref(), Some("steam://rungameid/123"));
        let move_end: PinOperation = serde_json::from_str(r#"{"kind":"move","target":"catalog","before":null}"#).unwrap();
        assert_eq!(dock.edit_pins(scope, move_end, None), Ok(false));
        assert!(serde_json::from_str::<PinScope>(r#""everywhere""#).is_err());
    }

    #[test]
    fn legacy_explicit_groups_and_empty_lists_survive_restart() {
        let old_json = r#"{"imported":true,"pins":[{"name":"A","target":"C:\\A.exe"}],"startPins":[{"name":"B","target":"C:\\B.exe"}]}"#;
        let mut old: Dock = serde_json::from_str(old_json).unwrap();
        old.sanitize();
        assert_eq!(targets(&old.pins), [r"C:\A.exe"]);
        assert_eq!(targets(&old.start_pins), [r"C:\B.exe"]);
        assert!(old.search_pins.is_empty() && old.imported);
        let empty: Dock = serde_json::from_str(r#"{"pins":[{"target":"A"}],"startPins":[]}"#).unwrap();
        assert!(empty.start_pins.is_empty() && empty.search_pins.is_empty());
        assert_eq!(old.edit_pins(PinScope::Start, PinOperation::Remove { target: r"C:\B.exe".into() }, None), Ok(true));
        let saved: Dock = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert!(saved.start_pins.is_empty() && saved.search_pins.is_empty());
        assert_eq!(targets(&saved.pins), [r"C:\A.exe"]);
    }

    #[test]
    fn scoped_add_remove_move_and_stale_settings_save_keep_other_groups() {
        let mut current = Dock::default();
        let stale = current.clone();
        let group = PinScope::Taskbar;
        assert_eq!(add(&mut current, group, "A"), Ok(true));
        assert_eq!(add(&mut current, group, "B"), Ok(true));
        let mut snapshot = current.clone();
        add(&mut current, PinScope::Start, "A").unwrap();
        add(&mut current, PinScope::Search, "A").unwrap();
        add(&mut current, group, "C").unwrap(); // another window adds while dragging A
        assert_eq!(current.edit_pins(group, PinOperation::Move { target: "A".into(), before: None }, None), Ok(true));
        assert_eq!(targets(&current.pins), ["B", "C", "A"]);
        assert_eq!(current.edit_pins(group, PinOperation::Remove { target: "A".into() }, None), Ok(true));
        // A stale full settings write still preserves the authoritative three lists.
        snapshot.keep_pin_groups(&current);
        assert_eq!(targets(&snapshot.pins), ["B", "C"]);
        assert_eq!(targets(&snapshot.start_pins), ["A"]);
        assert_eq!(targets(&snapshot.search_pins), ["A"]);
        let mut stale = stale;
        stale.keep_pin_groups(&current);
        assert_eq!(targets(&stale.pins), ["B", "C"]);
        assert_eq!(targets(&stale.search_pins), ["A"]);
    }

    #[test]
    fn native_import_only_initial_taskbar_and_never_implicit_fallback() {
        let mut dock = Dock::default();
        add(&mut dock, PinScope::Start, "S").unwrap();
        assert_eq!(dock.edit_pins(PinScope::Search, PinOperation::Import, Some(vec![pin("A")])), Err(PinError::ImportScope));
        assert_eq!(dock.edit_pins(PinScope::Taskbar, PinOperation::Import, None), Err(PinError::ImportUnavailable));
        assert!(!dock.imported && dock.pins.is_empty());
        assert_eq!(dock.edit_pins(PinScope::Taskbar, PinOperation::Import, Some(vec![pin("A"), pin("B")])), Ok(true));
        assert_eq!(targets(&dock.pins), ["A", "B"]);
        assert_eq!(targets(&dock.start_pins), ["S"]);
        assert!(dock.search_pins.is_empty() && dock.imported);
        dock.edit_pins(PinScope::Taskbar, PinOperation::Remove { target: "A".into() }, None).unwrap();
        dock.edit_pins(PinScope::Taskbar, PinOperation::Remove { target: "B".into() }, None).unwrap();
        assert_eq!(dock.edit_pins(PinScope::Taskbar, PinOperation::Import, Some(vec![pin("A")])), Ok(false));
        assert!(dock.pins.is_empty());
        let mut custom = Dock::default();
        add(&mut custom, PinScope::Taskbar, "custom").unwrap();
        assert_eq!(custom.edit_pins(PinScope::Taskbar, PinOperation::Import, None), Ok(true));
        assert_eq!(targets(&custom.pins), ["custom"]);
    }

    #[test]
    fn identity_never_collapses_different_urls_args_or_app_metadata() {
        let mut dock = Dock::default();
        let g = PinScope::Search;
        assert_eq!(add(&mut dock, g, r"C:\Apps\Foo.exe"), Ok(true));
        assert_eq!(add(&mut dock, g, "c:/apps/foo.EXE"), Ok(false));
        for target in [r"C:\Apps\Foo.lnk", r"C:\Apps\Other.lnk", r"C:\Apps\Foo.exe --profile A.exe",
            "steam://rungameid/123", "steam://rungameid/456", "https://example.test/Ab", "https://example.test/ab",
            r"shell:AppsFolder\Vendor.App_123!App", r"shell:AppsFolder\Vendor.App_123!Other"] {
            assert_eq!(add(&mut dock, g, target), Ok(true));
        }
        assert_eq!(add(&mut dock, g, r"SHELL:APPSFOLDER\vendor.app_123!app"), Ok(false));
        assert_eq!(dock.search_pins.len(), 10);
        assert_eq!(dock.edit_pins(g, PinOperation::Move { target: r"C:\Apps\Foo.exe".into(), before: Some("missing".into()) }, None), Err(PinError::Missing));
        assert_eq!(dock.search_pins.len(), 10);
    }

    #[test]
    fn legacy_alias_collisions_require_exact_target_and_do_not_delete_both() {
        let mut dock = Dock::default();
        dock.pins = vec![pin(r"C:\Apps\Foo.exe"), pin(r"C:\Apps\foo.exe")];
        assert_eq!(dock.edit_pins(PinScope::Taskbar, PinOperation::Remove { target: "c:/Apps/FOO.EXE".into() }, None), Err(PinError::Ambiguous));
        assert_eq!(dock.pins.len(), 2);
        assert_eq!(dock.edit_pins(PinScope::Taskbar, PinOperation::Remove { target: r"C:\Apps\Foo.exe".into() }, None), Ok(true));
        assert_eq!(targets(&dock.pins), [r"C:\Apps\foo.exe"]);
    }

    #[test]
    fn pin_limit_is_per_group_and_invalid_game_alias_does_not_replace_launch_target() {
        let mut dock = Dock::default();
        for n in 0..MAX_PINS { add(&mut dock, PinScope::Taskbar, &format!("A{n}")).unwrap(); }
        assert_eq!(add(&mut dock, PinScope::Taskbar, "extra"), Err(PinError::Full));
        assert_eq!(add(&mut dock, PinScope::Start, "extra"), Ok(true));
        let mut pinned = pin("original");
        pinned.game_url = Some("https://example.test/other".into());
        dock.edit_pins(PinScope::Search, PinOperation::Add { pin: pinned }, None).unwrap();
        assert_eq!(dock.search_pins[0].target, "original");
        assert_eq!(dock.search_pins[0].game_url, None);
        let mut good = pin("shell:AppsFolder\\test");
        good.game_url = Some("steam://rungameid/123".into());
        dock.edit_pins(PinScope::Search, PinOperation::Add { pin: good }, None).unwrap();
        assert_eq!(dock.search_pins[1].game_url.as_deref(), Some("steam://rungameid/123"));
        assert!(valid_game_url("com.epicgames.launcher://apps/ns%3Aitem%3AFortnite?action=launch&silent=true"));
        assert!(!valid_game_url("com.epicgames.launcher://apps/Fortnite?action=install"));
        assert!(!valid_game_url("steam://run/123?args=other"));
    }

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
