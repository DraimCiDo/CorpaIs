// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Files on a server through SSH. A server is known by its key: the first time
//! the user is asked whether it is the right one, and when its key is another one
//! later, nothing is told to it. Who one is shows a key of the user's own, as
//! `ssh` would, or a password.

use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, KeyboardInteractiveAuthResponse as Asked};
use russh::keys::{Algorithm, HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate, known_hosts, load_secret_key};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error;
use russh_sftp::protocol::{OpenFlags, StatusCode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::runtime::Runtime;

use super::archive::Progress;
use super::server::{Done, Fail, Link, One, Server};

/// For whatever is asked of a server.
const WAIT: Duration = Duration::from_secs(30);
const PIECE: usize = 256 << 10;

/// The key, and whether another one is known for this server.
type Shown = Arc<Mutex<Option<(String, bool)>>>;

/// Looks at the key the server shows.
struct Door {
    /// What is known of this server.
    known: Option<String>,
    /// What `ssh` has kept of it, for when we don't; None: that can't be read.
    ssh: Option<Vec<PublicKey>>,
    shown: Shown,
}

impl client::Handler for Door {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, russh::Error> {
        let key = key.public_key();
        let print = key.fingerprint(HashAlg::Sha256).to_string();
        // Whoever uses `ssh` has said so there already.
        let (known, is_other) = match &self.known {
            Some(k) => (*k == print, *k != print),
            None => said_to_ssh(self.ssh.as_deref(), &key),
        };
        if let Ok(mut shown) = self.shown.lock() {
            *shown = Some((print, is_other));
        }
        Ok(known)
    }
}

fn is_same_kind(a: &Algorithm, b: &Algorithm) -> bool {
    matches!((a, b), (Algorithm::Rsa { .. }, Algorithm::Rsa { .. })) || a == b
}

/// Whether `ssh` knows this key, and whether it knows another one that this one
/// should be. A server has one of each kind; those `ssh` knows are asked for
/// first, so a kind it doesn't know only comes when the others are gone.
fn said_to_ssh(kept: Option<&[PublicKey]>, key: &PublicKey) -> (bool, bool) {
    let Some(kept) = kept else { return (false, true) };
    let is_known = kept.iter().any(|k| k.key_data() == key.key_data());
    (is_known, !is_known && kept.iter().any(|k| is_same_kind(&k.algorithm(), &key.algorithm())))
}

pub struct Sftp {
    // Before what runs on it.
    files: SftpSession,
    _line: client::Handle<Door>,
    run: Runtime,
    /// The folder one begins in.
    home: String,
}

impl From<Error> for Fail {
    fn from(e: Error) -> Fail {
        Fail::Other(match e {
            Error::Status(s) if s.status_code == StatusCode::NoSuchFile => crate::i18n::tr("Там этого больше нет", "It no longer exists there").into(),
            Error::Status(s) if s.status_code == StatusCode::PermissionDenied => crate::i18n::tr("Сервер этого не разрешает", "The server does not allow this").into(),
            Error::Status(s) => crate::trf!("Сервер отвечает: {}", "Server response: {}", s.error_message),
            Error::Timeout => crate::i18n::tr("Сервер не отвечает", "The server is not responding").into(),
            other => other.to_string(),
        })
    }
}

fn plain(e: russh::Error) -> Fail {
    match e {
        russh::Error::IO(e) => e.into(),
        russh::Error::ConnectionTimeout | russh::Error::KeepaliveTimeout | russh::Error::InactivityTimeout => Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into()),
        other => Fail::Other(crate::trf!("Защитить соединение не вышло: {other}", "Could not secure the connection: {other}")),
    }
}

/// The user's own keys, where `ssh` has them.
fn own_keys() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return Vec::new() };
    ["id_ed25519", "id_ecdsa", "id_rsa"].iter().map(|n| home.join(".ssh").join(n)).filter(|p| p.is_file()).collect()
}

impl Sftp {
    /// `known`: the server's key as it was the first time.
    pub fn connect(server: &Server, password: Option<&str>, known: Option<String>) -> Done<Sftp> {
        Sftp::connect_with(server, password, known, &own_keys())
    }

