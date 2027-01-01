//! Separate background index manager; ordinary search remains available.
use crate::deep_index::{self, Index, Stats};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};
use tauri::{AppHandle, Emitter, State};
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    supported: bool,
    ready: bool,
    phase: &'static str,
    roots: Vec<String>,
    #[serde(flatten)]
    stats: Stats,
    revision: u64,
    error: Option<String>,
}
struct Inner {
    status: Status,
    index: Option<Index>,
    cancel: Option<Arc<AtomicBool>>,
}
pub struct DeepSearch {
    dir: Option<PathBuf>,
    inner: Arc<Mutex<Inner>>,
}

fn active(dir: &Path) -> PathBuf {
    dir.join("index.sqlite3")
}
fn stage(dir: &Path) -> PathBuf {
    dir.join("building.sqlite3")
}
fn marked_off(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join("off")).is_ok()
}
fn mark_off(dir: &Path) -> std::io::Result<()> {
    if marked_off(dir) {
        return Ok(());
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("off"))
        .map(drop)
}
fn clean_stage(dir: &Path) -> std::io::Result<()> {
    let a = deep_index::remove_snapshot(&stage(dir));
    let b = deep_index::remove_snapshot(&dir.join("building.sqlite3-journal"));
    a.and(b)
}
fn changed(app: &AppHandle, state: &mut Inner) {
    state.status.revision = state.status.revision.wrapping_add(1);
    let _ = app.emit("deep-search", &state.status);
}
fn failure(app: &AppHandle, state: &mut Inner, message: &str) -> String {
    state.status.phase = "error";
    state.status.error = Some(message.into());
    changed(app, state);
    message.into()
}
impl DeepSearch {
    pub fn new(dir: Option<PathBuf>, app: AppHandle) -> Self {
        let dir = dir
            .filter(|_| cfg!(windows))
            .map(|d| d.join(".corpais-fast-index"));
        let supported = dir.is_some();
        let status = Status {
            supported,
            ready: false,
            phase: if supported { "loading" } else { "off" },
            roots: vec![],
            stats: Stats::default(),
            revision: 0,
            error: None,
        };
        let inner = Arc::new(Mutex::new(Inner {
            status,
            index: None,
            cancel: None,
        }));
        if let Some(dir) = dir.clone() {
            let inner = Arc::clone(&inner);
            // No initial crawl. Restore only a previously and explicitly created snapshot.
            thread::spawn(move || {
                let result = deep_index::storage_dir(&dir, false).and_then(|exists| {
                    if !exists {
                        Ok(None)
                    } else if clean_stage(&dir).is_err() {
                        Err(crate::i18n::tr("Не удалось удалить незавершённый индекс", "Could not remove the incomplete index").into())
                    } else if marked_off(&dir) {
                        deep_index::remove_snapshot(&active(&dir))
                            .map(|_| None)
                            .map_err(|_| crate::i18n::tr("Не удалось удалить отключённый индекс", "Could not remove the disabled index").into())
                    } else if !active(&dir).exists() {
                        Ok(None)
                    } else {
                        Index::open(&active(&dir)).map(Some)
                    }
                });
                if let Ok(mut state) = inner.lock() {
                    state.status.phase = "off";
                    match result {
                        Ok(Some(index)) => {
                            state.status.ready = true;
                            state.status.phase = "ready";
                            state.status.roots = index.roots().to_vec();
                            state.status.stats = index.stats().clone();
                            state.index = Some(index);
                        }
                        Ok(None) => {}
                        Err(_) => {
                            state.status.phase = "error";
                            state.status.error=Some(crate::i18n::tr("Не удалось загрузить сохранённый индекс. Очистите или перестройте его.", "Could not load the saved index. Clear or rebuild it.").into());
                        }
                    }
                    changed(&app, &mut state);
                }
            });
        }
        Self { dir, inner }
    }
}
#[tauri::command(async)]
pub fn deep_search_status(index: State<'_, DeepSearch>) -> Result<Status, String> {
    Ok(index
        .inner
        .lock()
        .map_err(|_| crate::i18n::tr("Индекс недоступен", "Index unavailable"))?
        .status
        .clone())
}
#[tauri::command(async)]
pub fn deep_search_build(
    roots: Vec<String>,
    index: State<'_, DeepSearch>,
    app: AppHandle,
) -> Result<(), String> {
    let dir = index
        .dir
        .clone()
        .ok_or(crate::i18n::tr("Расширенный поиск пока доступен только на Windows", "Advanced search is currently available only on Windows"))?;
    let roots = deep_index::validate_roots(roots)?;
    let keys: Vec<String> = roots
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let mut state = index.inner.lock().map_err(|_| crate::i18n::tr("Индекс недоступен", "Index unavailable"))?;
    if state.cancel.is_some() || state.status.phase == "loading" {
        return Err(crate::i18n::tr("Дождитесь окончания операции", "Wait for the current operation to finish").into());
    }
    deep_index::storage_dir(&dir, true)?;
    let same = state.index.as_ref().is_some_and(|old| old.roots() == keys);
    if !same {
        // Withdraw old scope immediately, even when deleting files or rebuilding fails.
        state.index = None;
        state.status.ready = false;
        state.status.roots = keys.clone();
        state.status.stats = Stats::default();
        state.status.error = None;
        state.status.phase = "off";
        changed(&app, &mut state);
        let marker = mark_off(&dir);
        let deleted = deep_index::remove_snapshot(&active(&dir));
        if marker.is_err() || deleted.is_err() {
            return Err(failure(
                &app,
                &mut state,
                crate::i18n::tr("Не удалось отключить/удалить индекс предыдущих папок. Повторите очистку.", "Could not disable/remove the previous folders' index. Try clearing it again."),
            ));
        }
    }
    if clean_stage(&dir).is_err() {
        return Err(failure(
            &app,
            &mut state,
            crate::i18n::tr("Не удалось удалить незавершённый индекс. Повторите очистку.", "Could not remove the incomplete index. Try clearing it again."),
        ));
    }
    if !deep_index::enough_space(&dir) {
        return Err(failure(
            &app,
            &mut state,
            crate::i18n::tr("Для построения индекса необходимо 512 МиБ свободного места.", "512 MiB of free disk space is required to build the index."),
        ));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancel = Some(Arc::clone(&cancel));
    state.status.phase = "building";
    state.status.stats = Stats::default();
    state.status.roots = keys;
    state.status.error = None;
    changed(&app, &mut state);
    drop(state);
    let inner = Arc::clone(&index.inner);
    thread::spawn(move || {
        let result = deep_index::build(&stage(&dir), &roots, &cancel, |stats| {
            if let Ok(mut state) = inner.lock() {
                if !cancel.load(Ordering::Relaxed) {
                    state.status.stats = stats.clone()
                }
            }
        });
        if let Ok(mut state) = inner.lock() {
            state.cancel = None;
            if cancel.load(Ordering::Relaxed) {
                state.status.phase = if state.status.error.is_some() {
                    "error"
                } else {
                    "off"
                };
                if clean_stage(&dir).is_err() {
                    failure(
                        &app,
                        &mut state,
                        crate::i18n::tr("Не удалось удалить незавершённый индекс. Повторите очистку.", "Could not remove the incomplete index. Try clearing it again."),
                    );
                } else {
                    changed(&app, &mut state)
                }
                return;
            }
            let finished = result.and_then(|stats| {
                let check = Index::open(&stage(&dir))?;
                drop(check);
                state.index = None; // close read-only handle before atomic same-directory replace
                fs::rename(stage(&dir), active(&dir))
                    .map_err(|_| crate::i18n::tr("Не удалось заменить сохранённый индекс", "Could not replace the saved index").to_owned())?;
                deep_index::remove_snapshot(&dir.join("off"))
                    .map_err(|_| crate::i18n::tr("Не удалось включить готовый индекс", "Could not enable the completed index").to_owned())?;
                state.index = Some(Index::open(&active(&dir))?);
                Ok(stats)
            });
            match finished {
                Ok(stats) => {
                    state.status.ready = true;
                    state.status.phase = "ready";
                    state.status.stats = stats;
                    state.status.error = None;
                }
                Err(_) => {
                    if state.index.is_none() && !marked_off(&dir) {
                        state.index = Index::open(&active(&dir)).ok()
                    }
                    state.status.ready = state.index.is_some();
                    state.status.phase = "error";
                    state.status.error =
                        Some(crate::i18n::tr("Не удалось построить индекс. Обычный поиск работает.", "Could not build the index. Regular search is still available.").into());
                    if let Some(stats) = state.index.as_ref().map(|i| i.stats().clone()) {
                        state.status.stats = stats
                    }
                }
            }
            if clean_stage(&dir).is_err() {
                failure(
                    &app,
                    &mut state,
                    crate::i18n::tr("Не удалось удалить незавершённый индекс. Повторите очистку.", "Could not remove the incomplete index. Try clearing it again."),
                );
            } else {
                changed(&app, &mut state)
            }
        }
    });
    Ok(())
}
#[tauri::command(async)]
pub fn deep_search_clear(index: State<'_, DeepSearch>, app: AppHandle) -> Result<(), String> {
    let mut state = index.inner.lock().map_err(|_| crate::i18n::tr("Индекс недоступен", "Index unavailable"))?;
    if state.status.phase == "loading" {
        return Err(crate::i18n::tr("Дождитесь загрузки индекса", "Wait for the index to load").into());
    }
    if let Some(cancel) = &state.cancel {
        cancel.store(true, Ordering::Relaxed)
    }
    state.index = None;
    state.status.ready = false;
    state.status.roots.clear();
    state.status.stats = Stats::default();
    state.status.error = None;
    state.status.phase = if state.cancel.is_some() {
        "cancelling"
    } else {
        "off"
    };
    changed(&app, &mut state);
    let Some(dir) = &index.dir else { return Ok(()) };
    match deep_index::storage_dir(dir, false) {
        Ok(false) => return Ok(()),
        Ok(true) => {}
        Err(_) => {
            return Err(failure(
                &app,
                &mut state,
                crate::i18n::tr("Поиск выключен, но папка индекса недоступна.", "Search is disabled, but the index directory is unavailable."),
            ))
        }
    }
    let marker = mark_off(dir);
    let deleted = deep_index::remove_snapshot(&active(dir));
    let cleanup = if state.cancel.is_none() {
        clean_stage(dir)
    } else {
        Ok(())
    };
    if marker.is_err() || deleted.is_err() || cleanup.is_err() {
        return Err(failure(
            &app,
            &mut state,
            crate::i18n::tr("Поиск выключен, но удалить все файлы индекса не удалось. Повторите очистку.", "Search is disabled, but not all index files could be removed. Try clearing again."),
        ));
    }
    Ok(())
}
#[derive(Serialize)]
pub struct DeepMatch {
    name: String,
    target: String,
    rank: u8,
}
#[tauri::command(async)]
pub fn find_deep_files(
    query: String,
    limit: usize,
    index: State<'_, DeepSearch>,
) -> Vec<DeepMatch> {
    let Ok(state) = index.inner.try_lock() else {
        return vec![];
    };
    let Some(index) = &state.index else {
        return vec![];
    };
    index
        .query(&query, limit)
        .unwrap_or_default()
        .into_iter()
        .map(|h| DeepMatch {
            name: h.name,
            target: h.path,
            rank: h.rank,
        })
        .collect()
}
#[tauri::command(async)]
pub fn deep_open(target: String, folder: bool, index: State<'_, DeepSearch>) -> Result<(), String> {
    let valid = index
        .inner
        .lock()
        .ok()
        .and_then(|state| state.index.as_ref().map(|i| i.includes(&target)))
        .unwrap_or(false);
    if !valid {
        return Err(crate::i18n::tr("Путь больше недоступен или исключён из индекса", "The path is no longer available or has been excluded from the index").into());
    }
    if folder {
        crate::files::reveal(target)
    } else {
        crate::launcher::open_as(&target, false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_errors_are_not_swallowed() {
        let dir = std::env::temp_dir().join(format!("corpais-clean-stage-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(stage(&dir)).unwrap();
        fs::write(dir.join("building.sqlite3-journal"), []).unwrap();
        assert!(clean_stage(&dir).is_err());
        assert!(!dir.join("building.sqlite3-journal").exists());
        fs::remove_dir(stage(&dir)).unwrap();
        assert!(clean_stage(&dir).is_ok());
        mark_off(&dir).unwrap();
        assert!(marked_off(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }
}
