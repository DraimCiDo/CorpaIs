//! Что окно «Файлы» меняет: копирует, переносит, переименовывает, удаляет,
//! упаковывает. Почти всё можно отменить; то, что пропало бы насовсем, без
//! согласия человека не делается.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pixelr::files::folder::Listing;
use pixelr::files::archive::{self, Kind, Level, Progress};
use pixelr::files::ops::{self, Done, Op, Undo};
use pixelr::files::{bin, copy, rename};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::LABEL;

#[derive(Deserialize, Debug)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Act {
    Copy { files: Vec<PathBuf>, to: PathBuf },
    Move { files: Vec<PathBuf>, to: PathBuf },
    /// В корзину, а где её нет — насовсем, но только с согласия.
    Remove { files: Vec<PathBuf> },
    /// Лишние из одинаковых: сначала проверяется, что один из них останется.
    Twins { files: Vec<PathBuf> },
    /// Насовсем.
    Erase { files: Vec<PathBuf> },
    Rename { names: Vec<(PathBuf, String)> },
    Folder { dir: PathBuf, name: String },
    File { dir: PathBuf, name: String },
    Pack { files: Vec<PathBuf>, dir: PathBuf, stem: String, kind: String, level: String, password: Option<String> },
    Unpack { archive: PathBuf, dir: PathBuf, password: Option<String> },
    Undo,
    Redo,
}

#[derive(Serialize, Default, Debug)]
pub struct Outcome {
    /// Сначала нужно согласие: вопрос человеку. Ничего ещё не сделано.
    ask: Option<String>,
    /// Не вышло с частью.
    trouble: Option<String>,
    /// Архиву нужен пароль.
    locked: bool,
    /// Что появилось: окно это выделит.
    made: Vec<PathBuf>,
    /// Что отменят и вернут следующие нажатия.
    undo: Option<String>,
    redo: Option<String>,
}

type Step = (String, Undo);

#[derive(Default)]
pub struct Desk {
    undo: Mutex<Vec<Step>>,
    redo: Mutex<Vec<Step>>,
    jobs: Mutex<HashMap<u32, Arc<Progress>>>,
    /// Найденные в последний раз одинаковые файлы.
    pub twins: Mutex<Option<Listing>>,
}

/// Дальше в прошлое не отменяют.
const STEPS: usize = 50;

fn push(steps: &Mutex<Vec<Step>>, step: Step) {
    if let Ok(mut steps) = steps.lock() {
        steps.push(step);
        let extra = steps.len().saturating_sub(STEPS);
        steps.drain(..extra);
    }
}

fn last(steps: &Mutex<Vec<Step>>) -> Option<String> {
    steps.lock().ok()?.last().map(|s| s.0.clone())
}

#[derive(Serialize, Clone)]
struct Job {
    id: u32,
    title: String,
    /// 0..1; None: конец.
    part: Option<f32>,
}

/// Что отмена унесёт в корзину.
fn thrown(undo: &Undo) -> Vec<PathBuf> {
    match undo {
        Undo::Remove(files) => files.iter().filter(|f| f.symlink_metadata().is_ok()).cloned().collect(),
        Undo::Rebin(files) => files.iter().map(|f| f.0.clone()).collect(),
        Undo::Both(a, b) => [thrown(a), thrown(b)].concat(),
        _ => Vec::new(),
    }
}

fn named(files: &[PathBuf]) -> String {
    match files {
        [one] => format!("«{}»", one.file_name().unwrap_or(one.as_os_str()).to_string_lossy()),
        all => pixelr::words::count_local(all.len() as u64, "объект", "объекта", "объектов", "item", "items"),
    }
}

pub fn for_good(files: &[PathBuf]) -> String {
    crate::trf!("Удалить {} насовсем?", "Permanently delete {}?", named(files))
}

