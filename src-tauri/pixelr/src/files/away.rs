// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Files for somebody far away: straight from this PC to theirs, over the
//! internet. A code of 16 letters is all the other one needs. From it both PCs
//! make the keys they know each other by; nobody between them can read anything,
//! and nothing is kept anywhere. iroh finds the way: mostly a straight one, or
//! through a relay when neither side can be reached.
//!
//! What makes it fast: several lines at once, as one alone slows down with every
//! packet that is lost; room for much that is on its way; many small files in
//! one answer; and what can be made smaller is packed on the way.
//!
//! It goes on after everything that can end it, also a PC that crashes. The code
//! is written down (`unfinished.rs`), so the same one works again. Every question
//! names the list it is about, by its mark: whoever sends may have started again
//! with another one, where the same number is another file. Then the list is
//! asked for anew, and only what is different has to come.

use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::fs::File;
use std::future::Future;
use std::io::{self, Read, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

use iroh::endpoint::{Connection, ConnectionError, Incoming, QuicTransportConfig, RecvStream, SendStream, VarInt, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::{interval, sleep, timeout};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

use super::archive::{self, Fail, Progress};
use super::folder::long;
use super::half::{COMPARED_AT_ONCE, Mark, Plan, mark, together};
use super::unfinished::{Book, Note, Noted};

/// What the two programs speak. A later version that speaks otherwise gets another.
const SPEAKS: &[u8] = b"corpais/away/1";
/// So much is asked for at a time. Small: what is on its way when a line breaks
/// has to come again.
pub(super) const PIECE: usize = 256 << 10;
/// So many of them at once, on a fast line; a slow one gets fewer, see `Gate`.
const AT_ONCE: usize = 56;
const AT_FIRST: usize = 4;
const AT_LEAST: usize = 2;
/// Small files go together, but never more than this in one answer.
pub(super) const FILES_AT_ONCE: usize = 256;
/// Each line slows down by itself when something is lost.
const LINES: usize = 4;
/// So many people may take the files at the same time.
const GUESTS: usize = 4;
/// So many lines may be about to show that they have the code, and so long.
const STRANGERS: usize = 32;
const SHOWS_IT_IN: Duration = Duration::from_secs(10);
/// What one of ours asks for at once, on one line.
const ASKS: u32 = 64;
/// A list longer than this isn't one of ours.
const LONGEST_LIST: usize = 64 << 20;
pub(super) const MOST_FILES: usize = 1_000_000;
const PATIENCE: Duration = Duration::from_secs(20);
/// How long the first try to find the other PC takes.
const LOOKS_FOR: Duration = Duration::from_secs(45);
const TRIES_AGAIN: Duration = Duration::from_secs(3);
/// So many questions at once about what lies here from the last time.
const COMPARES: usize = 6;
/// How often it is written down how far it is.
const WRITES_IT_DOWN: Duration = Duration::from_secs(5);
/// Why something can't be sent is never longer.
const MOST_WORDS: usize = 4 << 10;
/// A line that is gone again as soon as this isn't tried again at once.
const LASTS: Duration = Duration::from_secs(1);
/// So often in a row what is offered may change without anything new coming.
const CHANGES: usize = 5;

/// Why a line was closed.
const DONE: u32 = 0;
const WRONG_CODE: u32 = 1;
const STOPPED: u32 = 2;
const FULL: u32 = 3;

/// What is asked for, as its first byte.
const LIST: u8 = 1;
const PIECES: u8 = 2;
const HAVE_ALL: u8 = 3;
/// The marks of these parts, to compare them with what is here.
const MARKS: u8 = 4;
/// Says how much is here already.
const HAVE: u8 = 5;

/// What an answer is, as its first byte.
const PLAIN: u8 = 0;
const PACKED: u8 = 1;
const TROUBLE: u8 = 2;
/// It was asked about another list than the one that is offered now.
const OTHER_LIST: u8 = 3;

/// 80 bits by chance: nobody guesses that, also not with a lot of computers.
#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; Code::BYTES]);

impl std::fmt::Debug for Code {
    // It is a secret: it stands in no log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Code")
    }
}

impl Code {
    const BYTES: usize = 10;
    /// Without those that are taken for one another.
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    fn new() -> io::Result<Code> {
        let mut bytes = [0u8; Code::BYTES];
        // SAFETY: fills the bytes it is given.
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| io::Error::other(e.message()))?;
        Ok(Code(bytes))
    }

    /// `7K2M-9QXD-4TRB-HW3E`
    pub fn text(&self) -> String {
        let all = self.0.iter().fold(0u128, |n, b| n << 8 | u128::from(*b));
        let letter = |i: usize| char::from(Code::LETTERS[(all >> (75 - 5 * i) & 31) as usize]);
        (0..16).flat_map(|i| (i > 0 && i % 4 == 0).then_some('-').into_iter().chain([letter(i)])).collect()
    }

    /// However somebody has typed it, also with words around it from a message.
    pub fn read(text: &str) -> Option<Code> {
        let value = |c: char| {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            Code::LETTERS.iter().position(|l| char::from(*l) == c)
        };
        let whole = |s: &str| {
            let letters: Vec<char> = s.chars().filter(|c| !c.is_whitespace() && !"-–—".contains(*c)).collect();
            let values: Vec<usize> = letters.iter().filter_map(|c| value(*c)).collect();
            (letters.len() == 16 && values.len() == 16).then_some(values)
        };
        let values = whole(text).or_else(|| text.split_whitespace().filter(|w| w.matches('-').count() == 3).find_map(whole))?;
        let all = values.iter().fold(0u128, |n, v| n << 5 | *v as u128);
        let mut bytes = [0u8; Code::BYTES];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (all >> (72 - 8 * i)) as u8;
        }
        Some(Code(bytes))
    }

    /// The key of whoever sends. The other one makes it too, and so knows whom
    /// to look for, and that it is the right one who answers.
    fn key(&self) -> SecretKey {
        SecretKey::from_bytes(&blake3::derive_key("CorpaIs 2027-01-01 away: the key of the one who sends", &self.0))
    }

    /// The key of whoever gets it: another one for each code, and always the same on
    /// the same PC. So one that comes back after a crash is known again.
    fn key_of_mine(&self, secret: &[u8; 32]) -> SecretKey {
        SecretKey::from_bytes(&blake3::derive_key("CorpaIs 2027-01-01 away: the key of one who gets", &[&secret[..], &self.0].concat()))
    }

    /// Shows the one who sends that this is somebody who has the code.
    fn proof(&self) -> [u8; 32] {
        blake3::derive_key("CorpaIs 2027-01-01 away: whoever has the code knows this", &self.0)
    }
}

/// Where what somebody sends goes, once the user has chosen a folder for it.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kept {
    into: Option<PathBuf>,
}

fn kept_file() -> PathBuf {
    crate::kept::data_dir().join("receive.json")
}

/// None: nowhere in particular. Not asked whether it is still there: that may
/// take long for a folder on another computer.
pub fn kept_place() -> Option<PathBuf> {
    crate::kept::load::<Kept>(&kept_file()).unwrap_or_default().into
}

pub fn keep_place(dir: &Path) -> io::Result<()> {
    crate::kept::save(&kept_file(), &Kept { into: Some(dir.to_path_buf()) })
}

/// What goes on, for whoever has the window open.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    /// It can be found now; so many files, so many bytes.
    Ready(usize, u64),
    /// The other PC is there: on a straight way, or through a relay.
    Here { straight: bool },
    /// The line is gone; it is tried again.
    Gone,
    /// What came the last time is compared with what they have; or that is done.
    Looks(bool),
    /// They have everything.
    Taken,
    Trouble(String),
    /// Nothing is sent any more.
    Ended,
}

/// One of those who get the files.
#[derive(Clone, PartialEq, Debug)]
pub struct Seen {
    /// In the order they came.
    pub number: usize,
    pub done: u64,
    /// It has a line to here now.
    pub is_there: bool,
    pub has_all: bool,
}

/// How the other PC is found.
#[derive(Clone)]
enum Net {
    World,
    /// Over the internet too, but only through a relay: opens no door here.
    #[cfg(test)]
    Relayed,
    /// Only on this PC, for tests: where the one who sends can be reached.
    #[cfg(test)]
    Here(Arc<Local>),
}

#[cfg(test)]
#[derive(Default)]
struct Local {
    at: Mutex<Option<EndpointAddr>>,
    /// The line that is used next breaks.
    cut: AtomicBool,
    /// After so many questions nothing more is asked; 0: there is no such end.
    /// Then how many were asked, and how many answers are written.
    only: AtomicUsize,
    asked: AtomicUsize,
    came: AtomicUsize,
}

#[cfg(test)]
impl Local {
    fn holds(&self, only: usize) {
        self.asked.store(0, Ordering::Relaxed);
        self.came.store(0, Ordering::Relaxed);
        self.only.store(only, Ordering::Relaxed);
    }

    /// Waits until something may be asked.
    async fn may_ask(&self, gate: &Gate) {
        let next = |n: usize| {
            let only = self.only.load(Ordering::Relaxed);
            (only == 0 || n < only).then_some(n + 1)
        };
        while self.asked.try_update(Ordering::Relaxed, Ordering::Relaxed, next).is_err() && !gate.over.load(Ordering::Relaxed) {
            sleep(Duration::from_millis(2)).await;
        }
    }
}

/// Files that wait to be taken. When it is dropped it is over for good.
pub struct Offer {
    pub code: Code,
    pub progress: Arc<Progress>,
    /// It ends now, but it isn't over: the next time it goes on.
    leaves: Arc<AtomicBool>,
    noted: Arc<Noted>,
    guests: Guests,
}

impl Offer {
    /// Everybody who has come for it, once they have said how much they have; and
    /// how far each of them is.
    pub fn seen(&self) -> Vec<Seen> {
        let all = self.guests.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<Seen> = all.values().filter(|g| g.knows).map(|g| Seen { number: g.number, done: g.done, is_there: g.lines > 0, has_all: g.has_all }).collect();
        out.sort_by_key(|s| s.number);
        out
    }

    /// Ends without a word, as if the line broke: they wait, and it can go on with
    /// the same code.
    pub fn leave(self) {
        self.leaves.store(true, Ordering::Relaxed);
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.progress.stop.store(true, Ordering::Relaxed);
        if !self.leaves.load(Ordering::Relaxed) {
            self.noted.over();
        }
    }
}

/// Room for what is on its way: a fast line to the other end of the world. The
/// one who sends takes in little: whoever knows where this PC is can come to the
/// door, also without the code, and is not to fill its memory.
fn how(sends: bool) -> QuicTransportConfig {
    let (one, all) = if sends { (16 << 10, 64 << 10) } else { (8 << 20, 96 << 20) };
    QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(one))
        .receive_window(VarInt::from_u32(all))
        .send_window(48 << 20)
        // More only for those who have the code; and nobody asks the one who gets.
        .max_concurrent_bidi_streams(VarInt::from_u32(u32::from(sends)))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .build()
}

async fn bind(net: &Net, key: SecretKey, sends: bool) -> Result<Endpoint, String> {
    let begin = match net {
        Net::World => Endpoint::builder(presets::N0),
        #[cfg(test)]
        Net::Relayed => Endpoint::builder(presets::N0).clear_ip_transports(),
        #[cfg(test)]
        Net::Here(_) => Endpoint::builder(presets::Minimal).relay_mode(iroh::RelayMode::Disabled).clear_ip_transports().bind_addr("127.0.0.1:0").map_err(|e| e.to_string())?,
    };
    let begin = begin.transport_config(how(sends)).secret_key(key);
    let begin = if sends { begin.alpns(vec![SPEAKS.to_vec()]) } else { begin };
    begin.bind().await.map_err(|e| e.to_string())
}

/// Two threads are enough: they only pass on what is read and written elsewhere.
fn on_own_thread(name: &str, work: impl Future<Output = ()> + Send + 'static) -> io::Result<()> {
    let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name(name).enable_all().build()?;
    std::thread::Builder::new().name(name.into()).spawn(move || {
        own.block_on(work);
        // A read that hangs is not waited for.
        own.shutdown_timeout(Duration::from_secs(2));
    })?;
    Ok(())
}

async fn stopped(progress: &Progress) {
    while !progress.stop.load(Ordering::Relaxed) {
        sleep(Duration::from_millis(100)).await;
    }
}

/// One line of the list: short names, as there may be very many.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Item {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s", default)]
    pub size: u64,
    /// Milliseconds since 1970: a file may change twice in a second.
    #[serde(rename = "m", default)]
    pub modified: u64,
    #[serde(rename = "d", default)]
    pub is_dir: bool,
}

