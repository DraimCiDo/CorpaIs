//! История буфера обмена в локальной базе SQLite.

use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::Serialize;
use std::{path::PathBuf, sync::Mutex};


/// Состояние доступно сразу, но база нужна лишь при первом обращении к буферу.
pub struct Store {
    path: PathBuf,
    history: Mutex<Option<History>>,
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self { path, history: Mutex::new(None) }
    }

    pub fn access<T>(&self, action: impl FnOnce(&History) -> rusqlite::Result<T>) -> Result<T, String> {
        let mut history = self.history.lock().map_err(|e| e.to_string())?;
        let db = match &mut *history {
            Some(db) => db,
            slot @ None => {
                let db = rusqlite::Connection::open(&self.path)
                    .and_then(History::new)
                    .map_err(|e| e.to_string())?;
                slot.insert(db)
            }
        };
        action(db).map_err(|e| e.to_string())
    }
}

pub enum Content<'a> {
    Text(&'a str),
    Image { png: &'a [u8], thumb: &'a [u8] },
}

#[derive(Serialize)]
pub struct Entry {
    pub id: i64,
    pub text: Option<String>,
    #[serde(skip)]
    pub thumb: Option<Vec<u8>>,
    /// Миниатюра картинки в виде data URL.
    pub preview: Option<String>,
    pub source: String,
    pub created: i64,
    pub pinned: bool,
}

pub struct History(Connection);

impl History {
    pub fn new(connection: Connection) -> Result<Self> {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS clips (
                id INTEGER PRIMARY KEY,
                text TEXT,
                image BLOB,
                thumb BLOB,
                source TEXT NOT NULL,
                created INTEGER NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        Ok(Self(connection))
    }

    /// Повтор уже сохранённого поднимает старую запись наверх, а не создаёт новую.
    pub fn add(&self, content: Content, source: &str, created: i64, limit: i64) -> Result<()> {
        let (text, image, thumb) = match content {
            Content::Text(text) => (Some(text), None, None),
            Content::Image { png, thumb } => (None, Some(png), Some(thumb)),
        };
        let existing: Option<i64> = self
            .0
            .query_row(
                "SELECT id FROM clips WHERE text IS ?1 AND image IS ?2",
                params![text, image],
                |row| row.get(0),
            )
            .optional()?;
        match existing {
            Some(id) => {
                self.0.execute(
                    "UPDATE clips SET created = ?2 WHERE id = ?1",
                    params![id, created],
                )?;
            }
            None => {
                self.0.execute(
                    "INSERT INTO clips (text, image, thumb, source, created) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![text, image, thumb, source, created],
                )?;
                self.0.execute(
                    "DELETE FROM clips WHERE pinned = 0 AND id NOT IN
                     (SELECT id FROM clips WHERE pinned = 0 ORDER BY created DESC, id DESC LIMIT ?1)",
                    [limit],
                )?;
            }
        }
        Ok(())
    }

    /// Закреплённые идут первыми. Поиск без учёта регистра, в том числе для кириллицы.
    pub fn list(&self, query: &str) -> Result<Vec<Entry>> {
        let needle = query.trim().to_lowercase();
        let mut statement = self.0.prepare(
            "SELECT id, text, thumb, source, created, pinned FROM clips
             ORDER BY pinned DESC, created DESC, id DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Entry {
                id: row.get(0)?,
                text: row.get(1)?,
                thumb: row.get(2)?,
                preview: None,
                source: row.get(3)?,
                created: row.get(4)?,
                pinned: row.get(5)?,
            })
        })?;
        let mut entries = Vec::new();
        for row in rows {
            let entry = row?;
            let matches = needle.is_empty()
                || entry.source.to_lowercase().contains(&needle)
                || entry
                    .text
                    .as_deref()
                    .is_some_and(|text| text.to_lowercase().contains(&needle));
            if matches {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    /// Полное содержимое записи: текст или PNG.
    pub fn content(&self, id: i64) -> Result<(Option<String>, Option<Vec<u8>>)> {
        self.0.query_row(
            "SELECT text, image FROM clips WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    pub fn toggle_pin(&self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE clips SET pinned = NOT pinned WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn remove(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM clips WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Закреплённые записи очистка не трогает.
    pub fn clear(&self) -> Result<()> {
        self.0.execute("DELETE FROM clips WHERE pinned = 0", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: i64 = 200;

    #[test]
    fn opening_the_history_is_deferred_and_a_failed_open_can_retry() {
        let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("corpais-history-{}-{id}", std::process::id()));
        let path = dir.join("test.db");
        let store = Store::new(path.clone());
        assert!(!path.exists());
        assert!(store.access(|h| h.list("")).is_err());
        std::fs::create_dir(&dir).unwrap();
        store.access(|h| h.add(Content::Text("сохранено"), "test", 0, 10)).unwrap();
        drop(store);
        let reopened = Store::new(path);
        assert_eq!(reopened.access(|h| h.list("")).unwrap()[0].text.as_deref(), Some("сохранено"));
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn history() -> History {
        History::new(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn texts(history: &History, query: &str) -> Vec<String> {
        history
            .list(query)
            .unwrap()
            .into_iter()
            .filter_map(|e| e.text)
            .collect()
    }

    #[test]
    fn repeat_moves_entry_to_top_without_duplicate() {
        let h = history();
        h.add(Content::Text("a"), "x", 1, LIMIT).unwrap();
        h.add(Content::Text("b"), "x", 2, LIMIT).unwrap();
        h.add(Content::Text("a"), "x", 3, LIMIT).unwrap();
        assert_eq!(texts(&h, ""), ["a", "b"]);
    }

    #[test]
    fn pinned_come_first_and_survive_clear() {
        let h = history();
        h.add(Content::Text("old"), "x", 1, LIMIT).unwrap();
        h.add(Content::Text("new"), "x", 2, LIMIT).unwrap();
        let old = h.list("old").unwrap()[0].id;
        h.toggle_pin(old).unwrap();
        assert_eq!(texts(&h, ""), ["old", "new"]);
        h.clear().unwrap();
        assert_eq!(texts(&h, ""), ["old"]);
    }

    #[test]
    fn search_ignores_cyrillic_case() {
        let h = history();
        h.add(Content::Text("Привет, мир"), "x", 1, LIMIT).unwrap();
        assert_eq!(texts(&h, "ПРИВЕТ").len(), 1);
        assert!(texts(&h, "пока").is_empty());
    }

    #[test]
    fn unpinned_history_is_limited() {
        let h = history();
        h.add(Content::Text("keep"), "x", 0, LIMIT).unwrap();
        h.toggle_pin(h.list("").unwrap()[0].id).unwrap();
        for i in 1..=LIMIT + 5 {
            h.add(Content::Text(&format!("item {i}")), "x", i, LIMIT).unwrap();
        }
        let all = h.list("").unwrap();
        assert_eq!(all.len() as i64, LIMIT + 1);
        assert_eq!(all[0].text.as_deref(), Some("keep"));
    }

    #[test]
    fn images_keep_full_data() {
        let h = history();
        h.add(Content::Image { png: &[1, 2, 3], thumb: &[4] }, "x", 1, LIMIT).unwrap();
        let id = h.list("").unwrap()[0].id;
        assert_eq!(h.content(id).unwrap(), (None, Some(vec![1, 2, 3])));
    }
}