fn title(act: &Act) -> String {
    match act {
        Act::Copy { files, .. } => crate::trf!("Копирование: {}", "Copying: {}", named(files)),
        Act::Move { files, .. } => crate::trf!("Перенос: {}", "Moving: {}", named(files)),
        Act::Remove { files } | Act::Twins { files } | Act::Erase { files } => crate::trf!("Удаление: {}", "Deleting: {}", named(files)),
        Act::Rename { names } => crate::trf!("Переименование: {}", "Renaming: {}", named(&names.iter().map(|n| n.0.clone()).collect::<Vec<_>>())),
        Act::Folder { name, .. } => crate::trf!("Новая папка: «{name}»", "New folder: “{name}”"),
        Act::File { name, .. } => crate::trf!("Новый файл: «{name}»", "New file: “{name}”"),
        Act::Pack { stem, .. } => crate::trf!("Упаковка: «{stem}»", "Packing: “{stem}”"),
        Act::Unpack { archive, .. } => crate::trf!("Распаковка: {}", "Extracting: {}", named(std::slice::from_ref(archive))),
        Act::Undo => crate::i18n::tr("Отмена", "Undo").into(),
        Act::Redo => crate::i18n::tr("Возврат", "Redo").into(),
    }
}

enum Fault {
    Ask(String),
    Locked(String),
    Text(String),
}

impl From<windows::core::Error> for Fault {
    fn from(e: windows::core::Error) -> Self {
        Fault::Text(e.message())
    }
}

impl From<archive::Fail> for Fault {
    fn from(e: archive::Fail) -> Self {
        match e {
            archive::Fail::NeedsPassword | archive::Fail::WrongPassword => Fault::Locked(e.words()),
            // Остановил сам человек.
            other => Fault::Text(other.words()),
        }
    }
}

fn checked(name: &str) -> Result<(), Fault> {
    ops::bad_name(name).map_or(Ok(()), |why| Err(Fault::Text(why.into())))
}

fn not_into_itself(files: &[PathBuf], to: &Path) -> Result<(), Fault> {
    let small = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let inside = files.iter().find(|f| small(to).starts_with(small(f)));
    inside.map_or(Ok(()), |f| Err(Fault::Text(crate::trf!("Папку {} нельзя положить в неё саму", "Cannot place folder {} inside itself", named(std::slice::from_ref(f))))))
}

/// Окно, которому принадлежат вопросы самой Windows.
pub type Owner = Option<isize>;

/// Кроме отмены и возврата: у них свои списки.
fn perform(act: &Act, sure: bool, owner: Owner, progress: &Progress) -> Result<Done, Fault> {
    let run = |op: &Op| ops::remove(op, owner.map(pixelr::window), progress, |_| {}).map_err(|e| Fault::Text(e.message()));
    let made = |path: PathBuf| Done { whole: true, undo: Some(Undo::Remove(vec![path])), trouble: None };
    match act {
        Act::Copy { files, to } => {
            not_into_itself(files, to)?;
            // Много мелких файлов — своим ходом, остальное и все вопросы — силами Windows.
            if let Some(done) = copy::plan(files, to).and_then(|plan| copy::run(&plan, progress)) {
                return Ok(done);
            }
            run(&Op::Copy { files: files.clone(), to: to.clone() })
        }
        Act::Move { files, to } => {
            not_into_itself(files, to)?;
            let files: Vec<PathBuf> = files.iter().filter(|f| f.parent() != Some(to)).cloned().collect();
            if files.is_empty() {
                return Ok(Done { whole: true, undo: None, trouble: None });
            }
            run(&Op::Move { files, to: to.clone() })
        }
        Act::Remove { files } | Act::Twins { files } if bin::loses(files, &progress.stop) => {
            if !sure {
                return Err(Fault::Ask(crate::trf!("{} Корзины для этого диска нет, она выключена или мала: вернуть будет нельзя.", "{} The recycle bin for this drive is unavailable, disabled, or too small: deletion cannot be undone.", for_good(files))));
            }
            run(&Op::Delete(files.clone()))
        }
        Act::Remove { files } | Act::Twins { files } => run(&Op::Recycle(files.clone())),
        Act::Erase { files } if !sure => Err(Fault::Ask(crate::trf!("{} Вернуть будет нельзя.", "{} This cannot be undone.", for_good(files)))),
        Act::Erase { files } => run(&Op::Delete(files.clone())),
        Act::Rename { names } => {
            names.iter().try_for_each(|(_, name)| checked(name))?;
            run(&Op::Rename(names.clone()))
        }
        Act::Folder { dir, name } => {
            checked(name)?;
            if dir.join(name).symlink_metadata().is_ok() {
                return Err(Fault::Text(crate::trf!("«{name}» здесь уже есть", "“{name}” already exists here")));
            }
            run(&Op::NewFolder { dir: dir.clone(), name: name.clone() })
        }
        Act::File { dir, name } => {
            checked(name)?;
            run(&Op::NewFile { dir: dir.clone(), name: name.clone() })
        }
        Act::Pack { files, dir, stem, kind, level, password } => {
            checked(stem)?;
            let kind = match kind.as_str() {
                "zip" => Kind::Zip,
                "7z" => Kind::SevenZ,
                _ => return Err(Fault::Text(crate::i18n::tr("Неизвестный вид архива", "Unknown archive type").into())),
            };
            let level = match level.as_str() {
                "store" => Level::Store,
                "fast" => Level::Fast,
                "best" => Level::Best,
                _ => Level::Normal,
            };
            let plan = archive::Plan { level, password: password.clone().filter(|p| !p.is_empty()), ..archive::Plan::new(stem, kind) };
            Ok(made(archive::pack(files, dir, &plan, progress)?))
        }
        Act::Unpack { archive, dir, password } => Ok(made(archive::unpack(archive, dir, None, password.as_deref().filter(|p| !p.is_empty()), progress)?)),
        Act::Undo | Act::Redo => Err(Fault::Text(crate::i18n::tr("Неизвестное действие", "Unknown action").into())),
    }
}

