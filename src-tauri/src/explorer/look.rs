//! Что окно «Файлы» показывает: места, папки, предпросмотр и поиск по дискам.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use pixelr::files::folder::{self, Listing};
use pixelr::files::index::{self, Finder};
use pixelr::files::watch::Watch;
use pixelr::files::{archive, kinds::Genre, sizes};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};

use super::tools::Colours;
use super::LABEL;
use crate::launcher;

/// Что окно держит, пока открыто.
#[derive(Default)]
pub struct Eye {
    /// Папка, с которой окно открыли.
    pub first: Mutex<Option<String>>,
    /// По одной папке на панель.
    watches: Mutex<HashMap<u32, Watch>>,
    finder: Mutex<Option<Finder>>,
}

impl Eye {
    pub fn close(&self) {
        if let Ok(mut watches) = self.watches.lock() {
            watches.clear();
        }
        if let Ok(mut finder) = self.finder.lock() {
            *finder = None;
        }
    }
}

const DIR: u8 = 1;
const HIDDEN: u8 = 2;
/// Ведёт в другое место.
const LINK: u8 = 4;
/// Содержимое только в облаке: заглядывать внутрь — значит скачать.
const AWAY: u8 = 8;

/// Имя, размер, время изменения в мс с 1970 года и пометки.
#[derive(Serialize, Debug)]
pub struct Row(String, u64, i64, u8);

pub fn ms(time: i64) -> i64 {
    time / 10_000 - 11_644_473_600_000
}

fn rows(list: &Listing) -> Vec<Row> {
    marked(list, &[])
}

/// С метками: их номер лежит в старших битах пометок.
fn marked(list: &Listing, tags: &[u8]) -> Vec<Row> {
    list.entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mark = |on: bool, bit: u8| if on { bit } else { 0 };
            let marks = mark(e.is_dir(), DIR) | mark(e.is_hidden(), HIDDEN) | mark(e.is_link(), LINK) | mark(sizes::is_away(e.attributes()), AWAY) | tags.get(i).map_or(0, |t| t << 4);
            // У найденного по дискам — весь путь.
            Row(list.key(i).unwrap_or_default().to_string(), if e.is_dir() { 0 } else { e.size }, ms(e.modified), marks)
        })
        .collect()
}

#[tauri::command(async)]
pub fn fx_list(folder: String, colours: State<'_, Colours>) -> Result<Vec<Row>, String> {
    if let Some(tag) = folder.strip_prefix(TAGGED) {
        return Ok(tagged(tag, &colours.named(tag)));
    }
    let list = read(&folder)?;
    let tags = colours.of(Path::new(&folder), &list);
    Ok(marked(&list, &tags))
}

/// С сервера: скрытыми там считаются имена с точкой.
pub fn far_rows(list: &Listing) -> Vec<Row> {
    let mut rows = rows(list);
    rows.iter_mut().filter(|r| r.0.starts_with('.')).for_each(|r| r.3 |= HIDDEN);
    rows
}

fn read(folder: &str) -> Result<Listing, String> {
    folder::read(Path::new(folder)).map_err(|e| e.message())
}

/// Вместо папки: всё, что помечено этим цветом, где бы оно ни лежало.
const TAGGED: &str = "tag:";

fn tagged(tag: &str, paths: &[PathBuf]) -> Vec<Row> {
    use std::os::windows::fs::MetadataExt;
    let mut list = Listing::scattered(false);
    for path in paths {
        if let Ok(m) = std::fs::symlink_metadata(folder::long(path)) {
            list.push_whole(path, m.len(), m.last_write_time() as i64, m.creation_time() as i64, m.file_attributes());
        }
    }
    let number = pixelr::files::tags::Tag::named(tag).map_or(0, |t| t as u8 + 1);
    marked(&list, &vec![number; list.entries.len()])
}

/// Следит за папкой панели и сообщает `fx-changed` с её путём. Без папки — перестаёт.
#[tauri::command(async)]
pub fn fx_watch(pane: u32, folder: Option<String>, app: AppHandle, eye: State<'_, Eye>) -> Result<(), String> {
    let mut watches = eye.watches.lock().map_err(|e| e.to_string())?;
    watches.remove(&pane);
    let watch = folder.and_then(|f| {
        Watch::start(f.into(), move |dir| {
            let _ = app.emit_to(LABEL, "fx-changed", dir);
        })
    });
    if let Some(watch) = watch {
        watches.insert(pane, watch);
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Place {
    /// «desktop», «downloads»… для значка.
    kind: &'static str,
    name: String,
    path: PathBuf,
}

#[derive(Serialize)]
pub struct Drive {
    path: String,
    name: String,
    /// «fixed», «removable», «network» или «disc».
    kind: &'static str,
    free: u64,
    total: u64,
}

#[derive(Serialize)]
pub struct Places {
    /// С чего начать; None: с начала.
    first: Option<String>,
    folders: Vec<Place>,
    drives: Vec<Drive>,
}

fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask >> i & 1 == 1)
        .filter_map(|i| {
            let path = format!("{}:\\", (b'A' + i) as char);
            let root = HSTRING::from(path.as_str());
            let kind = match unsafe { GetDriveTypeW(&root) } {
                2 => "removable",
                4 => "network",
                5 => "disc",
                3 | 6 => "fixed",
                _ => return None,
            };
            let (mut free, mut total, mut label) = (0, 0, [0u16; 64]);
            // Пустой привод и отключённый сетевой диск молчат.
            let there = unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.is_ok();
            if there && unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) }.is_err() {
                label = [0; 64];
            }
            let end = label.iter().position(|c| *c == 0).unwrap_or(0);
            Some(Drive { path, name: String::from_utf16_lossy(&label[..end]), kind, free, total })
        })
        .collect()
}

