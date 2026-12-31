//! Only an installed catalog entry can supply the icon for a launcher URI.
//! Keep paths native. Never start the executable, open the URI, download art,
//! scan a game's install tree, or read an Internet shortcut's IconFile.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[cfg(windows)]
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

#[cfg(windows)]
#[derive(Clone)]
pub(super) enum Source {
    Epic(PathBuf),
    Steam(u32),
}

#[cfg(windows)]
static SOURCES: LazyLock<Mutex<HashMap<String, Source>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(windows)]
pub(super) fn replace(entries: HashMap<String, Source>) {
    *SOURCES.lock().unwrap_or_else(|e| e.into_inner()) = entries;
}

fn safe_file(path: &Path) -> Option<fs::Metadata> {
    let name = path.file_name()?.to_str()?;
    if name.ends_with(['.', ' '])
        || name.contains(':')
        || name.chars().any(char::is_control)
        || !crate::deep_index::safe_index_dir(path.parent()?)
    {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && crate::deep_index::safe_attributes(&meta)).then_some(meta)
}

// Steam caches icon JPEGs as <appid>_icon.jpg or <appid>/<40 hex>.jpg.
// Don't pick a portrait cover or an arbitrary banner. Only accept small square
// images with a bounded JPEG header and leave ambiguous directories alone.
// Local layout: github.com/Matoking/protontricks/blob/master/src/protontricks/steam.py
fn square_jpeg(path: &Path) -> bool {
    if !safe_file(path).is_some_and(|m| m.len() <= 512 * 1024) {
        return false;
    }
    let mut head = Vec::new();
    if fs::File::open(path)
        .and_then(|f| f.take(4096).read_to_end(&mut head))
        .is_err()
    {
        return false;
    }
    let Some(mut data) = head.strip_prefix(&[0xff, 0xd8]) else {
        return false;
    };
    while data.first() == Some(&0xff) {
        while data.first() == Some(&0xff) {
            data = &data[1..];
        }
        let [kind, hi, lo, rest @ ..] = data else {
            break;
        };
        let len = u16::from_be_bytes([*hi, *lo]) as usize;
        if len < 2 {
            break;
        }
        if matches!(kind, 0xc0..=0xc2) {
            if len < 8 {
                break;
            }
            let [_, h1, h2, w1, w2, ..] = rest else { break };
            let h = u16::from_be_bytes([*h1, *h2]);
            return (16..=256).contains(&h) && h == u16::from_be_bytes([*w1, *w2]);
        }
        if matches!(kind, 0xd9 | 0xda) {
            break;
        }
        let Some(next) = rest.get(len - 2..) else {
            break;
        };
        data = next;
    }
    false
}

fn steam_cache(root: &Path, id: u32) -> Option<PathBuf> {
    let base = root.join("appcache").join("librarycache");
    let named = base.join(format!("{id}_icon.jpg"));
    if square_jpeg(&named) {
        return Some(named);
    }
    let folder = base.join(id.to_string());
    if !crate::deep_index::safe_index_dir(&folder) {
        return None;
    }
    let mut candidate = None;
    for (i, entry) in fs::read_dir(folder).ok()?.enumerate() {
        if i >= 32 {
            return None;
        }
        let path = entry.ok()?.path();
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("jpg"))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.len() == 40 && stem.bytes().all(|b| b.is_ascii_hexdigit()) && square_jpeg(&path) {
            if candidate.replace(path).is_some() {
                return None;
            }
        }
    }
    candidate
}