/// Отменяет последнее или возвращает отменённое. То, что при этом появилось,
/// ложится в соседний список.
fn step_back(desk: &Desk, redo: bool, sure: bool, owner: Owner, progress: &Progress) -> Result<Done, Fault> {
    let (from, to) = if redo { (&desk.redo, &desk.undo) } else { (&desk.undo, &desk.redo) };
    let Some((title, undo)) = from.lock().ok().and_then(|mut s| s.pop()) else {
        return Err(Fault::Text(if redo { crate::i18n::tr("Возвращать нечего", "Nothing to redo") } else { crate::i18n::tr("Отменять нечего", "Nothing to undo") }.into()));
    };
    let gone = thrown(&undo);
    let lost = !gone.is_empty() && bin::loses(&gone, &progress.stop);
    if lost && !sure {
        push(from, (title, undo));
        return Err(Fault::Ask(crate::trf!("{} Корзины здесь нет: вернуть будет нельзя.", "{} There is no recycle bin here: deletion cannot be undone.", for_good(&gone))));
    }
    let op = match &undo {
        Undo::Remove(_) if lost => Op::Delete(gone),
        _ if redo => Op::Again(undo.clone()),
        _ => Op::Back(undo.clone()),
    };
    match ops::remove(&op, owner.map(pixelr::window), progress, |_| {}) {
        Ok(done) => {
            if let Some(back) = done.undo.clone() {
                push(to, (title, back));
            }
            Ok(done)
        }
        Err(e) => {
            push(from, (title, undo));
            Err(Fault::Text(e.message()))
        }
    }
}

fn all_of(desk: &Desk, act: &Act, sure: bool, owner: Owner, progress: &Progress) -> Result<Outcome, String> {
    if let Act::Twins { files } = act {
        let twins = desk.twins.lock().map_err(|e| e.to_string())?;
        super::tools::may_go(twins.as_ref().ok_or(crate::i18n::tr("Сначала найдите одинаковые файлы", "Find duplicate files first"))?, files)?;
    }
    let done = match act {
        Act::Undo => step_back(desk, false, sure, owner, progress),
        Act::Redo => step_back(desk, true, sure, owner, progress),
        _ => perform(act, sure, owner, progress),
    };
    let mut outcome = Outcome::default();
    match done {
        Ok(done) => {
            outcome.trouble = done.trouble;
            outcome.made = match &done.undo {
                Some(Undo::Remove(files)) => files.clone(),
                Some(Undo::MoveBack(all)) => all.iter().map(|(now, _)| now.clone()).collect(),
                _ => Vec::new(),
            };
            if let (Some(undo), false) = (done.undo, matches!(act, Act::Undo | Act::Redo)) {
                push(&desk.undo, (title(act), undo));
                // После нового дела прежнее отменённое уже не вернуть.
                if let Ok(mut redo) = desk.redo.lock() {
                    redo.clear();
                }
            }
        }
        Err(Fault::Ask(question)) => outcome.ask = Some(question),
        Err(Fault::Locked(why)) => (outcome.locked, outcome.trouble) = (true, Some(why)),
        Err(Fault::Text(why)) => return Err(why),
    }
    (outcome.undo, outcome.redo) = (last(&desk.undo), last(&desk.redo));
    Ok(outcome)
}