#[tauri::command(async)]
pub fn fx_places(app: AppHandle, eye: State<'_, Eye>) -> Places {
    let p = app.path();
    let folders = [
        ("home", crate::i18n::tr("Домашняя папка", "Home"), p.home_dir()),
        ("desktop", crate::i18n::tr("Рабочий стол", "Desktop"), p.desktop_dir()),
        ("downloads", crate::i18n::tr("Загрузки", "Downloads"), p.download_dir()),
        ("documents", crate::i18n::tr("Документы", "Documents"), p.document_dir()),
        ("pictures", crate::i18n::tr("Изображения", "Pictures"), p.picture_dir()),
        ("videos", crate::i18n::tr("Видео", "Videos"), p.video_dir()),
        ("music", crate::i18n::tr("Музыка", "Music"), p.audio_dir()),
    ];
    Places {
        first: eye.first.lock().ok().and_then(|mut f| f.take()),
        folders: folders.into_iter().filter_map(|(kind, name, path)| Some(Place { kind, name: name.into(), path: path.ok().filter(|p| p.is_dir())? })).collect(),
        drives: drives(),
    }
}

/// Значки или, для плиток, миниатюры. Файлы из облака не трогаются.
#[tauri::command(async)]
pub fn fx_pictures(paths: Vec<String>, size: i32) -> Vec<Option<String>> {
    const THREADS: usize = 4;
    pixelr::files::side_by_side(&paths, THREADS, |path| launcher::file_image(path, size.clamp(16, 256), size > 48))
}

#[derive(Serialize, Default)]
pub struct Peek {
    text: Option<String>,
    image: Option<String>,
    /// Что внутри архива или папки.
    items: Option<Vec<Item>>,
    /// Показано не всё.
    cut: bool,
    kind: &'static str,
    created: i64,
    /// Архив, который можно распаковать.
    archive: bool,
    /// Архив закрыт паролем.
    locked: bool,
}

#[derive(Serialize)]
pub struct Item {
    name: String,
    dir: bool,
    size: u64,
}

const TEXT: usize = 64 * 1024;
const ITEMS: usize = 500;

/// Текст в обычных кодировках. None: это не текст.
fn text_of(bytes: &[u8]) -> Option<String> {
    let wide = |rest: &[u8], read: fn([u8; 2]) -> u16| String::from_utf16_lossy(&rest.chunks_exact(2).map(|b| read([b[0], b[1]])).collect::<Vec<_>>());
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Some(wide(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Some(wide(rest, u16::from_be_bytes));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.iter().any(|b| *b < 9 || (14..32).contains(b) && *b != 27) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.into()),
        // Обрезано посреди буквы.
        Err(e) if e.error_len().is_none() => Some(String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()),
        Err(_) => Some(bytes.iter().map(|b| cp1251(*b)).collect()),
    }
}

/// Старые русские тексты.
fn cp1251(b: u8) -> char {
    const HIGH: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{98}™љ›њќћџ\u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї°±Ііґµ¶·ё№є»јЅѕї";
    match b {
        0..=0x7F => b as char,
        0xC0.. => char::from_u32(0x410 + u32::from(b) - 0xC0).unwrap_or('?'),
        _ => HIGH.chars().nth(usize::from(b) - 0x80).unwrap_or('?'),
    }
}

