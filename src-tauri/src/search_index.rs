//! In-memory index for scoped search; no drive-wide scan, services or elevation.
use super::Found;
use std::collections::{BinaryHeap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub(super) struct Row {
    pub item: Found,
    folded: String,
    /// 0: application, 1: launch shortcut, 2: ordinary file/folder.
    source: u8,
    epic_url: OnceLock<Option<String>>,
}

impl Row {
    /// Resolve only shortlisted .url files, once per snapshot. Never follow the URL.
    pub(super) fn epic_url(&self) -> Option<String> {
        if self.source != 1 || !self.folded.ends_with(".url") {
            return None;
        }
        self.epic_url
            .get_or_init(|| shortcut_epic_url(Path::new(&self.item.target)))
            .clone()
    }
}

fn shortcut_epic_url(path: &Path) -> Option<String> {
    let path_text = path.to_str()?;
    if path_text.starts_with(r"\\") || path_text.starts_with("//") {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 16_384 {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Don't hydrate offline files or follow reparse points just for search.
        if meta.file_attributes() & (0x1000 | 0x400 | 0x40000 | 0x400000) != 0 {
            return None;
        }
    }
    let mut bytes = vec![];
    std::fs::File::open(path)
        .ok()?
        .take(16_385)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16_384 {
        return None;
    }
    let text = if let Some(utf16) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if utf16.len() % 2 != 0 {
            return None;
        }
        String::from_utf16(
            &utf16
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .ok()?
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    epic_url_from_ini(&text)
}

fn epic_url_from_ini(text: &str) -> Option<String> {
    let mut shortcut = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            shortcut = line.eq_ignore_ascii_case("[InternetShortcut]");
        }
        if shortcut {
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim();
                if key.trim().eq_ignore_ascii_case("URL") {
                    return value
                        .starts_with("com.epicgames.launcher://apps/")
                        .then(|| value.to_owned());
                }
            }
        }
    }
    None
}

fn fold(name: &str) -> String {
    name.trim().to_lowercase().replace('ё', "е")
}

pub(super) struct Catalog(Vec<Row>);

impl Catalog {
    fn new(items: Vec<Found>, apps: bool) -> Self {
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for item in items {
            // Different paths with the same basename are still different results.
            if !seen.insert(item.target.clone()) {
                continue;
            }
            let folded = fold(&item.name);
            let source = if apps {
                0
            } else if shortcut_stem(&folded).is_some() {
                1
            } else {
                2
            };
            rows.push(Row {
                item,
                folded,
                source,
                epic_url: OnceLock::new(),
            });
        }
        Self(rows)
    }

    pub(super) fn apps(&self) -> impl Iterator<Item = &Found> {
        self.0.iter().map(|r| &r.item)
    }

    pub(super) fn matching(&self, query: &str, limit: usize) -> Vec<(u8, &Row)> {
        let query = fold(query);
        let words: Vec<_> = query.split_whitespace().collect();
        if words.is_empty() || limit == 0 {
            return vec![];
        }
        let fuzzy = words.len() == 1 && (5..=64).contains(&query.chars().count());
        // Keep only winners, not all matches. The worst candidate is at the top.
        let mut top = BinaryHeap::with_capacity(limit + 1);
        for (i, row) in self.0.iter().enumerate() {
            let name = row.folded.as_str();
            let title = if row.source == 1 {
                shortcut_stem(name).unwrap_or(name)
            } else {
                name
            };
            let tier = if name == query || title == query {
                0
            } else if name.starts_with(&query) {
                1
            } else if words.iter().all(|w| name.contains(w)) {
                if words.iter().all(|w| {
                    name.split(|c: char| !c.is_alphanumeric())
                        .any(|p| p.starts_with(w))
                }) {
                    2
                } else {
                    3
                }
            } else if fuzzy
                && row.source < 2
                && title
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| one_edit(w, &query))
            {
                4
            } else {
                continue;
            };
            let score = tier * 4 + row.source;
            let key = (score, title.len(), name, row.item.target.as_str(), i);
            if top.len() < limit {
                top.push(key);
            } else if top.peek().is_some_and(|worst| key < *worst) {
                *top.peek_mut().unwrap() = key;
            }
        }
        top.into_sorted_vec()
            .into_iter()
            .map(|(score, _, _, _, i)| (score, &self.0[i]))
            .collect()
    }
}

fn shortcut_stem(name: &str) -> Option<&str> {
    name.strip_suffix(".url")
        .or_else(|| name.strip_suffix(".lnk"))
        .or_else(|| name.strip_suffix(".desktop"))
}

/// At most one insertion, deletion, substitution or adjacent transposition.
/// Walk Unicode scalars, without building a distance matrix or allocating per row.
fn one_edit(a: &str, b: &str) -> bool {
    if a.len().abs_diff(b.len()) > 4 {
        return false;
    }
    let (mut aa, mut bb) = (a.chars(), b.chars());
    loop {
        let (x, y) = (aa.next(), bb.next());
        if x == y {
            if x.is_none() {
                return true;
            }
            continue;
        }
        let (at, bt) = (aa.as_str(), bb.as_str());
        if at == bt {
            return true;
        }
        return x.is_some_and(|c| bt.strip_prefix(c) == Some(at))
            || y.is_some_and(|c| at.strip_prefix(c) == Some(bt))
            || x.zip(y).is_some_and(|(x, y)| {
                at.strip_prefix(y)
                    .zip(bt.strip_prefix(x))
                    .is_some_and(|(a, b)| a == b)
            });
    }
}

