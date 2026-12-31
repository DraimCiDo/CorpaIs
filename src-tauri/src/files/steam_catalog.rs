//! Steam's local install metadata, not its download queue or online library.
//! Launch only a numeric client URI, never an executable or a manifest command.
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_MANIFEST: usize = 256 * 1024;
type Games = BTreeMap<u32, String>;

fn plain_id(s: &str) -> Option<u32> {
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub(super) fn launch_id(uri: &str) -> Option<u32> {
    let (scheme, rest) = uri.split_once("://")?;
    let (action, path) = rest.split_once('/')?;
    if !scheme.eq_ignore_ascii_case("steam")
        || !(action.eq_ignore_ascii_case("rungameid") || action.eq_ignore_ascii_case("run"))
    {
        return None;
    }
    plain_id(path.strip_suffix('/').unwrap_or(path))
}
pub(super) fn uri(id: u32) -> String {
    format!("steam://rungameid/{id}")
}

fn read_text(path: &Path, max: usize, budget: &mut usize) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    let max = max.min(*budget);
    if !meta.is_file() || !crate::deep_index::safe_attributes(&meta) || meta.len() > max as u64 {
        return None;
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .ok()?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    *budget = budget.saturating_sub(bytes.len());
    if bytes.len() > max {
        return None;
    }
    String::from_utf8(bytes).ok()
}

// Steam writes quoted KV1 strings and braces. Stream fields with their exact object
// path so nested config/depot fields never masquerade as top-level installation data.
fn fields(text: &str, mut field: impl FnMut(&[String], &str, &str)) -> Option<()> {
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut stack = Vec::new();
    let mut key: Option<String> = None;
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => (),
            '/' if chars.next_if_eq(&'/').is_some() => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '{' if stack.len() < 32 => stack.push(key.take()?),
            '}' if key.is_none() => {
                stack.pop()?;
            }
            '"' => {
                let mut value = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            c @ ('\\' | '"') => value.push(c),
                            c => {
                                value.push('\\');
                                value.push(c);
                            }
                        },
                        c => value.push(c),
                    }
                }
                if let Some(k) = key.take() {
                    field(&stack, &k, &value)
                } else {
                    key = Some(value)
                }
            }
            _ => return None,
        }
    }
    (key.is_none() && stack.is_empty()).then_some(())
}

fn library_paths(vdf: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let ok = fields(vdf, |obj, key, value| {
        if paths.len() < 32
            && obj
                .first()
                .is_some_and(|s| s.eq_ignore_ascii_case("libraryfolders"))
            && ((obj.len() == 2
                && obj[1].parse::<u32>().is_ok()
                && key.eq_ignore_ascii_case("path"))
                || (obj.len() == 1 && key.parse::<u32>().is_ok()))
        {
            paths.push(PathBuf::from(value));
        }
    });
    if ok.is_some() {
        paths
    } else {
        Vec::new()
    }
}

fn manifest(id: u32, text: &str) -> Option<(String, String)> {
    let mut parts = [None, None, None, None];
    let mut unique = true;
    fields(text, |obj, k, v| {
        if obj.len() == 1 && obj[0].eq_ignore_ascii_case("AppState") {
            if let Some(i) = ["appid", "name", "installdir", "StateFlags"]
                .iter()
                .position(|k2| k2.eq_ignore_ascii_case(k))
            {
                if parts[i].replace(v.to_owned()).is_some() {
                    unique = false
                }
            }
        }
    })?;
    let [Some(a), Some(name), Some(dir), Some(flags)] = parts else {
        return None;
    };
    let flags: u32 = flags.parse().ok()?;
    if !unique
        || plain_id(&a) != Some(id)
        || flags & 4 == 0
        || flags & (1 | 2048) != 0
        || name.trim().is_empty()
        || name.len() > 512
        || name.chars().any(char::is_control)
        || dir.is_empty()
        || dir.len() > 255
        || dir.ends_with(['.', ' '])
        || dir.contains(['/', '\\', ':'])
        || dir.chars().any(char::is_control)
    {
        return None;
    }
    Some((name.trim().to_owned(), dir))
}