// Some clients register a per-app DisplayIcon in their local steam/games
// directory. Never accept arbitrary paths, icon-library resource indices or URLs.
fn registered_ico(root: &Path, value: &str) -> Option<PathBuf> {
    let trimmed = value.trim();
    let raw = trimmed.strip_suffix(",0").unwrap_or(trimmed).trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let path = PathBuf::from(raw);
    let folder = root.join("steam").join("games");
    // SteamPath commonly uses forward slashes; DisplayIcon commonly uses
    // backslashes. Compare native components, not raw string spelling.
    if !path
        .parent()?
        .components()
        .map(|c| c.as_os_str().to_ascii_lowercase())
        .eq(folder
            .components()
            .map(|c| c.as_os_str().to_ascii_lowercase()))
        || !path.extension()?.eq_ignore_ascii_case("ico")
    {
        return None;
    }
    let meta = safe_file(&path)?;
    (meta.len() <= 2 * 1024 * 1024).then_some(path)
}

#[cfg(windows)]
fn client_icon(root: &Path, id: u32) -> Option<String> {
    use winreg::{
        enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        },
        RegKey,
    };
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Steam App {id}");
    for (hive, view) in [
        (HKEY_CURRENT_USER, 0),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
    ] {
        let value = RegKey::predef(hive)
            .open_subkey_with_flags(&key, KEY_READ | view)
            .and_then(|k| k.get_value::<String, _>("DisplayIcon"));
        if let Some(icon) = value
            .ok()
            .and_then(|s| registered_ico(root, &s))
            .and_then(|p| crate::launcher::icon(p.to_str()?))
        {
            return Some(icon);
        }
    }
    None
}

#[cfg(windows)]
pub(crate) fn image(uri: &str) -> Option<String> {
    let source = SOURCES.lock().ok()?.get(uri)?.clone();
    // Do I/O on the existing async icon worker only, never under the catalog lock.
    match source {
        Source::Epic(exe) => {
            safe_file(&exe)?;
            crate::launcher::icon(exe.to_str()?)
        }
        Source::Steam(id) => {
            let root = crate::steam::root()?;
            steam_cache(&root, id)
                .and_then(|p| crate::launcher::picture(p.to_str()?, 64))
                .or_else(|| client_icon(&root, id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_unique_small_icon_for_the_exact_appid_is_selected() {
        let root = std::env::temp_dir().join(format!("corpais-icon-test-{}", std::process::id()));
        let library = root.join("appcache/librarycache");
        let game = library.join("42");
        fs::create_dir_all(&game).unwrap();
        let data = [
            0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 32, 0, 32, 1, 1, 0x11, 0, 0xff, 0xd9,
        ];
        let first = game.join(format!("{}.jpg", "c".repeat(40)));
        fs::write(&first, data).unwrap();
        fs::write(game.join("library_600x900.jpg"), data).unwrap();
        assert_eq!(steam_cache(&root, 42), Some(first.clone()));
        assert_eq!(steam_cache(&root, 43), None);
        let another = game.join(format!("{}.jpg", "a".repeat(40)));
        fs::write(&another, data).unwrap();
        assert_eq!(steam_cache(&root, 42), None);
        let named = library.join("42_icon.jpg");
        fs::write(&named, data).unwrap();
        assert_eq!(steam_cache(&root, 42), Some(named.clone()));
        let mut wide = data;
        wide[9] = 3;
        fs::write(&named, wide).unwrap();
        fs::write(&another, [0xff, 0xd8]).unwrap();
        assert_eq!(steam_cache(&root, 42), Some(first));
        let ico = root.join("steam/games/icon.ico");
        fs::create_dir_all(ico.parent().unwrap()).unwrap();
        fs::write(&ico, []).unwrap();
        assert_eq!(
            registered_ico(&root, &format!("\"{}\",0", ico.display())),
            Some(ico.clone())
        );
        #[cfg(windows)]
        {
            let slashed = root.to_str().unwrap().replace('\\', "/");
            assert_eq!(
                registered_ico(Path::new(&slashed), ico.to_str().unwrap()),
                Some(ico.clone())
            );
        }
        assert!(registered_ico(&root, named.to_str().unwrap()).is_none());
        assert!(registered_ico(&root, &format!("{},-5", ico.display())).is_none());
        assert!(registered_ico(&root, r"\\server\share\icon.ico").is_none());
        fs::remove_dir_all(&root).unwrap();
    }
}
