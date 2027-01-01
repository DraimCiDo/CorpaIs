//! Optional, metadata-only index. No raw volume access, file contents or services.
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
const VERSION: u32 = 1;
const MAX_ROWS: usize = 1_500_000;
const MAX_EXAMINED: usize = 3_000_000;
const PAGE_CAP: u32 = 38_400; // 150 MiB; active + staged + rollback journal <= ~450 MiB
const SOFT_PAGES: u32 = 36_864; // 144 MiB, room for final transaction
const BATCH: usize = 1024;
const MAX_ROOTS: usize = 16;
const MAX_DEPTH: usize = 128;
const CANDIDATES: usize = 384;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub rows: usize,
    pub examined: usize,
    pub skipped: usize,
    pub partial: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Info {
    version: u32,
    roots: Vec<String>,
    stats: Stats,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub rank: u8,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn fold(s: &str) -> String {
    s.trim().to_lowercase().replace('ё', "е")
}
fn prefix_end(s: &str) -> Option<String> {
    let mut chars: Vec<char> = s.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next) = ((last as u32 + 1)..=0x10ffff).find_map(char::from_u32) {
            chars.push(next);
            return Some(chars.into_iter().collect());
        }
    }
    None
}
fn fts_literal(word: &str) -> String {
    format!("\"{}\"", word.replace('"', "\"\""))
}

#[cfg(windows)]
fn fixed_drive(path: &Path) -> bool {
    use std::{os::windows::ffi::OsStrExt, path::Prefix};
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDriveTypeW};
    let Some(Component::Prefix(p)) = path.components().next() else {
        return false;
    };
    if !matches!(p.kind(), Prefix::Disk(_)) {
        return false;
    }
    let mut root: Vec<u16> = p.as_os_str().encode_wide().collect();
    root.extend([b'\\' as u16, 0]);
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == 3 } // DRIVE_FIXED, no mapped network/removable/device/UNC
}
#[cfg(not(windows))]
fn fixed_drive(_: &Path) -> bool {
    cfg!(test)
}

#[cfg(windows)]
pub fn enough_space(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None).is_ok()
            && free >= 512 * 1024 * 1024
    }
}
#[cfg(not(windows))]
pub fn enough_space(_: &Path) -> bool {
    cfg!(test)
}