#[tauri::command(async)]
pub fn fx_peek(path: String) -> Result<Peek, String> {
    use std::os::windows::fs::MetadataExt;
    let file = Path::new(&path);
    let about = std::fs::metadata(folder::long(file)).map_err(|e| e.to_string())?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let mut peek = Peek { kind: Genre::of(&name, about.is_dir()).words(), created: ms(about.creation_time() as i64), ..Default::default() };
    if about.is_dir() {
        let mut list = folder::read(file).map(|l| rows(&l)).unwrap_or_default();
        list.sort_by_key(|r| (r.3 & DIR == 0, r.0.to_lowercase()));
        peek.cut = list.len() > ITEMS;
        peek.items = Some(list.into_iter().take(ITEMS).map(|r| Item { name: r.0, dir: r.3 & DIR != 0, size: r.1 }).collect());
        return Ok(peek);
    }
    if sizes::is_away(about.file_attributes()) {
        return Ok(peek);
    }
    if archive::is_archive(file) {
        peek.archive = true;
        match archive::list(file, None) {
            Ok(all) => {
                peek.cut = all.len() > ITEMS;
                peek.items = Some(all.into_iter().take(ITEMS).map(|i| Item { name: i.name, dir: i.is_dir, size: i.size }).collect());
            }
            Err(archive::Fail::NeedsPassword | archive::Fail::WrongPassword) => peek.locked = true,
            Err(e) => return Err(e.words()),
        }
        return Ok(peek);
    }
    peek.image = launcher::picture(&path, 512);
    if peek.image.is_none() {
        let mut bytes = Vec::new();
        let read = std::fs::File::open(folder::long(file)).and_then(|f| f.take(TEXT as u64).read_to_end(&mut bytes));
        peek.text = read.ok().and_then(|_| text_of(&bytes));
        peek.cut = peek.text.is_some() && about.len() > TEXT as u64;
    }
    Ok(peek)
}

/// Сколько занимают папки и файлы вместе с содержимым.
#[tauri::command(async)]
pub fn fx_size(paths: Vec<String>) -> (u64, u64) {
    let go = AtomicBool::new(false);
    paths.iter().filter_map(|p| sizes::of(Path::new(p), &go).ok()).fold((0, 0), |sum, s| (sum.0 + s.bytes, sum.1 + s.files))
}

#[derive(Serialize, Clone)]
struct Found {
    typed: String,
    rows: Vec<Row>,
    /// Сколько имён уже известно, пока диски читаются в первый раз.
    reading: Option<usize>,
}

impl Clone for Row {
    fn clone(&self) -> Self {
        Row(self.0.clone(), self.1, self.2, self.3)
    }
}

/// Ищет по именам на всех встроенных дисках. Ответы приходят событием `fx-found`,
/// и ещё раз, когда на дисках что-то изменилось.
#[tauri::command(async)]
pub fn fx_find(typed: String, app: AppHandle, eye: State<'_, Eye>) -> Result<(), String> {
    let mut finder = eye.finder.lock().map_err(|e| e.to_string())?;
    if finder.is_none() {
        // Пустой вопрос только отменяет прошлый: ради него диски не читаются.
        if typed.trim().is_empty() {
            return Ok(());
        }
        let path = app.path();
        // Как и остальные данные, в другом месте, если так попросили.
        let dir = match std::env::var_os("CORPAIS_DATA_DIR") {
            Some(dir) => dir.into(),
            None => path.app_local_data_dir().map_err(|e| e.to_string())?,
        };
        let own = path.home_dir().unwrap_or_default();
        let tell = app.clone();
        let started = Finder::start(dir.join("file-names.bin"), index::drives(), own, move |a| {
            let _ = tell.emit_to(LABEL, "fx-found", Found { typed: a.typed, rows: rows(&a.found), reading: a.reading });
        });
        *finder = Some(started.map_err(|e| e.to_string())?);
    }
    if let Some(finder) = finder.as_ref() {
        finder.find(typed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_known_in_its_encodings() {
        assert_eq!(text_of("Привет, ёж".as_bytes()).as_deref(), Some("Привет, ёж"));
        assert_eq!(text_of(&[0xEF, 0xBB, 0xBF, b'a']).as_deref(), Some("a"));
        assert_eq!(text_of(&[0xFF, 0xFE, 0x1F, 0x04]).as_deref(), Some("П"));
        assert_eq!(text_of(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2, 0x20, 0xB8, 0xA8, 0xB9]).as_deref(), Some("Привет ёЁ№"), "cp1251");
        let cut = &"Привет".as_bytes()[..5];
        assert_eq!(text_of(cut).as_deref(), Some("Пр"), "обрезано посреди буквы");
        assert_eq!(text_of(b"MZ\0\x01"), None);
    }

    #[test]
    fn a_folder_is_read_with_its_marks() {
        let dir = std::env::temp_dir().join(format!("corpais-explorer-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("папка")).unwrap();
        std::fs::write(dir.join("файл.txt"), "abc").unwrap();
        let mut list = rows(&read(&dir.display().to_string()).unwrap());
        let green = tagged("green", &[dir.join("файл.txt"), dir.join("нет")]);
        assert_eq!((green.len(), green[0].3), (1, 4 << 4));
        list.sort_by_key(|r| r.3);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        assert_eq!((list[0].0.as_str(), list[0].1, list[0].3), ("файл.txt", 3, 0));
        assert!((now - list[0].2).abs() < 60_000, "время с 1970 года");
        assert_eq!((list[1].0.as_str(), list[1].3), ("папка", DIR));
        let peek = fx_peek(dir.display().to_string()).unwrap();
        assert_eq!(peek.items.unwrap().iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["папка", "файл.txt"]);
        assert_eq!(fx_size(vec![dir.display().to_string()]), (3, 1));
        std::fs::remove_dir_all(dir).unwrap();
        assert!(read(r"C:\нет такой папки").is_err());
    }
}