pub(super) fn millis(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// ---------------------------------------------------------------------------
// Sending
// ---------------------------------------------------------------------------

type Guests = Arc<Mutex<HashMap<EndpointId, Guest>>>;

struct Guest {
    number: usize,
    /// So much of it is there.
    done: u64,
    lines: usize,
    straight: Option<bool>,
    has_all: bool,
    /// It has said how much it has.
    knows: bool,
    /// It has a part of it, or has asked for some: it is missed when it goes.
    needs: bool,
}

struct Shop {
    proof: [u8; 32],
    /// What was chosen: looked through again when something in it has changed.
    chosen: Vec<PathBuf>,
    stock: RwLock<Arc<Stock>>,
    /// Only one looks through it at a time.
    looks: tokio::sync::Mutex<()>,
    progress: Arc<Progress>,
    guests: Guests,
    /// How many have come.
    came: AtomicUsize,
    leaves: Arc<AtomicBool>,
    noted: Arc<Noted>,
    tell: Tell,
}

impl Shop {
    fn stock(&self) -> Arc<Stock> {
        self.stock.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// How far it is: of several who are at it, what each has on average.
    fn sums_up(&self, all: &HashMap<EndpointId, Guest>) {
        let at_it: Vec<u64> = all.values().filter(|g| g.lines > 0 && g.knows && !g.has_all).map(|g| g.done).collect();
        if !at_it.is_empty() {
            self.progress.done.store(at_it.iter().sum::<u64>() / at_it.len() as u64, Ordering::Relaxed);
        }
    }

    /// Nobody is at it now. When all who came for it have everything it is over, and
    /// the code isn't needed after this. Whoever has only a part may come back.
    fn rests(&self, all_have_it: bool) {
        if !all_have_it {
            return (self.tell)(News::Gone);
        }
        self.progress.done.store(self.progress.total.load(Ordering::Relaxed), Ordering::Relaxed);
        self.noted.over();
        (self.tell)(News::Taken);
    }
}

/// Offers these files to whoever has the code.
pub fn offer(book: &Book, files: Vec<PathBuf>, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Offer> {
    offer_in(Net::World, book.clone(), files, None, tell)
}

/// Goes on with one that was cut off: the same files, and the same code.
pub fn offer_again(book: &Book, note: &Note, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Offer> {
    offer_in(Net::World, book.clone(), note.files.clone(), Some(note), tell)
}

fn offer_in(net: Net, book: Book, files: Vec<PathBuf>, was: Option<&Note>, tell: impl Fn(News) + Send + Sync + 'static) -> io::Result<Offer> {
    let code = match was {
        Some(note) => note.code().ok_or_else(|| io::Error::other(crate::i18n::tr("Код больше не прочитать", "The code can no longer be read")))?,
        None => Code::new()?,
    };
    let progress = Arc::new(Progress::default());
    let note = match was {
        Some(note) => {
            progress.done.store(note.done, Ordering::Relaxed);
            progress.total.store(note.size, Ordering::Relaxed);
            Some(note.clone())
        }
        // Written down before anybody is told the code.
        None => Note::to_send(&code, &files).filter(|n| book.add(n.clone(), None).inspect_err(|e| crate::log::debug(&format!("it can't go on after a crash: {e}"))).is_ok()),
    };
    let offer = Offer { code: code.clone(), progress: progress.clone(), leaves: Arc::default(), noted: Arc::new(Noted::new(book, note)), guests: Arc::default() };
    let (leaves, noted, guests, goes_on) = (offer.leaves.clone(), offer.noted.clone(), offer.guests.clone(), was.is_some());
    on_own_thread("away", async move {
        let tell: Tell = Box::new(tell);
        let last = match serve(&net, &code, files, Sent { progress, leaves: leaves.clone(), noted, guests }, tell).await {
            Ok(tell) => tell,
            Err((why, tell)) => {
                // What went on once can go on again: perhaps only a drive is away.
                leaves.store(goes_on, Ordering::Relaxed);
                tell(News::Trouble(why));
                tell
            }
        };
        last(News::Ended);
    })?;
    Ok(offer)
}

type Tell = Box<dyn Fn(News) + Send + Sync>;

/// What the window and the one who sends both know of.
struct Sent {
    progress: Arc<Progress>,
    leaves: Arc<AtomicBool>,
    noted: Arc<Noted>,
    guests: Guests,
}

async fn serve(net: &Net, code: &Code, files: Vec<PathBuf>, sent: Sent, tell: Tell) -> Result<Tell, (String, Tell)> {
    let chosen = files.clone();
    let stock = match spawn_blocking(move || list(&files)).await {
        Ok(Ok(all)) => all,
        Ok(Err(why)) => return Err((why, tell)),
        Err(e) => return Err((e.to_string(), tell)),
    };
    let (count, size) = (stock.items.iter().filter(|i| !i.is_dir).count(), stock.size());
    let Sent { progress, leaves, noted, guests } = sent;
    progress.total.store(size, Ordering::Relaxed);
    let door = match bind(net, code.key(), true).await {
        Ok(door) => door,
        Err(why) => return Err((why, tell)),
    };
    let shop = Arc::new(Shop { proof: code.proof(), chosen, stock: RwLock::new(Arc::new(stock)), looks: tokio::sync::Mutex::default(), progress, guests, came: AtomicUsize::new(0), leaves, noted, tell });
    match net {
        Net::World => {
            // Without the internet it goes on trying: one may only have to wait.
            tokio::select! {
                () = door.online() => {}
                () = async { sleep(PATIENCE).await; (shop.tell)(News::Trouble(crate::i18n::tr("Этот компьютер не в сети", "This computer is offline").into())); door.online().await } => {}
                () = stopped(&shop.progress) => {}
            }
        }
        #[cfg(test)]
        Net::Relayed => drop(timeout(PATIENCE, door.online()).await),
        #[cfg(test)]
        Net::Here(own) => *own.at.lock().unwrap() = door.bound_sockets().first().map(|s| EndpointAddr::new(door.id()).with_ip_addr(*s)),
    }
    (shop.tell)(News::Ready(count, size));
    let mut all = JoinSet::new();
    let strangers = Arc::new(Semaphore::new(STRANGERS));
    let mut writes = interval(WRITES_IT_DOWN);
    loop {
        tokio::select! {
            () = stopped(&shop.progress) => break,
            guest = door.accept() => match (guest, strangers.clone().try_acquire_owned()) {
                (Some(guest), Ok(place)) => drop(all.spawn(host(shop.clone(), guest, place))),
                (Some(guest), Err(_)) => guest.refuse(),
                (None, _) => break,
            },
            _ = writes.tick() => {
                let own = shop.clone();
                spawn_blocking(move || own.noted.see(&own.progress));
            }
            Some(_) = all.join_next() => {}
        }
    }
    // They are told that it wasn't the line.
    let _ = timeout(Duration::from_secs(1), async { while all.join_next().await.is_some() {} }).await;
    all.shutdown().await;
    let _ = timeout(Duration::from_secs(3), door.close()).await;
    match Arc::try_unwrap(shop) {
        Ok(shop) => Ok(shop.tell),
        // A read still has it: nobody has to hear anything more.
        Err(shop) => {
            (shop.tell)(News::Ended);
            Ok(Box::new(|_| {}))
        }
    }
}

/// What is offered, where each of them lies, and the list as it goes out.
struct Stock {
    items: Vec<Item>,
    files: Vec<PathBuf>,
    sent: (u8, Vec<u8>),
    mark: Mark,
}

impl Stock {
    fn size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }
}

fn list(files: &[PathBuf]) -> Result<Stock, String> {
    let mut jobs = archive::gather(files).map_err(|e| e.words())?;
    // Folders have their names first: a file beside one gives way.
    jobs.sort_by_key(|j| !j.is_dir);
    let (mut items, mut files) = (Vec::with_capacity(jobs.len()), Vec::with_capacity(jobs.len()));
    let mut taken = HashSet::new();
    for j in jobs {
        let known = if j.is_dir { None } else { Some(std::fs::metadata(long(j.path())).map_err(|e| format!("{}: {e}", format_args!("«{}»", j.name)))?) };
        items.push(Item { name: name_there(&j.name, j.is_dir, &mut taken), size: known.as_ref().map_or(0, |m| m.len()), modified: known.and_then(|m| m.modified().ok()).map_or(0, millis), is_dir: j.is_dir });
        files.push(j.path().to_path_buf());
    }
    let sent = serde_json::to_vec(&items).map_err(|e| e.to_string())?;
    if items.len() > MOST_FILES || sent.len() > LONGEST_LIST {
        return Err(crate::i18n::tr("Слишком много файлов за один раз. Сначала упакуйте их в архив", "Too many files at once. Pack them into an archive first").into());
    }
    Ok(Stock { items, files, mark: mark(&sent), sent: shrunk(sent) })
}

/// The name it gets on the other PC. `a.` and `a` are two files here and would
/// be one there: the second gets a number.
fn name_there(name: &str, is_dir: bool, taken: &mut HashSet<String>) -> String {
    let as_it_lands = |n: &str| archive::inside(n).map_or_else(|| n.to_lowercase(), |p| p.to_string_lossy().to_lowercase());
    // What two folders of one name hold comes together.
    if taken.insert(as_it_lands(name)) || is_dir {
        return name.to_string();
    }
    let (folder, file) = name.rsplit_once('/').map_or(("", name), |(d, f)| (&name[..=d.len()], f));
    let file = file.trim_end_matches(['.', ' ']);
    let (stem, end) = file.rfind('.').filter(|i| *i > 0).map_or((file, ""), |i| file.split_at(i));
    (2..).map(|n| format!("{folder}{stem} ({n}){end}")).find(|n| taken.insert(as_it_lands(n))).unwrap_or_default()
}

fn guests(shop: &Shop) -> std::sync::MutexGuard<'_, HashMap<EndpointId, Guest>> {
    shop.guests.lock().unwrap_or_else(PoisonError::into_inner)
}

fn close(line: &Connection, why: u32) {
    line.close(VarInt::from_u32(why), b"");
}

/// One line of somebody who may have the code.
async fn host(shop: Arc<Shop>, guest: Incoming, place: OwnedSemaphorePermit) {
    let Ok(Ok(line)) = timeout(SHOWS_IT_IN, async { guest.await }).await else { return };
    if !knows(&shop, &line).await {
        // Whoever only tries has to wait.
        sleep(Duration::from_millis(500)).await;
        return close(&line, WRONG_CODE);
    }
    drop(place);
    line.set_max_concurrent_bi_streams(VarInt::from_u32(ASKS));
    let who = line.remote_id();
    let welcome = {
        let mut all = guests(&shop);
        let others = all.values().filter(|g| g.lines > 0).count();
        let is_there = all.get(&who).is_some_and(|g| g.lines > 0);
        let fits = is_there || others < GUESTS;
        if fits {
            all.entry(who).or_insert_with(|| Guest { number: shop.came.fetch_add(1, Ordering::Relaxed) + 1, done: 0, lines: 0, straight: None, has_all: false, knows: false, needs: false }).lines += 1;
        }
        fits
    };
    if !welcome {
        return close(&line, FULL);
    }
    let mut answers = JoinSet::new();
    // Also while there is always something to do.
    let mut now_and_then = interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            () = stopped(&shop.progress) => {
                close(&line, if shop.leaves.load(Ordering::Relaxed) { DONE } else { STOPPED });
                break;
            }
            asked = line.accept_bi() => match asked {
                Ok((to, from)) => drop(answers.spawn(answer(shop.clone(), who, to, from))),
                Err(_) => break,
            },
            _ = now_and_then.tick() => tell_the_way(&shop, who, &line),
            Some(_) = answers.join_next() => {}
        }
    }
    answers.shutdown().await;
    let (is_last, all_have_it) = {
        let mut all = guests(&shop);
        let gone = all.get_mut(&who).is_some_and(|g| {
            g.lines = g.lines.saturating_sub(1);
            g.straight = g.straight.filter(|_| g.lines > 0);
            g.lines == 0 && !g.has_all
        });
        shop.sums_up(&all);
        (gone && !goes_on(&all), all_have_it(&all))
    };
    if is_last && !shop.progress.stop.load(Ordering::Relaxed) {
        shop.rests(all_have_it);
    }
}

/// Whether somebody is at it now.
fn goes_on(all: &HashMap<EndpointId, Guest>) -> bool {
    all.values().any(|g| g.lines > 0 && !g.has_all)
}

/// Whoever only looked what there is isn't missed.
fn all_have_it(all: &HashMap<EndpointId, Guest>) -> bool {
    all.values().any(|g| g.has_all) && all.values().all(|g| g.has_all || !g.needs)
}

/// The first thing on every line. All of it is compared, so the time it takes
/// says nothing.
async fn knows(shop: &Shop, line: &Connection) -> bool {
    let first = async {
        let (mut to, mut from) = line.accept_bi().await.ok()?;
        let mut said = [0u8; 32];
        from.read_exact(&mut said).await.ok()?;
        let same = said.iter().zip(shop.proof).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
        if same {
            to.write_all(&[PLAIN]).await.ok()?;
            to.finish().ok()?;
        }
        Some(same)
    };
    timeout(SHOWS_IT_IN, first).await.ok().flatten().unwrap_or(false)
}

fn is_straight(line: &Connection) -> Option<bool> {
    line.paths().iter().find(|p| p.is_selected()).map(|p| p.is_ip())
}

fn tell_the_way(shop: &Shop, who: EndpointId, line: &Connection) {
    let Some(straight) = is_straight(line) else { return };
    let is_news = guests(shop).get_mut(&who).is_some_and(|g| !g.has_all && g.straight.replace(straight) != Some(straight));
    if is_news {
        (shop.tell)(News::Here { straight });
    }
}

