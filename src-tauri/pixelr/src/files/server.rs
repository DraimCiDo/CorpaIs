// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Files on servers: FTP and FTPS by ourselves, SFTP too (`sftp`). A name that comes from a server is never
//! trusted: what is fetched goes into new files with names Windows allows, and
//! nothing that is there is written over, on neither side.

use std::fs::File;
use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use suppaftp::list::{File as Listed, ListParser};
use suppaftp::native_tls::TlsConnector;
use suppaftp::types::FileType;
use suppaftp::{FtpError, NativeTlsConnector, NativeTlsFtpStream, Status};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::core::{HSTRING, PWSTR};

use super::archive::{self, Counted, Progress};
use super::folder::Listing;
use super::sftp::Sftp;

const DIR: u32 = 0x10;
const WAIT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ftp,
    /// The same, encrypted from the start on.
    Ftps,
    /// Through SSH.
    Sftp,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Server {
    pub kind: Kind,
    pub host: String,
    pub port: u16,
    /// Empty: whoever comes is let in.
    pub user: String,
}

/// A folder on a server.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spot {
    pub server: Server,
    /// With `/`, without one at either end.
    pub path: String,
    /// All of it as an address.
    text: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Fail {
    /// It wants to know who is there; whether something was tried already.
    SignIn { wrong: bool },
    /// It shows this key, and was never seen before.
    NewKey(String),
    /// It shows another key than before.
    OtherKey,
    Stopped,
    Other(String),
}

pub type Done<T> = Result<T, Fail>;

impl Fail {
    pub fn words(&self) -> String {
        match self {
            Fail::SignIn { .. } => crate::i18n::tr("Сервер просит имя и пароль", "The server requires a username and password").into(),
            Fail::NewKey(_) => crate::i18n::tr("Этот сервер ещё незнаком. Сначала откройте его", "This server is not trusted yet. Open it first").into(),
            Fail::OtherKey => crate::i18n::tr("Сервер показывает не тот ключ, что раньше: возможно, кто-то встал посередине. Если вы знаете причину, уберите сервер из списка и добавьте снова", "The server presents a different key than before: there may be a man-in-the-middle attack. If you know the reason, remove the server from the list and add it again").into(),
            Fail::Stopped => crate::i18n::tr("Остановлено", "Stopped").into(),
            Fail::Other(why) => why.clone(),
        }
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        match e.kind() {
            io::ErrorKind::Interrupted => Fail::Stopped,
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into()),
            _ => match archive::plain(archive::Fail::Other(e.to_string())) {
                archive::Fail::Cancelled => Fail::Stopped,
                other => Fail::Other(other.words()),
            },
        }
    }
}

impl From<FtpError> for Fail {
    fn from(e: FtpError) -> Fail {
        match e {
            FtpError::ConnectionError(e) => e.into(),
            FtpError::UnexpectedResponse(r) if r.status == Status::NotLoggedIn => Fail::SignIn { wrong: true },
            FtpError::UnexpectedResponse(r) => Fail::Other(crate::trf!("Сервер отвечает: {}", "Server response: {}", String::from_utf8_lossy(&r.body).trim())),
            FtpError::SecureError(e) => Fail::Other(crate::trf!("Защитить соединение не вышло: {e}", "Could not secure the connection: {e}")),
            other => Fail::Other(other.to_string()),
        }
    }
}

/// `%20` and the like as the letters they stand for.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether this is the address of a server.
pub fn is_address(text: &str) -> bool {
    let lower = text.trim_start().to_lowercase();
    ["ftp://", "ftps://", "sftp://"].iter().any(|s| lower.starts_with(s))
}

impl Spot {
    pub fn new(server: Server, path: &str) -> Spot {
        let path = path.split('/').filter(|p| !p.is_empty() && *p != "." && *p != "..").collect::<Vec<_>>().join("/");
        let user = if server.user.is_empty() { String::new() } else { format!("{}@", server.user.replace('%', "%25").replace('@', "%40").replace(':', "%3A").replace('/', "%2F")) };
        let (scheme, port) = match server.kind {
            Kind::Ftp => ("ftp", 21),
            Kind::Ftps => ("ftps", 21),
            Kind::Sftp => ("sftp", 22),
        };
        let port = if server.port == port { String::new() } else { format!(":{}", server.port) };
        let text = format!("{scheme}://{user}{}{port}{}{}", server.host, if path.is_empty() && server.kind != Kind::Sftp { "" } else { "/" }, path.replace('%', "%25"));
        Spot { server, path, text }
    }

    /// Reads an address, and a password if there is one in it.
    pub fn read(text: &str) -> Option<(Spot, Option<String>)> {
        let (scheme, rest) = text.trim().split_once("://")?;
        let kind = match scheme.to_lowercase().as_str() {
            "ftp" => Kind::Ftp,
            "ftps" => Kind::Ftps,
            "sftp" | "ssh" => Kind::Sftp,
            _ => return None,
        };
        let (at, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (who, host) = at.rsplit_once('@').map_or((None, at), |(w, h)| (Some(w), h));
        let (user, password) = who.map_or((String::new(), None), |w| w.split_once(':').map_or_else(|| (decoded(w), None), |(u, p)| (decoded(u), Some(decoded(p)))));
        let (host, port) = match host.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().ok()?),
            None => (host, if kind == Kind::Sftp { 22 } else { 21 }),
        };
        let fits = !host.is_empty() && host.chars().all(|c| c.is_alphanumeric() || "-._ []:+".contains(c));
        // There one begins in the user's own folder; only with a `/` at the server's top.
        let path = if kind == Kind::Sftp && !rest.contains('/') { "~".into() } else { decoded(path) };
        fits.then(|| (Spot::new(Server { kind, host: host.into(), port, user }, &path), password))
    }

    pub fn address(&self) -> &str {
        &self.text
    }

    pub fn title(&self) -> String {
        self.path.rsplit('/').next().filter(|p| !p.is_empty()).unwrap_or(&self.server.host).to_string()
    }

    pub fn up(&self) -> Option<Spot> {
        (!self.path.is_empty()).then(|| Spot::new(self.server.clone(), self.path.rsplit_once('/').map_or("", |(up, _)| up)))
    }

    pub fn inside(&self, name: &str) -> Spot {
        Spot::new(self.server.clone(), &format!("{}/{name}", self.path))
    }

    /// The same for somebody else.
    pub fn with_user(&self, user: &str) -> Spot {
        Spot::new(Server { user: user.into(), ..self.server.clone() }, &self.path)
    }
}