fn scan(root: &Path) -> Games {
    let main = root.join("steamapps");
    let mut found = Games::new();
    if !crate::deep_index::safe_index_dir(&main) {
        return found;
    }
    let mut budget = 32 * 1024 * 1024;
    let mut libraries = vec![main.clone()];
    if let Some(text) = read_text(&main.join("libraryfolders.vdf"), 1024 * 1024, &mut budget) {
        for p in library_paths(&text) {
            let folder = p.join("steamapps");
            if !libraries.contains(&folder) && crate::deep_index::safe_index_dir(&folder) {
                libraries.push(folder)
            }
        }
    }
    let mut remaining = 8192;
    for folder in libraries {
        let common = folder.join("common");
        if !crate::deep_index::safe_index_dir(&common) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries {
            if remaining == 0 || budget == 0 {
                return found;
            }
            remaining -= 1;
            let Ok(entry) = entry else { continue };
            let filename = entry.file_name();
            let Some(id) = filename
                .to_str()
                .and_then(|s| s.strip_prefix("appmanifest_")?.strip_suffix(".acf"))
                .and_then(plain_id)
            else {
                continue;
            };
            if found.contains_key(&id) || id == 228980 {
                continue;
            } // Steamworks Common Redistributables
            let Some((name, dir)) =
                read_text(&entry.path(), MAX_MANIFEST, &mut budget).and_then(|s| manifest(id, &s))
            else {
                continue;
            };
            if fs::symlink_metadata(common.join(dir))
                .is_ok_and(|m| m.is_dir() && crate::deep_index::safe_attributes(&m))
            {
                found.insert(id, name);
            }
        }
    }
    found
}

#[cfg(windows)]
pub(super) fn installed() -> Games {
    use winreg::{enums::HKEY_CLASSES_ROOT, RegKey};
    if RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey("steam")
        .is_err()
    {
        return Games::new();
    }
    crate::steam::root()
        .map(|root| scan(&root))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_launch_identity_only() {
        for u in ["steam://rungameid/1422450", "STEAM://RUN/1422450/"] {
            assert_eq!(launch_id(u), Some(1422450));
        }
        for u in [
            "steam://store/1422450",
            "steam://run/0",
            "steam://run/-7",
            "steam://run/4294967296",
            "steam://run/123/-safe",
            "steam://run/123?foo=1",
            "steam://run/123#x",
            "steam://run/12%33",
            "https://steam.test/123",
        ] {
            assert_eq!(launch_id(u), None);
        }
    }
    #[test]
    fn discovers_secondary_library_without_shortcuts() {
        let base =
            std::env::temp_dir().join(format!("corpais-steam-search-{}", std::process::id()));
        let root = base.join("Steam");
        let primary = root.join("steamapps");
        let second = base.join("Games").join("steamapps");
        fs::create_dir_all(&primary).unwrap();
        fs::create_dir_all(second.join("common").join("project8")).unwrap();
        fs::write(
            primary.join("libraryfolders.vdf"),
            format!(
                r#""libraryfolders" {{ "1" {{ "path" "{}" "apps" {{ "42" "1" }} }} }}"#,
                base.join("Games")
                    .display()
                    .to_string()
                    .replace('\\', "\\\\")
            ),
        )
        .unwrap();
        let data = r#""AppState" { "appid" "1422450" "name" "Deadlock" "installdir" "project8" "StateFlags" "4" }"#;
        fs::write(second.join("appmanifest_1422450.acf"), data).unwrap();
        fs::write(second.join("appmanifest_22.acf"), data).unwrap();
        let expected = Games::from([(1422450, String::from("Deadlock"))]);
        assert_eq!(scan(&root), expected);
        for bad in [
            data.replace("\"4\"", "\"1\""),
            data.replace("project8", "../common"),
            data.replace("project8", "missing"),
            data.replace("1422450", "22"),
            data.replace("Deadlock", ""),
            data.replace("\"StateFlags\"", "\"nested\" { \"StateFlags\"") + "}",
        ] {
            fs::write(second.join("appmanifest_1422450.acf"), bad).unwrap();
            assert!(scan(&root).is_empty());
        }
        fs::remove_dir_all(&base).unwrap();
    }
}