async fn answer(shop: Arc<Shop>, who: EndpointId, mut to: SendStream, mut from: RecvStream) {
    let Ok(asked) = from.read_to_end(1 + size_of::<Mark>() + FILES_AT_ONCE * Part::LONG).await else { return };
    let (kind, body) = match asked.split_first() {
        Some((&LIST, _)) => {
            let stock = shop.stock();
            reply(&mut to, stock.sent.0, &stock.sent.1).await;
            return;
        }
        Some((what @ (&PIECES | &MARKS), rest)) => match give(&shop, who, *what, rest).await {
            Some(Given::Data(len, kind, data)) => {
                if reply(&mut to, kind, &data).await && to.stopped().await.is_ok_and(|why| why.is_none()) {
                    let mut all = guests(&shop);
                    // Not on top of all of it, when that was said meanwhile.
                    if let Some(g) = all.get_mut(&who).filter(|g| !g.has_all) {
                        g.done += len;
                    }
                    shop.sums_up(&all);
                }
                return;
            }
            Some(Given::OtherList) => (OTHER_LIST, Vec::new()),
            Some(Given::Trouble(why)) => {
                if !why.is_empty() {
                    (shop.tell)(News::Trouble(why.clone()));
                }
                (TROUBLE, why.into_bytes())
            }
            None => return,
        },
        Some((&HAVE, rest)) => {
            let Ok(n) = rest.try_into().map(u64::from_le_bytes) else { return };
            has_so_much(&shop, who, n);
            (PLAIN, Vec::new())
        }
        Some((&HAVE_ALL, _)) => {
            // Somebody else may be in the middle of it: then it isn't over yet.
            let (goes_on, all_have_it) = {
                let mut all = guests(&shop);
                if let Some(g) = all.get_mut(&who) {
                    (g.has_all, g.done) = (true, shop.progress.total.load(Ordering::Relaxed));
                }
                shop.sums_up(&all);
                (goes_on(&all), all_have_it(&all))
            };
            if !goes_on {
                shop.rests(all_have_it);
            }
            (PLAIN, Vec::new())
        }
        _ => return,
    };
    reply(&mut to, kind, &body).await;
}

/// Somebody has so much of it: from there the bar goes on.
fn has_so_much(shop: &Shop, who: EndpointId, n: u64) {
    let mut all = guests(shop);
    if let Some(g) = all.get_mut(&who) {
        // Whoever had it all may take it once more.
        (g.done, g.knows, g.needs, g.has_all) = (n, true, true, false);
    }
    shop.sums_up(&all);
}

/// What somebody gets who asks for parts, or for their marks.
enum Given {
    /// So many bytes of the files, how it goes out, and what does.
    Data(u64, u8, Vec<u8>),
    OtherList,
    /// Why not; nothing when it isn't what one of ours asks for.
    Trouble(String),
}

/// None: CorpaIs ends.
async fn give(shop: &Arc<Shop>, who: EndpointId, what: u8, asked: &[u8]) -> Option<Given> {
    let stock = shop.stock();
    if let Some(g) = guests(shop).get_mut(&who) {
        g.needs = true;
    }
    let Some((of, parts)) = asked.split_at_checked(size_of::<Mark>()) else { return Some(Given::Trouble(String::new())) };
    if of != stock.mark {
        return Some(Given::OtherList);
    }
    let (own, parts) = (stock.clone(), Part::read(parts, if what == MARKS { COMPARED_AT_ONCE } else { PIECE }));
    let given = spawn_blocking(move || {
        let parts = parts.ok_or(Cant::Wrong)?;
        Ok(match what {
            MARKS => Given::Data(0, PLAIN, marks(&own, &parts)?),
            _ => read(&own, &parts).map(|(len, (kind, data))| Given::Data(len, kind, data))?,
        })
    });
    Some(match given.await.ok()? {
        Ok(given) => given,
        Err(Cant::Wrong) => Given::Trouble(String::new()),
        // What is there now is offered from now on.
        Err(Cant::Changed(name)) => match look_again(shop, &stock).await {
            Ok(true) => Given::OtherList,
            Ok(false) => Given::Trouble(format!("«{name}» сейчас не прочитать, поэтому и не отправить")),
            Err(why) => Given::Trouble(why),
        },
    })
}

/// Something isn't as it was when it was looked through: so that is done again.
/// False: it looks as before.
async fn look_again(shop: &Shop, old: &Arc<Stock>) -> Result<bool, String> {
    let _one = shop.looks.lock().await;
    if !Arc::ptr_eq(&shop.stock(), old) {
        return Ok(true);
    }
    let chosen = shop.chosen.clone();
    let new = spawn_blocking(move || list(&chosen)).await.map_err(|e| e.to_string())??;
    if new.mark == old.mark {
        return Ok(false);
    }
    shop.progress.total.store(new.size(), Ordering::Relaxed);
    *shop.stock.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
    Ok(true)
}

async fn reply(to: &mut SendStream, kind: u8, body: &[u8]) -> bool {
    to.write_all(&[kind]).await.is_ok() && to.write_all(body).await.is_ok() && to.finish().is_ok()
}

/// A part of a file: which one, from where on, and how much.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    pub file: u32,
    pub from: u64,
    pub len: u32,
}

impl Part {
    const LONG: usize = 16;

    /// What is asked about these parts of the list with this mark.
    fn write(what: u8, of: &Mark, all: &[Part]) -> Vec<u8> {
        all.iter().fold([&[what], &of[..]].concat(), |mut out, p| {
            out.extend_from_slice(&p.file.to_le_bytes());
            out.extend_from_slice(&p.from.to_le_bytes());
            out.extend_from_slice(&p.len.to_le_bytes());
            out
        })
    }

    /// None: not what one of ours asks for, or more than `most` bytes of the files.
    fn read(bytes: &[u8], most: usize) -> Option<Vec<Part>> {
        let one = |b: &[u8]| Some(Part { file: u32::from_le_bytes(b.get(..4)?.try_into().ok()?), from: u64::from_le_bytes(b.get(4..12)?.try_into().ok()?), len: u32::from_le_bytes(b.get(12..16)?.try_into().ok()?) });
        let all: Vec<Part> = bytes.chunks(Part::LONG).map(one).collect::<Option<_>>()?;
        let size: u64 = all.iter().map(|p| u64::from(p.len)).sum();
        (!all.is_empty() && all.len() <= FILES_AT_ONCE && all.iter().all(|p| p.len as usize <= PIECE) && size <= most as u64).then_some(all)
    }
}

/// Why a part can't be given.
enum Cant {
    /// Not what one of ours asks for.
    Wrong,
    /// This one isn't as it was when it was looked through.
    Changed(String),
}

/// Reads one part, where the file still is as it was.
fn read_part(stock: &Stock, p: &Part, to: &mut [u8]) -> Result<(), Cant> {
    let (item, path) = stock.items.get(p.file as usize).zip(stock.files.get(p.file as usize)).filter(|(i, _)| !i.is_dir).ok_or(Cant::Wrong)?;
    if p.from.saturating_add(u64::from(p.len)) > item.size {
        return Err(Cant::Wrong);
    }
    let changed = |_| Cant::Changed(item.name.clone());
    let file = File::open(long(path)).map_err(changed)?;
    let is_same = file.metadata().is_ok_and(|m| m.len() == item.size && m.modified().map_or(0, millis) == item.modified);
    if !is_same {
        return Err(Cant::Changed(item.name.clone()));
    }
    read_at(&file, to, p.from).map_err(changed)
}

/// How much these are, and them as they go out.
fn read(stock: &Stock, parts: &[Part]) -> Result<(u64, (u8, Vec<u8>)), Cant> {
    let mut all = Vec::with_capacity(parts.iter().map(|p| p.len as usize).sum());
    for p in parts {
        let begin = all.len();
        all.resize(begin + p.len as usize, 0);
        read_part(stock, p, &mut all[begin..])?;
    }
    Ok((all.len() as u64, shrunk(all)))
}

/// The marks of these, one after the other.
fn marks(stock: &Stock, parts: &[Part]) -> Result<Vec<u8>, Cant> {
    let mut room = vec![0; PIECE];
    let mut out = Vec::with_capacity(parts.len() * size_of::<Mark>());
    for p in parts {
        let some = &mut room[..p.len as usize];
        read_part(stock, p, some)?;
        out.extend_from_slice(&mark(some));
    }
    Ok(out)
}