/// What can be done on a server. Paths are from its top on.
pub trait Link: Send {
    fn list(&mut self, path: &str) -> Done<Vec<One>>;
    fn get(&mut self, path: &str, to: &mut File, progress: &Progress) -> Done<()>;
    /// `begun`: the server has taken the first of it, so what is there now is ours.
    fn put(&mut self, from: File, size: u64, path: &str, progress: &Progress, begun: &mut bool) -> Done<()>;
    /// Whether there is something with this very name, also what a list keeps quiet about.
    fn is_there(&mut self, path: &str) -> Done<bool>;
    fn delete(&mut self, path: &str, is_dir: bool) -> Done<()>;
    fn make_dir(&mut self, path: &str) -> Done<()>;
    fn rename(&mut self, from: &str, to: &str) -> Done<()>;
    /// Whether it is still there after a while.
    fn is_alive(&mut self) -> bool;
    /// It is only a link: what it leads to isn't in this folder.
    fn leads_away(&mut self, _path: &str) -> Done<bool> {
        Ok(false)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct One {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

struct Ftp {
    stream: NativeTlsFtpStream,
    /// The folder one begins in.
    top: String,
}

impl Ftp {
    fn connect(server: &Server, password: Option<&str>) -> Done<Ftp> {
        let not_there = |_| Fail::Other(crate::trf!("Сервера «{}» нет", "Server “{}” not found", server.host));
        let addrs: Vec<_> = (server.host.trim_matches(['[', ']']), server.port).to_socket_addrs().map_err(not_there)?.collect();
        let mut last = Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into());
        let stream = addrs.iter().find_map(|a| match TcpStream::connect_timeout(a, WAIT) {
            Ok(s) => Some(s),
            Err(e) => {
                last = e.into();
                None
            }
        });
        let Some(tcp) = stream else { return Err(last) };
        tcp.set_read_timeout(Some(2 * WAIT))?;
        tcp.set_write_timeout(Some(2 * WAIT))?;
        let mut stream = NativeTlsFtpStream::connect_with_stream(tcp)?;
        if server.kind == Kind::Ftps {
            let tls = TlsConnector::new().map_err(|e| Fail::Other(e.to_string()))?;
            stream = stream.into_secure(NativeTlsConnector::from(tls), server.host.trim_matches(['[', ']']))?;
        }
        let tried = !server.user.is_empty() && password.is_some();
        let (user, word) = if server.user.is_empty() { ("anonymous", "anonymous@") } else { (server.user.as_str(), password.ok_or(Fail::SignIn { wrong: false })?) };
        stream.login(user, word).map_err(|e| match e.into() {
            Fail::SignIn { .. } => Fail::SignIn { wrong: tried },
            other => other,
        })?;
        stream.transfer_type(FileType::Binary)?;
        // Behind a router a server may tell the address it has inside.
        stream.set_passive_nat_workaround(true);
        let top = stream.pwd()?.trim_end_matches('/').to_string();
        Ok(Ftp { stream, top })
    }

    fn whole(&self, path: &str) -> Done<String> {
        // A line's end would begin another command.
        if path.contains(['\r', '\n', '\0']) {
            return Err(Fail::Other(crate::i18n::tr("Такое имя на сервере не подходит", "That name is not allowed on the server").into()));
        }
        Ok(if path.is_empty() && self.top.is_empty() { "/".into() } else if path.is_empty() { self.top.clone() } else { format!("{}/{path}", self.top) })
    }
}

impl Link for Ftp {
    fn list(&mut self, path: &str) -> Done<Vec<One>> {
        let whole = self.whole(path)?;
        self.stream.cwd(&whole)?;
        let lines: Vec<Listed> = match self.stream.mlsd(None) {
            Ok(l) => l.iter().filter_map(|l| ListParser::parse_mlsd(l).ok()).collect(),
            // An older one: it only has a list for people to read.
            Err(FtpError::UnexpectedResponse(_)) => self.stream.list(None)?.iter().filter_map(|l| ListParser::parse_posix(l).or_else(|_| ListParser::parse_dos(l)).ok()).collect(),
            Err(e) => return Err(e.into()),
        };
        let one = |f: &Listed| One { name: f.name().to_string(), is_dir: f.is_directory(), size: if f.is_directory() { 0 } else { f.size() as u64 }, modified: Some(f.modified()).filter(|t| *t > SystemTime::UNIX_EPOCH) };
        Ok(lines.iter().map(one).collect())
    }

    fn get(&mut self, path: &str, to: &mut File, progress: &Progress) -> Done<()> {
        let mut from = self.stream.retr_as_stream(self.whole(path)?)?;
        io::copy(&mut Counted(&mut from, progress), to)?;
        Ok(from.finish()?)
    }

    fn is_there(&mut self, path: &str) -> Done<bool> {
        let whole = self.whole(path)?;
        for asked in [self.stream.size(&whole).map(drop), self.stream.mlst(Some(&whole)).map(drop)] {
            match asked {
                Ok(()) => return Ok(true),
                // It isn't there, or this server doesn't know the question.
                Err(FtpError::UnexpectedResponse(_) | FtpError::BadResponse) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(false)
    }

    fn put(&mut self, from: File, _: u64, path: &str, progress: &Progress, begun: &mut bool) -> Done<()> {
        let mut to = self.stream.put_with_stream(self.whole(path)?)?;
        *begun = true;
        io::copy(&mut Counted(from, progress), &mut to)?;
        Ok(to.finish()?)
    }

    fn delete(&mut self, path: &str, is_dir: bool) -> Done<()> {
        let whole = self.whole(path)?;
        Ok(if is_dir { self.stream.rmdir(whole) } else { self.stream.rm(whole) }?)
    }

    fn make_dir(&mut self, path: &str) -> Done<()> {
        Ok(self.stream.mkdir(self.whole(path)?)?)
    }

    fn rename(&mut self, from: &str, to: &str) -> Done<()> {
        Ok(self.stream.rename(self.whole(from)?, self.whole(to)?)?)
    }

    fn is_alive(&mut self) -> bool {
        self.stream.noop().is_ok()
    }
}

type Kept = Option<(Server, Box<dyn Link>, Instant)>;
/// The connection that was used last: signing in takes longer than most of
/// what is done then.
static KEPT: Mutex<Kept> = Mutex::new(None);

fn link(server: &Server) -> Done<Box<dyn Link>> {
    const FRESH: Duration = Duration::from_secs(20);
    const LONG: Duration = Duration::from_secs(300);
    let kept = KEPT.lock().ok().and_then(|mut k| k.take());
    if let Some((of, mut link, when)) = kept
        && of == *server
        && when.elapsed() < LONG
        && (when.elapsed() < FRESH || link.is_alive())
    {
        return Ok(link);
    }
    if server.kind == Kind::Sftp {
        return Ok(Box::new(Sftp::connect(server, password(server).as_deref(), known_key(server)?)?));
    }
    Ok(Box::new(Ftp::connect(server, password(server).as_deref())?))
}

/// Does something with a connection, and keeps it when that went well.
fn with<T>(server: &Server, what: impl FnOnce(&mut dyn Link) -> Done<T>) -> Done<T> {
    let mut link = link(server)?;
    let done = what(link.as_mut())?;
    if let Ok(mut kept) = KEPT.lock() {
        *kept = Some((server.clone(), link, Instant::now()));
    }
    Ok(done)
}

fn file_time(t: SystemTime) -> i64 {
    const TO_1970: i64 = 116_444_736_000_000_000;
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| TO_1970 + (d.as_nanos() / 100) as i64)
}

/// All that is in a folder there.
pub fn list(at: &Spot) -> Done<Listing> {
    let all = with(&at.server, |l| l.list(&at.path))?;
    let mut list = Listing::default();
    for o in all.iter().filter(|o| !["", ".", ".."].contains(&o.name.as_str()) && !o.name.contains('/')) {
        list.push(&o.name, o.size, o.modified.map_or(0, file_time), if o.is_dir { DIR } else { 0 });
    }
    Ok(list)
}

fn joined(path: &str, name: &str) -> String {
    if path.is_empty() { name.into() } else { format!("{path}/{name}") }
}

/// A name from a server as Windows can have it; None: it leads elsewhere.
fn safe(name: &str) -> Option<PathBuf> {
    archive::inside(name).filter(|p| p.components().count() == 1)
}

/// Something to be fetched: where it is, and where it goes from the new thing on.
struct Item {
    from: String,
    to: PathBuf,
    is_dir: bool,
    size: u64,
}

fn gather(link: &mut dyn Link, path: String, to: PathBuf, one: &One, progress: &Progress, all: &mut Vec<Item>) -> Done<()> {
    // Links on a server may go round and round.
    const DEEPEST: usize = 64;
    const MOST: usize = 1_000_000;
    if progress.stop.load(Ordering::Relaxed) {
        return Err(Fail::Stopped);
    }
    all.push(Item { from: path.clone(), to: to.clone(), is_dir: one.is_dir, size: one.size });
    if !one.is_dir {
        return Ok(());
    }
    if to.components().count() > DEEPEST {
        return Err(Fail::Other(crate::i18n::tr("Папки там вложены слишком глубоко", "The remote folder nesting is too deep").into()));
    }
    if all.len() > MOST {
        return Err(Fail::Other(crate::i18n::tr("Там больше миллиона файлов. Выберите поменьше", "There are more than one million files. Choose a smaller selection").into()));
    }
    for o in link.list(&path)?.iter().filter(|o| !["", ".", ".."].contains(&o.name.as_str())) {
        let name = safe(&o.name).ok_or_else(|| Fail::Other(crate::trf!("Имя «{}» здесь небезопасно", "Name “{}” is unsafe here", o.name)))?;
        gather(link, joined(&path, &o.name), to.join(name), o, progress, all)?;
    }
    Ok(())
}

/// Copies these from a server into `dir`, under names that are free. Answers
/// with what is there now.
pub fn fetch(at: &Spot, names: &[(String, bool)], dir: &Path, progress: &Progress) -> Done<Vec<PathBuf>> {
    with(&at.server, |link| {
        let there = link.list(&at.path)?;
        let mut jobs = Vec::new();
        for (name, _) in names {
            let one = there.iter().find(|o| o.name == *name).ok_or_else(|| Fail::Other(crate::trf!("«{name}» там больше нет", "“{name}” no longer exists there")))?;
            let own = safe(name).ok_or_else(|| Fail::Other(crate::trf!("Имя «{name}» здесь небезопасно", "Name “{name}” is unsafe here")))?;
            let mut all = Vec::new();
            gather(link, joined(&at.path, name), PathBuf::new(), one, progress, &mut all)?;
            jobs.push((own.to_string_lossy().into_owned(), one.is_dir, all));
        }
        progress.total.store(jobs.iter().flat_map(|j| &j.2).map(|i| i.size).sum(), Ordering::Relaxed);
        let mut made = Vec::new();
        for (name, is_dir, all) in jobs {
            let (stem, end) = if is_dir { (name.as_str(), "") } else { name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i)) };
            // Under a name of its own until it is whole.
            let half = archive::unused(dir, &name, ".part");
            let done = all.iter().try_for_each(|i| {
                let to = if i.to.as_os_str().is_empty() { half.clone() } else { half.join(&i.to) };
                if i.is_dir {
                    return Ok(std::fs::create_dir(&to)?);
                }
                let mut file = File::create_new(&to)?;
                link.get(&i.from, &mut file, progress)?;
                file.flush()?;
                // A server may hang up and call it done.
                if file.metadata()?.len() < i.size {
                    return Err(Fail::Other(crate::i18n::tr("Дошла только часть файла", "Only part of the file was received").into()));
                }
                drop(file);
                // Windows is to know that it isn't from here, before it is opened.
                Ok(archive::note(&to, archive::FROM_ELSEWHERE)?)
            });
            if let Err(why) = done {
                let _ = if is_dir { std::fs::remove_dir_all(&half) } else { std::fs::remove_file(&half) };
                return Err(why);
            }
            let to = archive::unused(dir, stem, end);
            made.push(if archive::renamed(&half, &to, archive::PATIENCE) { to } else { half });
        }
        Ok(made)
    })
}

/// A name that isn't taken there.
fn free_name(name: &str, taken: &std::collections::HashSet<String>) -> String {
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |i| name.split_at(i));
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{stem} ({n}){end}"))).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or_default()
}