pub(crate) fn safe_attributes(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() || !(meta.is_dir() || meta.is_file()) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // REPARSE_POINT, OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS
        if meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
            return false;
        }
    }
    true
}
fn visible(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x6 != 0 {
            return false;
        }
    }
    safe_attributes(meta)
}
fn safe_component(c: Component<'_>) -> bool {
    match c {
        Component::ParentDir | Component::CurDir => false,
        Component::Normal(name) => name.to_str().is_some_and(|s| {
            !s.contains(':') && !s.ends_with(['.', ' ']) && !s.chars().any(char::is_control)
        }),
        _ => true,
    }
}
/// Probe every ancestor with current user's permissions; metadata-only stat on
/// Windows is insufficient because traverse privilege may bypass LIST_DIRECTORY.
/// Cache shared directory checks per query; never follow known reparse points.
/// Best effort under concurrent renames, not a handle-based security sandbox.
fn safe_existing(path: &Path, cache: &mut HashMap<PathBuf, bool>, visible_leaf: bool) -> bool {
    if !path.is_absolute() || !fixed_drive(path) {
        return false;
    }
    let mut part = PathBuf::new();
    for c in path.components() {
        if !safe_component(c) {
            return false;
        }
        part.push(c.as_os_str());
        if matches!(c, Component::Prefix(_)) {
            continue;
        }
        let final_part = part == path;
        if !final_part {
            let ok = *cache.entry(part.clone()).or_insert_with(|| {
                fs::symlink_metadata(&part).is_ok_and(|m| m.is_dir() && safe_attributes(&m))
                    && fs::read_dir(&part).is_ok()
            });
            if !ok {
                return false;
            }
        } else {
            let Ok(meta) = fs::symlink_metadata(&part) else {
                return false;
            };
            if !safe_attributes(&meta)
                || (visible_leaf && !visible(&meta))
                || (meta.is_dir() && fs::read_dir(&part).is_err())
            {
                return false;
            }
        }
    }
    true
}
pub fn safe_index_dir(path: &Path) -> bool {
    safe_existing(path, &mut HashMap::new(), false) && path.is_dir()
}
/// Validate the private storage path before touching it. Create each missing
/// directory only after proving all existing ancestors are local and unlinked.
pub fn storage_dir(path: &Path, create: bool) -> Result<bool, String> {
    if !path.is_absolute() || !fixed_drive(path) {
        return Err(crate::i18n::tr("Папка индекса не на локальном диске", "The index directory is not on a local disk").into());
    }
    let mut part = PathBuf::new();
    for component in path.components() {
        if !safe_component(component) {
            return Err(crate::i18n::tr("Неверная папка индекса", "Invalid index directory").into());
        }
        part.push(component.as_os_str());
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let meta = match fs::symlink_metadata(&part) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !create => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&part).map_err(|_| crate::i18n::tr("Не удалось создать папку индекса", "Could not create the index directory"))?;
                fs::symlink_metadata(&part).map_err(|_| crate::i18n::tr("Папка индекса недоступна", "Index directory unavailable"))?
            }
            Err(_) => return Err(crate::i18n::tr("Папка индекса недоступна", "Index directory unavailable").into()),
        };
        if !meta.is_dir() || !safe_attributes(&meta) || fs::read_dir(&part).is_err() {
            return Err(crate::i18n::tr("Папка индекса недоступна или перенаправлена", "Index directory is unavailable or redirected").into());
        }
    }
    Ok(true)
}
#[cfg(windows)]
fn under(path: &Path, root: &Path) -> bool {
    let mut components = path.components();
    root.components().all(|r| {
        components.next().is_some_and(|p| {
            p.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&r.as_os_str().to_string_lossy())
        })
    })
}
#[cfg(not(windows))]
fn under(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}
pub fn validate_roots(roots: Vec<String>) -> Result<Vec<PathBuf>, String> {
    if roots.is_empty() || roots.len() > MAX_ROOTS {
        return Err(crate::i18n::tr("Укажите 1–16 локальных папок или дисков", "Choose 1–16 local folders or drives").into());
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for raw in roots {
        let path = PathBuf::from(raw.trim());
        if !safe_index_dir(&path) {
            return Err(
                crate::i18n::tr("Папка недоступна или диск не является локальным фиксированным диском", "The folder is unavailable or the drive is not a local fixed drive").into(),
            );
        }
        if out.iter().any(|r| under(&path, r)) {
            continue;
        }
        out.retain(|r| !under(r, &path));
        out.push(path);
    }
    Ok(out)
}
fn skip(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with('.')
        || n.starts_with('$')
        || matches!(
            n.as_str(),
            "system volume information" | "node_modules" | "target"
        )
}
fn configure(c: &Connection) -> Result<(), String> {
    c.execute_batch("PRAGMA cache_size=-16384; PRAGMA temp_store=MEMORY; PRAGMA mmap_size=0; PRAGMA trusted_schema=OFF;").map_err(err)
}
struct Builder {
    conn: Connection,
    batch: Vec<(String, String, String)>,
    stats: Stats,
    max_rows: usize,
}
impl Builder {
    fn new(db: &Path, max_rows: usize) -> Result<Self, String> {
        let conn = Connection::open(db).map_err(err)?;
        configure(&conn)?;
        conn.execute_batch(&format!("PRAGMA page_size=4096;PRAGMA journal_mode=DELETE;PRAGMA synchronous=NORMAL;PRAGMA max_page_count={PAGE_CAP};
  CREATE TABLE entries(id INTEGER PRIMARY KEY,name TEXT NOT NULL,folded TEXT NOT NULL,path TEXT NOT NULL);
  CREATE INDEX folded_idx ON entries(folded,id);
  CREATE VIRTUAL TABLE names USING fts5(folded,content='entries',content_rowid='id',tokenize='trigram case_sensitive 1');
  CREATE TABLE snapshot(info TEXT NOT NULL);")).map_err(err)?;
        Ok(Self {
            conn,
            batch: Vec::with_capacity(BATCH),
            stats: Stats::default(),
            max_rows,
        })
    }
    fn push(&mut self, name: String, path: String) -> Result<bool, String> {
        if self.stats.rows + self.batch.len() >= self.max_rows {
            self.stats.partial = true;
            return Ok(false);
        }
        if name.len() > 1024 || path.len() > 16384 {
            self.stats.skipped += 1;
            return Ok(true);
        }
        self.batch.push((fold(&name), name, path));
        if self.batch.len() >= BATCH {
            self.flush()?
        }
        Ok(!self.stats.partial)
    }
    fn flush(&mut self) -> Result<(), String> {
        if self.batch.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(err)?;
        {
            let mut row = tx
                .prepare_cached("INSERT INTO entries(name,folded,path) VALUES (?1,?2,?3)")
                .map_err(err)?;
            let mut tokens = tx
                .prepare_cached("INSERT INTO names(rowid,folded) VALUES (?1,?2)")
                .map_err(err)?;
            for (folded, name, path) in &self.batch {
                row.execute(params![name, folded, path]).map_err(err)?;
                tokens
                    .execute(params![tx.last_insert_rowid(), folded])
                    .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        self.stats.rows += self.batch.len();
        self.batch.clear();
        let pages: u32 = self
            .conn
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .map_err(err)?;
        if pages >= SOFT_PAGES {
            self.stats.partial = true
        }
        Ok(())
    }
    fn tick(&mut self, progress: &impl Fn(&Stats)) -> bool {
        if self.stats.examined >= MAX_EXAMINED {
            self.stats.partial = true;
            return false;
        }
        self.stats.examined += 1;
        if self.stats.examined % BATCH == 0 {
            progress(&self.stats);
            thread::sleep(Duration::from_millis(12))
        }
        true
    }
    fn finish(mut self, roots: Vec<String>) -> Result<Stats, String> {
        self.flush()?;
        let info = Info {
            version: VERSION,
            roots,
            stats: self.stats.clone(),
        };
        self.conn
            .execute(
                "INSERT INTO snapshot VALUES (?1)",
                [serde_json::to_string(&info).map_err(err)?],
            )
            .map_err(err)?;
        Ok(info.stats)
    }
}
fn walk(
    path: &Path,
    depth: usize,
    b: &mut Builder,
    cancel: &AtomicBool,
    progress: &impl Fn(&Stats),
) -> Result<bool, String> {
    if cancel.load(Ordering::Relaxed) || b.stats.partial {
        return Ok(false);
    }
    if depth > MAX_DEPTH {
        b.stats.skipped += 1;
        b.stats.partial = true;
        return Ok(false);
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        b.stats.skipped += 1;
        return Ok(true);
    };
    if !safe_attributes(&meta) || !meta.is_dir() {
        b.stats.skipped += 1;
        return Ok(true);
    }
    let Ok(entries) = fs::read_dir(path) else {
        b.stats.skipped += 1;
        return Ok(true);
    };
    for entry in entries {
        if cancel.load(Ordering::Relaxed) || b.stats.partial || !b.tick(progress) {
            return Ok(false);
        }
        let Ok(entry) = entry else {
            b.stats.skipped += 1;
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            b.stats.skipped += 1;
            continue;
        };
        if skip(&name) {
            b.stats.skipped += 1;
            continue;
        }
        let child = entry.path();
        let Ok(meta) = fs::symlink_metadata(&child) else {
            b.stats.skipped += 1;
            continue;
        };
        if !visible(&meta) {
            b.stats.skipped += 1;
            continue;
        }
        if meta.is_dir() && fs::read_dir(&child).is_err() {
            b.stats.skipped += 1;
            continue;
        }
        let Some(target) = child.to_str() else {
            b.stats.skipped += 1;
            continue;
        };
        if !b.push(name, target.into())? {
            return Ok(false);
        }
        if meta.is_dir() && !walk(&child, depth + 1, b, cancel, progress)? {
            return Ok(false);
        }
    }
    Ok(true)
}
pub fn build(
    db: &Path,
    roots: &[PathBuf],
    cancel: &AtomicBool,
    progress: impl Fn(&Stats),
) -> Result<Stats, String> {
    let mut b = Builder::new(db, MAX_ROWS)?;
    for root in roots {
        if !safe_index_dir(root) {
            b.stats.skipped += 1;
            continue;
        }
        if !walk(root, 0, &mut b, cancel, &progress)? {
            break;
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(crate::i18n::tr("Индексирование отменено", "Indexing cancelled").into());
    }
    b.finish(
        roots
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    )
}
pub struct Index {
    conn: Connection,
    info: Info,
}
impl Index {
    pub fn open(db: &Path) -> Result<Self, String> {
        if !fs::symlink_metadata(db).is_ok_and(|m| m.is_file() && safe_attributes(&m)) {
            return Err(crate::i18n::tr("Файл индекса недоступен", "Index file unavailable").into());
        }
        let conn =
            Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
        configure(&conn)?;
        let raw: String = conn
            .query_row("SELECT info FROM snapshot LIMIT 1", [], |r| r.get(0))
            .map_err(err)?;
        let info: Info = serde_json::from_str(&raw).map_err(err)?;
        if info.version != VERSION || info.roots.is_empty() || info.roots.len() > MAX_ROOTS {
            return Err(crate::i18n::tr("Индекс устарел; перестройте его", "The index is outdated; rebuild it").into());
        }
        Ok(Self { conn, info })
    }
    pub fn roots(&self) -> &[String] {
        &self.info.roots
    }
    pub fn stats(&self) -> &Stats {
        &self.info.stats
    }
    fn raw_query(&self, query: &str, limit: usize) -> Result<Vec<Hit>, String> {
        let query = fold(query);
        if !(2..=128).contains(&query.chars().count()) || limit == 0 {
            return Ok(vec![]);
        }
        let limit = limit.min(CANDIDATES);
        let words: Vec<&str> = query.split_whitespace().collect();
        let Some(upper) = prefix_end(&query) else {
            return Ok(vec![]);
        };
        let mut prefix=self.conn.prepare_cached("SELECT name,path,folded FROM entries WHERE folded>=?1 AND folded<?2 ORDER BY folded,id LIMIT ?3").map_err(err)?;
        let mut out: Vec<Hit> = prefix
            .query_map(params![query, upper, limit as i64], |r| {
                let folded: String = r.get(2)?;
                Ok(Hit {
                    name: r.get(0)?,
                    path: r.get(1)?,
                    rank: if folded == query { 2 } else { 6 },
                })
            })
            .map_err(err)?
            .collect::<Result<_, _>>()
            .map_err(err)?;
        out.sort_by(|a, b| {
            (a.rank, a.name.len(), &a.name, &a.path).cmp(&(b.rank, b.name.len(), &b.name, &b.path))
        });
        if out.len() >= limit {
            return Ok(out);
        }
        // FTS5 trigram supports >=3 Unicode scalars. Short-only query is prefix-only,
        // never falls back to a SQL full table scan. All user tokens are quoted.
        let terms: Vec<String> = words
            .iter()
            .filter(|w| w.chars().count() >= 3)
            .map(|w| fts_literal(w))
            .collect();
        if terms.is_empty() {
            return Ok(out);
        }
        let expression = terms.join(" AND ");
        let mut contains=self.conn.prepare_cached("SELECT e.name,e.path,e.folded FROM names JOIN entries e ON e.id=names.rowid WHERE names MATCH ?1 AND (e.folded<?2 OR e.folded>=?3) LIMIT ?4").map_err(err)?;
        let candidates = contains
            .query_map(params![expression, query, upper, CANDIDATES as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(err)?;
        let mut hits = Vec::new();
        for c in candidates {
            let (name, path, folded) = c.map_err(err)?;
            if !words.iter().all(|w| folded.contains(w)) {
                continue;
            }
            let prefix = words.iter().all(|w| {
                folded
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|p| p.starts_with(w))
            });
            hits.push(Hit {
                name,
                path,
                rank: if prefix { 10 } else { 14 },
            });
        }
        hits.sort_by(|a, b| {
            (a.rank, a.name.len(), &a.name, &a.path).cmp(&(b.rank, b.name.len(), &b.name, &b.path))
        });
        out.extend(hits.into_iter().take(limit - out.len()));
        Ok(out)
    }
    fn allowed(&self, target: &str, cache: &mut HashMap<PathBuf, bool>) -> bool {
        let path = Path::new(target);
        self.info.roots.iter().any(|r| under(path, Path::new(r)))
            && safe_existing(path, cache, true)
    }
    pub fn includes(&self, target: &str) -> bool {
        self.allowed(target, &mut HashMap::new())
    }
    pub fn query(&self, query: &str, limit: usize) -> Result<Vec<Hit>, String> {
        let limit = limit.clamp(1, 32);
        let rows = self.raw_query(query, (limit * 3).min(96))?;
        let mut cache = HashMap::new();
        Ok(rows
            .into_iter()
            .filter(|h| self.allowed(&h.path, &mut cache))
            .take(limit)
            .collect())
    }
}
pub fn remove_snapshot(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::atomic::AtomicUsize, time::Instant};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "corpais-deep-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn permission_scope_links_cancel_and_deleted() {
        let tmp = Temp::new();
        let root = tmp.0.join("chosen");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("Fortnite.url"), b"not read").unwrap();
        fs::write(root.join("Старый отчёт.txt"), b"not read").unwrap();
        fs::write(tmp.0.join("outside"), []).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&tmp.0, root.join("loop")).unwrap();
        let roots = validate_roots(vec![root.to_string_lossy().into_owned()]).unwrap();
        let db = tmp.0.join("index.sqlite");
        let cancel = AtomicBool::new(false);
        assert_eq!(build(&db, &roots, &cancel, |_| {}).unwrap().rows, 2);
        let index = Index::open(&db).unwrap();
        assert_eq!(index.query("For", 8).unwrap()[0].name, "Fortnite.url");
        assert_eq!(index.query("отчет", 8).unwrap()[0].name, "Старый отчёт.txt");
        assert!(!index.includes(&tmp.0.join("outside").to_string_lossy()));
        fs::remove_file(root.join("Fortnite.url")).unwrap();
        assert!(index.query("Fortnite", 8).unwrap().is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o100)).unwrap();
            // Non-root tests enforce denied directory listing; root may bypass it.
            if fs::read_dir(&root).is_err() {
                assert!(index.query("отчет", 8).unwrap().is_empty())
            }
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        cancel.store(true, Ordering::Relaxed);
        assert!(build(&tmp.0.join("cancel.sqlite"), &roots, &cancel, |_| {}).is_err());
    }
    #[test]
    fn literal_prefix_unicode_and_limits() {
        let tmp = Temp::new();
        let db = tmp.0.join("index.sqlite");
        let mut b = Builder::new(&db, 5).unwrap();
        for name in [
            "for",
            "Fortnite.url",
            "Tools for UWP",
            "Отчёт-2026.txt",
            "foo-bar%_2026",
        ] {
            assert!(b.push(name.into(), name.into()).unwrap())
        }
        assert!(!b.push("excess".into(), "excess".into()).unwrap());
        assert!(b.finish(vec!["fixture".into()]).unwrap().partial);
        let i = Index::open(&db).unwrap();
        let names = |q| {
            i.raw_query(q, 8)
                .unwrap()
                .into_iter()
                .map(|h| h.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("For"), ["for", "Fortnite.url", "Tools for UWP"]);
        assert_eq!(names("fo"), ["for", "Fortnite.url", "foo-bar%_2026"]);
        assert_eq!(names("отчет"), ["Отчёт-2026.txt"]);
        assert_eq!(names("bar%_"), ["foo-bar%_2026"]);
        assert!(names("\" OR *").is_empty());
    }
    #[test]
    fn storage_creation_never_follows_existing_links() {
        let tmp = Temp::new();
        let path = tmp.0.join("private").join("inner");
        assert_eq!(storage_dir(&path, false).unwrap(), false);
        assert!(!path.exists());
        assert!(storage_dir(&path, true).unwrap());
        #[cfg(unix)]
        {
            let outside = tmp.0.join("outside");
            fs::create_dir(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, tmp.0.join("redirect")).unwrap();
            assert!(storage_dir(&tmp.0.join("redirect").join("new"), true).is_err());
            assert!(!outside.join("new").exists());
        }
    }
    #[test]
    fn examined_cap_counts_skips() {
        let tmp = Temp::new();
        let mut b = Builder::new(&tmp.0.join("test.sqlite"), 10).unwrap();
        b.stats.examined = MAX_EXAMINED;
        assert!(!b.tick(&|_| {}));
        assert!(b.stats.partial);
    }
    fn timing(name: &str, f: impl Fn() -> usize) {
        let _ = f();
        let mut times = Vec::new();
        let mut hits = 0;
        for _ in 0..51 {
            let at = Instant::now();
            hits = std::hint::black_box(f());
            times.push(at.elapsed().as_secs_f64() * 1000.0)
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{name}: {hits} hits, p50 {:.3}ms, p95 {:.3}ms",
            times[25], times[48]
        );
    }
    #[test]
    #[ignore = "synthetic 100k paths; cargo test --release -- --ignored --nocapture"]
    fn benchmark() {
        let tmp = Temp::new();
        let db = tmp.0.join("bench.sqlite");
        let start = Instant::now();
        let count = 100_000;
        let mut b = Builder::new(&db, count).unwrap();
        for n in 0..count {
            let name = if n % 777 == 0 {
                format!("Fortnite-{n:07}.url")
            } else {
                format!("fixture_{n:07}_document_{:05}.txt", n % 17377)
            };
            if !b
                .push(
                    name.clone(),
                    format!("C:\\Fixture\\Folder{}\\{name}", n / 500),
                )
                .unwrap()
            {
                break;
            }
        }
        let stats = b.finish(vec!["C:\\Fixture".into()]).unwrap();
        let build = start.elapsed();
        let index = Index::open(&db).unwrap();
        for q in [
            "For",
            "Fortnite",
            "document_123",
            "ture_000",
            "fi",
            "missing",
        ] {
            timing(q, || index.raw_query(q, 32).unwrap().len())
        }
        println!(
            "{} synthetic rows, build {:?}, DB {} bytes, partial {}",
            stats.rows,
            build,
            fs::metadata(db).unwrap().len(),
            stats.partial
        );
    }
    #[test]
    #[ignore = "local fixture with actual filesystem metadata checks"]
    fn fixture_benchmark() {
        let tmp = Temp::new();
        let root = tmp.0.join("chosen");
        fs::create_dir(&root).unwrap();
        for n in 0..2000 {
            let folder = root.join(format!("folder{}", n / 100));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("fixture-{n:05}.txt")), []).unwrap()
        }
        let db = tmp.0.join("fixture.sqlite");
        let at = Instant::now();
        let stats = build(&db, &[root], &AtomicBool::new(false), |_| {}).unwrap();
        println!(
            "{} actual fixture entries built in {:?}",
            stats.rows,
            at.elapsed()
        );
        let index = Index::open(&db).unwrap();
        timing("fixture query incl permission and stat", || {
            index.query("fixture", 32).unwrap().len()
        });
    }
}
