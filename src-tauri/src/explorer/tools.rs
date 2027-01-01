//! Долгие дела окна «Файлы»: карта места, одинаковые файлы, метки и две папки,
//! которые должны совпадать.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use pixelr::files::archive::Progress;
use pixelr::files::folder::Listing;
use pixelr::files::sync::{self, Base, Found, Pair, Row};
use pixelr::files::tags::{self, Tag, Tags};
use pixelr::files::{map, same};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

use super::act::{on_thread, Desk};
use super::LABEL;

/// Имя, место папки в списке (-1: это сама папка), размер, вид; у папки вид со знаком минус.
#[derive(Serialize, Clone, Debug)]
pub struct Spot(String, i64, u64, i8);

#[derive(Serialize, Clone, Debug)]
pub struct Map {
    id: u32,
    spots: Vec<Spot>,
    /// Ещё не всё прочитано или остановлено.
    part: bool,
}

fn drawn(id: u32, list: &Listing, part: bool) -> Map {
    let spot = |i: usize| {
        let e = &list.entries[i];
        let kind = list.kinds.get(i).map_or(0, |k| *k as i8) + 1;
        let above = list.above.get(i).filter(|a| **a != u32::MAX).map_or(-1, |a| i64::from(*a));
        Spot(list.name(e).into(), above, e.size, if e.is_dir() { -kind } else { kind })
    };
    Map { id, spots: (0..list.entries.len()).map(spot).collect(), part }
}

const GONE: &str = "Такой папки нет";

fn used_on(root: &Path) -> Option<u64> {
    if root.parent().is_some() {
        return None;
    }
    let (mut free, mut total) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut total), Some(&mut free)) }.ok()?;
    Some(total.saturating_sub(free))
}

/// Что занимает место. Пока читается, известное приходит событием `fx-map`.
#[tauri::command]
pub async fn fx_map(id: u32, folder: PathBuf, app: AppHandle) -> Result<Map, String> {
    if !folder.is_dir() {
        return Err(GONE.into());
    }
    let tell = app.clone();
    on_thread(id, crate::trf!("Карта места: {}", "Storage map: {}", folder.display()), app, move |_, progress, _| {
        progress.total.store(used_on(&folder).unwrap_or(0), Ordering::Relaxed);
        let list = map::read(&folder, progress, |l| {
            let _ = tell.emit_to(LABEL, "fx-map", drawn(id, &l, true));
        });
        drawn(id, &list, list.part)
    })
    .await
}

#[derive(Serialize, Debug)]
pub struct Twins {
    size: u64,
    /// Путь и время изменения в мс; первый — самый старый.
    files: Vec<(String, i64)>,
}

#[derive(Serialize, Debug)]
pub struct Same {
    groups: Vec<Twins>,
    part: bool,
}

fn grouped(list: &Listing) -> Same {
    let groups = same::groups_of(list).map(|g| Twins { size: list.entries[g.start].size, files: g.map(|i| (list.far[i].clone(), super::look::ms(list.entries[i].modified))).collect() });
    Same { groups: groups.collect(), part: list.part }
}

/// Файлы, одинаковые до последнего байта.
#[tauri::command]
pub async fn fx_same(id: u32, folder: PathBuf, app: AppHandle) -> Result<Same, String> {
    if !folder.is_dir() {
        return Err(GONE.into());
    }
    if !same::may_look(&folder) {
        return Err(crate::i18n::tr("В папках Windows и программ повторы нужны, там их не ищем", "Windows and application folders may require duplicate files, so they are excluded").into());
    }
    on_thread(id, crate::trf!("Одинаковые файлы: {}", "Duplicate files: {}", folder.display()), app, move |desk, progress, _| {
        let list = same::find(&folder, progress, |_| ());
        let answer = grouped(&list);
        if let Ok(mut twins) = desk.twins.lock() {
            *twins = Some(list);
        }
        answer
    })
    .await
}

/// Можно ли удалить эти повторы: в каждой группе должен остаться нетронутый файл,
/// и всё должно быть таким, каким сравнивалось.
pub fn may_go(list: &Listing, files: &[PathBuf]) -> Result<(), String> {
    // Удалённое и изменённое с тех пор не в счёт: оставаться должен нетронутый.
    let list = &same::without_gone(list);
    let going: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let is_going = |i: usize| going.contains(Path::new(&list.far[i]));
    let known = same::groups_of(list).flatten().filter(|i| is_going(*i)).count();
    if known != going.len() {
        return Err(crate::i18n::tr("Список повторов устарел, найдите их заново", "The duplicate list is outdated; search again").into());
    }
    if same::groups_of(list).any(|mut g| g.all(is_going)) {
        return Err(crate::i18n::tr("Хотя бы один из одинаковых файлов должен остаться", "At least one copy of each duplicate file must remain").into());
    }
    match same::changed(&same::facts(list, files)) {
        Some(path) => Err(crate::trf!("{} изменился после сравнения, найдите повторы заново", "{} has changed since comparison; search for duplicates again", path.display())),
        None => Ok(()),
    }
}

