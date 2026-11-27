//! Загрузки Steam: по файлам манифестов в папках библиотек.

use std::fs;
use std::path::PathBuf;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

#[derive(Debug, PartialEq)]
pub struct Update {
    pub id: String,
    pub name: String,
    pub done: u64,
    pub total: u64,
}

/// Значения ключа из текстового формата Valve: `"ключ"  "значение"`.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    text.lines().filter_map(move |line| {
        let mut parts = line.split('"');
        let (_, found, _, value) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        found.eq_ignore_ascii_case(key).then_some(value)
    })
}

fn parse(manifest: &str) -> Option<Update> {
    let number = |key| values(manifest, key).next()?.parse::<u64>().ok();
    let (total, done) = (number("BytesToDownload")?, number("BytesDownloaded")?);
    (total > 0).then(|| Update {
        id: values(manifest, "appid").next().unwrap_or_default().into(),
        name: values(manifest, "name").next().unwrap_or_default().into(),
        done: done.min(total),
        total,
    })
}

fn libraries() -> Vec<PathBuf> {
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|key| key.get_value::<String, _>("SteamPath"))
    else {
        return Vec::new();
    };
    let root = PathBuf::from(root);
    let mut found = vec![root.join("steamapps")];
    if let Ok(text) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for path in values(&text, "path") {
            let folder = PathBuf::from(path.replace("\\\\", "\\")).join("steamapps");
            if !found.contains(&folder) {
                found.push(folder);
            }
        }
    }
    found
}

/// Все приложения, у которых есть что скачивать (в том числе уже скачанное).
pub fn updates() -> Vec<Update> {
    libraries()
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| parse(&fs::read_to_string(entry.path()).ok()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_from_a_manifest() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"10\"\n\t\"name\"\t\t\"Game\"\n\t\"BytesToDownload\"\t\t\"200\"\n\t\"BytesDownloaded\"\t\t\"50\"\n}";
        assert_eq!(
            parse(text),
            Some(Update { id: "10".into(), name: "Game".into(), done: 50, total: 200 })
        );
        assert_eq!(parse("\"AppState\" {}"), None);
    }
}
