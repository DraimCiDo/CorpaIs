//! Local Epic Games Launcher catalog. Discovery never starts a process, contacts
//! Epic, or uses the executable/arguments from a manifest as a launch command.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

const ITEM_LIMIT: usize = 256 * 1024;
const JOURNAL_LIMIT: usize = 8 * 1024 * 1024;
// Keep the checked executable only as an icon resource, never as the launch target.
type Games = BTreeMap<String, (String, PathBuf)>;

fn bounded_file(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !matches!(id, "." | "..")
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.~".contains(&c))
}

fn local_absolute(path: &Path) -> bool {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        // Exclude direct UNC/device prefixes. A drive letter may still be mapped
        // or contain a junction; only the syntax is checked here.
        matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
    }
    #[cfg(not(windows))]
    {
        true
    } // real temporary directories in the portable parser tests
}

fn launch_uri(ids: [&str; 3]) -> Option<String> {
    ids.iter().all(|id| valid_id(id)).then(|| {
        format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            ids.join("%3A")
        )
    })
}

// Only check that the manifest's relative executable exists; never run it.
// The official activation URI contains identifiers, never a path or LaunchCommand:
// https://dev.epicgames.com/docs/epic-games-store/protocol-activation
fn insert(games: &mut Games, name: &str, ids: [&str; 3], dir: &str, executable: &str) {
    let Some(uri) = launch_uri(ids) else { return };
    let name = name.trim();
    let dir = Path::new(dir);
    if name.is_empty()
        || name.len() > 512
        || name.chars().any(char::is_control)
        || !local_absolute(dir)
        || !executable
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"))
    {
        return;
    }
    let mut path = dir.to_owned();
    for part in executable.split(['/', '\\']) {
        if part.is_empty()
            || matches!(part, "." | "..")
            || part.contains(':')
            || part.chars().any(char::is_control)
        {
            return;
        }
        path.push(part);
    }
    if path.is_file() {
        games.entry(uri).or_insert_with(|| (name.to_owned(), path));
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    display_name: String,
    catalog_namespace: String,
    catalog_item_id: String,
    app_name: String,
    install_location: String,
    launch_executable: String,
    #[serde(rename = "bIsIncompleteInstall")]
    incomplete: bool,
    #[serde(rename = "bIsApplication")]
    application: Option<bool>,
    #[serde(rename = "bIsExecutable")]
    executable: Option<bool>,
    #[serde(default)]
    app_categories: Vec<String>,
}

fn read_items(root: &Path, games: &mut Games) {
    let Ok(files) = fs::read_dir(root.join("Manifests")) else {
        return;
    };
    let mut budget = 32 * 1024 * 1024;
    for entry in files.take(8192).flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let Some(bytes) = bounded_file(&path, ITEM_LIMIT.min(budget)) else {
            continue;
        };
        budget -= bytes.len();
        let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        let Ok(item) = serde_json::from_slice::<Item>(data) else {
            continue;
        };
        let category = |name| item.app_categories.iter().any(|s| s == name);
        if item.incomplete
            || item.application == Some(false)
            || item.executable == Some(false)
            || (category("addons") && !category("addons/launchable"))
            || category("plugins")
            || category("plugins/engine")
        {
            continue;
        }
        insert(
            games,
            &item.display_name,
            [
                &item.catalog_namespace,
                &item.catalog_item_id,
                &item.app_name,
            ],
            &item.install_location,
            &item.launch_executable,
        );
    }
}

// Best-effort support for the per-user Early Preview launcher. Its local
// journal schema is not an Epic public API; accept version 1 only. Only the
// last record for each installation counts, including incomplete tombstones.
// Format sample: https://github.com/PhilipK/BoilR/issues/641
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Installation {
    installation_id: String,
    complete: Option<bool>,
    platform: String,
    namespace: String,
    item_id: String,
    artifact_id: String,
    dir: String,
    launch_executable: String,
}