/// Как часто окно узнаёт, сколько сделано.
const TICK: Duration = Duration::from_millis(200);

/// Своим потоком: копирование может идти часами, а движок Windows показывает из него свои
/// окна. Пока идёт, окно узнаёт о ходе событием `fx-job` и может остановить.
pub async fn on_thread<T: Send + 'static>(id: u32, title: String, app: AppHandle, work: impl FnOnce(&Desk, &Progress, Owner) -> T + Send + 'static) -> Result<T, String> {
    let owner = app.get_webview_window(LABEL).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
    let (tell, told) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let desk = app.state::<Desk>();
        let progress = Arc::new(Progress::default());
        if let Ok(mut jobs) = desk.jobs.lock() {
            jobs.insert(id, progress.clone());
        }
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let over = AtomicBool::new(false);
        let say = |part| drop(app.emit_to(LABEL, "fx-job", Job { id, title: title.clone(), part }));
        let answer = std::thread::scope(|s| {
            let ticker = s.spawn(|| loop {
                std::thread::park_timeout(TICK);
                if over.load(Ordering::Relaxed) {
                    return;
                }
                say(Some(progress.part()));
            });
            let answer = work(&desk, &progress, owner);
            over.store(true, Ordering::Relaxed);
            ticker.thread().unpark();
            answer
        });
        say(None);
        if com {
            unsafe { CoUninitialize() };
        }
        if let Ok(mut jobs) = desk.jobs.lock() {
            jobs.remove(&id);
        }
        let _ = tell.send(answer);
    });
    told.await.map_err(|_| crate::i18n::tr("Действие прервалось", "The operation was interrupted").to_string())
}

#[tauri::command]
pub async fn fx_act(id: u32, act: Act, sure: bool, app: AppHandle) -> Result<Outcome, String> {
    on_thread(id, title(&act), app, move |desk, progress, owner| all_of(desk, &act, sure, owner, progress)).await?
}

#[tauri::command]
pub fn fx_stop(id: u32, desk: State<'_, Desk>) {
    if let Some(progress) = desk.jobs.lock().ok().and_then(|jobs| jobs.get(&id).cloned()) {
        progress.stop.store(true, Ordering::Relaxed);
    }
}

/// Новые имена по образцу: `#` — номер, `*` — старое имя, `было > стало`.
#[tauri::command]
pub fn fx_names(names: Vec<String>, pattern: String, taken: HashSet<String>) -> Result<Vec<String>, String> {
    rename::renamed(&names, &pattern, &taken)
}