type Snapshot = (Vec<String>, Instant, Arc<Catalog>);
#[derive(Default)]
pub(super) struct Cache(Mutex<Option<Snapshot>>);

impl Cache {
    pub(super) fn get(
        &self,
        folders: &[String],
        apps: bool,
        build: impl FnOnce() -> Vec<Found>,
    ) -> Arc<Catalog> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((key, time, rows)) = &*state {
            if key == folders && time.elapsed() < Duration::from_secs(300) {
                return Arc::clone(rows);
            }
        }
        let rows = Arc::new(Catalog::new(build(), apps));
        *state = Some((folders.to_vec(), Instant::now(), Arc::clone(&rows)));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(names: &[&str], apps: bool) -> Catalog {
        Catalog::new(
            names
                .iter()
                .map(|s| Found {
                    name: s.to_string(),
                    target: s.to_string(),
                })
                .collect(),
            apps,
        )
    }
    fn names<'a>(c: &'a Catalog, q: &str, n: usize) -> Vec<&'a str> {
        c.matching(q, n)
            .into_iter()
            .map(|(_, f)| f.item.name.as_str())
            .collect()
    }
    #[test]
    fn exact_prefix_before_noise_and_typos() {
        let c = rows(
            &[
                "Tools for UWP Apps",
                "Minecraft for Windows",
                "Tools for Desktop Apps",
                "Doc for UWP",
                "Doc for Desktop",
                "Fortran",
                "Fortnite",
            ],
            true,
        );
        for q in ["For", "Fort", "Forntite", "FORTNITE"] {
            assert!(names(&c, q, 2).contains(&"Fortnite"), "{q}");
        }
        assert_eq!(names(&c, "Forntite", 1), ["Fortnite"]);
        assert_eq!(names(&c, "FORTNITE", 1), ["Fortnite"]);
        assert!(names(&c, "Fop", 9).is_empty());
    }
    #[test]
    fn shortcuts_before_folders_and_middle_application_words() {
        let c = rows(
            &[
                "Forest",
                "Forest R2",
                "Forest 3",
                "Forest 4",
                "Forest 5",
                "Forest 6",
                "Fortnite.url",
            ],
            false,
        );
        assert_eq!(names(&c, "For", 1), ["Fortnite.url"]);
        assert_eq!(names(&c, "Forntite", 1), ["Fortnite.url"]);
        assert!(
            c.matching("For", 1)[0].0 < rows(&["Tools for Desktop"], true).matching("For", 1)[0].0
        );
    }
    #[test]
    fn unicode_and_all_terms() {
        let c = rows(&["Мой блокнот", "Блокнот", "Заблокировать", "Расчёт"], true);
        assert_eq!(
            names(&c, "БЛОК", 5),
            ["Блокнот", "Мой блокнот", "Заблокировать"]
        );
        assert_eq!(names(&c, "мой блок", 5), ["Мой блокнот"]);
        assert_eq!(names(&c, "Рсчёт", 5), ["Расчёт"]);
        assert_eq!(names(&c, "расчет", 5), ["Расчёт"]);
        assert!(names(&c, "  ", 5).is_empty());
    }
    #[test]
    fn only_a_real_epic_internet_shortcut_has_an_alias() {
        let uri = "com.epicgames.launcher://apps/Fortnite?action=launch&silent=true";
        assert_eq!(
            epic_url_from_ini(&format!("[InternetShortcut]\nURL={uri}")),
            Some(uri.into())
        );
        assert!(epic_url_from_ini(&format!("[Other]\nURL={uri}")).is_none());
        assert!(
            epic_url_from_ini("[InternetShortcut]\nURL=https://example.com/Fortnite").is_none()
        );
    }
    #[test]
    fn bounded_typos() {
        for (a, b) in [
            ("fortnite", "forntite"),
            ("фортнайт", "фортнаит"),
            ("abcde", "acde"),
            ("abcde", "abcde!"),
            ("эфир", "фиэр"),
        ] {
            assert_eq!(one_edit(a, b), a != "эфир");
            assert_eq!(one_edit(b, a), a != "эфир");
        }
        assert!(!one_edit("abcde", "abXYe"));
        assert!(!one_edit("abcde", "axcdeZ"));
    }
    #[test]
    fn changing_folders_invalidates_cache_and_repeated_roots_do_not_duplicate() {
        let cache = Cache::default();
        let get = |folder: &str| {
            cache.get(&[folder.into()], false, || {
                vec![
                    Found {
                        name: "x".into(),
                        target: folder.into()
                    };
                    2
                ]
            })
        };
        let old = get("a");
        assert!(Arc::ptr_eq(&old, &get("a")));
        assert_eq!(old.apps().count(), 1);
        assert_eq!(get("b").apps().next().unwrap().target, "b");
    }
}