/// Copies files and folders of this PC to a server, under names that are free.
pub fn put(files: &[PathBuf], at: &Spot, progress: &Progress) -> Done<()> {
    let jobs = archive::gather(files).map_err(|e| Fail::Other(e.words()))?;
    progress.total.store(jobs.iter().map(|j| j.size).sum(), Ordering::Relaxed);
    with(&at.server, |link| {
        let taken = link.list(&at.path)?.into_iter().map(|o| o.name.to_lowercase()).collect();
        // Only the first part of each name can meet one that is there.
        let mut names = std::collections::HashMap::new();
        for j in &jobs {
            if progress.stop.load(Ordering::Relaxed) {
                return Err(Fail::Stopped);
            }
            let (top, rest) = j.name.split_once('/').map_or((j.name.as_str(), None), |(t, r)| (t, Some(r)));
            let top = match names.get(top) {
                Some(known) => String::clone(known),
                None => {
                    let mut taken: std::collections::HashSet<String> = Clone::clone(&taken);
                    // Some servers keep quiet about names that begin with a dot.
                    let mut tries = 0;
                    let free = loop {
                        // Some say yes to whatever they are asked.
                        tries += 1;
                        if progress.stop.load(Ordering::Relaxed) {
                            return Err(Fail::Stopped);
                        }
                        if tries > 100 {
                            return Err(Fail::Other(crate::i18n::tr("Сервер говорит, что все имена заняты", "The server reports that all names are taken").into()));
                        }
                        let name = free_name(top, &taken);
                        if !link.is_there(&joined(&at.path, &name))? {
                            break name;
                        }
                        taken.insert(name.to_lowercase());
                    };
                    names.insert(top.to_string(), free.clone());
                    free
                }
            };
            let path = joined(&at.path, &rest.map_or(top.clone(), |r| format!("{top}/{r}")));
            if j.is_dir {
                link.make_dir(&path)?;
            } else {
                let mut begun = false;
                let sent = link.put(File::open(super::folder::long(j.path()))?, j.size, &path, progress, &mut begun);
                if let Err(why) = sent {
                    // Half a file isn't left there; one we didn't begin isn't ours.
                    if begun {
                        let _ = link.delete(&path, false);
                    }
                    return Err(why);
                }
            }
        }
        Ok(())
    })
}