/// Метки. Читаются с диска один раз.
#[derive(Default)]
pub struct Colours(Mutex<Option<Tags>>);

impl Colours {
    fn with<T>(&self, work: impl FnOnce(&mut Tags) -> T) -> Option<T> {
        let mut kept = self.0.lock().ok()?;
        Some(work(kept.get_or_insert_with(tags::load)))
    }

    /// Номер метки каждого, начиная с единицы; 0: метки нет. Заодно запоминает,
    /// куда переехали помеченные.
    pub fn of(&self, folder: &Path, list: &Listing) -> Vec<u8> {
        self.with(|tags| {
            if tags.is_empty() {
                return Vec::new();
            }
            let there = list.entries.iter().map(|e| (folder.join(list.name(e)), e.id)).collect();
            if let Ok(Some(new)) = tags::follow(there) {
                *tags = new;
            }
            list.entries.iter().map(|e| tags.of(&folder.join(list.name(e)), e.id).map_or(0, |t| t as u8 + 1)).collect()
        })
        .unwrap_or_default()
    }

    /// Пути с этой меткой.
    pub fn named(&self, word: &str) -> Vec<PathBuf> {
        let Some(tag) = Tag::named(word) else { return Vec::new() };
        self.with(|tags| tags.with(tag).map(Path::to_path_buf).collect()).unwrap_or_default()
    }
}

/// Какие метки сейчас у кого-нибудь есть.
#[tauri::command(async)]
pub fn fx_tags(colours: State<'_, Colours>) -> Vec<&'static str> {
    colours.with(|tags| Tag::ALL.into_iter().filter(|t| tags.with(*t).next().is_some()).map(Tag::key).collect()).unwrap_or_default()
}

#[tauri::command(async)]
pub fn fx_tag(paths: Vec<PathBuf>, tag: Option<String>, colours: State<'_, Colours>) -> Result<(), String> {
    let tag = tag.map(|t| Tag::named(&t).ok_or(crate::i18n::tr("Такой метки нет", "Tag not found"))).transpose()?;
    let mut kept = colours.0.lock().map_err(|e| e.to_string())?;
    *kept = Some(tags::set(&paths, tag).map_err(|e| e.to_string())?);
    Ok(())
}

#[derive(Serialize)]
pub struct Couple {
    id: String,
    paths: [PathBuf; 2],
    /// Когда они в последний раз совпали, в секундах с 1970 года; 0: ещё никогда.
    last: u64,
}

#[tauri::command(async)]
pub fn fx_pairs() -> Result<Vec<Couple>, String> {
    let all = sync::pairs().map_err(|e| e.to_string())?;
    Ok(all.into_iter().map(|p| Couple { paths: p.sides.each_ref().map(|s| s.now().unwrap_or_else(|| s.path.clone())), id: p.id, last: p.last }).collect())
}

/// Забывает пару. Сами папки не меняются.
#[tauri::command(async)]
pub fn fx_pair_forget(id: String) -> Result<(), String> {
    let _one = one_at_a_time();
    let mut all = sync::pairs().map_err(|e| e.to_string())?;
    all.retain(|p| p.id != id);
    sync::keep_pairs(&all).map_err(|e| e.to_string())?;
    sync::forget_base(&id);
    Ok(())
}

/// Записанное о парах читает и меняет один.
fn one_at_a_time() -> Option<std::sync::MutexGuard<'static, ()>> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().ok()
}

fn is_same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Пара этих папок, и стоят ли они в ней наоборот.
fn pair_of(all: &[Pair], a: &Path, b: &Path) -> Option<(usize, bool)> {
    all.iter().enumerate().find_map(|(i, p)| {
        let [x, y] = p.sides.each_ref().map(|s| s.now());
        let (x, y) = (x?, y?);
        if is_same(&x, a) && is_same(&y, b) {
            return Some((i, false));
        }
        (is_same(&x, b) && is_same(&y, a)).then_some((i, true))
    })
}

fn look_at(roots: [&Path; 2], stop: &AtomicBool) -> Result<[Found; 2], String> {
    let now = sync::now();
    std::thread::scope(|s| {
        let other = s.spawn(|| sync::scan(roots[1], now, stop));
        let one = sync::scan(roots[0], now, stop);
        Ok([one?, other.join().map_err(|_| crate::i18n::tr("Не удалось прочитать папку", "Could not read the folder").to_string())??])
    })
}