/// Свойства файла и «Открыть с помощью» — окна самой Windows.
#[tauri::command(async)]
pub fn fx_shell(path: String, verb: String) -> Result<(), String> {
    if !["properties", "openas"].contains(&verb.as_str()) {
        return Err(crate::i18n::tr("Неизвестное действие", "Unknown action").into());
    }
    let (file, verb) = (HSTRING::from(path), HSTRING::from(verb));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteExW(&mut info).map_err(|e| e.message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("corpais-act-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // Временная папка бывает записана коротким именем, а Windows отвечает полным.
            let dir = PathBuf::from(dir.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
            unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
            Temp(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, name).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn go(desk: &Desk, act: Act, sure: bool) -> Result<Outcome, String> {
        all_of(desk, &act, sure, None, &Progress::default())
    }

    #[test]
    fn nothing_is_lost_without_consent() {
        let (dir, desk) = (Temp::new("consent"), Desk::default());
        let file = dir.file("нужный.txt");
        let asked = go(&desk, Act::Erase { files: vec![file.clone()] }, false).unwrap();
        assert!(asked.ask.unwrap().contains("«нужный.txt» насовсем") && file.exists() && asked.undo.is_none());
        // Где корзины нет, обычное удаление спрашивает так же.
        if bin::loses(std::slice::from_ref(&file), &AtomicBool::new(false)) {
            assert!(go(&desk, Act::Remove { files: vec![file.clone()] }, false).unwrap().ask.is_some() && file.exists());
        }
        assert!(go(&desk, Act::Erase { files: vec![file.clone()] }, true).unwrap().ask.is_none());
        assert!(!file.exists());
    }

    #[test]
    fn a_move_and_a_rename_are_undone_and_done_again() {
        let (dir, desk) = (Temp::new("undo"), Desk::default());
        let (file, to) = (dir.file("а.txt"), dir.0.join("куда"));
        go(&desk, Act::Folder { dir: dir.0.clone(), name: "куда".into() }, false).unwrap();
        let moved = go(&desk, Act::Move { files: vec![file.clone()], to: to.clone() }, false).unwrap();
        assert_eq!((moved.made, moved.undo.as_deref()), (vec![to.join("а.txt")], Some("Перенос: «а.txt»")));
        go(&desk, Act::Rename { names: vec![(to.join("а.txt"), "б.txt".into())] }, false).unwrap();
        assert!(to.join("б.txt").exists());
        go(&desk, Act::Undo, false).unwrap();
        let back = go(&desk, Act::Undo, false).unwrap();
        assert!(file.exists() && !to.join("б.txt").exists());
        assert_eq!((back.undo.as_deref(), back.redo.as_deref()), (Some("Новая папка: «куда»"), Some("Перенос: «а.txt»")));
        go(&desk, Act::Redo, false).unwrap();
        let again = go(&desk, Act::Redo, false).unwrap();
        assert!(to.join("б.txt").exists() && again.redo.is_none());
        // Новое дело закрывает дорогу к возврату.
        go(&desk, Act::Undo, false).unwrap();
        assert!(go(&desk, Act::File { dir: dir.0.clone(), name: "в.txt".into() }, false).unwrap().redo.is_none());
    }

    #[test]
    fn a_folder_never_goes_into_itself_and_names_are_checked() {
        let (dir, desk) = (Temp::new("checks"), Desk::default());
        let top = dir.0.join("Папка");
        std::fs::create_dir_all(top.join("внутри")).unwrap();
        for act in [
            Act::Move { files: vec![top.clone()], to: top.join("внутри") },
            Act::Copy { files: vec![top.clone()], to: dir.0.join("папка") },
            Act::Folder { dir: dir.0.clone(), name: "a:b".into() },
            Act::Folder { dir: dir.0.clone(), name: "Папка".into() },
            Act::Undo,
        ] {
            let what = format!("{act:?}");
            assert!(go(&desk, act, false).is_err(), "{what}");
        }
        assert!(top.join("внутри").exists());
    }

    #[test]
    fn an_archive_with_a_password_asks_for_it() {
        let (dir, desk) = (Temp::new("archive"), Desk::default());
        let file = dir.file("тайна.txt");
        for kind in ["zip", "7z"] {
            let pack = Act::Pack { files: vec![file.clone()], dir: dir.0.clone(), stem: format!("архив {kind}"), kind: kind.into(), level: "normal".into(), password: Some("ключ".into()) };
            let made = go(&desk, pack, false).unwrap().made.remove(0);
            let to = dir.0.join(format!("вышло {kind}"));
            std::fs::create_dir(&to).unwrap();
            let open = |password: Option<&str>| go(&desk, Act::Unpack { archive: made.clone(), dir: to.clone(), password: password.map(Into::into) }, false).unwrap();
            assert!(open(None).locked && open(Some("не тот")).locked);
            let out = open(Some("ключ"));
            assert_eq!((out.locked, out.made), (false, vec![to.join("тайна.txt")]), "{kind}");
            assert_eq!(std::fs::read_to_string(to.join("тайна.txt")).unwrap(), "тайна.txt");
        }
    }
}