/// Deletes these for good: a server has no Recycle Bin.
pub fn delete(at: &Spot, names: &[(String, bool)], progress: &Progress) -> Done<()> {
    fn all_in(link: &mut dyn Link, path: &str, progress: &Progress, depth: usize) -> Done<()> {
        // What a link leads to stays: only the link goes.
        if link.leads_away(path)? {
            return link.delete(path, false);
        }
        for o in link.list(path)?.iter().filter(|o| !["", ".", ".."].contains(&o.name.as_str())) {
            if progress.stop.load(Ordering::Relaxed) || depth > 64 {
                return Err(Fail::Stopped);
            }
            let inner = joined(path, &o.name);
            if o.is_dir {
                all_in(link, &inner, progress, depth + 1)?;
            } else {
                link.delete(&inner, false)?;
            }
        }
        link.delete(path, true)
    }
    with(&at.server, |link| names.iter().try_for_each(|(name, is_dir)| {
        let path = joined(&at.path, name);
        if *is_dir { all_in(link, &path, progress, 0) } else { link.delete(&path, false) }
    }))
}

pub fn make_dir(at: &Spot, name: &str) -> Done<()> {
    with(&at.server, |l| l.make_dir(&joined(&at.path, name)))
}

/// Never over another one: some servers would do that without a word.
pub fn rename(at: &Spot, from: &str, to: &str) -> Done<()> {
    with(&at.server, |l| {
        // Many don't tell capitals apart: `B` would take the place of `b`.
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let taken = !same(from, to) && (l.list(&at.path)?.iter().any(|o| same(&o.name, to)) || l.is_there(&joined(&at.path, to))?);
        if taken {
            return Err(Fail::Other(crate::trf!("«{to}» там уже есть", "“{to}” already exists there")));
        }
        l.rename(&joined(&at.path, from), &joined(&at.path, to))
    })
}

