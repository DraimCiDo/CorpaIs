//! Передача файлов через интернет напрямую между двумя компьютерами с CorpaIs.
//! Начатое живёт здесь, а не в окне: его можно закрыть, и передача не прервётся.
//! Оборванное продолжается с того же места (`pixelr::files::unfinished`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use pixelr::files::archive::{Fail, Progress};
use pixelr::files::away::{self, Code, News, Offer, Pace};
use pixelr::files::unfinished::{self, Book, Note};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::LABEL;

#[derive(Default)]
pub struct Ways {
    list: Mutex<Vec<Way>>,
    last: AtomicU32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Stage {
    /// Готовится или ищет другой компьютер.
    Starts,
    /// Код можно отдавать: ждём, пока за файлами придут.
    Waits,
    Goes,
    /// Сверяет то, что пришло в прошлый раз.
    Looks,
    /// Связь прервалась, пробует снова.
    Line,
    Done,
    Failed,
}

impl Stage {
    fn is_over(self) -> bool {
        matches!(self, Stage::Done | Stage::Failed)
    }
}

struct Way {
    id: u32,
    sends: bool,
    name: String,
    code: Code,
    stage: Stage,
    straight: Option<bool>,
    trouble: Option<String>,
    made: Vec<PathBuf>,
    progress: Arc<Progress>,
    pace: Pace,
    offer: Option<Offer>,
}

impl Way {
    fn hears(&mut self, news: News) {
        match news {
            News::Ready(..) => self.stage = if self.sends { Stage::Waits } else { Stage::Goes },
            News::Here { straight } => (self.stage, self.straight) = (Stage::Goes, Some(straight)),
            News::Gone => (self.stage, self.straight) = (if self.sends { Stage::Waits } else { Stage::Line }, None),
            News::Looks(on) => self.stage = if on { Stage::Looks } else { Stage::Goes },
            News::Taken => self.stage = Stage::Done,
            News::Trouble(why) => self.trouble = Some(why),
            // Сама собой раздача кончается только от беды.
            News::Ended if !self.stage.is_over() => self.stage = Stage::Failed,
            News::Ended => {}
        }
        if self.stage == Stage::Goes {
            self.trouble = None;
        }
    }
}

#[derive(Serialize)]
pub struct Shown {
    id: u32,
    sends: bool,
    name: String,
    /// Только у раздачи: действует, пока её не уберут.
    code: Option<String>,
    stage: Stage,
    /// Напрямую или через посредника.
    straight: Option<bool>,
    done: u64,
    total: u64,
    /// Байтов в секунду и секунд до конца.
    speed: Option<u64>,
    left: Option<u64>,
    /// Сколько человек забирает прямо сейчас.
    people: usize,
    trouble: Option<String>,
    made: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct Rest {
    /// Строкой: в числах JavaScript оно не уместится.
    id: String,
    sends: bool,
    name: String,
    percent: u64,
}

#[derive(Serialize)]
pub struct Table {
    ways: Vec<Shown>,
    rest: Vec<Rest>,
    /// Куда класть полученное.
    into: Option<PathBuf>,
}

impl Ways {
    fn list(&self) -> MutexGuard<'_, Vec<Way>> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Этот код уже в деле.
    fn is_on(&self, sends: bool, code: &Code) -> bool {
        self.list().iter().any(|w| w.sends == sends && !w.stage.is_over() && w.code == *code)
    }