#[derive(Serialize, Debug)]
pub struct Compared {
    /// Что изменит синхронизация. Стороны — в том порядке, в каком папки названы.
    rows: Vec<Row>,
    /// Показано не всё.
    cut: bool,
    /// Эти папки уже синхронизировались: удалённое с одной стороны уйдёт и с другой.
    known: bool,
}

const ROWS: usize = 2000;

fn compare(a: &Path, b: &Path, stop: &AtomicBool) -> Result<Compared, String> {
    if let Some(why) = sync::why_not(a, b) {
        return Err(why.into());
    }
    let all = sync::pairs().map_err(|e| e.to_string())?;
    let pair = pair_of(&all, a, b);
    let base = pair.map_or(Ok(Base::new()), |(i, _)| sync::base_of(&all[i].id)).map_err(|e| e.to_string())?;
    let turned = pair.is_some_and(|p| p.1);
    let found = look_at(if turned { [b, a] } else { [a, b] }, stop)?;
    let mut rows = sync::plan(&base, [&found[0], &found[1]]).rows();
    if turned {
        rows.iter_mut().for_each(Row::turn);
    }
    let cut = rows.len() > ROWS;
    rows.truncate(ROWS);
    Ok(Compared { rows, cut, known: !base.is_empty() })
}

#[tauri::command]
pub async fn fx_compare(id: u32, a: PathBuf, b: PathBuf, app: AppHandle) -> Result<Compared, String> {
    on_thread(id, crate::i18n::tr("Сравнение папок", "Compare folders").into(), app, move |_, progress, _| compare(&a, &b, &progress.stop)).await?
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Much {
    /// Спросить, если с одной стороны пропало подозрительно много.
    Ask,
    /// Так и надо: убрать и с другой.
    Go,
    /// Это ошибка: вернуть пропавшее.
    Back,
}

#[derive(Serialize, Default, Debug)]
pub struct Synced {
    /// Ничего не сделано: столько файлов пропало с одной стороны.
    ask: Option<usize>,
    came: [usize; 2],
    went: [usize; 2],
    both: usize,
    /// Имя и почему не вышло.
    troubles: Vec<(String, String)>,
    more: usize,
    /// Что-то менялось на ходу: стоит повторить.
    again: bool,
    stopped: bool,
}

fn make_same(a: &Path, b: &Path, much: Much, progress: &Progress) -> Result<Synced, String> {
    let _one = one_at_a_time();
    if let Some(why) = sync::why_not(a, b) {
        return Err(why.into());
    }
    let words = |e: std::io::Error| e.to_string();
    let mut all = sync::pairs().map_err(words)?;
    let (at, turned) = match pair_of(&all, a, b) {
        Some(p) => p,
        None => {
            let others: Vec<[PathBuf; 2]> = all.iter().map(|p| p.sides.each_ref().map(|s| s.path.clone())).collect();
            if let Some(why) = sync::why_not_beside(a, b, &others) {
                return Err(why.into());
            }
            all.push(Pair::new(a, b).ok_or(crate::i18n::tr("Одной из папок нет на месте", "One of the folders is missing"))?);
            // Сначала пара, потом дело: прерванное продолжится с того же места.
            sync::keep_pairs(&all).map_err(words)?;
            (all.len() - 1, false)
        }
    };
    let pair = all[at].clone();
    let sides = pair.sides.each_ref().map(|s| s.now());
    let [Some(x), Some(y)] = &sides else { return Err(crate::i18n::tr("Одной из папок нет на месте", "One of the folders is missing").into()) };
    let roots = [x.as_path(), y.as_path()];
    let found = look_at(roots, &progress.stop)?;
    // Диск вынули, пока смотрели: увиденное — только часть.
    if pair.sides.each_ref().map(|s| s.now()) != sides {
        return Err(crate::i18n::tr("Одной из папок нет на месте", "One of the folders is missing").into());
    }
    let mut base = sync::base_of(&pair.id).map_err(words)?;
    let mut plan = sync::plan(&base, [&found[0], &found[1]]);
    if let Some((_, files, _)) = sync::is_much(&plan, &base, &sync::Going::new()) {
        match much {
            Much::Ask => return Ok(Synced { ask: Some(files), ..Default::default() }),
            Much::Go => {}
            Much::Back => {
                let mut left = sync::Going::new();
                while let Some((_, _, going)) = sync::is_much(&plan, &base, &left) {
                    sync::bring_back(&going, &mut base);
                    left.extend(going);
                    plan = sync::plan(&base, [&found[0], &found[1]]);
                }
            }
        }
    }
    let mut unsaved = None;
    let out = sync::carry_out(roots, plan, &found, &mut base, progress, |b| {
        if let Err(e) = sync::keep_base(&pair.id, b) {
            unsaved = Some(e.to_string());
        }
    });
    if let Some(why) = unsaved {
        return Err(why);
    }
    if out.troubles.is_empty() && !out.again && !out.stopped {
        all[at].last = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        sync::keep_pairs(&all).map_err(words)?;
    }
    let turn = |mut two: [usize; 2]| {
        if turned {
            two.reverse();
        }
        two
    };
    const SHOWN: usize = 50;
    let more = out.troubles.len().saturating_sub(SHOWN);
    Ok(Synced { ask: None, came: turn(out.came), went: turn(out.went), both: out.both, troubles: out.troubles.into_iter().take(SHOWN).collect(), more, again: out.again, stopped: out.stopped })
}

#[tauri::command]
pub async fn fx_sync(id: u32, a: PathBuf, b: PathBuf, much: Much, app: AppHandle) -> Result<Synced, String> {
    on_thread(id, crate::i18n::tr("Синхронизация папок", "Folder synchronization").into(), app, move |_: &Desk, progress, _| make_same(&a, &b, much, progress)).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// Рядом с `target`, а не во временной папке: та лежит в AppData, куда синхронизация не ходит.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("tools {name} {}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        fn write(&self, name: &str, text: &[u8], ago: u64) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(ago)).unwrap();
        }

        fn text(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(name)).ok()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn one_of_the_same_always_stays() {
        let dir = Temp::new("same");
        for n in ["а.bin", "б.bin", "в.bin"] {
            dir.write(n, &vec![7; 200_000], 60);
        }
        let list = same::find(&dir.0, &Progress::default(), |_| ());
        assert_eq!(grouped(&list).groups[0].files.len(), 3);
        let at = |n: &str| dir.0.join(n);
        assert!(may_go(&list, &[at("а.bin"), at("б.bin")]).is_ok());
        assert!(may_go(&list, &[at("а.bin"), at("б.bin"), at("в.bin")]).is_err(), "все сразу нельзя");
        assert!(may_go(&list, &[at("чужой.bin")]).is_err());
        dir.write("в.bin", &vec![8; 200_000], 10);
        assert!(may_go(&list, &[at("в.bin")]).is_err() && may_go(&list, &[at("а.bin"), at("б.bin")]).is_err(), "третий уже другой");
        assert!(may_go(&list, &[at("а.bin")]).is_ok());
        std::fs::remove_file(at("а.bin")).unwrap();
        assert!(may_go(&list, &[at("б.bin")]).is_err(), "теперь он один такой");
    }

    #[test]
    fn two_folders_become_the_same_and_nothing_is_lost() {
        let dir = Temp::new("sync");
        let [a, b] = ["левая", "правая"].map(|n| dir.0.join(n));
        for i in 0..4 {
            dir.write(&format!("левая/{i}.txt"), b"1", 100);
        }
        dir.write("правая/своё.txt", b"2", 100);
        let go = |x: &Path, y: &Path, much| make_same(x, y, much, &Progress::default()).unwrap();
        let before = compare(&a, &b, &AtomicBool::new(false)).unwrap();
        assert_eq!((before.rows.len(), before.known, dir.text("правая/0.txt")), (5, false, None), "сравнение ничего не меняет");
        let out = go(&a, &b, Much::Ask);
        assert_eq!((out.came, out.went), ([1, 4], [0, 0]), "{out:?}");
        // Удалённое слева уходит справа, но не пропадает; папки названы наоборот.
        std::fs::remove_file(a.join("0.txt")).unwrap();
        let there = compare(&b, &a, &AtomicBool::new(false)).unwrap();
        assert!(there.known && there.rows.len() == 1, "{there:?}");
        assert_eq!(go(&b, &a, Much::Ask).went, [1, 0]);
        assert_eq!(dir.text("правая/0.txt"), None);
        // Слева пропало всё: сначала вопрос, а потом возврат.
        for n in ["1.txt", "2.txt", "3.txt", "своё.txt"] {
            std::fs::remove_file(a.join(n)).unwrap();
        }
        assert_eq!(go(&a, &b, Much::Ask).ask, Some(4));
        assert_eq!(dir.text("правая/своё.txt").as_deref(), Some("2"));
        assert_eq!(go(&a, &b, Much::Back).came, [4, 0]);
        assert_eq!(dir.text("левая/своё.txt").as_deref(), Some("2"));
        assert!(make_same(&a, &a, Much::Ask, &Progress::default()).is_err());
        let id = fx_pairs().unwrap().into_iter().find(|p| p.paths[0] == a).unwrap().id;
        fx_pair_forget(id).unwrap();
        assert!(!fx_pairs().unwrap().iter().any(|p| p.paths[0] == a) && a.join("1.txt").exists());
    }
}