pub(super) fn read_at(file: &File, mut to: &mut [u8], mut at: u64) -> io::Result<()> {
    while !to.is_empty() {
        match file.seek_read(to, at)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                to = &mut to[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

/// Packed where that makes it clearly smaller: a first bit of it tells. Films,
/// pictures and archives go as they are, and cost no time.
fn shrunk(all: Vec<u8>) -> (u8, Vec<u8>) {
    const TRY: usize = 32 << 10;
    let pack = |what: &[u8]| {
        let mut out = flate2::write::DeflateEncoder::new(Vec::with_capacity(what.len() / 2), flate2::Compression::fast());
        out.write_all(what).and_then(|()| out.finish()).ok()
    };
    let is_worth_it = |small: usize, of: usize| small * 10 < of * 8;
    if all.len() < 256 || pack(&all[..all.len().min(TRY)]).is_none_or(|t| !is_worth_it(t.len(), all.len().min(TRY))) {
        return (PLAIN, all);
    }
    match pack(&all) {
        Some(small) if is_worth_it(small.len(), all.len()) => (PACKED, small),
        _ => (PLAIN, all),
    }
}

/// The other way. `most`: what it may become, however little came.
fn grown(kind: u8, body: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    match kind {
        PLAIN => (body.len() <= most).then_some(body),
        PACKED => {
            let mut out = Vec::new();
            let mut from = flate2::read::DeflateDecoder::new(&body[..]).take(most as u64 + 1);
            (from.read_to_end(&mut out).is_ok() && out.len() <= most).then_some(out)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Getting
// ---------------------------------------------------------------------------

/// Why something didn't come.
enum Miss {
    /// The line: it is tried again.
    Line,
    /// They offer something else than what was asked about.
    OtherList,
    /// Not now. What is here stays, and it can go on later.
    Never(Fail),
    /// They have ended it: what is here is of no use any more.
    Over(Fail),
}

fn never(why: &str) -> Miss {
    Miss::Never(Fail::Other(why.into()))
}

pub(super) fn not_right() -> &'static str {
    crate::i18n::tr("Другой компьютер прислал что-то не то", "The other computer returned an unexpected response")
}

/// Takes what waits behind the code into `dir`, and says what came. Nothing
/// that is there is written over. What isn't whole waits in a folder of its own,
/// and it can go on later: see `fetch_again`.
pub fn fetch(book: &Book, code: &Code, dir: &Path, progress: &Arc<Progress>, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Vec<PathBuf>, Fail> {
    fetch_in(Net::World, book.clone(), code, dir, None, progress, tell)
}

/// Goes on with one that was cut off.
pub fn fetch_again(book: &Book, note: &Note, progress: &Arc<Progress>, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Vec<PathBuf>, Fail> {
    let code = note.code().ok_or_else(|| Fail::Other(crate::i18n::tr("Код больше не прочитать", "The code can no longer be read").into()))?;
    fetch_in(Net::World, book.clone(), &code, &note.into, Some(note), progress, tell)
}

fn fetch_in(net: Net, book: Book, code: &Code, dir: &Path, was: Option<&Note>, progress: &Arc<Progress>, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Vec<PathBuf>, Fail> {
    let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("away").enable_all().build().map_err(|e| Fail::Other(e.to_string()))?;
    if was.is_some_and(|n| !n.is_here() && !n.into.is_dir()) {
        // Its drive is away: it can go on once that is back.
        return Err(Fail::Other(crate::i18n::tr("Папки, куда это приходило, сейчас нет", "The destination folder is currently missing").into()));
    }
    // Somebody may have thrown away what was here: then it begins anew.
    let was = was.filter(|n| if n.is_here() { true } else { book.forget(n.id); false });
    if let Some(note) = was {
        progress.done.store(note.done, Ordering::Relaxed);
        progress.total.store(note.size, Ordering::Relaxed);
    }
    let secret = book.secret();
    let noted = Arc::new(Noted::new(book, was.cloned()));
    let done = own.block_on(async {
        let me = bind(&net, code.key_of_mine(&secret), false).await.map_err(|e| Miss::Never(Fail::Other(e)))?;
        let taker = Taker { net, me, code: code.clone(), dir: dir.to_path_buf(), progress: progress.clone(), tell: Arc::new(tell), noted: noted.clone(), sure: AtomicBool::new(was.is_none()) };
        let whole = tokio::select! {
            whole = taker.take(was) => whole,
            () = stopped(progress) => Err(Miss::Never(Fail::Cancelled)),
            never = taker.writes_it_down() => match never {},
        };
        // Once all of it is here nothing throws it away again, also not Stop.
        let done = match whole {
            Ok((plan, line)) => {
                let to = dir.to_path_buf();
                let half = plan.half.clone();
                let there = spawn_blocking(move || plan.settle(&to)).await.unwrap_or_else(|_| vec![half]);
                // They hear that it is all here. If they don't, it is here all the same.
                let _ = timeout(Duration::from_secs(3), asked_for(&line, &[HAVE_ALL], 16)).await;
                close(&line, DONE);
                Ok(there)
            }
            Err(why) => {
                if taker.sure.load(Ordering::Relaxed) {
                    let (own, its) = (noted.clone(), progress.clone());
                    let _ = spawn_blocking(move || own.see(&its)).await;
                }
                Err(why)
            }
        };
        let _ = timeout(Duration::from_secs(3), taker.me.close()).await;
        done
    });
    // Whatever is being written ends first.
    own.shutdown_timeout(Duration::from_secs(10));
    let nothing_yet = was.is_none() && !noted.has_come();
    match done {
        Ok(there) => {
            noted.over();
            Ok(there)
        }
        Err(why) => {
            // What couldn't be written down can't go on: nobody would know of it.
            if nothing_yet || matches!(why, Miss::Over(_)) || noted.note.get().is_none() {
                let given_up = match (noted.note.get(), noted.plan()) {
                    (Some(note), _) => give_up(&noted.book, note),
                    (None, Some(plan)) => plan.give_up(),
                    (None, None) => Ok(()),
                };
                // Then the line about it stays, too: from there it can be tried again.
                if let Err(e) = given_up {
                    crate::log::debug(&format!("what had come stays: {}", e.words()));
                }
            }
            Err(match why {
                Miss::Never(why) | Miss::Over(why) => why,
                Miss::Line | Miss::OtherList => Fail::Other(crate::i18n::tr("Связь с другим компьютером прервалась", "The connection to the other computer was interrupted").into()),
            })
        }
    }
}

type Teller = Arc<dyn Fn(News) + Send + Sync>;

/// Whoever gets something, from whom, and who hears how it goes.
struct Taker {
    net: Net,
    me: Endpoint,
    code: Code,
    dir: PathBuf,
    progress: Arc<Progress>,
    tell: Teller,
    noted: Arc<Noted>,
    /// `progress` says how much really is here: all that lay there was looked at.
    sure: AtomicBool,
}

/// What there was the last time, as it was written down.
fn of_last_time(book: &Book, note: &Note) -> Option<Plan> {
    let list = book.list(note.id)?;
    let (kind, body) = list.split_first()?;
    let list = grown(*kind, body.to_vec(), LONGEST_LIST)?;
    Plan::of_last_time(serde_json::from_slice(&list).ok()?, mark(&list), &note.half).ok()
}

/// Nobody wants it any more. What had come of it goes; a file that the user has put
/// beside it stays, and the folder with it.
pub fn give_up(book: &Book, note: &Note) -> Result<(), Fail> {
    if !note.sends
        && note.is_here()
        && let Some(plan) = of_last_time(book, note)
    {
        plan.give_up()?;
    }
    book.forget(note.id);
    Ok(())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, Fail> + Send + 'static) -> Result<T, Miss> {
    spawn_blocking(work).await.unwrap_or_else(|e| Err(Fail::Other(e.to_string()))).map_err(Miss::Never)
}

impl Taker {
    /// All of it. `was`: what is known of the last time.
    async fn take(&self, was: Option<&Note>) -> Result<(Arc<Plan>, Connection), Miss> {
        let mut line = self.first_line(was.is_some()).await?;
        let mut plan = self.last_time(was).await;
        let (mut looks, mut is_old) = (Vec::new(), true);
        // The most that was ever here of what was offered just then, and how often
        // that has changed since without getting any further.
        let (mut best, mut in_a_row) = (0, 0);
        loop {
            let begun = Instant::now();
            let round = async {
                if is_old {
                    let (new, parts) = self.ask_what(&line, plan.clone()).await?;
                    (plan, looks, is_old) = (Some(new), parts, false);
                }
                let plan = plan.as_ref().ok_or(Miss::OtherList)?;
                if !looks.is_empty() {
                    self.compare(&line, plan, &looks).await?;
                    looks.clear();
                }
                let have = plan.have();
                if have > best {
                    (best, in_a_row) = (have, 0);
                }
                asked_for(&line, &[&[HAVE], &have.to_le_bytes()[..]].concat(), 16).await?;
                self.all_of_it(line.clone(), plan).await
            };
            match round.await {
                Ok(last) => return plan.map(|p| (p, last)).ok_or(Miss::Line),
                Err(Miss::Line) => {
                    (self.tell)(News::Gone);
                    if begun.elapsed() < LASTS {
                        sleep(LASTS).await;
                    }
                    line = self.next_line().await?;
                }
                Err(Miss::OtherList) => {
                    in_a_row += 1;
                    if in_a_row > CHANGES {
                        return Err(never(crate::i18n::tr("Один из файлов там всё время меняется. Закройте там то, что им пользуется, и продолжите", "One of the remote files keeps changing. Close the program using it on the other computer, then resume")));
                    }
                    if in_a_row > 1 {
                        sleep(LASTS).await;
                    }
                    is_old = true;
                }
                Err(why) => return Err(why),
            }
        }
    }

    /// `waits`: they were cut off too, perhaps, so it may take until they are back.
    async fn first_line(&self, waits: bool) -> Result<Connection, Miss> {
        let until = Instant::now() + LOOKS_FOR;
        loop {
            match self.reach().await {
                Err(Miss::Line) if !waits && Instant::now() > until => return Err(never(crate::i18n::tr("С этим кодом сейчас никто ничего не передаёт. Открыт ли там CorpaIs?", "No transfer is currently using this code. Is CorpaIs open on the other computer?"))),
                Err(Miss::Line) => sleep(TRIES_AGAIN).await,
                line => return line,
            }
        }
    }

    /// For as long as the user wants: Stop ends it.
    async fn next_line(&self) -> Result<Connection, Miss> {
        self.first_line(true).await
    }

    /// A line to the other PC that knows we have the code.
    async fn reach(&self) -> Result<Connection, Miss> {
        reach(&self.net, &self.me, &self.code).await
    }

    /// What there was the last time, as it was written down. None: it begins anew.
    async fn last_time(&self, was: Option<&Note>) -> Option<Arc<Plan>> {
        let (note, noted) = (was?.clone(), self.noted.clone());
        spawn_blocking(move || of_last_time(&noted.book, &note)).await.ok().flatten().map(Arc::new)
    }

    /// Asks what is offered, and makes room for it. Answers also with those parts
    /// that lie here and may be as they are there.
    async fn ask_what(&self, line: &Connection, old: Option<Arc<Plan>>) -> Result<(Arc<Plan>, Vec<Part>), Miss> {
        let list = asked_for(line, &[LIST], LONGEST_LIST).await?;
        let items = serde_json::from_slice::<Vec<Item>>(&list).map_err(|_| never(not_right()))?;
        let (noted, code, dir) = (self.noted.clone(), self.code.clone(), self.dir.clone());
        let made = blocking(move || {
            let of = mark(&list);
            let kept = || {
                let (kind, body) = shrunk(list.clone());
                [&[kind], &body[..]].concat()
            };
            // Without what was written down everything there is taken for what is offered now.
            let old = match (old, noted.note.get()) {
                (None, Some(note)) => Some(Arc::new(Plan::of_last_time(items.clone(), of, &note.half)?)),
                (old, _) => old,
            };
            let Some(old) = old else {
                let size = items.iter().fold(0u64, |n, i| n.saturating_add(i.size));
                let tops = tops_of(&items);
                let plan = Arc::new(Plan::begin(items, of, &dir)?);
                noted.begins(&code, &dir, &plan.half, &tops, size, &kept());
                noted.plan_is(&plan);
                plan.fill()?;
                return Ok((plan, Vec::new()));
            };
            let (plan, looks) = old.again(items, of, || noted.list_is(&kept()))?;
            let plan = Arc::new(plan);
            noted.plan_is(&plan);
            Ok((plan, looks))
        });
        let (plan, looks) = made.await?;
        self.sure.store(plan.is_sure(), Ordering::Relaxed);
        self.progress.total.store(plan.size(), Ordering::Relaxed);
        self.progress.done.store(plan.have(), Ordering::Relaxed);
        (self.tell)(News::Ready(plan.count(), plan.size()));
        Ok((plan, looks))
    }

    /// Which of these parts are as they are there: those needn't come again.
    async fn compare(&self, line: &Connection, plan: &Arc<Plan>, looks: &[Part]) -> Result<(), Miss> {
        (self.tell)(News::Looks(true));
        let mut todo = together(looks.iter().copied().filter(|p| !plan.has(p)), COMPARED_AT_ONCE);
        let mut work = JoinSet::new();
        let mut done = Ok(());
        loop {
            while work.len() < COMPARES
                && done.is_ok()
                && let Some(some) = todo.pop_front()
            {
                work.spawn(compare_some(line.clone(), plan.clone(), some, self.progress.clone()));
            }
            // Also after something went wrong: nobody is to be at it any more then.
            match work.join_next().await {
                None => break,
                Some(one) => done = done.and(one.unwrap_or_else(|e| Err(Miss::Never(Fail::Other(e.to_string()))))),
            }
        }
        done?;
        plan.now_sure();
        self.sure.store(true, Ordering::Relaxed);
        (self.tell)(News::Looks(false));
        Ok(())
    }

    /// How far it is, now and then: for the next time, should this one be cut off.
    async fn writes_it_down(&self) -> Infallible {
        loop {
            sleep(WRITES_IT_DOWN).await;
            if self.sure.load(Ordering::Relaxed) {
                let (noted, progress) = (self.noted.clone(), self.progress.clone());
                let _ = spawn_blocking(move || noted.see(&progress)).await;
            }
        }
    }
}

/// What these are called that lie beside each other in the list.
fn tops_of(items: &[Item]) -> Vec<String> {
    let mut seen = HashSet::new();
    items.iter().filter_map(|i| i.name.split(['/', '\\']).find(|p| !p.is_empty())).filter(|n| seen.insert(n.to_lowercase())).map(str::to_string).collect()
}

/// One question about parts that lie here.
async fn compare_some(line: Connection, plan: Arc<Plan>, some: Vec<Part>, progress: Arc<Progress>) -> Result<(), Miss> {
    const ONE: usize = size_of::<Mark>();
    let (own, parts) = (plan.clone(), some.clone());
    let mine = blocking(move || Ok(own.marks(&parts))).await?;
    let asks: Vec<Part> = some.iter().zip(&mine).filter(|(_, m)| m.is_some()).map(|(p, _)| *p).collect();
    let theirs = if asks.is_empty() { Vec::new() } else { asked_for(&line, &Part::write(MARKS, &plan.mark, &asks), asks.len() * ONE).await? };
    if theirs.len() != asks.len() * ONE {
        return Err(never(not_right()));
    }
    blocking(move || {
        let mut theirs = theirs.chunks_exact(ONE);
        for (p, mine) in some.iter().zip(&mine) {
            let is_same = mine.is_some_and(|m| theirs.next() == Some(&m[..]));
            if plan.looked(p, is_same)? {
                progress.done.fetch_add(u64::from(p.len), Ordering::Relaxed);
            }
        }
        Ok(())
    })
    .await
}

/// A line to the other PC that knows we have the code.
async fn reach(net: &Net, me: &Endpoint, code: &Code) -> Result<Connection, Miss> {
    let to = match net {
        Net::World => EndpointAddr::from(code.key().public()),
        #[cfg(test)]
        Net::Relayed => EndpointAddr::from(code.key().public()),
        #[cfg(test)]
        Net::Here(own) => own.at.lock().unwrap().clone().filter(|a| a.id == code.key().public()).ok_or(Miss::Line)?,
    };
    let line = timeout(PATIENCE, me.connect(to, SPEAKS)).await.map_err(|_| Miss::Line)?.map_err(|_| Miss::Line)?;
    match timeout(PATIENCE, asked_for(&line, &code.proof(), 16)).await {
        Ok(Ok(_)) => Ok(line),
        Ok(Err(why)) => Err(why),
        Err(_) => Err(Miss::Line),
    }
}

/// What a broken line means.
fn why(line: &Connection) -> Miss {
    match line.close_reason() {
        Some(ConnectionError::ApplicationClosed(c)) => match u32::try_from(c.error_code.into_inner()).unwrap_or(DONE) {
            STOPPED => Miss::Over(Fail::Other(crate::i18n::tr("Там остановили передачу", "The transfer was stopped on the other computer").into())),
            WRONG_CODE => Miss::Over(Fail::Other(crate::i18n::tr("Код неверный", "Invalid code").into())),
            FULL => never(crate::i18n::tr("Эти файлы уже забирают слишком многие. Попробуйте позже", "Too many recipients are downloading these files. Try again later")),
            _ => Miss::Line,
        },
        _ => Miss::Line,
    }
}

/// Asks, and gives back what was answered.
async fn asked_for(line: &Connection, what: &[u8], most: usize) -> Result<Vec<u8>, Miss> {
    let talk = async {
        let (mut to, mut from) = line.open_bi().await.ok()?;
        to.write_all(what).await.ok()?;
        to.finish().ok()?;
        // Packed it is never longer than plain: more than that isn't ours. But why
        // something can't be sent may take more words than a small file has bytes.
        from.read_to_end(most.max(MOST_WORDS) + 1).await.ok()
    };
    let Some(mut all) = talk.await else { return Err(why(line)) };
    if all.is_empty() {
        return Err(why(line));
    }
    let kind = all[0];
    all.drain(..1);
    if kind == OTHER_LIST {
        return Err(Miss::OtherList);
    }
    if kind == TROUBLE {
        return Err(Miss::Never(Fail::Other(if all.is_empty() { not_right().into() } else { String::from_utf8_lossy(&all).chars().take(400).collect() })));
    }
    grown(kind, all, most).ok_or_else(|| never(not_right()))
}

/// How many pieces are asked for at once: more as long as they come quickly,
/// fewer when they take long. So a line is full, and never far behind.
struct Gate {
    lets: AtomicUsize,
    /// The line is gone: nobody waits any more.
    over: AtomicBool,
}

impl Gate {
    fn new() -> Gate {
        Gate { lets: AtomicUsize::new(AT_FIRST), over: AtomicBool::new(false) }
    }

    const QUICK: Duration = Duration::from_secs(2);
    const SLOW: Duration = Duration::from_secs(6);

    fn came_in(&self, took: Duration) {
        let next = |n: usize| {
            if took < Gate::QUICK {
                (n + 1).min(AT_ONCE)
            } else if took > Gate::SLOW {
                n.saturating_sub(1).max(AT_LEAST)
            } else {
                n
            }
        };
        let _ = self.lets.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(next(n)));
    }

    fn lets(&self, which: usize) -> bool {
        which < self.lets.load(Ordering::Relaxed)
    }
}

impl Taker {
    /// Everything that is left, over several lines. Ends with one of them, or when
    /// they broke. When something else is offered the first line stays.
    async fn all_of_it(&self, first: Connection, plan: &Arc<Plan>) -> Result<Connection, Miss> {
        let left = Arc::new(Mutex::new(plan.batches()));
        let lines = Arc::new(RwLock::new(vec![first.clone()]));
        let turn = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(Gate::new());
        let mut work = JoinSet::new();
        for which in 0..AT_ONCE {
            let (lines, turn, plan, left, progress, gate, noted) = (lines.clone(), turn.clone(), plan.clone(), left.clone(), self.progress.clone(), gate.clone(), self.noted.clone());
            #[cfg(test)]
            let net = self.net.clone();
            work.spawn(async move {
                loop {
                    while !gate.lets(which) {
                        if gate.over.load(Ordering::Relaxed) || left.lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
                            return Ok(());
                        }
                        sleep(Duration::from_millis(20)).await;
                    }
                    if gate.over.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    #[cfg(test)]
                    if let Net::Here(own) = &net {
                        own.may_ask(&gate).await;
                    }
                    let begun = Instant::now();
                    let Some(batch) = left.lock().unwrap_or_else(PoisonError::into_inner).pop_front() else { return Ok(()) };
                    let line = {
                        let all = lines.read().unwrap_or_else(PoisonError::into_inner);
                        all[turn.fetch_add(1, Ordering::Relaxed) % all.len()].clone()
                    };
                    #[cfg(test)]
                    if let Net::Here(own) = &net
                        && own.cut.swap(false, Ordering::Relaxed)
                    {
                        close(&line, DONE);
                    }
                    let size: usize = batch.iter().map(|p| p.len as usize).sum();
                    let data = asked_for(&line, &Part::write(PIECES, &plan.mark, &batch), size).await?;
                    if data.len() != size {
                        return Err(never(not_right()));
                    }
                    gate.came_in(begun.elapsed());
                    let (own, count) = (plan.clone(), progress.clone());
                    blocking(move || own.write(&batch, &data).map(|()| count.done.fetch_add(size as u64, Ordering::Relaxed))).await?;
                    noted.comes();
                    #[cfg(test)]
                    if let Net::Here(own) = &net {
                        own.came.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
        let done = self.see_to_it(&first, &lines, &mut work).await;
        // What the others had asked for and didn't get is missing still, so it is
        // asked for the next time.
        if let Err(why) = &done {
            gate.over.store(true, Ordering::Relaxed);
            let stays = usize::from(matches!(why, Miss::OtherList));
            for line in lines.read().unwrap_or_else(PoisonError::into_inner).iter().skip(stays) {
                close(line, DONE);
            }
            while work.join_next().await.is_some() {}
        }
        done
    }

    /// Waits until all have done their work, and gets more lines meanwhile.
    async fn see_to_it(&self, first: &Connection, lines: &Arc<RwLock<Vec<Connection>>>, work: &mut JoinSet<Result<(), Miss>>) -> Result<Connection, Miss> {
        let mut more = JoinSet::new();
        let mut way = None;
        let mut wanted = LINES - 1;
        let mut now_and_then = interval(Duration::from_millis(300));
        loop {
            tokio::select! {
                one = work.join_next() => match one {
                    None => return Ok(first.clone()),
                    Some(Ok(Ok(()))) => {}
                    Some(Ok(Err(miss))) => return Err(miss),
                    Some(Err(e)) => return Err(Miss::Never(Fail::Other(e.to_string()))),
                },
                Some(line) = more.join_next() => if let Ok(Ok(line)) = line {
                    lines.write().unwrap_or_else(PoisonError::into_inner).push(line);
                },
                _ = now_and_then.tick() => {
                    let now = is_straight(first);
                    if now.is_some() && now != way {
                        way = now;
                        (self.tell)(News::Here { straight: now == Some(true) });
                    }
                    // Through a relay more lines bring nothing: it lets through what it lets through.
                    if now == Some(true) && wanted > 0 {
                        wanted -= 1;
                        let (net, me, code) = (self.net.clone(), self.me.clone(), self.code.clone());
                        more.spawn(async move { reach(&net, &me, &code).await });
                    }
                }
            }
        }
    }
}

/// How fast it goes, over the last few seconds, and how long it still takes.
#[derive(Default, Clone, Debug)]
pub struct Pace(VecDeque<(Instant, u64)>);

impl Pace {
    const OVER: Duration = Duration::from_secs(4);

    pub fn see(&mut self, now: Instant, done: u64) {
        // Somebody new begins at nothing.
        if self.0.back().is_some_and(|(_, d)| *d > done) {
            self.0.clear();
        }
        self.0.push_back((now, done));
        while self.0.len() > 2 && self.0.front().is_some_and(|(t, _)| now.duration_since(*t) > Pace::OVER) {
            self.0.pop_front();
        }
    }

    /// Bytes in a second; None: nothing came lately, or it only began.
    pub fn speed(&self) -> Option<u64> {
        let ((t0, d0), (t1, d1)) = (self.0.front()?, self.0.back()?);
        let t = t1.duration_since(*t0).as_secs_f64();
        (t >= 0.8 && d1 > d0).then(|| ((d1 - d0) as f64 / t) as u64)
    }

    /// In seconds.
    pub fn left(&self, total: u64) -> Option<u64> {
        let (speed, done) = (self.speed()?, self.0.back()?.1);
        Some(total.saturating_sub(done) / speed.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::fs::OpenOptions;

    #[test]
    fn a_code_is_read_however_it_was_typed() {
        for _ in 0..50 {
            let code = Code::new().unwrap();
            let text = code.text();
            assert!(text.len() == 19 && Code::read(&text) == Some(code.clone()), "{text}");
            assert!(Code::read(&text.to_lowercase().replace('-', " ")) == Some(code.clone()));
            assert!(Code::read(&format!("Take it with {text} please")) == Some(code));
        }
        let one = Code::read("0123-4567-89AB-CDEF").unwrap();
        assert!(Code::read("oi23 4567 89ab cdef").unwrap() == one && one.text() == "0123-4567-89AB-CDEF");
        for wrong in ["", "0123", "0123-4567-89AB-CDE", "0123-4567-89AB-CDEFG", "0123-4567-89AB-CD!F", "ছবি"] {
            assert!(Code::read(wrong).is_none(), "{wrong}");
        }
        assert_eq!(format!("{one:?}"), "Code", "it is a secret");
    }

    #[test]
    fn both_make_the_same_keys_and_only_from_the_same_code() {
        let (a, b) = (Code::new().unwrap(), Code::new().unwrap());
        assert_eq!(a.key().public(), Code::read(&a.text()).unwrap().key().public());
        assert!(a.key().public() != b.key().public() && a.proof() != b.proof() && a.proof() != a.key().to_bytes());
        // Whoever gets it is the same one the next time, and another one with another code.
        let mine = |c: &Code, n: u8| c.key_of_mine(&[n; 32]).public();
        assert!(mine(&a, 1) == mine(&a, 1) && mine(&a, 1) != mine(&a, 2) && mine(&a, 1) != mine(&b, 1) && mine(&a, 1) != a.key().public());
    }

    #[test]
    fn only_what_gets_smaller_is_packed() {
        let words = b"the same words again and again, ".repeat(4000);
        let (kind, small) = shrunk(words.clone());
        assert!(kind == PACKED && small.len() < words.len() / 10);
        assert!(grown(kind, small.clone(), words.len()) == Some(words.clone()));
        assert!(grown(kind, small, words.len() - 1).is_none(), "more than was asked for");
        let mut noise = vec![0u8; 100_000];
        unsafe { BCryptGenRandom(None, &mut noise, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().unwrap();
        assert!(shrunk(noise.clone()) == (PLAIN, noise));
        assert!(shrunk(Vec::new()) == (PLAIN, Vec::new()) && grown(7, vec![1], 9).is_none());
    }

    #[test]
    fn nobody_can_ask_for_more_than_a_piece() {
        let part = |file, from, len| Part { file, from, len };
        let some = [part(1, 5, 100), part(7, 1 << 40, 1)];
        let said = |all: &[Part], most| {
            let out = Part::write(PIECES, &[7; 16], all);
            assert!(out[0] == PIECES && out[1..17] == [7; 16]);
            Part::read(&out[17..], most)
        };
        assert_eq!(said(&some, PIECE), Some(some.to_vec()));
        assert!(Part::read(&[], PIECE).is_none() && Part::read(&[1, 2, 3], PIECE).is_none());
        let much = [part(0, 0, PIECE as u32), part(1, 0, 1)];
        assert!(said(&much, PIECE).is_none() && said(&much, COMPARED_AT_ONCE).is_some());
        assert!(said(&[part(0, 0, PIECE as u32 + 1)], COMPARED_AT_ONCE).is_none(), "no part is larger than a piece");
        assert!(said(&vec![part(0, 0, 0); FILES_AT_ONCE + 1], PIECE).is_none());
    }

    #[test]
    fn what_comes_is_called_by_what_lies_beside_each_other() {
        let item = |name: &str| Item { name: name.into(), size: 0, modified: 0, is_dir: false };
        assert_eq!(tops_of(&[item("s/1"), item("S/2"), item("big"), item(r"/deep\\er/x"), item("")]), ["s", "big", "deep"]);
    }

    #[test]
    fn two_names_that_would_be_one_there_stay_two() {
        let mut taken = HashSet::new();
        let mut name = |n: &str, is_dir| name_there(n, is_dir, &mut taken);
        assert_eq!((name("Trip", true), name("Trip/a.txt", false), name("Trip/A.TXT", false)), ("Trip".into(), "Trip/a.txt".into(), "Trip/A (2).TXT".into()));
        assert_eq!((name("Trip/note", false), name("Trip/note.", false), name("Trip/note. ", false)), ("Trip/note".into(), "Trip/note (2)".into(), "Trip/note (3)".into()));
        assert_eq!((name("Trip.", true), name(".git", false), name(".GIT", false)), ("Trip.".into(), ".git".into(), ".GIT (2)".into()));
    }

    #[test]
    fn what_is_whole_is_never_thrown_away() {
        let b = Both::new("away whole");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(3 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        let progress = Arc::new(Progress::default());
        let its = progress.clone();
        // Stop is pressed the moment the last of it is here.
        std::thread::spawn(move || {
            while its.done.load(Ordering::Relaxed) < 3 * PIECE as u64 {
                std::thread::yield_now();
            }
            its.stop.store(true, Ordering::Relaxed);
        });
        let inbox = b.dir.0.join("in");
        match fetch_in(b.net.clone(), b.book("there"), &offer.code, &inbox, None, &progress, |_| {}) {
            Ok(there) => assert_eq!((there, std::fs::metadata(inbox.join("a.bin")).unwrap().len()), (vec![inbox.join("a.bin")], 3 * PIECE as u64)),
            Err(why) => assert!(matches!(why, Fail::Cancelled) && inbox.join("CorpaIs.part/a.bin").exists(), "it is all there, or what came of it"),
        }
    }

    #[test]
    fn a_slow_line_is_asked_for_less() {
        let gate = Gate::new();
        (0..200).for_each(|_| gate.came_in(Duration::from_millis(50)));
        assert!(gate.lets(AT_ONCE - 1));
        gate.came_in(Duration::from_secs(4));
        assert!(gate.lets(AT_ONCE - 1), "neither quick nor slow");
        (0..200).for_each(|_| gate.came_in(Duration::from_secs(9)));
        assert!(gate.lets(AT_LEAST - 1) && !gate.lets(AT_LEAST));
    }

    #[test]
    fn the_speed_is_that_of_the_last_seconds() {
        let (t, mut p) = (Instant::now(), Pace::default());
        assert_eq!((p.speed(), p.left(10)), (None, None));
        for i in 0..=100u64 {
            p.see(t + Duration::from_millis(100 * i), i * 1000 * if i > 50 { 1 } else { 0 });
        }
        for i in 101..=150u64 {
            p.see(t + Duration::from_millis(100 * i), i * 1000);
        }
        assert_eq!((p.speed(), p.left(250_000)), (Some(10_000), Some(10)));
        p.see(t + Duration::from_secs(16), 0);
        assert_eq!(p.speed(), None, "somebody new");
    }

    /// Sends over this very PC, without anybody else's.
    struct Both {
        dir: TestDir,
        net: Net,
        news: Arc<Mutex<Vec<News>>>,
    }

    impl Both {
        fn new(name: &str) -> Both {
            let dir = TestDir::new(name);
            std::fs::create_dir(dir.0.join("in")).unwrap();
            Both { dir, net: Net::Here(Arc::default()), news: Arc::default() }
        }

        /// What the PC here writes down, or the one there.
        fn book(&self, whose: &str) -> Book {
            Book::at(&self.dir.0.join("data").join(whose))
        }

        fn offer(&self, files: Vec<PathBuf>) -> Offer {
            self.offers(files, None)
        }

        fn offers(&self, files: Vec<PathBuf>, was: Option<&Note>) -> Offer {
            self.news.lock().unwrap().clear();
            let told = self.news.clone();
            let offer = offer_in(self.net.clone(), self.book("here"), files, was, move |n| told.lock().unwrap().push(n)).unwrap();
            self.until("it is ready", |n| n.iter().any(|n| matches!(n, News::Ready(..))));
            offer
        }

        fn until(&self, what: &str, done: impl Fn(&[News]) -> bool) {
            let end = Instant::now() + Duration::from_secs(40);
            while !done(&self.news.lock().unwrap()) {
                assert!(Instant::now() < end, "never: {what}: {:?}", self.news.lock().unwrap());
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn get(&self, code: &Code) -> Result<Vec<PathBuf>, Fail> {
            fetch_in(self.net.clone(), self.book("there"), code, &self.dir.0.join("in"), None, &Arc::default(), |_| {})
        }

        /// Goes on with what was cut off there.
        fn get_the_rest(&self, progress: &Arc<Progress>) -> Result<Vec<PathBuf>, Fail> {
            let note = self.book("there").all().remove(0);
            fetch_in(self.net.clone(), self.book("there"), &note.code().unwrap(), &note.into, Some(&note), progress, |_| {})
        }

        /// Somebody who says that he has this, whatever is true.
        fn pretends(&self, list: &str) -> (tokio::runtime::Runtime, Code) {
            let (own, code, net) = (tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap(), Code::new().unwrap(), self.net.clone());
            let list = list.as_bytes().to_vec();
            let items: Vec<Item> = serde_json::from_slice(&list).unwrap();
            let stock = Stock { files: vec![self.dir.0.clone(); items.len()], items, mark: mark(&list), sent: (PLAIN, list) };
            let shop = Arc::new(Shop { proof: code.proof(), chosen: Vec::new(), stock: RwLock::new(Arc::new(stock)), looks: tokio::sync::Mutex::default(), progress: Arc::default(), guests: Arc::default(), came: AtomicUsize::new(0), leaves: Arc::default(), noted: Arc::new(Noted::new(self.book("here"), None)), tell: Box::new(|_| {}) });
            let door = own.block_on(bind(&net, code.key(), true)).unwrap();
            *self.local().at.lock().unwrap() = door.bound_sockets().first().map(|s| EndpointAddr::new(door.id()).with_ip_addr(*s));
            own.spawn(async move {
                let places = Arc::new(Semaphore::new(STRANGERS));
                while let Some(guest) = door.accept().await {
                    tokio::spawn(host(shop.clone(), guest, places.clone().acquire_owned().await.unwrap()));
                }
            });
            (own, code)
        }

        fn local(&self) -> Arc<Local> {
            let Net::Here(own) = &self.net else { panic!() };
            own.clone()
        }

        /// Begins to get it, and stops once so many answers are here.
        fn get_only(&self, code: &Code, answers: usize) {
            let (own, progress) = (self.local(), Arc::new(Progress::default()));
            own.holds(answers);
            let (its, there) = (progress.clone(), own.clone());
            std::thread::spawn(move || {
                there.has(answers);
                its.stop.store(true, Ordering::Relaxed);
            });
            let done = fetch_in(self.net.clone(), self.book("there"), code, &self.dir.0.join("in"), None, &progress, |_| {});
            assert!(matches!(done, Err(Fail::Cancelled)));
            own.holds(0);
        }
    }

    impl Local {
        /// Waits until so many answers are written.
        fn has(&self, answers: usize) {
            let end = Instant::now() + Duration::from_secs(40);
            while self.came.load(Ordering::Relaxed) < answers {
                assert!(Instant::now() < end, "only {} came", self.came.load(Ordering::Relaxed));
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    fn noise(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed | 1;
        (0..len).map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        }).collect()
    }

    #[test]
    fn files_and_folders_arrive_as_they_were() {
        let b = Both::new("away");
        let (film, trip) = (b.dir.0.join("film ছবি.bin"), b.dir.0.join("Trip"));
        let data = noise(5 * PIECE + 123, 7);
        std::fs::write(&film, &data).unwrap();
        std::fs::create_dir_all(trip.join("deep/empty")).unwrap();
        for i in 0..700 {
            std::fs::write(trip.join(format!("deep/{i}.txt")), format!("number {i} ").repeat(i % 40)).unwrap();
        }
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        OpenOptions::new().write(true).open(&film).unwrap().set_modified(then).unwrap();
        // One of that name is there already.
        std::fs::write(b.dir.0.join("in/film ছবি.bin"), "mine").unwrap();
        let offer = b.offer(vec![film.clone(), trip.clone()]);
        let there = b.get(&offer.code).map_err(|e| e.words()).unwrap();
        let inbox = b.dir.0.join("in");
        assert_eq!(there, [inbox.join("Trip"), inbox.join("film ছবি (2).bin")]);
        assert_eq!(std::fs::read(inbox.join("film ছবি.bin")).unwrap(), b"mine", "what is there stays");
        let came = inbox.join("film ছবি (2).bin");
        assert!(std::fs::read(&came).unwrap() == data);
        assert_eq!(std::fs::metadata(&came).unwrap().modified().unwrap(), then);
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", came.display())).unwrap().contains("ZoneId=3"));
        assert!(inbox.join("Trip/deep/empty").is_dir());
        for i in 0..700 {
            assert_eq!(std::fs::read(inbox.join(format!("Trip/deep/{i}.txt"))).unwrap(), std::fs::read(trip.join(format!("deep/{i}.txt"))).unwrap());
        }
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 3, "nothing else is left");
        b.until("they have it", |n| n.contains(&News::Taken));
        assert_eq!(offer.progress.part(), 1.0);
        // Once more, for somebody else.
        assert!(b.get(&offer.code).is_ok());
        drop(offer);
        b.until("it ended", |n| n.contains(&News::Ended));
    }

    #[test]
    fn it_is_over_when_everybody_who_takes_it_has_it() {
        let b = Both::new("away two");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(3 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        // One is in the middle of it, and slow.
        let own = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let (me, line) = own.block_on(async {
            let Net::Here(there) = &b.net else { panic!() };
            let to = there.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, SecretKey::generate(), false).await.unwrap();
            let line = me.connect(to, SPEAKS).await.unwrap();
            assert!(asked_for(&line, &offer.code.proof(), 16).await.is_ok() && asked_for(&line, &[LIST], 1 << 20).await.is_ok());
            (me, line)
        });
        assert!(b.get(&offer.code).is_ok(), "another one is quicker");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!b.news.lock().unwrap().contains(&News::Taken), "the first one still needs it");
        own.block_on(async {
            assert!(asked_for(&line, &[HAVE_ALL], 16).await.is_ok());
            close(&line, DONE);
            me.close().await;
        });
        b.until("both have it", |n| n.contains(&News::Taken));
        assert!(b.book("here").all().is_empty(), "nobody needs anything more");
        // A third one only looks what there is; and then it begins, and leaves in the
        // middle. That one may come back.
        b.news.lock().unwrap().clear();
        for (has, then) in [(false, News::Taken), (true, News::Gone)] {
        b.news.lock().unwrap().clear();
        own.block_on(async {
            let Net::Here(there) = &b.net else { panic!() };
            let to = there.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, SecretKey::generate(), false).await.unwrap();
            let line = me.connect(to, SPEAKS).await.unwrap();
            assert!(asked_for(&line, &offer.code.proof(), 16).await.is_ok() && asked_for(&line, &[LIST], 1 << 20).await.is_ok());
            assert!(!has || asked_for(&line, &[&[HAVE], &7u64.to_le_bytes()[..]].concat(), 16).await.is_ok());
            me.close().await;
        });
        b.until("it is told", |n| n.iter().any(|n| matches!(n, News::Gone | News::Taken)));
        assert_eq!(b.news.lock().unwrap().iter().filter(|n| matches!(n, News::Gone | News::Taken)).collect::<Vec<_>>(), [&then]);
        }
        // The first one never said how much it had.
        assert_eq!(offer.seen().iter().map(|s| s.has_all).collect::<Vec<_>>(), [true, false]);
    }

    /// Three take it at the same time: each has a count of its own, and the one
    /// bar isn't full while the others still wait.
    #[test]
    fn with_several_each_has_its_own_count() {
        let b = Both::new("away several");
        let file = b.dir.0.join("a.bin");
        let data = noise(20 * PIECE, 5);
        std::fs::write(&file, &data).unwrap();
        let offer = b.offer(vec![file]);
        assert!(offer.seen().is_empty());
        let piece = |n: usize| (n * PIECE) as u64;
        // Two stop in the middle and wait.
        let mut waits = Vec::new();
        for (who, n) in [("one", 5), ("two", 15)] {
            let own = Arc::new(Local { at: Mutex::new(b.local().at.lock().unwrap().clone()), ..Local::default() });
            own.holds(n);
            let (net, book, code, into, progress) = (Net::Here(own.clone()), b.book(who), offer.code.clone(), b.dir.0.join(who), Arc::new(Progress::default()));
            std::fs::create_dir(&into).unwrap();
            let its = progress.clone();
            let gets = std::thread::spawn(move || fetch_in(net, book, &code, &into, None, &its, |_| {}));
            own.has(n);
            waits.push((own, gets, progress));
        }
        let until = |what: &str, is: &dyn Fn(&[Seen]) -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !is(&offer.seen()) {
                assert!(Instant::now() < end, "never: {what}: {:?}", offer.seen());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until("both are counted", &|s| s.iter().map(|s| s.done).eq([piece(5), piece(15)]));
        assert_eq!(offer.seen().iter().map(|s| (s.number, s.is_there, s.has_all)).collect::<Vec<_>>(), [(1, true, false), (2, true, false)]);
        assert_eq!(offer.progress.done.load(Ordering::Relaxed), piece(10), "what each has on average");
        // A third one is quicker than both.
        assert!(b.get(&offer.code).is_ok());
        until("the third has it all", &|s| s.len() == 3 && s[2] == Seen { number: 3, done: piece(20), is_there: false, has_all: true });
        assert!(!b.news.lock().unwrap().contains(&News::Taken) && b.book("here").all().len() == 1, "two still need it");
        // The first goes in the middle of it, and comes back as somebody new.
        let (own, gets, progress) = waits.remove(0);
        progress.stop.store(true, Ordering::Relaxed);
        assert!(gets.join().unwrap().is_err());
        until("it is gone", &|s| !s[0].is_there && s[0].done == piece(5));
        assert!(!b.news.lock().unwrap().contains(&News::Gone), "the second is still at it");
        own.holds(0);
        let note = b.book("one").all().remove(0);
        assert!(fetch_in(Net::Here(own), b.book("one"), &offer.code, &note.into, Some(&note), &Arc::default(), |_| {}).is_ok());
        until("it has it all, and is the one it was", &|s| s.len() == 3 && s[0].has_all && s[0].number == 1);
        waits[0].0.holds(0);
        assert!(waits.remove(0).1.join().unwrap().is_ok());
        b.until("all have it", |n| n.contains(&News::Taken));
        assert!(["one", "two", "in"].iter().all(|d| std::fs::read(b.dir.0.join(d).join("a.bin")).unwrap() == data));
        assert!(b.book("here").all().is_empty());
    }

    /// One has it all, another one only a part, and then this PC crashes: that one
    /// still needs it.
    #[test]
    fn it_isnt_forgotten_while_somebody_has_only_a_part() {
        let b = Both::new("away part");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(12 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        b.get_only(&offer.code, 4);
        b.until("it is gone", |n| n.contains(&News::Gone));
        std::fs::create_dir(b.dir.0.join("other")).unwrap();
        assert!(fetch_in(b.net.clone(), b.book("other"), &offer.code, &b.dir.0.join("other"), None, &Arc::default(), |_| {}).is_ok());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!b.news.lock().unwrap().contains(&News::Taken));
        offer.leave();
        b.until("it ended", |n| n.contains(&News::Ended));
        let note = b.book("here").all().remove(0);
        let _offer = b.offers(note.files.clone(), Some(&note));
        assert!(b.get_the_rest(&Arc::default()).is_ok());
        b.until("now all have it", |n| n.contains(&News::Taken));
        assert!(b.book("here").all().is_empty());
    }

    /// Both PCs crash. While the one that comes back is still comparing what it has,
    /// another one gets everything: the first one still needs the code.
    #[test]
    fn one_that_is_still_comparing_is_missed_too() {
        let b = Both::new("away compares");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(12 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        let own = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        own.block_on(async {
            let to = b.local().at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, SecretKey::generate(), false).await.unwrap();
            let line = me.connect(to, SPEAKS).await.unwrap();
            assert!(asked_for(&line, &offer.code.proof(), 16).await.is_ok());
            let list = asked_for(&line, &[LIST], 1 << 20).await.ok().unwrap();
            let part = Part { file: 0, from: 0, len: PIECE as u32 };
            assert_eq!(asked_for(&line, &Part::write(MARKS, &mark(&list), &[part]), 16).await.ok().unwrap(), mark(&noise(PIECE, 5)));
            assert!(tokio::task::block_in_place(|| b.get(&offer.code)).is_ok());
            assert!(offer.seen().len() == 1 && !b.news.lock().unwrap().contains(&News::Taken));
            me.close().await;
        });
        b.until("it is gone", |n| n.contains(&News::Gone));
        assert!(!b.news.lock().unwrap().contains(&News::Taken) && b.book("here").all().len() == 1);
    }

    /// The drive is full, or something is in the way, while room is made for it.
    #[test]
    fn what_cant_even_begin_leaves_nothing() {
        let b = Both::new("away begins");
        // Both would be the same file here, so the second one can't be made.
        let (_there, code) = b.pretends(r#"[{"n":"Game","d":true},{"n":"Game/a.bin","s":600000},{"n":"Game/A.BIN","s":600000}]"#);
        assert!(b.get(&code).is_err());
        assert!(b.book("there").all().is_empty() && std::fs::read_dir(b.dir.0.join("in")).unwrap().count() == 0);
    }

    #[test]
    fn a_drive_that_is_away_is_waited_for() {
        let b = Both::new("away unplugged");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(12 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file]);
        b.get_only(&offer.code, 4);
        let (inbox, elsewhere) = (b.dir.0.join("in"), b.dir.0.join("unplugged"));
        std::fs::rename(&inbox, &elsewhere).unwrap();
        assert_eq!(b.book("there").all().len(), 1, "it is still offered");
        assert_eq!(b.get_the_rest(&Arc::default()).unwrap_err().words(), "Папки, куда это приходило, сейчас нет");
        std::fs::rename(&elsewhere, &inbox).unwrap();
        assert!(b.get_the_rest(&Arc::default()).is_ok() && inbox.join("a.bin").exists());
    }

    #[test]
    fn what_is_given_up_goes_and_the_users_own_file_stays() {
        let b = Both::new("away given up");
        let game = b.dir.0.join("Game");
        std::fs::create_dir_all(game.join("deep/deeper")).unwrap();
        std::fs::write(game.join("a.bin"), noise(12 * PIECE, 5)).unwrap();
        std::fs::write(game.join("deep/deeper/b.txt"), "b").unwrap();
        let offer = b.offer(vec![game]);
        for own in [false, true] {
            b.get_only(&offer.code, 13);
            let (note, half) = (b.book("there").all().remove(0), b.dir.0.join("in/CorpaIs.part"));
            assert!(half.join("Game/deep/deeper/b.txt").exists());
            if own {
                std::fs::write(half.join("Game/deep/mine.txt"), "mine").unwrap();
            }
            give_up(&b.book("there"), &note).map_err(|e| e.words()).unwrap();
            assert!(b.book("there").all().is_empty() && half.exists() == own);
            assert!(!half.join("Game/a.bin").exists() && !half.join("Game/deep/deeper").exists());
            assert_eq!(half.join("Game/deep/mine.txt").exists(), own);
        }
    }

    /// Somebody who offers another list each time and never sends anything.
    #[test]
    fn a_list_that_changes_without_end_is_given_up() {
        let b = Both::new("away endless");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(2 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![file.clone()]);
        let stop = Arc::new(AtomicBool::new(false));
        let (ends, its) = (stop.clone(), file.clone());
        let changes = std::thread::spawn(move || {
            let mut n = 1;
            while !ends.load(Ordering::Relaxed) {
                n += 1;
                let when = SystemTime::UNIX_EPOCH + Duration::from_millis(1_600_000_000_000 + n);
                let _ = OpenOptions::new().write(true).open(&its).and_then(|f| f.set_modified(when));
            }
        });
        let why = b.get(&offer.code).err().map(|e| e.words());
        stop.store(true, Ordering::Relaxed);
        changes.join().unwrap();
        // It may also have slipped through between two changes.
        assert!(why.as_ref().is_none_or(|w| w.contains("всё время меняется")), "{why:?}");
        assert!(why.is_none() || b.get(&offer.code).is_ok());
    }

    #[test]
    fn without_the_code_nobody_gets_anything() {
        let b = Both::new("away code");
        let file = b.dir.0.join("a.txt");
        std::fs::write(&file, "secret").unwrap();
        let offer = b.offer(vec![file]);
        // Somebody who knows where it is, but not the code.
        let own = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        own.block_on(async {
            let Net::Here(own) = &b.net else { return };
            let to = own.at.lock().unwrap().clone().unwrap();
            let me = bind(&b.net, SecretKey::generate(), false).await.unwrap();
            for first in [vec![LIST], Code::new().unwrap().proof().to_vec()] {
                let line = me.connect(to.clone(), SPEAKS).await.unwrap();
                assert!(asked_for(&line, &first, 1 << 20).await.is_err());
                assert!(asked_for(&line, &[LIST], 1 << 20).await.is_err());
            }
            me.close().await;
        });
        assert!(!b.news.lock().unwrap().iter().any(|n| matches!(n, News::Here { .. } | News::Taken)));
        drop(offer);
    }

    #[test]
    fn it_goes_on_where_it_was_when_the_line_breaks() {
        let b = Both::new("away again");
        let file = b.dir.0.join("big.bin");
        let data = noise(200 * PIECE, 3);
        std::fs::write(&file, &data).unwrap();
        let offer = b.offer(vec![file]);
        let (net, code, inbox, progress) = (b.net.clone(), offer.code.clone(), b.dir.0.join("in"), Arc::new(Progress::default()));
        let (its, book) = (progress.clone(), b.book("there"));
        let gone = Arc::new(AtomicUsize::new(0));
        let seen = gone.clone();
        let own = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let there = own.block_on(async move {
            let to = inbox.clone();
            let Net::Here(local) = net.clone() else { unreachable!() };
            let me = bind(&net, SecretKey::generate(), false).await.unwrap();
            let tell: Teller = Arc::new(move |n| {
                if n == News::Gone {
                    seen.fetch_add(1, Ordering::Relaxed);
                }
            });
            let taker = Taker { net, me, code, dir: inbox, progress: its.clone(), tell, noted: Arc::new(Noted::new(book, None)), sure: true.into() };
            let getting = taker.take(None);
            // Cuts a line once a part of it is here.
            let cut = async {
                while its.done.load(Ordering::Relaxed) < 5 * PIECE as u64 {
                    sleep(Duration::from_millis(1)).await;
                }
                local.cut.store(true, Ordering::Relaxed);
                std::future::pending::<()>().await;
            };
            let (plan, line) = tokio::select! { done = getting => done.ok().unwrap(), () = cut => unreachable!() };
            close(&line, DONE);
            plan.settle(&to)
        });
        assert!(std::fs::read(&there[0]).unwrap() == data);
        assert_eq!(gone.load(Ordering::Relaxed), 1, "the line was gone once");
        assert_eq!(progress.done.load(Ordering::Relaxed), data.len() as u64, "nothing was written twice");
    }

    #[test]
    fn only_a_file_that_changed_meanwhile_comes_again() {
        let b = Both::new("away changed");
        let game = b.dir.0.join("Game");
        std::fs::create_dir_all(game.join("saves")).unwrap();
        for i in 0..40 {
            std::fs::write(game.join(format!("{i}.txt")), format!("level {i}")).unwrap();
        }
        std::fs::write(game.join("a.bin"), noise(3 * PIECE, 1)).unwrap();
        let offer = b.offer(vec![game.clone()]);
        // Before anything went: it isn't as it was when it was looked through.
        let new = noise(2 * PIECE + 9, 2);
        std::fs::write(game.join("a.bin"), &new).unwrap();
        std::fs::remove_file(game.join("7.txt")).unwrap();
        std::fs::write(game.join("saves/new.txt"), "new").unwrap();
        assert_eq!(b.get(&offer.code).map_err(|e| e.words()).unwrap(), [b.dir.0.join("in/Game")]);
        let there = b.dir.0.join("in/Game");
        assert!(std::fs::read(there.join("a.bin")).unwrap() == new);
        assert!(!there.join("7.txt").exists() && std::fs::read_to_string(there.join("saves/new.txt")).unwrap() == "new");
        assert_eq!(std::fs::read_to_string(there.join("39.txt")).unwrap(), "level 39");
        b.until("they have it", |n| n.contains(&News::Taken));
    }

    #[test]
    fn a_file_that_nobody_can_read_stops_it_and_what_came_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let b = Both::new("away locked");
        let (one, two) = (b.dir.0.join("one.bin"), b.dir.0.join("two.bin"));
        std::fs::write(&one, noise(2 * PIECE, 1)).unwrap();
        std::fs::write(&two, noise(2 * PIECE, 2)).unwrap();
        let offer = b.offer(vec![one, two.clone()]);
        b.get_only(&offer.code, 3);
        // Another program has it all to itself.
        let held = std::fs::File::options().read(true).share_mode(0).open(&two).unwrap();
        let why = b.get_the_rest(&Arc::default()).unwrap_err().words();
        assert!(why.contains("two.bin") && why.contains("сейчас не прочитать"), "{why}");
        drop(held);
        // Nothing was lost, and it goes on.
        assert_eq!(b.get_the_rest(&Arc::default()).map_err(|e| e.words()).unwrap().len(), 2);
        assert!(std::fs::read(b.dir.0.join("in/two.bin")).unwrap() == noise(2 * PIECE, 2));
        assert_eq!(std::fs::read_dir(b.dir.0.join("in")).unwrap().count(), 2);
    }

    #[test]
    fn what_was_stopped_goes_on_where_it_was() {
        let b = Both::new("away stop");
        let file = b.dir.0.join("a.bin");
        let data = noise(50 * PIECE, 1);
        std::fs::write(&file, &data).unwrap();
        let offer = b.offer(vec![file]);
        b.get_only(&offer.code, 20);
        let (inbox, note) = (b.dir.0.join("in"), b.book("there").all().remove(0));
        assert!(inbox.join("CorpaIs.part/a.bin").exists());
        assert_eq!(note.percent(), 40);
        assert_eq!((note.name.as_str(), note.more, note.sends), ("a.bin", 0, false));
        // The one who sends counted only what really arrived.
        let progress = Arc::new(Progress::default());
        assert_eq!(b.get_the_rest(&progress).map_err(|e| e.words()).unwrap(), [inbox.join("a.bin")]);
        assert!(std::fs::read(inbox.join("a.bin")).unwrap() == data);
        assert_eq!(progress.done.load(Ordering::Relaxed), data.len() as u64);
        b.until("they have it", |n| n.contains(&News::Taken));
        assert!(b.book("there").all().is_empty() && b.book("here").all().is_empty(), "nothing is written down any more");
        assert_eq!(std::fs::read_dir(b.dir.0.join("data/there")).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>(), ["unfinished.key"]);
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 1);
        assert!(offer.seen().iter().all(|s| s.has_all), "the one who was here before is the same");
        // Stopped before anything came, nothing stays.
        let progress = Arc::new(Progress { stop: true.into(), ..Progress::default() });
        assert!(fetch_in(b.net.clone(), b.book("there"), &offer.code, &inbox, None, &progress, |_| {}).is_err());
        assert!(b.book("there").all().is_empty() && std::fs::read_dir(&inbox).unwrap().count() == 1);
    }

    /// The PC of the one who sends goes off in the middle of it. Later the same
    /// code works again, and the other one only has to wait.
    #[test]
    fn whoever_sends_may_crash_and_goes_on_with_the_same_code() {
        let b = Both::new("away crash here");
        let game = b.dir.0.join("Game");
        std::fs::create_dir(&game).unwrap();
        let (a, z) = (noise(20 * PIECE, 1), noise(20 * PIECE, 9));
        std::fs::write(game.join("a.bin"), &a).unwrap();
        std::fs::write(game.join("z.bin"), noise(20 * PIECE, 5)).unwrap();
        let offer = b.offer(vec![game.clone()]);
        b.local().holds(24);
        let (code, progress) = (offer.code.clone(), Arc::new(Progress::default()));
        let told: Arc<Mutex<Vec<News>>> = Arc::default();
        let (net, its, book, inbox, hears) = (b.net.clone(), progress.clone(), b.book("there"), b.dir.0.join("in"), told.clone());
        let getting = {
            let code = code.clone();
            std::thread::spawn(move || fetch_in(net, book, &code, &inbox, None, &its, move |n| hears.lock().unwrap().push(n)))
        };
        b.local().has(24);
        assert_eq!(progress.done.load(Ordering::Relaxed), 24 * PIECE as u64);
        offer.leave();
        b.until("it ended", |n| n.contains(&News::Ended));
        let note = b.book("here").all().remove(0);
        assert!(note.sends && note.code() == Some(code.clone()) && note.files == [game.clone()] && note.name == "Game");
        // One of its files is another one by now, and one was added before all others.
        std::fs::write(game.join("z.bin"), &z).unwrap();
        std::fs::write(game.join("0.txt"), "first").unwrap();
        let offer = b.offers(note.files.clone(), Some(&note));
        b.local().holds(0);
        assert_eq!(offer.code.text(), code.text());
        assert_eq!(getting.join().unwrap().map_err(|e| e.words()).unwrap(), [b.dir.0.join("in/Game")]);
        let there = b.dir.0.join("in/Game");
        assert!(std::fs::read(there.join("a.bin")).unwrap() == a && std::fs::read(there.join("z.bin")).unwrap() == z);
        assert_eq!(std::fs::read_to_string(there.join("0.txt")).unwrap(), "first");
        assert!(told.lock().unwrap().contains(&News::Gone));
        b.until("they have it", |n| n.contains(&News::Taken));
        assert!(b.book("here").all().is_empty());
    }

    /// The power fails where it comes to: some files are there, but with nothing
    /// or something else in them.
    #[test]
    fn what_a_crash_left_broken_comes_again() {
        let b = Both::new("away crash there");
        let game = b.dir.0.join("Game");
        std::fs::create_dir_all(game.join("deep")).unwrap();
        let big = noise(20 * PIECE + 77, 3);
        std::fs::write(game.join("big.bin"), &big).unwrap();
        for i in 0..300 {
            std::fs::write(game.join(format!("deep/{i}.txt")), noise(900 + i, 1 + i as u32)).unwrap();
        }
        std::fs::write(game.join("empty.txt"), "").unwrap();
        let offer = b.offer(vec![game.clone()]);
        // The large one, and one lot of small ones.
        b.get_only(&offer.code, 22);
        let half = b.dir.0.join("in/CorpaIs.part/Game");
        // What Windows had not written yet when the power went.
        let part = OpenOptions::new().write(true).open(half.join("big.bin")).unwrap();
        part.seek_write(&vec![0; PIECE], 0).unwrap();
        part.seek_write(b"wrong", 9 * PIECE as u64 + 5).unwrap();
        drop(part);
        let small: Vec<PathBuf> = std::fs::read_dir(half.join("deep")).unwrap().map(|e| e.unwrap().path()).collect();
        assert!(small.len() > 10, "{}", small.len());
        std::fs::write(&small[0], vec![0; std::fs::metadata(&small[0]).unwrap().len() as usize]).unwrap();
        std::fs::write(&small[1], "cut").unwrap();
        std::fs::remove_file(&small[2]).unwrap();
        // Something of the user's own is in there: it stays.
        std::fs::write(half.join("mine.txt"), "mine").unwrap();
        let progress = Arc::new(Progress::default());
        assert_eq!(b.get_the_rest(&progress).map_err(|e| e.words()).unwrap(), [b.dir.0.join("in/Game")]);
        let there = b.dir.0.join("in/Game");
        assert!(std::fs::read(there.join("big.bin")).unwrap() == big);
        for i in 0..300 {
            assert!(std::fs::read(there.join(format!("deep/{i}.txt"))).unwrap() == noise(900 + i, 1 + i as u32), "{i}");
        }
        assert_eq!(std::fs::metadata(there.join("empty.txt")).unwrap().len(), 0);
        assert_eq!(std::fs::read_to_string(there.join("mine.txt")).unwrap(), "mine");
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", there.join("big.bin").display())).unwrap().contains("ZoneId=3"));
        assert_eq!(progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
        assert_eq!(std::fs::read_dir(b.dir.0.join("in")).unwrap().count(), 1);
    }

    #[test]
    fn stop_here_ends_it_for_them_too_and_leaves_nothing() {
        let b = Both::new("away over");
        let file = b.dir.0.join("a.bin");
        std::fs::write(&file, noise(20 * PIECE, 1)).unwrap();
        let offer = b.offer(vec![file]);
        b.local().holds(5);
        let (net, code, book, inbox) = (b.net.clone(), offer.code.clone(), b.book("there"), b.dir.0.join("in"));
        let getting = std::thread::spawn(move || fetch_in(net, book, &code, &inbox, None, &Arc::default(), |_| {}));
        b.local().has(5);
        assert_eq!(b.book("here").all().len(), 1);
        drop(offer);
        b.local().holds(0);
        assert_eq!(getting.join().unwrap().unwrap_err().words(), "Там остановили передачу");
        assert!(b.book("here").all().is_empty() && b.book("there").all().is_empty());
        assert_eq!(std::fs::read_dir(b.dir.0.join("in")).unwrap().count(), 0, "nothing half stays");
    }

    /// A drive that is only away is no reason to forget it.
    #[test]
    fn what_cant_go_on_now_can_later_and_what_never_began_is_forgotten() {
        let b = Both::new("away missing");
        let file = b.dir.0.join("a.txt");
        std::fs::write(&file, "text").unwrap();
        b.offer(vec![file.clone()]).leave();
        b.until("it ended", |n| n.contains(&News::Ended));
        let note = b.book("here").all().remove(0);
        std::fs::remove_file(&file).unwrap();
        for (was, stay) in [(Some(&note), 1), (None, 1)] {
            b.news.lock().unwrap().clear();
            let told = b.news.clone();
            let offer = offer_in(b.net.clone(), b.book("here"), vec![file.clone()], was, move |n| told.lock().unwrap().push(n)).unwrap();
            b.until("it can't", |n| n.iter().any(|n| matches!(n, News::Trouble(_))) && n.contains(&News::Ended));
            drop(offer);
            assert_eq!(b.book("here").all().len(), stay);
        }
        std::fs::write(&file, "text").unwrap();
        let offer = b.offers(note.files.clone(), Some(&note));
        assert!(b.get(&offer.code).is_ok());
    }

    /// The other PC in `live_crash`: a program of its own, which is ended the hard
    /// way in the middle of it.
    #[test]
    #[ignore = "a part of live_crash"]
    fn live_crash_there() {
        let Some(what) = std::env::var_os("CORPAIS_CRASH") else { return };
        let what = what.to_string_lossy().into_owned();
        let mut what = what.split('|');
        let (role, dir, code) = (what.next().unwrap(), PathBuf::from(what.next().unwrap()), what.next().unwrap());
        let net = Arc::new(Local::default());
        if role == "sends" {
            let _offer = offer_in(Net::Here(net.clone()), Book::at(&dir.join("data/here")), vec![dir.join("Game")], None, |_| {}).unwrap();
            loop {
                if let Some(at) = net.at.lock().unwrap().clone() {
                    let port = at.ip_addrs().next().unwrap().to_string();
                    std::fs::write(dir.join("door.new"), port).unwrap();
                    let _ = std::fs::rename(dir.join("door.new"), dir.join("door"));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let code = Code::read(code).unwrap();
        let door = what.next().unwrap().parse().unwrap();
        *net.at.lock().unwrap() = Some(EndpointAddr::new(code.key().public()).with_ip_addr(door));
        let _ = fetch_in(Net::Here(net), Book::at(&dir.join("data/there")), &code, &dir.join("in"), None, &Arc::default(), |_| {});
    }

    /// Two programs, one of which is killed without a word at about a third: as
    /// when its PC goes off. Then the same code has to work again, and what comes
    /// is as it was. On 2026-12-30 with 600 MB in 402 files: 173 MB that were
    /// there were compared in 0.8 s, and whoever gets it notices after 31 s that
    /// the other one is gone.
    #[test]
    #[ignore = "ends another program, and takes a minute"]
    fn live_crash() {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let there = |what: String| std::process::Command::new(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "files::away::tests::live_crash_there"]).env("CORPAIS_CRASH", what).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).creation_flags(NO_WINDOW).spawn().unwrap();
        let game = |dir: &Path| {
            std::fs::create_dir_all(dir.join("Game/deep")).unwrap();
            for i in 0..400u32 {
                std::fs::write(dir.join(format!("Game/deep/{i}.bin")), noise(200_000 + i as usize, i + 1)).unwrap();
            }
            for i in 0..2 {
                std::fs::write(dir.join(format!("Game/{i}.pak")), noise(260 << 20, 900 + i)).unwrap();
            }
        };
        let same = |dir: &Path| {
            let all = archive::gather(&[dir.join("Game")]).map_err(|e| e.words()).unwrap();
            assert_eq!(all.iter().filter(|j| !j.is_dir).count(), 402);
            assert!(all.iter().filter(|j| !j.is_dir).all(|j| std::fs::read(j.path()).unwrap() == std::fs::read(dir.join("in").join(&j.name)).unwrap()));
            assert_eq!(std::fs::read_dir(dir.join("in")).unwrap().count(), 1);
        };
        let size = 520u64 << 20;
        // The one who gets it is killed.
        let b = Both::new("away live crash");
        game(&b.dir.0);
        let offer = b.offer(vec![b.dir.0.join("Game")]);
        let door = b.local().at.lock().unwrap().clone().unwrap().ip_addrs().next().unwrap().to_string();
        let mut other = there(format!("gets|{}|{}|{door}", b.dir.0.display(), offer.code.text()));
        while offer.progress.done.load(Ordering::Relaxed) < size / 3 {
            std::thread::sleep(Duration::from_millis(2));
        }
        other.kill().unwrap();
        other.wait().unwrap();
        let note = b.book("there").all().remove(0);
        println!("killed at {}%; written down were {}%", offer.progress.done.load(Ordering::Relaxed) * 100 / size, note.percent());
        let (t, looked) = (Instant::now(), Arc::new(Mutex::new((None, 0))));
        let (progress, seen) = (Arc::new(Progress::default()), looked.clone());
        let its = progress.clone();
        let done = fetch_in(b.net.clone(), b.book("there"), &offer.code, &note.into, Some(&note), &progress, move |n| {
            if n == News::Looks(false) {
                *seen.lock().unwrap() = (Some(Instant::now()), its.done.load(Ordering::Relaxed));
            }
        });
        assert!(done.is_ok());
        let looked = *looked.lock().unwrap();
        println!("compared after {} ms: {} MB were there; all of it after {} ms", (looked.0.unwrap() - t).as_millis(), looked.1 >> 20, t.elapsed().as_millis());
        same(&b.dir.0);
        assert!(looked.1 > size / 5, "most of it didn't have to come again");
        b.until("they have it", |n| n.contains(&News::Taken));
        drop(offer);
        // The one who sends is killed.
        let b = Both::new("away live crash too");
        game(&b.dir.0);
        let mut other = there(format!("sends|{}|", b.dir.0.display()));
        let end = Instant::now() + Duration::from_secs(30);
        while !b.dir.0.join("door").exists() {
            assert!(Instant::now() < end, "it never opened");
            std::thread::sleep(Duration::from_millis(20));
        }
        let note = b.book("here").all().remove(0);
        let code = note.code().unwrap();
        *b.local().at.lock().unwrap() = Some(EndpointAddr::new(code.key().public()).with_ip_addr(std::fs::read_to_string(b.dir.0.join("door")).unwrap().parse().unwrap()));
        let (progress, gone) = (Arc::new(Progress::default()), Arc::new(Mutex::new(None)));
        let (net, its, book, inbox, seen, own) = (b.net.clone(), progress.clone(), b.book("there"), b.dir.0.join("in"), gone.clone(), code.clone());
        let gets = std::thread::spawn(move || {
            fetch_in(net, book, &own, &inbox, None, &its, move |n| {
                if n == News::Gone {
                    seen.lock().unwrap().get_or_insert_with(Instant::now);
                }
            })
        });
        while progress.done.load(Ordering::Relaxed) < size / 3 {
            std::thread::sleep(Duration::from_millis(2));
        }
        other.kill().unwrap();
        other.wait().unwrap();
        let t = Instant::now();
        let offer = b.offers(note.files.clone(), Some(&note));
        assert_eq!(offer.code.text(), code.text());
        assert!(gets.join().unwrap().is_ok());
        println!("noticed after {} ms, all of it after {} ms", (gone.lock().unwrap().unwrap() - t).as_millis(), t.elapsed().as_millis());
        same(&b.dir.0);
        assert_eq!(progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
    }

    /// Once around over the internet, with nothing in it but noise: is the other
    /// one found by the code alone, and what does a relay let through? On
    /// 2026-12-30: found after 1.1 s, then 48 KB in a second, which is the free
    /// relays' limit.
    #[test]
    #[ignore = "goes through somebody else's servers"]
    fn live_relay() {
        let b = Both { net: Net::Relayed, ..Both::new("away relay") };
        let (file, data) = (b.dir.0.join("a.bin"), noise(1 << 20, 11));
        std::fs::write(&file, &data).unwrap();
        let t = Instant::now();
        let offer = b.offer(vec![file]);
        println!("ready after {} ms: {:?}", t.elapsed().as_millis(), b.news.lock().unwrap());
        let (t, progress) = (Instant::now(), Arc::new(Progress::default()));
        let found = Arc::new(std::sync::OnceLock::new());
        let seen = found.clone();
        let its = progress.clone();
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_secs(3));
                println!("after {} s: {} KB", t.elapsed().as_secs(), its.done.load(Ordering::Relaxed) >> 10);
            }
        });
        let there = fetch_in(b.net.clone(), b.book("there"), &offer.code, &b.dir.0.join("in"), None, &progress, move |n| {
            println!("after {} ms: {n:?}", t.elapsed().as_millis());
            if matches!(n, News::Ready(..)) {
                let _ = seen.set(Instant::now());
            }
        });
        let there = there.map_err(|e| e.words()).unwrap();
        assert!(std::fs::read(&there[0]).unwrap() == data);
        let found = *found.get().unwrap();
        println!("found after {} ms, then {:.1} MB in a second through the relay", (found - t).as_millis(), 1.05 / found.elapsed().as_secs_f64());
    }

    /// How fast it is on this PC alone, so what the program itself lets through:
    /// cargo test --release live_away -- --ignored --nocapture
    #[test]
    #[ignore = "measures on the real PC"]
    fn live_away() {
        for (what, data) in [("a film", noise(200 << 20, 9)), ("text", b"the same words, again and again. ".repeat((200 << 20) / 33))] {
            let b = Both::new("away live");
            let file = b.dir.0.join("a.bin");
            std::fs::write(&file, &data).unwrap();
            let offer = b.offer(vec![file]);
            let t = Instant::now();
            b.get(&offer.code).map_err(|e| e.words()).unwrap();
            println!("{what}: {:.0} MB in a second", data.len() as f64 / 1e6 / t.elapsed().as_secs_f64());
        }
    }

    /// Takes what the window offers, over the internet: `CORPAIS_CODE`, into `CORPAIS_INTO`.
    #[test]
    #[ignore = "goes through somebody else's servers"]
    fn live_get() {
        let into = PathBuf::from(std::env::var_os("CORPAIS_INTO").unwrap());
        let code = Code::read(&std::env::var("CORPAIS_CODE").unwrap()).unwrap();
        let book = Book::at(&into.join("data"));
        let got = fetch(&book, &code, &into, &Arc::default(), |n| println!("{n:?}")).map_err(|e| e.words()).unwrap();
        println!("{got:?}");
    }

    /// The other way: offers `CORPAIS_SEND` until it was taken, or for two minutes.
    #[test]
    #[ignore = "goes through somebody else's servers"]
    fn live_send() {
        let file = PathBuf::from(std::env::var_os("CORPAIS_SEND").unwrap());
        let (tell, told) = std::sync::mpsc::channel();
        let dir = TestDir::new("live send");
        let offer = offer(&Book::at(&dir.0), vec![file], move |n| drop(tell.send(n))).unwrap();
        println!("code {}", offer.code.text());
        while let Ok(news) = told.recv_timeout(Duration::from_secs(120)) {
            println!("{news:?}");
            if news == News::Taken {
                return;
            }
        }
    }
}