/// Something to be done with files on a server.
#[derive(Clone, PartialEq, Debug)]
pub enum Task {
    /// Each with whether it is a folder. `open`: only to look at it.
    Fetch { from: Spot, names: Vec<(String, bool)>, to: PathBuf, open: bool },
    Put { files: Vec<PathBuf>, to: Spot },
    Delete { at: Spot, names: Vec<(String, bool)> },
    Folder { at: Spot, name: String },
    Rename { at: Spot, from: String, to: String },
}

impl Task {
    pub fn server(&self) -> &Spot {
        match self {
            Task::Fetch { from: at, .. } | Task::Put { to: at, .. } | Task::Delete { at, .. } | Task::Folder { at, .. } | Task::Rename { at, .. } => at,
        }
    }

    pub fn title(&self) -> String {
        let of = |names: Vec<String>| match &names[..] {
            [one] => format!("«{one}»"),
            all => crate::words::count_local(all.len() as u64, "объект", "объекта", "объектов", "item", "items"),
        };
        let far = |names: &[(String, bool)]| of(names.iter().map(|n| n.0.clone()).collect());
        match self {
            Task::Fetch { names, .. } => crate::trf!("С сервера: {}", "From server: {}", far(names)),
            Task::Put { files, .. } => crate::trf!("На сервер: {}", "To server: {}", of(files.iter().map(|f| f.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect())),
            Task::Delete { names, .. } => crate::trf!("Удаление на сервере: {}", "Deleting on server: {}", far(names)),
            Task::Folder { name, .. } => crate::trf!("Новая папка на сервере: «{name}»", "New folder on server: “{name}”"),
            Task::Rename { from, .. } => crate::trf!("Переименование на сервере: «{from}»", "Renaming on server: “{from}”"),
        }
    }

    /// Does it. Answers with what is new on this PC.
    pub fn run(&self, progress: &Progress) -> Done<Vec<PathBuf>> {
        match self {
            Task::Fetch { from, names, to, open } => {
                if *open {
                    sweep(to);
                }
                std::fs::create_dir_all(to)?;
                fetch(from, names, to, progress)
            }
            Task::Put { files, to } => put(files, to, progress).map(|()| Vec::new()),
            Task::Delete { at, names } => delete(at, names, progress).map(|()| Vec::new()),
            Task::Folder { at, name } => make_dir(at, name).map(|()| Vec::new()),
            Task::Rename { at, from, to } => rename(at, from, to).map(|()| Vec::new()),
        }
    }
}

/// Where files go that are only looked at.
pub fn look_dir() -> PathBuf {
    std::env::temp_dir().join("CorpaIs с серверов")
}

/// Those that were looked at more than a day ago.
fn sweep(dir: &Path) {
    const DAY: Duration = Duration::from_secs(86_400);
    if dir != look_dir() {
        return;
    }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let is_old = e.metadata().and_then(|m| m.created()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > DAY);
        if is_old && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn kept_as(server: &Server) -> HSTRING {
    HSTRING::from(format!("CorpaIs {}", Spot::new(server.clone(), "").address()))
}

/// The password Windows keeps for this one.
fn password(server: &Server) -> Option<String> {
    if server.user.is_empty() {
        return None;
    }
    let mut found = std::ptr::null_mut::<CREDENTIALW>();
    unsafe {
        CredReadW(&kept_as(server), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        // SAFETY: Windows filled it, and it is freed only after it was copied.
        let c = &*found;
        let word = if c.CredentialBlob.is_null() { Vec::new() } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
        CredFree(found.cast());
        String::from_utf8(word).ok()
    }
}

/// Has Windows keep it, where only this user can read it. None: no longer.
pub fn keep_password(server: &Server, word: Option<&str>) -> windows::core::Result<()> {
    let name = kept_as(server);
    let Some(word) = word else {
        return match unsafe { CredDeleteW(&name, CRED_TYPE_GENERIC, None) } {
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
            other => other,
        };
    };
    let (mut target, mut user): (Vec<u16>, Vec<u16>) = (name.iter().copied().chain([0]).collect(), server.user.encode_utf16().chain([0]).collect());
    let mut blob = word.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        LastWritten: FILETIME::default(),
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }
}

/// The servers the user has added (kept in `data/servers.json`, without passwords).
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Servers(Vec<String>);

fn file() -> PathBuf {
    crate::kept::data_dir().join("servers.json")
}

/// The keys servers have shown, as the user has said that they are the right ones.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
struct Keys(std::collections::BTreeMap<String, String>);

fn keys_file() -> PathBuf {
    crate::kept::data_dir().join("server-keys.json")
}

fn door(server: &Server) -> String {
    format!("{}:{}", server.host.to_lowercase(), server.port)
}

/// Unlike other things that are kept, these aren't begun anew when their file is
/// damaged: every server would be a new one then, a wrong one too.
fn keys() -> io::Result<Keys> {
    match std::fs::read(keys_file()) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| io::Error::other(crate::trf!("Список знакомых серверов повреждён, и тот ли это сервер, не узнать. Удалите файл, чтобы начать список заново: {}", "The trusted server list is damaged, so the server identity cannot be verified. Delete the file to start the list again: {}", keys_file().display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Keys::default()),
        Err(e) => Err(e),
    }
}

fn known_key(server: &Server) -> io::Result<Option<String>> {
    Ok(keys()?.0.remove(&door(server)))
}

/// This is the server's key from now on; None: it is asked again.
pub fn trust(server: &Server, key: Option<&str>) -> io::Result<()> {
    let mut all = keys()?;
    match key {
        Some(k) => drop(all.0.insert(door(server), k.into())),
        None => drop(all.0.remove(&door(server))),
    }
    crate::kept::save(&keys_file(), &all)
}

/// All servers that were added.
pub fn all() -> Vec<Spot> {
    let own: Servers = crate::kept::load(&file()).unwrap_or_default();
    own.0.iter().filter_map(|a| Spot::read(a)).map(|s| s.0).collect()
}

/// Keeps a server in the sidebar, or takes it away.
pub fn keep(at: &Spot, on: bool) -> io::Result<()> {
    let top = Spot::new(at.server.clone(), if at.server.kind == Kind::Sftp { "~" } else { "" });
    let mut all: Servers = crate::kept::load(&file())?;
    all.0.retain(|a| a != top.address());
    if !on && at.server.kind == Kind::Sftp && !all.0.iter().filter_map(|a| Spot::read(a)).any(|(s, _)| door(&s.server) == door(&at.server)) {
        trust(&at.server, None)?;
    }
    if on {
        all.0.push(top.address().into());
    }
    crate::kept::save(&file(), &all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    /// A small FTP server for one folder, on this PC only.
    fn serve(root: PathBuf, old: bool) -> u16 {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for guest in door.incoming().flatten() {
                let root = root.clone();
                std::thread::spawn(move || drop(talk(guest, &root, old)));
            }
        });
        port
    }

    fn talk(guest: TcpStream, root: &Path, old: bool) -> io::Result<()> {
        let mut out = guest.try_clone()?;
        let mut say = |s: &str| out.write_all(format!("{s}\r\n").as_bytes());
        say("220 hello")?;
        let (mut user, mut here, mut from, mut data) = (String::new(), String::new(), String::new(), None::<TcpListener>);
        let real = |here: &str, p: &str| root.join(if p.starts_with('/') { p.trim_matches('/').to_string() } else { format!("{here}/{p}").trim_matches('/').to_string() });
        for line in BufReader::new(guest).lines() {
            let line = line?;
            let (cmd, arg) = line.split_once(' ').unwrap_or((&line, ""));
            let at = real(&here, arg);
            let wire = |data: &mut Option<TcpListener>| data.take().and_then(|d| d.accept().ok()).map(|d| d.0);
            match cmd.to_uppercase().as_str() {
                "USER" => { user = arg.into(); say("331 who are you")? }
                "PASS" if (user.as_str(), arg) == ("me", "geheim") || user == "anonymous" => say("230 come in")?,
                "PASS" => say("530 no")?,
                "TYPE" | "NOOP" => say("200 fine")?,
                "PWD" => say("257 \"/\" is here")?,
                "CWD" if at.is_dir() => { here = arg.trim_matches('/').into(); say("250 fine")? }
                "PASV" => {
                    let d = TcpListener::bind("127.0.0.1:0")?;
                    let p = d.local_addr()?.port();
                    data = Some(d);
                    say(&format!("227 here (127,0,0,1,{},{})", p >> 8, p & 255))?;
                }
                "MLSD" if old => say("502 what is that")?,
                "MLSD" | "LIST" => {
                    say("150 listen")?;
                    if let Some(mut w) = wire(&mut data) {
                        for e in std::fs::read_dir(root.join(&here))?.flatten() {
                            let (m, name) = (e.metadata()?, e.file_name().to_string_lossy().into_owned());
                            // As many do: these aren't told.
                            if name.starts_with('.') {
                                continue;
                            }
                            let line = if old { format!("{}rw-r--r-- 1 me me {} Dec 29 10:12 {name}", if m.is_dir() { 'd' } else { '-' }, m.len()) } else { format!("type={};size={};modify=20261229101200; {name}", if m.is_dir() { "dir" } else { "file" }, m.len()) };
                            w.write_all(format!("{line}\r\n").as_bytes())?;
                        }
                    }
                    say("226 done")?;
                }
                "SIZE" if at.is_file() => say(&format!("213 {}", std::fs::metadata(&at)?.len()))?,
                "RETR" if at.is_file() => {
                    say("150 listen")?;
                    if let Some(mut w) = wire(&mut data) {
                        let _ = io::copy(&mut File::open(&at)?, &mut w);
                    }
                    say("226 done")?;
                }
                "STOR" => {
                    say("150 speak")?;
                    if let Some(mut w) = wire(&mut data) {
                        io::copy(&mut w, &mut File::create(&at)?)?;
                    }
                    say("226 done")?;
                }
                "DELE" if std::fs::remove_file(&at).is_ok() => say("250 gone")?,
                "RMD" if std::fs::remove_dir(&at).is_ok() => say("250 gone")?,
                "MKD" if std::fs::create_dir(&at).is_ok() => say("257 \"it\" is there")?,
                "RNFR" => { from = arg.into(); say("350 and to")? }
                "RNTO" if std::fs::rename(real(&here, &from), &at).is_ok() => say("250 fine")?,
                "QUIT" => return say("221 bye"),
                _ => say("550 can't")?,
            }
        }
        Ok(())
    }

    fn at(port: u16, user: &str, path: &str) -> Spot {
        Spot::new(Server { kind: Kind::Ftp, host: "127.0.0.1".into(), port, user: user.into() }, path)
    }

    fn names(l: &Listing) -> Vec<(String, u64, bool)> {
        let mut all: Vec<_> = l.entries.iter().map(|e| (l.name(e).to_string(), e.size, e.is_dir())).collect();
        all.sort();
        all
    }

    #[test]
    fn an_address_is_read_and_written() {
        let (s, p) = Spot::read(" FTP://me:pa%3Ass@example.com:2121/a%20b/../c//ছবি/ ").unwrap();
        assert_eq!((s.server.clone(), s.path.as_str(), p.as_deref()), (Server { kind: Kind::Ftp, host: "example.com".into(), port: 2121, user: "me".into() }, "a b/c/ছবি", Some("pa:ss")));
        assert_eq!((s.address(), s.title().as_str()), ("ftp://me@example.com:2121/a b/c/ছবি", "ছবি"));
        assert_eq!(Spot::read(s.address()).unwrap().0, s);
        let up = s.up().unwrap().up().unwrap().up().unwrap();
        assert_eq!((up.address(), up.up(), up.title().as_str()), ("ftp://me@example.com:2121", None, "example.com"));
        let odd = Spot::new(Server { kind: Kind::Ftps, host: "h".into(), port: 21, user: "a@b:c/d%".into() }, "50%");
        assert_eq!(Spot::read(odd.address()).unwrap(), (odd, None));
        let of = |a: &str| Spot::read(a).unwrap().0;
        assert_eq!((of("sftp://h").address(), of("sftp://h/").address(), of("sftp://h/~/a").up().unwrap().address()), ("sftp://h/~", "sftp://h/", "sftp://h/~"));
        assert!(["http://a", "ftp://", "ftp://a b;c/", "ftp://h:x/", r"C:\a", "ftp:/a"].iter().all(|a| Spot::read(a).is_none()));
        assert!(is_address("ftp://a") && !is_address(r"C:\ftp"));
    }

    #[test]
    fn files_go_to_a_server_and_back_as_they_were() {
        for old in [false, true] {
            let dir = TestDir::new(if old { "ftp old" } else { "ftp" });
            let (far, near) = (dir.0.join("far"), dir.0.join("near"));
            std::fs::create_dir_all(far.join("docs")).unwrap();
            std::fs::create_dir_all(near.join("Trip/deep")).unwrap();
            let photo: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
            std::fs::write(near.join("Trip/deep/ছবি.jpg"), &photo).unwrap();
            std::fs::write(near.join("Trip/a b.txt"), "hello").unwrap();
            std::fs::write(far.join("docs/old.txt"), "old").unwrap();
            let port = serve(far.clone(), old);
            let docs = at(port, "", "docs");
            assert_eq!(names(&list(&docs).unwrap()), [("old.txt".to_string(), 3, false)]);
            let progress = Progress::default();
            put(&[near.join("Trip")], &docs, &progress).unwrap();
            assert_eq!((progress.done.load(Ordering::Relaxed), progress.part()), (300_005, 1.0));
            assert!(std::fs::read(far.join("docs/Trip/deep/ছবি.jpg")).unwrap() == photo);
            put(&[near.join("Trip/a b.txt")], &docs, &Progress::default()).unwrap();
            put(&[near.join("Trip/a b.txt")], &docs, &Progress::default()).unwrap();
            assert!(far.join("docs/a b (2).txt").exists(), "nothing there is written over");
            // And back, twice: the second gets a name of its own.
            let back = dir.0.join("back");
            std::fs::create_dir(&back).unwrap();
            for name in ["Trip", "Trip (2)"] {
                assert_eq!(fetch(&docs, &[("Trip".into(), true)], &back, &Progress::default()).unwrap(), [back.join(name)]);
                assert!(std::fs::read(back.join(name).join("deep/ছবি.jpg")).unwrap() == photo);
            }
            make_dir(&docs, "new one").unwrap();
            rename(&docs, "old.txt", "new.txt").unwrap();
            assert!(rename(&docs, "new.txt", "a b.txt").is_err() && far.join("docs/new.txt").exists());
            delete(&docs, &[("Trip".into(), true), ("new.txt".into(), false)], &Progress::default()).unwrap();
            assert_eq!(names(&list(&docs).unwrap()).iter().map(|n| n.0.as_str()).collect::<Vec<_>>(), ["a b (2).txt", "a b.txt", "new one"]);
            // One the list keeps quiet about isn't written over, nor one that has other capitals.
            std::fs::write(far.join("docs/.env"), "theirs").unwrap();
            std::fs::write(near.join(".env"), "mine").unwrap();
            put(&[near.join(".env")], &docs, &Progress::default()).unwrap();
            assert_eq!((std::fs::read_to_string(far.join("docs/.env")).unwrap().as_str(), std::fs::read_to_string(far.join("docs/.env (2)")).unwrap().as_str()), ("theirs", "mine"));
            assert!(rename(&docs, "a b.txt", "A B (2).TXT").is_err() && rename(&docs, "a b.txt", ".env").is_err());
            [".env", ".env (2)"].iter().for_each(|n| std::fs::remove_file(far.join("docs").join(n)).unwrap());
            // Windows knows that what came isn't from here.
            let zone = std::fs::read_to_string(format!("{}:Zone.Identifier", back.join("Trip/deep/ছবি.jpg").display()));
            assert!(zone.is_ok_and(|z| z.contains("ZoneId=3")));
            // Stopped: nothing half is left, here or there.
            let stop = Progress::default();
            stop.stop.store(true, Ordering::Relaxed);
            assert_eq!(fetch(&docs, &[("a b.txt".into(), false)], &back, &stop), Err(Fail::Stopped));
            assert_eq!(put(&[near.join("Trip/deep/ছবি.jpg")], &docs, &stop), Err(Fail::Stopped));
            assert_eq!((std::fs::read_dir(&back).unwrap().count(), far.join("docs/ছবি.jpg").exists()), (2, false));
            assert!(matches!(make_dir(&docs, "a\r\nDELE new one"), Err(Fail::Other(_))));
        }
    }

    #[test]
    fn files_go_through_ssh_and_a_link_is_never_followed_when_it_is_deleted() {
        let dir = TestDir::new("server sftp");
        let (there, here) = (dir.0.join("there"), dir.0.join("here"));
        std::fs::create_dir_all(there.join("home/me/old/in")).unwrap();
        std::fs::create_dir_all(there.join("precious")).unwrap();
        std::fs::create_dir(&here).unwrap();
        std::fs::write(there.join("precious/keep.txt"), "never delete me").unwrap();
        std::fs::write(there.join("home/me/old/in/a.txt"), "a").unwrap();
        crate::kept::link_folder(&there.join("home/me/old/way"), &there.join("precious"));
        let (port, print) = crate::files::sftp::tests::serve(there.clone());
        let server = Server { kind: Kind::Sftp, host: "127.0.0.1".into(), port, user: "me".into() };
        let home = Spot::read(&format!("sftp://me@127.0.0.1:{port}")).unwrap().0;
        assert_eq!((home.path.as_str(), home.up().unwrap().path.as_str()), ("~", ""));
        // The password is only said to a server that is known.
        keep_password(&server, Some("geheim")).unwrap();
        assert_eq!(list(&home).err(), Some(Fail::NewKey(print.clone())));
        trust(&server, Some(&print)).unwrap();
        assert_eq!(names(&list(&home).unwrap()), [("old".to_string(), 0, true)]);
        let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::create_dir(here.join("ছবি")).unwrap();
        std::fs::write(here.join("ছবি/film.bin"), &big).unwrap();
        let progress = Progress::default();
        put(&[here.join("ছবি")], &home, &progress).unwrap();
        assert_eq!((std::fs::read(there.join("home/me/ছবি/film.bin")).unwrap() == big, progress.part()), (true, 1.0));
        // A second time it gets a name of its own.
        put(&[here.join("ছবি")], &home, &Progress::default()).unwrap();
        assert!(there.join("home/me/ছবি (2)/film.bin").is_file());
        let made = fetch(&home, &[("ছবি".into(), true)], &here, &Progress::default()).unwrap();
        assert_eq!(made, [here.join("ছবি (2)")]);
        assert!(std::fs::read(made[0].join("film.bin")).unwrap() == big);
        rename(&home, "ছবি (2)", "pictures").unwrap();
        assert!(matches!(rename(&home, "ছবি", "Pictures"), Err(Fail::Other(_))));
        make_dir(&home, "new").unwrap();
        delete(&home, &[("old".into(), true), ("new".into(), true)], &Progress::default()).unwrap();
        assert!(!there.join("home/me/old").exists() && !there.join("home/me/new").exists());
        assert_eq!(std::fs::read_to_string(there.join("precious/keep.txt")).unwrap(), "never delete me");
        keep_password(&server, None).unwrap();
        trust(&server, None).unwrap();
        assert_eq!(known_key(&server).unwrap(), None);
        std::fs::write(keys_file(), "{\"a").unwrap();
        assert!(known_key(&server).is_err() && trust(&server, Some("x")).is_err(), "a damaged list isn't an empty one");
        std::fs::remove_file(keys_file()).unwrap();
    }

    #[test]
    fn a_password_is_asked_for_and_kept_by_windows() {
        let dir = TestDir::new("ftp password");
        std::fs::write(dir.0.join("a.txt"), "a").unwrap();
        let me = at(serve(dir.0.clone(), false), "me", "");
        assert_eq!(list(&me), Err(Fail::SignIn { wrong: false }));
        keep_password(&me.server, Some("no")).unwrap();
        assert_eq!(list(&me), Err(Fail::SignIn { wrong: true }));
        keep_password(&me.server, Some("geheim")).unwrap();
        let first = list(&me).map(|l| l.entries.len());
        keep_password(&me.server, None).unwrap();
        keep_password(&me.server, None).unwrap();
        assert_eq!((first, password(&me.server)), (Ok(1), None));
    }

    #[test]
    fn a_name_from_a_server_never_leads_out_of_the_new_folder() {
        assert_eq!(safe("a.txt"), Some("a.txt".into()));
        assert!([r"..\x", "../x", "..", r"C:\x", "a/b", ""].iter().all(|n| safe(n).is_none()), "{:?}", safe(""));
        assert_eq!(safe("CON.txt"), Some("_CON.txt".into()));
        assert_eq!(safe("ab:c?"), Some("ab_c_".into()));
    }

    #[test]
    fn a_server_that_isnt_there_is_said_soon() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let t = Instant::now();
        assert!(matches!(list(&at(free, "", "")), Err(Fail::Other(_))) && t.elapsed() < WAIT + Duration::from_secs(5));
        let _ = Arc::new(());
    }

    /// Servers to try the window with, for ten minutes: the folder is in `CORPAIS_SERVE`.
    #[test]
    #[ignore = "waits for somebody to come"]
    fn live_serve() {
        let root = PathBuf::from(std::env::var_os("CORPAIS_SERVE").unwrap());
        println!("ftp {}, sftp {:?}", serve(root.clone(), false), crate::files::sftp::tests::serve(root));
        std::thread::sleep(Duration::from_secs(600));
    }
}