fn read_journal(root: &Path, games: &mut Games, claimed: &mut BTreeSet<String>) {
    let Some(bytes) = bounded_file(&root.join("installations.jsonl"), JOURNAL_LIMIT) else {
        return;
    };
    let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    let mut lines = data
        .split(|&b| b == b'\n')
        .filter(|line| !line.iter().all(u8::is_ascii_whitespace));
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let Some(header) = lines.next().filter(|line| line.len() <= ITEM_LIMIT) else {
        return;
    };
    if !matches!(
        serde_json::from_slice::<Header>(header),
        Ok(Header { version: 1 })
    ) {
        return;
    }
    // Keep the last valid triple as well as the latest record: an incomplete
    // entry may be a sparse tombstone with only the installation ID.
    let mut latest: BTreeMap<String, (Option<String>, bool, Installation)> = BTreeMap::new();
    for line in lines {
        if line.len() > ITEM_LIMIT {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<Installation>(line) else {
            continue;
        };
        let Some(complete) = record.complete else {
            continue;
        };
        if !valid_id(&record.installation_id) {
            continue;
        }
        let previous = latest.get(&record.installation_id);
        let uri =
            launch_uri([&record.namespace, &record.item_id, &record.artifact_id]).or_else(|| {
                if !complete {
                    previous.and_then(|(uri, _, _)| uri.clone())
                } else {
                    None
                }
            });
        let windows = record.platform.eq_ignore_ascii_case("windows")
            || (record.platform.is_empty()
                && !complete
                && uri.is_some()
                && previous.is_none_or(|(_, windows, _)| *windows));
        latest.insert(record.installation_id.clone(), (uri, windows, record));
    }

    // One triple may have multiple installations. Any verified complete one
    // keeps the game; otherwise the newer journal entry supersedes the old item.
    let mut mentioned = BTreeSet::new();
    let mut current = Games::new();
    for (uri, windows, record) in latest.into_values() {
        let Some(uri) = uri.filter(|_| windows) else {
            continue;
        };
        mentioned.insert(uri);
        if record.complete != Some(true) {
            continue;
        }
        // This format has no localized DisplayName. Fortnite and UEFN share
        // an install directory but have separate artifact IDs (see
        // https://github.com/JosefNemec/PlayniteExtensions/issues/521).
        let name = match (record.namespace.as_str(), record.artifact_id.as_str()) {
            ("fn", "Fortnite") => Some("Fortnite"),
            ("fn", "Fortnite_Studio") => Some("Unreal Editor for Fortnite"),
            _ => Path::new(&record.dir).file_name().and_then(|n| n.to_str()),
        };
        let Some(name) = name else { continue };
        insert(
            &mut current,
            name,
            [&record.namespace, &record.item_id, &record.artifact_id],
            &record.dir,
            &record.launch_executable,
        );
    }

    for uri in mentioned {
        // The earlier roots (per-user registry first) have priority if another
        // journal contains the same triple. Keep a legacy display name if known.
        if claimed.insert(uri.clone()) {
            if let Some((name, exe)) = current.remove(&uri) {
                // Prefer the localized legacy name, but the latest verified installation's EXE.
                games.entry(uri).or_insert_with(|| (name, PathBuf::new())).1 = exe;
            } else {
                games.remove(&uri);
            }
        }
    }
}

fn catalog(roots: Vec<PathBuf>) -> Games {
    let mut games = Games::new();
    let mut unique = Vec::new();
    for root in roots {
        if local_absolute(&root) && !unique.contains(&root) {
            unique.push(root);
        }
    }
    for root in &unique {
        read_items(root, &mut games);
    } // prefer manifests with real display names
    let mut claimed = BTreeSet::new();
    for root in &unique {
        read_journal(root, &mut games, &mut claimed);
    }
    games
}

#[cfg(windows)]
pub(super) fn installed() -> Games {
    use winreg::{
        enums::{
            HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
            KEY_WOW64_64KEY,
        },
        RegKey,
    };
    if RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey("com.epicgames.launcher")
        .is_err()
    {
        return Games::new();
    }
    let mut roots = Vec::new();
    for (hive, view) in [
        (HKEY_CURRENT_USER, KEY_READ),
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
    ] {
        let key = RegKey::predef(hive)
            .open_subkey_with_flags(r"SOFTWARE\Epic Games\EpicGamesLauncher", view);
        if let Ok(path) = key.and_then(|k| k.get_value::<String, _>("AppDataPath")) {
            roots.push(path.into());
        }
    }
    for (var, path) in [
        ("ProgramData", r"Epic\EpicGamesLauncher\Data"),
        ("LOCALAPPDATA", "com.epicgames.eglv2"),
    ] {
        if let Some(base) = std::env::var_os(var) {
            roots.push(PathBuf::from(base).join(path));
        }
    }
    catalog(roots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Library(PathBuf);
    impl Library {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "corpais-epic-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            fs::create_dir(dir.join("Manifests")).unwrap();
            fs::create_dir_all(dir.join("Игры").join("Fortnite").join("Binaries")).unwrap();
            fs::write(dir.join("Игры/Fortnite/Binaries/game.exe"), []).unwrap(); // not an actual executable
            Self(dir)
        }
        fn game_dir(&self) -> PathBuf {
            self.0.join("Игры").join("Fortnite")
        }
        fn item(&self) -> Value {
            json!({"DisplayName":"Фортнайт", "CatalogNamespace":"test", "CatalogItemId":"sample-id",
                   "AppName":"Fortnite", "InstallLocation": self.game_dir(), "LaunchExecutable":"Binaries/game.exe",
                   "LaunchCommand":"never copied to the URI", "bIsIncompleteInstall":false, "bIsApplication":true,
                   "bIsExecutable":true, "MainGameAppName":"Fortnite_Studio"})
        }
        fn put(&self, file: &str, item: &Value) {
            let mut data = vec![0xef, 0xbb, 0xbf];
            data.extend(serde_json::to_vec(item).unwrap());
            fs::write(self.0.join("Manifests").join(file), data).unwrap();
        }
        fn record(&self) -> Value {
            json!({"installationId":"test-install", "complete":true, "namespace":"test","itemId":"sample-id",
                "artifactId":"Fortnite", "dir":self.game_dir(), "platform":"Windows", "launchExecutable":"Binaries\\game.exe"})
        }
        fn results(&self) -> Games {
            catalog(vec![self.0.clone(), self.0.clone()])
        }
    }
    impl Drop for Library {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const TARGET: &str =
        "com.epicgames.launcher://apps/test%3Asample-id%3AFortnite?action=launch&silent=true";

    #[test]
    fn catalog_discovers_installed_game_without_shortcuts_and_deduplicates_by_launch_id() {
        let lib = Library::new();
        lib.put("game.item", &lib.item());
        lib.put("copy.ITEM", &lib.item());
        fs::write(
            lib.0.join("installations.jsonl"),
            format!("{{\"version\":1}}\n{}", lib.record()),
        )
        .unwrap();
        let games = lib.results();
        assert_eq!(games.len(), 1);
        assert_eq!(games[TARGET].1, lib.game_dir().join("Binaries/game.exe"));
        assert_eq!(games.get(TARGET).map(|row| row.0.as_str()), Some("Фортнайт"));
    }

    #[test]
    fn incomplete_stale_dlc_and_non_launchable_installs_are_absent() {
        let lib = Library::new();
        for (i, (field, value)) in [
            ("bIsIncompleteInstall", json!(true)),
            ("bIsExecutable", json!(false)),
            ("bIsApplication", json!(false)),
            ("AppCategories", json!(["addons"])),
            ("AppCategories", json!(["plugins/engine"])),
            ("InstallLocation", json!(lib.0.join("moved"))),
            ("LaunchExecutable", json!("missing.exe")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut item = lib.item();
            item[field] = value;
            lib.put(&format!("{i}.item"), &item);
        }
        assert!(lib.results().is_empty());
    }

    #[test]
    fn malformed_oversized_and_unsafe_entries_do_not_become_launch_targets() {
        let lib = Library::new();
        let manifests = lib.0.join("Manifests");
        fs::write(manifests.join("broken.item"), b"{").unwrap();
        fs::write(manifests.join("huge.item"), vec![b' '; ITEM_LIMIT + 1]).unwrap();
        for (i, (field, value)) in [
            ("AppName", "Fortnite?x=1"),
            ("CatalogNamespace", "x%3Ay"),
            ("CatalogItemId", "a/b"),
            ("AppName", "a:b"),
            ("CatalogItemId", ""),
            ("InstallLocation", "."),
            ("LaunchExecutable", "../Fortnite/Binaries/game.exe"),
            ("LaunchExecutable", r"C:\game.exe"),
            ("LaunchExecutable", r"\\server\bad.exe"),
            ("LaunchExecutable", "Binaries\\game.exe:bad.exe"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut item = lib.item();
            item[field] = json!(value);
            lib.put(&format!("{i}.item"), &item);
        }
        lib.put("not-manifest.json", &lib.item());
        assert!(lib.results().is_empty());
    }

    #[test]
    fn known_journal_tombstones_supersede_stale_legacy_items_only_for_matching_triples() {
        let lib = Library::new();
        lib.put("game.item", &lib.item());
        let mut other = lib.item();
        other["AppName"] = json!("AnotherGame");
        lib.put("other.item", &other);
        let done = lib.record();
        let other_target = TARGET.replace("Fortnite", "AnotherGame");
        let tombstone = json!({"installationId":"test-install","complete":false});
        let header = json!({"version":1,"entries":0});
        let path = lib.0.join("installations.jsonl");

        // A sparse tombstone inherits its previous triple, not a different game.
        fs::write(&path, format!("{header}\n{done}\n{tombstone}")).unwrap();
        let results = lib.results();
        assert!(!results.contains_key(TARGET));
        assert!(results.contains_key(&other_target));

        // If a second local install is complete, the game is still available.
        let mut second_install = done.clone();
        second_install["installationId"] = json!("second-install");
        fs::write(
            &path,
            format!("{header}\n{done}\n{second_install}\n{tombstone}"),
        )
        .unwrap();
        assert_eq!(
            lib.results().get(TARGET).map(|row| row.0.as_str()),
            Some("Фортнайт")
        );

        // An explicitly incomplete full record is enough to suppress a legacy entry.
        let mut incomplete = done;
        incomplete["complete"] = json!(false);
        fs::write(&path, format!("{header}\n{incomplete}")).unwrap();
        assert!(!lib.results().contains_key(TARGET));

        // An unknown ID must not suppress the legacy catalog.
        fs::write(&path, format!("{header}\n{tombstone}")).unwrap();
        assert!(lib.results().contains_key(TARGET));
    }

    #[test]
    fn fortnite_and_uefn_have_distinct_preview_names_even_in_one_directory() {
        let lib = Library::new();
        let mut game = lib.record();
        game["namespace"] = json!("fn");
        let mut editor = game.clone();
        editor["installationId"] = json!("editor-install");
        editor["itemId"] = json!("editor-id");
        editor["artifactId"] = json!("Fortnite_Studio");
        editor["launchExecutable"] = json!("Binaries/editor.exe");
        fs::write(lib.game_dir().join("Binaries/editor.exe"), []).unwrap();
        fs::write(
            lib.0.join("installations.jsonl"),
            format!("{{\"version\":1}}\n{game}\n{editor}"),
        )
        .unwrap();
        let results = lib.results();
        assert_eq!(results.len(), 2);
        let game_uri = TARGET.replace("test%3A", "fn%3A");
        let editor_uri = game_uri.replace("sample-id%3AFortnite?", "editor-id%3AFortnite_Studio?");
        assert_eq!(results[&game_uri].1, lib.game_dir().join("Binaries/game.exe"));
        assert_eq!(results[&editor_uri].1, lib.game_dir().join("Binaries/editor.exe"));
        assert_eq!(results.get(&game_uri).map(|row| row.0.as_str()), Some("Fortnite"));
        assert_eq!(
            results.get(&editor_uri).map(|row| row.0.as_str()),
            Some("Unreal Editor for Fortnite")
        );
    }

    #[test]
    fn journal_uses_last_record_and_ignores_header_and_broken_lines() {
        let lib = Library::new();
        let path = lib.0.join("installations.jsonl");
        let done = lib.record();
        let not_done = json!({"installationId":"test-install","complete":false});
        let header = json!({"version":1,"entries":0});
        fs::write(
            &path,
            format!("{header}\r\n{not_done}\r\n{{broken\n{done}\r\n"),
        )
        .unwrap();
        assert_eq!(
            lib.results().get(TARGET).map(|row| row.0.as_str()),
            Some("Fortnite")
        );
        fs::write(&path, format!("{header}\n{done}\n{not_done}")).unwrap();
        assert!(lib.results().is_empty());
        fs::write(&path, format!("{{\"version\":2}}\n{done}")).unwrap();
        assert!(lib.results().is_empty());
        let mut mac = done;
        mac["platform"] = json!("Mac");
        fs::write(&path, format!("{header}\n{mac}")).unwrap();
        assert!(lib.results().is_empty());
    }
}