    fn connect_with(server: &Server, password: Option<&str>, known: Option<String>, keys: &[PathBuf]) -> Done<Sftp> {
        if server.user.is_empty() {
            return Err(Fail::SignIn { wrong: false });
        }
        // It goes on by itself between two things that are asked of it.
        let run = tokio::runtime::Builder::new_multi_thread().worker_threads(1).thread_name("sftp").enable_all().build()?;
        let host = server.host.trim_matches(['[', ']']).to_string();
        let shown: Shown = Arc::default();
        let ssh = if known.is_some() { Some(Vec::new()) } else { known_hosts::known_host_keys(&host.to_lowercase(), server.port).ok().map(|all| all.into_iter().map(|k| k.1).collect()) };
        let mut config = client::Config::default();
        if let Some(kept) = ssh.as_deref().filter(|k: &&[PublicKey]| !k.is_empty()) {
            let (first, then): (Vec<_>, Vec<_>) = config.preferred.key.iter().cloned().partition(|a| kept.iter().any(|k| is_same_kind(&k.algorithm(), a)));
            config.preferred.key = [first, then].concat().into();
        }
        let is_ours = known.is_some();
        let door = Door { known, ssh, shown: shown.clone() };
        (config.keepalive_interval, config.nodelay) = (Some(WAIT), true);
        let line = run.block_on(async { tokio::time::timeout(WAIT / 2, client::connect(Arc::new(config), (host.as_str(), server.port), door)).await });
        let mut line = match line {
            Err(_) => return Err(Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into())),
            Ok(Err(russh::Error::UnknownKey)) => {
                let (print, is_other) = shown.lock().ok().and_then(|mut s| s.take()).unwrap_or_default();
                let name = if server.port == 22 { host } else { format!("[{host}]:{}", server.port) };
                return Err(match (is_other, is_ours) {
                    (true, true) => Fail::OtherKey,
                    (true, false) => Fail::Other(crate::trf!("Сервер показывает не тот ключ, который знает ssh на этом компьютере: возможно, кто-то встал посередине. Если вы знаете причину, уберите старый командой: ssh-keygen -R {name}", "The server presents a different key from the one SSH knows on this computer: there may be a man-in-the-middle attack. If you know the reason, remove the old key using: ssh-keygen -R {name}")),
                    _ => Fail::NewKey(print),
                });
            }
            Ok(Err(e)) => return Err(plain(e)),
            Ok(Ok(line)) => line,
        };
        let silent = |_| Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into());
        let signed_in = run.block_on(async { tokio::time::timeout(2 * WAIT, sign_in(&mut line, &server.user, password, keys)).await }).map_err(silent)?.map_err(plain)?;
        if !signed_in {
            return Err(Fail::SignIn { wrong: password.is_some() });
        }
        let files = run.block_on(async {
            let way = tokio::time::timeout(WAIT, line.channel_open_session()).await.map_err(silent)?.map_err(plain)?;
            tokio::time::timeout(WAIT, way.request_subsystem(true, "sftp")).await.map_err(silent)?.map_err(plain)?;
            tokio::time::timeout(WAIT, SftpSession::new(way.into_stream())).await.map_err(silent)?.map_err(|_| Fail::Other(crate::i18n::tr("На этом сервере SFTP выключен", "SFTP is disabled on this server").into()))
        })?;
        files.set_timeout(WAIT.as_secs());
        let home = run.block_on(files.canonicalize(".")).map(|h| h.trim_end_matches('/').to_string()).unwrap_or_default();
        Ok(Sftp { files, _line: line, run, home })
    }

    /// Paths are from the server's top on; one that begins with `~` from the
    /// folder one begins in.
    fn whole(&self, path: &str) -> Done<String> {
        if path.contains('\0') {
            return Err(Fail::Other(crate::i18n::tr("Такое имя на сервере не подходит", "That name is not allowed on the server").into()));
        }
        Ok(match path.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/')) {
            Some(rest) if self.home.is_empty() && rest.is_empty() => "/".into(),
            Some(rest) => format!("{}{rest}", self.home),
            None => format!("/{path}"),
        })
    }
}