    /// `false`: её уже убрали.
    fn change(&self, id: u32, how: impl FnOnce(&mut Way)) -> bool {
        self.list().iter_mut().find(|w| w.id == id).map(how).is_some()
    }
}

fn told(why: &Fail) -> String {
    match why {
        Fail::Escapes => crate::i18n::tr("Другой компьютер прислал опасные имена файлов", "The other computer sent unsafe file names").into(),
        other => other.words(),
    }
}

fn many(name: &str, more: usize) -> String {
    if more == 0 { name.into() } else { crate::trf!("{name} и ещё {more}", "{name} and {more} more") }
}

fn hear(app: &AppHandle, id: u32, news: News) {
    app.state::<Ways>().change(id, |w| w.hears(news));
    let _ = app.emit_to(LABEL, "fx-away", id);
}

#[tauri::command(async)]
pub fn fx_away(app: AppHandle, ways: State<'_, Ways>) -> Table {
    // Лежит на диске, и диск может отвечать долго: не под замком.
    let notes = Book::own().all();
    let mut list = ways.list();
    let rest = notes
        .iter()
        .filter(|n| !list.iter().any(|w| w.sends == n.sends && !w.stage.is_over() && n.code().as_ref() == Some(&w.code)))
        .map(|n| Rest { id: n.id.to_string(), sends: n.sends, name: many(&n.name, n.more), percent: n.percent() })
        .collect();
    let shown = |w: &mut Way| {
        let (done, total) = (w.progress.done.load(Ordering::Relaxed), w.progress.total.load(Ordering::Relaxed));
        let goes = w.stage == Stage::Goes;
        if goes {
            w.pace.see(Instant::now(), done);
        }
        Shown {
            id: w.id,
            sends: w.sends,
            name: w.name.clone(),
            code: (w.sends && w.stage != Stage::Failed).then(|| w.code.text()),
            stage: w.stage,
            straight: w.straight,
            done,
            total,
            speed: w.pace.speed().filter(|_| goes),
            left: w.pace.left(total).filter(|_| goes),
            people: w.offer.as_ref().map_or(0, |o| o.seen().iter().filter(|s| s.is_there && !s.has_all).count()),
            trouble: w.trouble.clone(),
            made: w.made.clone(),
        }
    };
    let ways = list.iter_mut().map(shown).collect();
    drop(list);
    Table { ways, rest, into: away::kept_place().or_else(|| app.path().download_dir().ok()) }
}

fn send(app: &AppHandle, files: Vec<PathBuf>, was: Option<&Note>) -> Result<(), String> {
    let ways = app.state::<Ways>();
    let id = ways.last.fetch_add(1, Ordering::Relaxed) + 1;
    let first = files.first().ok_or(crate::i18n::tr("Нечего передавать", "Nothing to transfer"))?;
    let name = first.file_name().unwrap_or(first.as_os_str()).to_string_lossy();
    let (name, book, hears) = (many(&name, files.len() - 1), Book::own(), app.clone());
    // Новости могут прийти раньше, чем раздача попадёт в список: пусть подождут.
    let mut list = ways.list();
    let tell = move |news| hear(&hears, id, news);
    let offer = match was {
        Some(note) => away::offer_again(&book, note, tell),
        None => away::offer(&book, files, tell),
    };
    let offer = offer.map_err(|e| e.to_string())?;
    list.push(Way { id, sends: true, name, code: offer.code.clone(), stage: Stage::Starts, straight: None, trouble: None, made: Vec::new(), progress: offer.progress.clone(), pace: Pace::default(), offer: Some(offer) });
    drop(list);
    let _ = app.emit_to(LABEL, "fx-away", id);
    Ok(())
}

/// Раздаёт эти файлы тому, у кого будет код.
#[tauri::command(async)]
pub fn fx_away_send(files: Vec<PathBuf>, app: AppHandle, ways: State<'_, Ways>) -> Result<(), String> {
    let notes = Book::own().all();
    // Те же файлы после обрыва: и код пусть будет прежним.
    let was = unfinished::sent_before(&notes, &files);
    if was.and_then(Note::code).is_some_and(|code| ways.is_on(true, &code)) {
        return Err(crate::i18n::tr("Эти файлы уже передаются", "These files are already being transferred").into());
    }
    send(&app, files, was)
}

fn receive(app: &AppHandle, code: Code, into: PathBuf, was: Option<Note>) -> Result<(), String> {
    let ways = app.state::<Ways>();
    if ways.is_on(false, &code) {
        return Err(crate::i18n::tr("По этому коду уже идёт приём", "A transfer using this code is already being received").into());
    }
    if ways.is_on(true, &code) {
        return Err(crate::i18n::tr("Это ваш собственный код: его вводят на другом компьютере", "This is your own code: enter it on the other computer").into());
    }
    let id = ways.last.fetch_add(1, Ordering::Relaxed) + 1;
    let progress = Arc::new(Progress::default());
    let name = was.as_ref().map_or_else(|| crate::i18n::tr("Файлы по коду", "Files by code").into(), |n| many(&n.name, n.more));
    ways.list().push(Way { id, sends: false, name, code: code.clone(), stage: Stage::Starts, straight: None, trouble: None, made: Vec::new(), progress: progress.clone(), pace: Pace::default(), offer: None });
    let app = app.clone();
    std::thread::spawn(move || {
        let (book, hears) = (Book::own(), app.clone());
        let tell = move |news| hear(&hears, id, news);
        let done = match &was {
            Some(note) => away::fetch_again(&book, note, &progress, tell),
            None => away::fetch(&book, &code, &into, &progress, tell),
        };
        app.state::<Ways>().change(id, |w| match done {
            Ok(made) => {
                if let Some(first) = made.first() {
                    w.name = many(&first.file_name().unwrap_or(first.as_os_str()).to_string_lossy(), made.len() - 1);
                }
                (w.stage, w.trouble, w.made) = (Stage::Done, None, made);
            }
            Err(why) => (w.stage, w.trouble) = (Stage::Failed, Some(told(&why))),
        });
        let _ = app.emit_to(LABEL, "fx-away", id);
    });
    Ok(())
}

/// Забирает по коду в папку `into`.
#[tauri::command(async)]
pub fn fx_away_get(code: String, into: PathBuf, app: AppHandle) -> Result<(), String> {
    let code = Code::read(&code).ok_or(crate::i18n::tr("В коде 16 букв и цифр, например 7K2M-9QXD-4TRB-HW3E", "A code contains 16 letters and digits, e.g. 7K2M-9QXD-4TRB-HW3E"))?;
    if !into.is_absolute() || !into.is_dir() {
        return Err(crate::i18n::tr("Такой папки на этом компьютере нет", "This folder does not exist on this computer").into());
    }
    if let Err(e) = away::keep_place(&into) {
        eprintln!("папка для полученного не запомнилась: {e}");
    }
    let notes = Book::own().all();
    let was = unfinished::begun_before(&notes, &code, &into).cloned();
    receive(&app, code, into, was)
}

fn note(id: &str) -> Result<Note, String> {
    Book::own().all().into_iter().find(|n| n.id.to_string() == id).ok_or_else(|| crate::i18n::tr("Продолжать уже нечего", "Nothing to resume").into())
}

/// Продолжает оборванное.
#[tauri::command(async)]
pub fn fx_away_again(id: String, app: AppHandle, ways: State<'_, Ways>) -> Result<(), String> {
    let note = note(&id)?;
    let code = note.code().ok_or(crate::i18n::tr("Код больше не прочитать", "The code can no longer be read"))?;
    if !note.sends {
        return receive(&app, code, note.into.clone(), Some(note));
    }
    if ways.is_on(true, &code) {
        return Err(crate::i18n::tr("Эти файлы уже передаются", "These files are already being transferred").into());
    }
    send(&app, note.files.clone(), Some(&note))
}

/// Оборванное больше не нужно: пришедшая часть удаляется, код перестаёт действовать.
#[tauri::command(async)]
pub fn fx_away_forget(id: String, ways: State<'_, Ways>) -> Result<(), String> {
    let note = note(&id)?;
    if note.code().is_some_and(|code| ways.is_on(note.sends, &code)) {
        return Err(crate::i18n::tr("Сначала остановите передачу", "Stop the transfer first").into());
    }
    away::give_up(&Book::own(), &note).map_err(|e| told(&e))
}

/// Идущую останавливает (принятое остаётся, его можно продолжить), конченую убирает из списка.
#[tauri::command(async)]
pub fn fx_away_end(id: u32, ways: State<'_, Ways>) {
    let gone = {
        let mut list = ways.list();
        let Some(at) = list.iter().position(|w| w.id == id) else { return };
        if !list[at].sends && !list[at].stage.is_over() {
            return list[at].progress.stop.store(true, Ordering::Relaxed);
        }
        list.remove(at)
    };
    // Раздача без окна забывается: здесь, а не под замком, она пишет на диск.
    drop(gone);
}

/// Программа закрывается: раздачи не забываются, а ждут следующего раза.
pub fn leave(app: &AppHandle) {
    let all = std::mem::take(&mut *app.state::<Ways>().list());
    for way in all {
        match way.offer {
            Some(offer) if !way.stage.is_over() => offer.leave(),
            _ => way.progress.stop.store(true, Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(sends: bool) -> Way {
        let code = Code::read("0123-4567-89AB-CDEF").unwrap();
        Way { id: 1, sends, name: "а".into(), code, stage: Stage::Starts, straight: None, trouble: None, made: Vec::new(), progress: Arc::default(), pace: Pace::default(), offer: None }
    }

    #[test]
    fn news_become_what_the_window_shows() {
        let mut w = way(true);
        let mut after = |news| {
            w.hears(news);
            (w.stage, w.trouble.clone())
        };
        assert_eq!(after(News::Trouble("не в сети".into())), (Stage::Starts, Some("не в сети".into())));
        assert_eq!(after(News::Ready(1, 9)).0, Stage::Waits);
        assert_eq!(after(News::Here { straight: true }), (Stage::Goes, None));
        assert_eq!(after(News::Gone).0, Stage::Waits);
        assert_eq!(after(News::Taken).0, Stage::Done);
        assert_eq!(after(News::Ended).0, Stage::Done);
        let mut w = way(false);
        w.hears(News::Gone);
        assert_eq!(w.stage, Stage::Line);
        w.hears(News::Ended);
        assert_eq!(w.stage, Stage::Failed);
    }

    #[test]
    fn one_code_is_used_once_at_a_time() {
        let ways = Ways::default();
        ways.list().push(way(true));
        let code = way(true).code;
        assert!(ways.is_on(true, &code) && !ways.is_on(false, &code));
        assert!(ways.change(1, |w| w.stage = Stage::Done) && !ways.change(2, |_| {}));
        assert!(!ways.is_on(true, &code));
    }
}