/// With one of the keys, or with the password. A server may ask for that as a
/// question of its own.
async fn sign_in(line: &mut client::Handle<Door>, user: &str, password: Option<&str>, keys: &[PathBuf]) -> Result<bool, russh::Error> {
    for path in keys {
        // One with a password of its own opens with this one, or not at all.
        let Ok(key) = load_secret_key(path, None).or_else(|_| load_secret_key(path, password)) else { continue };
        let hash = line.best_supported_rsa_hash().await.ok().flatten().flatten();
        if line.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await?.success() {
            return Ok(true);
        }
    }
    let Some(password) = password else { return Ok(false) };
    if line.authenticate_password(user, password).await?.success() {
        return Ok(true);
    }
    let mut said = line.authenticate_keyboard_interactive_start(user, None).await?;
    for _ in 0..4 {
        said = match said {
            Asked::Success => return Ok(true),
            Asked::Failure { .. } => return Ok(false),
            Asked::InfoRequest { prompts, .. } => line.authenticate_keyboard_interactive_respond(vec![password.to_string(); prompts.len()]).await?,
        };
    }
    Ok(false)
}

impl Link for Sftp {
    fn list(&mut self, path: &str) -> Done<Vec<One>> {
        let whole = self.whole(path)?;
        let (run, files) = (&self.run, &self.files);
        let all: Vec<_> = run.block_on(files.read_dir(whole))?.collect();
        Ok(all
            .into_iter()
            .map(|e| (e.file_name(), e.path(), e.metadata()))
            .map(|(name, path, m)| {
                // Where a link leads to a folder one can go into it.
                let m = if m.is_symlink() { run.block_on(files.metadata(path)).unwrap_or(m) } else { m };
                One { name, is_dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, modified: m.modified().ok() }
            })
            .collect())
    }

    fn get(&mut self, path: &str, to: &mut File, progress: &Progress) -> Done<()> {
        let whole = self.whole(path)?;
        self.run.block_on(async {
            let mut from = self.files.open(whole).await?;
            let mut piece = vec![0; PIECE];
            loop {
                let n = tokio::time::timeout(WAIT, from.read(&mut piece)).await.map_err(|_| Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into()))??;
                if n == 0 {
                    return Ok(());
                }
                to.write_all(&piece[..n])?;
                progress.add(n)?;
            }
        })
    }

    fn put(&mut self, mut from: File, _: u64, path: &str, progress: &Progress, begun: &mut bool) -> Done<()> {
        let whole = self.whole(path)?;
        self.run.block_on(async {
            // Never over one that is there, whatever a list has said.
            let mut to = self.files.open_with_flags(whole, OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE).await?;
            *begun = true;
            let mut piece = vec![0; PIECE];
            loop {
                let n = from.read(&mut piece)?;
                if n == 0 {
                    break;
                }
                tokio::time::timeout(2 * WAIT, to.write_all(&piece[..n])).await.map_err(|_| Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into()))??;
                progress.add(n)?;
            }
            // Only now it is known whether all of it has arrived.
            Ok(tokio::time::timeout(2 * WAIT, to.close()).await.map_err(|_| Fail::Other(crate::i18n::tr("Сервер не отвечает", "The server is not responding").into()))??)
        })
    }

    fn is_there(&mut self, path: &str) -> Done<bool> {
        match self.run.block_on(self.files.symlink_metadata(self.whole(path)?)) {
            Ok(_) => Ok(true),
            Err(Error::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn leads_away(&mut self, path: &str) -> Done<bool> {
        Ok(self.run.block_on(self.files.symlink_metadata(self.whole(path)?))?.is_symlink())
    }

    fn delete(&mut self, path: &str, is_dir: bool) -> Done<()> {
        let whole = self.whole(path)?;
        Ok(if is_dir { self.run.block_on(self.files.remove_dir(whole)) } else { self.run.block_on(self.files.remove_file(whole)) }?)
    }

    fn make_dir(&mut self, path: &str) -> Done<()> {
        Ok(self.run.block_on(self.files.create_dir(self.whole(path)?))?)
    }

    fn rename(&mut self, from: &str, to: &str) -> Done<()> {
        Ok(self.run.block_on(self.files.rename(self.whole(from)?, self.whole(to)?))?)
    }

    fn is_alive(&mut self) -> bool {
        self.run.block_on(async { tokio::time::timeout(Duration::from_secs(5), self.files.canonicalize(".")).await.is_ok_and(|r| r.is_ok()) })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::files::server::Kind;
    use crate::kept::TestDir;
    use russh::server::{Auth, ChannelOpenHandle, Msg, Server as _, Session};
    use russh::{Channel, ChannelId, keys::PrivateKey};
    use russh_sftp::protocol::{Attrs, Data, File as Named, FileAttributes, Handle, Name, SftpHandle, SftpString, Status, Version};
    use std::collections::HashMap;
    use std::os::windows::fs::FileExt;

    /// A key that is only ever used by these tests, on this PC.
    const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\nQyNTUxOQAAACCzPq7zfqLffKoBDe/eo04kH2XxtSmk9D7RQyf1xUqrYgAAAJgAIAxdACAM\nXQAAAAtzc2gtZWQyNTUxOQAAACCzPq7zfqLffKoBDe/eo04kH2XxtSmk9D7RQyf1xUqrYg\nAAAEC2BsIi0QwW2uFscKTUUXNHLsYX4FxlaSDSblbAj7WR7bM+rvN+ot98qgEN796jTiQf\nZfG1KaT0PtFDJ/XFSqtiAAAAEHVzZXJAZXhhbXBsZS5jb20BAgMEBQ==\n-----END OPENSSH PRIVATE KEY-----\n";

    #[derive(Clone)]
    struct House(PathBuf);

    impl russh::server::Server for House {
        type Handler = Guest;
        fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Guest {
            Guest { root: self.0.clone(), ways: HashMap::new() }
        }
    }

    struct Guest {
        root: PathBuf,
        ways: HashMap<ChannelId, Channel<Msg>>,
    }

    impl russh::server::Handler for Guest {
        type Error = russh::Error;

        async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, russh::Error> {
            Ok(if (user, password) == ("me", "geheim") { Auth::Accept } else { Auth::reject() })
        }

        async fn channel_open_session(&mut self, way: Channel<Msg>, reply: ChannelOpenHandle, _: &mut Session) -> Result<(), russh::Error> {
            self.ways.insert(way.id(), way);
            reply.accept().await;
            Ok(())
        }

        async fn subsystem_request(&mut self, id: ChannelId, name: &str, session: &mut Session) -> Result<(), russh::Error> {
            let Some(way) = self.ways.remove(&id).filter(|_| name == "sftp") else { return session.channel_failure(id) };
            session.channel_success(id)?;
            russh_sftp::server::run(way.into_stream(), Shelf { root: self.root.clone(), open: HashMap::new(), next: 0 }).await;
            Ok(())
        }
    }

    enum Open {
        File(File),
        Dir(Vec<Named>),
    }

    /// One folder, as a server shows it.
    struct Shelf {
        root: PathBuf,
        open: HashMap<Vec<u8>, Open>,
        next: usize,
    }

    fn code(e: std::io::Error) -> StatusCode {
        match e.kind() {
            std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
            std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
            _ => StatusCode::Failure,
        }
    }

    impl Shelf {
        fn at(&self, path: &SftpString) -> PathBuf {
            self.root.join(path.trim_matches('/'))
        }

        fn hold(&mut self, id: u32, what: Open) -> Handle {
            self.next += 1;
            let name = self.next.to_string();
            self.open.insert(name.clone().into_bytes(), what);
            Handle { id, handle: name.into() }
        }

        fn about(path: &std::path::Path, follow: bool) -> Result<FileAttributes, StatusCode> {
            let m = if follow { std::fs::metadata(path) } else { std::fs::symlink_metadata(path) }.map_err(code)?;
            let mut a = FileAttributes { size: Some(m.len()), permissions: Some(0o644), mtime: Some(1_767_000_000), ..FileAttributes::empty() };
            if m.file_type().is_symlink() { a.set_symlink(true) } else if m.is_dir() { a.set_dir(true) } else { a.set_regular(true) }
            Ok(a)
        }
    }

    fn fine(id: u32, done: std::io::Result<()>) -> Result<Status, StatusCode> {
        done.map(|()| Status { id, status_code: StatusCode::Ok, error_message: "fine".into(), language_tag: "en".into() }).map_err(code)
    }

    impl russh_sftp::server::Handler for Shelf {
        type Error = StatusCode;

        fn unimplemented(&self) -> StatusCode {
            StatusCode::OpUnsupported
        }

        async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
            Ok(Version::new())
        }

        async fn open(&mut self, id: u32, name: SftpString, flags: OpenFlags, _: FileAttributes) -> Result<Handle, StatusCode> {
            let mut o = File::options();
            o.read(flags.contains(OpenFlags::READ)).write(flags.contains(OpenFlags::WRITE)).create(flags.contains(OpenFlags::CREATE)).create_new(flags.contains(OpenFlags::EXCLUDE));
            let file = o.open(self.at(&name)).map_err(code)?;
            Ok(self.hold(id, Open::File(file)))
        }

        async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
            self.open.remove(handle.as_bytes());
            fine(id, Ok(()))
        }

        async fn read(&mut self, id: u32, handle: SftpHandle, at: u64, len: u32) -> Result<Data, StatusCode> {
            let Some(Open::File(f)) = self.open.get(handle.as_bytes()) else { return Err(StatusCode::Failure) };
            let mut data = vec![0; len as usize];
            let n = f.seek_read(&mut data, at).map_err(code)?;
            data.truncate(n);
            if n == 0 { Err(StatusCode::Eof) } else { Ok(Data { id, data }) }
        }

        async fn write(&mut self, id: u32, handle: SftpHandle, at: u64, data: Vec<u8>) -> Result<Status, StatusCode> {
            let Some(Open::File(f)) = self.open.get(handle.as_bytes()) else { return Err(StatusCode::Failure) };
            fine(id, f.seek_write(&data, at).map(drop))
        }

        async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusCode> {
            Ok(Attrs { id, attrs: Shelf::about(&self.at(&path), false)? })
        }

        async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusCode> {
            Ok(Attrs { id, attrs: Shelf::about(&self.at(&path), true)? })
        }

        async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, StatusCode> {
            let mut all = Vec::new();
            for e in std::fs::read_dir(self.at(&path)).map_err(code)?.flatten() {
                all.push(Named::new(e.file_name().to_string_lossy().into_owned(), Shelf::about(&e.path(), false)?));
            }
            Ok(self.hold(id, Open::Dir(all)))
        }

        async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
            let Some(Open::Dir(all)) = self.open.get_mut(handle.as_bytes()) else { return Err(StatusCode::Failure) };
            if all.is_empty() { Err(StatusCode::Eof) } else { Ok(Name { id, files: std::mem::take(all) }) }
        }

        async fn remove(&mut self, id: u32, path: SftpString) -> Result<Status, StatusCode> {
            let at = self.at(&path);
            // On such a server a link is a file, wherever it leads.
            let is_link = std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink());
            fine(id, if is_link { std::fs::remove_dir(&at) } else { std::fs::remove_file(&at) })
        }

        async fn mkdir(&mut self, id: u32, path: SftpString, _: FileAttributes) -> Result<Status, StatusCode> {
            fine(id, std::fs::create_dir(self.at(&path)))
        }

        async fn rmdir(&mut self, id: u32, path: SftpString) -> Result<Status, StatusCode> {
            fine(id, std::fs::remove_dir(self.at(&path)))
        }

        async fn realpath(&mut self, id: u32, _: SftpString) -> Result<Name, StatusCode> {
            Ok(Name { id, files: vec![Named::dummy("/home/me")] })
        }

        async fn rename(&mut self, id: u32, from: SftpString, to: SftpString) -> Result<Status, StatusCode> {
            fine(id, std::fs::rename(self.at(&from), self.at(&to)))
        }
    }

    /// A server for one folder, on this PC only, and its key.
    pub fn serve(root: PathBuf) -> (u16, String) {
        let key = PrivateKey::from_openssh(KEY).unwrap();
        let print = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            Runtime::new().unwrap().block_on(async move {
                let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tell.send(door.local_addr().unwrap().port()).unwrap();
                let mut config = russh::server::Config::default();
                (config.keys, config.auth_rejection_time) = (vec![key], Duration::ZERO);
                let _ = House(root).run_on_socket(Arc::new(config), &door).await;
            });
        });
        (told.recv().unwrap(), print)
    }

    fn at(port: u16, user: &str) -> Server {
        Server { kind: Kind::Sftp, host: "127.0.0.1".into(), port, user: user.into() }
    }

    #[test]
    fn a_server_ssh_knows_by_another_key_is_no_new_one() {
        let key = |line: &str| PublicKey::from_openssh(line).unwrap();
        let a = key("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ");
        let b = key("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILM+rvN+ot98qgEN796jTiQfZfG1KaT0PtFDJ/XFSqti me");
        let other_kind = key("ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBHwf2HMM5TRXvo2SQJjsNkiDD5KqiiNjrGVv3UUh+mMT5RHxiRtOnlqvjhQtBq0VpmpCV/PwUdhOig4vkbqAcEc=");
        let said = |kept: Option<&[PublicKey]>| said_to_ssh(kept, &a);
        assert_eq!([said(Some(&[])), said(Some(&[b.clone(), a.clone()])), said(Some(&[b])), said(Some(&[other_kind])), said(None)], [(false, false), (true, false), (false, true), (false, false), (false, true)]);
    }

    #[test]
    fn nothing_is_told_to_a_server_whose_key_isnt_known() {
        let dir = TestDir::new("sftp key");
        let (port, print) = serve(dir.0.clone());
        let to = |user: &str, word: Option<&str>, known: Option<&str>| Sftp::connect_with(&at(port, user), word, known.map(str::to_string), &[]).map(drop);
        assert_eq!(to("me", Some("geheim"), None), Err(Fail::NewKey(print.clone())));
        assert_eq!(to("me", Some("geheim"), Some("SHA256:another")), Err(Fail::OtherKey));
        assert_eq!(to("me", Some("wrong"), Some(&print)), Err(Fail::SignIn { wrong: true }));
        assert_eq!(to("me", None, Some(&print)), Err(Fail::SignIn { wrong: false }));
        assert_eq!(to("", None, Some(&print)), Err(Fail::SignIn { wrong: false }));
        assert_eq!(to("me", Some("geheim"), Some(&print)), Ok(()));
    }

    #[test]
    fn one_begins_at_home_and_can_go_to_the_top() {
        let dir = TestDir::new("sftp home");
        std::fs::create_dir_all(dir.0.join("home/me/ছবি")).unwrap();
        std::fs::write(dir.0.join("home/me/a.txt"), "12345").unwrap();
        std::fs::create_dir(dir.0.join("etc")).unwrap();
        // A link on the server that leads to a folder.
        crate::kept::link_folder(&dir.0.join("home/me/way"), &dir.0.join("etc"));
        let (port, print) = serve(dir.0.clone());
        let mut s = Sftp::connect_with(&at(port, "me"), Some("geheim"), Some(print), &[]).ok().unwrap();
        let mut names = |path: &str| {
            let mut all: Vec<_> = s.list(path).unwrap().into_iter().map(|o| (o.name, o.is_dir, o.size)).collect();
            all.sort();
            all
        };
        assert_eq!(names("~"), [("a.txt".to_string(), false, 5), ("way".into(), true, 0), ("ছবি".into(), true, 0)]);
        assert_eq!(names(""), [("etc".to_string(), true, 0), ("home".into(), true, 0)]);
        assert_eq!(names("~"), names("home/me"));
        assert!(s.leads_away("~/way").unwrap() && !s.leads_away("~/ছবি").unwrap());
        assert!(s.is_there("~/a.txt").unwrap() && !s.is_there("~/none").unwrap() && s.is_alive());
        assert!(matches!(s.list("~/none"), Err(Fail::Other(w)) if w.contains("больше нет")));
        std::fs::remove_dir(dir.0.join("home/me/way")).unwrap();
    }
}
