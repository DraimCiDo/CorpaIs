// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Archives: looking into them, unpacking and packing. They come from
//! strangers, so an archive never gets to write outside the new folder made
//! for it, nothing that exists is written over, and what fails halfway is
//! taken away again.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant, SystemTime};

use rarchive::{Entry, Sink};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::HSTRING;

use super::{folder, foreign, squeeze};
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use zip::write::SimpleFileOptions;

#[derive(Debug, PartialEq)]
pub enum Fail {
    NeedsPassword,
    WrongPassword,
    Cancelled,
    /// It names a file outside the folder it is unpacked to.
    Escapes,
    /// What it says it holds doesn't fit on the drive.
    NoRoom,
    Other(String),
}

impl Fail {
    pub fn words(&self) -> String {
        match self {
            Fail::NeedsPassword => crate::i18n::tr("Архив закрыт паролем", "The archive is password-protected").into(),
            Fail::WrongPassword => crate::i18n::tr("Пароль не подошёл", "Incorrect password").into(),
            Fail::Cancelled => crate::i18n::tr("Остановлено", "Stopped").into(),
            Fail::Escapes => crate::i18n::tr("Архив пытается записать файлы за пределы своей папки, поэтому не распакован. Он может быть опасен", "The archive tried to write files outside its destination folder, so it was not extracted. It may be dangerous").into(),
            Fail::NoRoom => crate::i18n::tr("На диске не хватает места", "Not enough disk space").into(),
            Fail::Other(e) => e.clone(),
        }
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        if e.kind() == io::ErrorKind::Interrupted { Fail::Cancelled } else { Fail::Other(e.to_string()) }
    }
}

impl From<rarchive::Error> for Fail {
    fn from(e: rarchive::Error) -> Fail {
        match e {
            rarchive::Error::NeedPassword => Fail::NeedsPassword,
            rarchive::Error::BadPassword => Fail::WrongPassword,
            rarchive::Error::Io(e) => e.into(),
            other => Fail::Other(other.to_string()),
        }
    }
}

impl From<zip::result::ZipError> for Fail {
    fn from(e: zip::result::ZipError) -> Fail {
        match e {
            zip::result::ZipError::Io(e) => e.into(),
            other => Fail::Other(other.to_string()),
        }
    }
}

pub type Done<T> = Result<T, Fail>;

/// How far a job is; `stop` ends it.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
}

impl Progress {
    pub fn add(&self, n: usize) -> io::Result<()> {
        self.done.fetch_add(n as u64, Ordering::Relaxed);
        if self.stop.load(Ordering::Relaxed) { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
    }

    /// 0..=1
    pub fn part(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { (self.done.load(Ordering::Relaxed) as f64 / total as f64).min(1.0) as f32 }
    }
}

/// Counts what is read, and stops when it should.
pub struct Counted<'a, R>(pub R, pub &'a Progress);

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        // Interrupted would only be tried again by some readers.
        self.1.add(n).map_err(|_| io::Error::other(STOPPED))?;
        Ok(n)
    }
}

const STOPPED: &str = "stopped";

/// One thing in an archive; folders are written with `/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// RAR, ZIP and 7z, and what is one of them under another name.
    Packed,
    Tar(Squeeze),
    /// One squeezed file, without a list of what is in it.
    Single(Squeeze),
    /// Another program opens it for us.
    Foreign,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Squeeze {
    None,
    Gz,
    Bz2,
    Xz,
    Zst,
}

fn family(path: &Path) -> Option<Family> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let is = |ends: &[&str]| ends.iter().any(|e| name.ends_with(e));
    let end = name.rsplit_once('.').map_or("", |(_, e)| e);
    Some(match end {
        _ if is(&[".tar.gz", ".tgz", ".tpz"]) => Family::Tar(Squeeze::Gz),
        _ if is(&[".tar.bz2", ".tbz", ".tbz2"]) => Family::Tar(Squeeze::Bz2),
        _ if is(&[".tar.xz", ".txz"]) => Family::Tar(Squeeze::Xz),
        _ if is(&[".tar.zst", ".tzst"]) => Family::Tar(Squeeze::Zst),
        "tar" | "ova" => Family::Tar(Squeeze::None),
        _ if is(&[".zip.001", ".7z.001"]) => Family::Packed,
        "zip" | "zipx" | "rar" | "7z" | "cbz" | "cbr" | "cb7" | "jar" | "apk" | "aab" | "ipa" | "xpi" | "nupkg" | "vsix" | "whl" | "appx" | "msix" | "appxbundle" | "msixbundle" => Family::Packed,
        "gz" => Family::Single(Squeeze::Gz),
        "bz2" => Family::Single(Squeeze::Bz2),
        "xz" => Family::Single(Squeeze::Xz),
        "zst" => Family::Single(Squeeze::Zst),
        end if foreign::is_known(end) => Family::Foreign,
        _ => return None,
    })
}

/// Whether there are files in it although it is something else first: these
/// open with their program, and are unpacked only when that is asked for.
pub fn has_files_inside(path: &Path) -> bool {
    let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    is_archive(path) || ["docx", "xlsx", "pptx", "odt", "ods", "odp", "epub", "exe", "dll", "sfx"].contains(&end.as_str())
}

/// Whether PixelR can open this one, by its name.
pub fn is_archive(path: &Path) -> bool {
    family(path).is_some()
}

/// The archive's name without its ending: what its folder is called.
pub fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let lower = name.to_lowercase();
    let ends = [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".zip.001", ".7z.001"];
    let cut = ends.iter().find(|e| lower.ends_with(*e)).map(|e| e.len()).or_else(|| name.rfind('.').map(|i| name.len() - i)).unwrap_or(0);
    let stem = name[..name.len() - cut].trim_end_matches(['.', ' ']);
    if stem.is_empty() { "Архив".into() } else { stem.to_string() }
}

/// What is in a file once it isn't squeezed any more.
fn unsqueezed<'a>(path: &Path, squeeze: Squeeze, progress: Option<&'a Progress>) -> Done<Box<dyn Read + 'a>> {
    let file = BufReader::with_capacity(1 << 20, File::open(path)?);
    let raw: Box<dyn Read + 'a> = match progress {
        Some(p) => Box::new(Counted(file, p)),
        None => Box::new(file),
    };
    Ok(match squeeze {
        Squeeze::None => raw,
        Squeeze::Gz => Box::new(flate2::read::MultiGzDecoder::new(raw)),
        Squeeze::Xz => Box::new(lzma_rust2::XzReader::new(raw, true)),
        Squeeze::Bz2 => Box::new(bzip2::read::MultiBzDecoder::new(raw)),
        Squeeze::Zst => Box::new(ruzstd::decoding::StreamingDecoder::new(raw).map_err(|e| Fail::Other(e.to_string()))?),
    })
}

fn open_tar<'a>(path: &Path, squeeze: Squeeze, progress: Option<&'a Progress>) -> Done<tar::Archive<Box<dyn Read + 'a>>> {
    Ok(tar::Archive::new(unsqueezed(path, squeeze, progress)?))
}

/// None: no clock can show it.
fn since_1970(seconds: u64) -> Option<SystemTime> {
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(seconds))
}

/// What is in an archive.
pub fn list(path: &Path, password: Option<&str>) -> Done<Vec<Item>> {
    match family(path) {
        Some(Family::Tar(squeeze)) => {
            let mut tar = open_tar(path, squeeze, None)?;
            let mut items = Vec::new();
            for e in tar.entries()? {
                let e = e?;
                let modified = e.header().mtime().ok().and_then(since_1970);
                items.push(Item { name: e.path()?.to_string_lossy().replace('\\', "/"), is_dir: e.header().entry_type().is_dir(), size: e.size(), modified });
            }
            Ok(items)
        }
        // How large it will be, it doesn't say.
        Some(Family::Single(_)) => Ok(vec![Item { name: stem(path), is_dir: false, size: 0, modified: std::fs::metadata(path)?.modified().ok() }]),
        Some(Family::Foreign) => foreign::list(path, password),
        _ => {
            let a = match rarchive::Archive::open_with_password(path, password).map_err(Fail::from) {
                // Something only 7-Zip knows, perhaps.
                Err(Fail::Other(_)) if foreign::seven_zip().is_some() => return foreign::list(path, password),
                other => other?,
            };
            Ok(a.entries().iter().map(|e| Item { name: e.name.replace('\\', "/"), is_dir: e.is_dir, size: e.size, modified: e.mtime }).collect())
        }
    }
}

/// Where in its folder a thing from an archive goes. None: outside of it.
/// Signs and names Windows can't have are changed.
pub fn inside(name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut path = PathBuf::new();
    for part in name.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." {
            return None;
        }
        path.push(windows_name(part));
    }
    // Once more, by Windows' own rules.
    path.components().all(|c| matches!(c, Component::Normal(_))).then_some(path)
}

fn windows_name(part: &str) -> String {
    let clean: String = part.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim_end_matches(['.', ' ']);
    let base = clean.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |n: &str| base.strip_prefix(n).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit());
    if clean.is_empty() || ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || numbered("COM") || numbered("LPT") { format!("_{clean}") } else { clean.to_string() }
}

/// `dir\name`, or with a number behind it when that exists.
pub fn unused(dir: &Path, stem: &str, end: &str) -> PathBuf {
    // Also a link that leads nowhere is there.
    let there = |p: &PathBuf| std::fs::symlink_metadata(super::folder::long(p)).is_ok();
    let first = dir.join(format!("{stem}{end}"));
    if !there(&first) {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}){end}"))).find(|p| !there(p)).unwrap_or(first)
}

/// Writes what comes out of an archive into its folder.
struct Writer<'a> {
    root: &'a Path,
    only: Option<&'a BTreeSet<String>>,
    progress: &'a Progress,
    /// Windows' note that a file came from the internet goes along.
    zone: Option<&'a [u8]>,
    file: Option<(BufWriter<File>, PathBuf)>,
}

impl Writer<'_> {
    fn wanted(&self, name: &str) -> bool {
        self.only.is_none_or(|only| only.iter().any(|o| name == o || name.strip_prefix(o.as_str()).is_some_and(|rest| rest.starts_with('/'))))
    }

    fn start(&mut self, name: &str, is_dir: bool) -> io::Result<bool> {
        let name = name.replace('\\', "/");
        if !self.wanted(name.trim_end_matches('/')) {
            return Ok(false);
        }
        let path = self.root.join(inside(&name).ok_or_else(|| io::Error::other(ESCAPES))?);
        if is_dir {
            std::fs::create_dir_all(&path)?;
            return Ok(false);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // The folder is new, so one that is there already came twice.
        self.file = Some((BufWriter::with_capacity(1 << 18, File::create(&path)?), path));
        Ok(true)
    }

    fn finish(&mut self, modified: Option<SystemTime>) -> io::Result<()> {
        let Some((file, path)) = self.file.take() else { return Ok(()) };
        let file = file.into_inner().map_err(io::IntoInnerError::into_error)?;
        if let Some(zone) = self.zone {
            let mut stream = path.into_os_string();
            stream.push(":Zone.Identifier");
            // A drive that can't keep the note is no reason to stop.
            let _ = std::fs::write(stream, zone);
        }
        if let Some(t) = modified {
            let _ = file.set_modified(t);
        }
        Ok(())
    }
}

const ESCAPES: &str = "outside its folder";

impl Sink for Writer<'_> {
    fn begin(&mut self, e: &Entry) -> io::Result<bool> {
        if e.is_link { Ok(false) } else { self.start(&e.name, e.is_dir) }
    }

    fn data(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.progress.add(bytes.len()).map_err(|_| io::Error::other(STOPPED))?;
        self.file.as_mut().map_or(Ok(()), |(f, _)| f.write_all(bytes))
    }

    fn end(&mut self, e: &Entry) -> io::Result<()> {
        self.finish(e.mtime)
    }
}

/// Our own words that came back through a library's error.
pub fn plain(f: Fail) -> Fail {
    match f {
        Fail::Other(w) if w.contains(ESCAPES) => Fail::Escapes,
        Fail::Other(w) if w.contains(STOPPED) => Fail::Cancelled,
        other => other,
    }
}

/// Unpacks into `dir`: into a folder with the archive's name, or, when there is
/// only one thing in it, just that. Returns what is there now. `only` names
/// what is wanted of it.
pub fn unpack(archive: &Path, dir: &Path, only: Option<&BTreeSet<String>>, password: Option<&str>, progress: &Progress) -> Done<PathBuf> {
    let root = unused(dir, &stem(archive), "");
    // Made here and now: it can't be anybody else's.
    std::fs::create_dir(&root)?;
    let done = unpack_into(archive, &root, only, password, progress).and_then(|()| Ok(lift(dir, &root, PATIENCE)?));
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
    done.map_err(plain)
}

/// A folder with only one thing in it is left out: the thing takes its place.
/// Where that can't be done, all stays as it is: nothing that came out is lost.
pub fn lift(dir: &Path, root: &Path, patience: Duration) -> io::Result<PathBuf> {
    let inside: Vec<PathBuf> = std::fs::read_dir(root)?.take(2).map(|e| e.map(|e| e.path())).collect::<io::Result<_>>()?;
    let [one] = &inside[..] else { return Ok(root.to_path_buf()) };
    let name = one.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (stem, end) = if one.is_dir() { (name.as_str(), "") } else { name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i)) };
    // Out of the way first: it may have the folder's own name.
    let aside = unused(dir, &format!("{name}.unpacking"), "");
    if !renamed(one, &aside, patience) {
        return Ok(root.to_path_buf());
    }
    std::fs::remove_dir(root)?;
    for _ in 0..3 {
        // Somebody may take the name in the last moment: then the next one.
        let to = unused(dir, stem, end);
        if renamed(&aside, &to, patience) {
            return Ok(to);
        }
    }
    Ok(aside)
}

/// Virus scanners keep new files open for a moment, and then the folder they
/// are in can't be renamed: it is tried again for a while.
pub fn renamed(from: &Path, to: &Path, patience: Duration) -> bool {
    let until = Instant::now() + patience;
    loop {
        // Unlike the usual call this one never takes the place of a file.
        match unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), MOVE_FILE_FLAGS(0)) } {
            Ok(()) => return true,
            Err(e) if [ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION].iter().any(|w| e.code() == w.to_hresult()) && Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                crate::log::debug(&format!("what was unpacked stays in its folder: {e}"));
                return false;
            }
        }
    }
}

fn unpack_into(archive: &Path, root: &Path, only: Option<&BTreeSet<String>>, password: Option<&str>, progress: &Progress) -> Done<()> {
    let own = match family(archive) {
        Some(Family::Foreign) => Err(Fail::Other(String::new())),
        _ => unpack_ourselves(archive, root, only, password, progress).map_err(plain),
    };
    let foreign = family(archive) == Some(Family::Foreign) || (matches!(own, Err(Fail::Other(_))) && !matches!(family(archive), Some(Family::Tar(_) | Family::Single(_))) && foreign::seven_zip().is_some());
    if !foreign {
        return own;
    }
    // What the first try has left is in our own new folder.
    clear(root)?;
    progress.done.store(0, Ordering::Relaxed);
    let done = foreign::unpack(archive, root, only, password, progress);
    if let (Ok(()), Ok(zone)) = (&done, std::fs::read(format!("{}:Zone.Identifier", archive.display()))) {
        mark(root, &zone)?;
    }
    done
}

/// How long a scanner is waited for.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// From this many files on Windows' own tar, or 7-Zip, unpacks a ZIP or 7z. Windows Defender
/// lets a program it doesn't know make a thousand files, and then holds it back
/// at each: 20,000 took a minute, and tar needs 7 seconds. All are scanned
/// either way.
const LARGE: usize = 1000;
/// What does nothing when it is opened.
const HARMLESS: [&str; 34] = [
    "txt", "log", "md", "csv", "json", "xml", "css", "jpg", "jpeg", "png", "gif", "bmp", "webp", "ico", "tif", "tiff", "heic", "mp3", "wav", "flac", "ogg", "m4a", "aac", "mp4", "mkv", "mov", "avi", "webm", "ttf", "otf", "woff",
    "woff2", "srt", "dat",
];

fn may_harm(name: &str) -> bool {
    !name.rsplit_once('.').is_some_and(|(_, end)| HARMLESS.contains(&end.to_lowercase().as_str()))
}

/// By what it begins with, whatever it is called.
pub fn is_zip(path: &Path) -> bool {
    let mut first = [0u8; 4];
    File::open(path).and_then(|mut f| f.read_exact(&mut first)).is_ok() && first == *b"PK\x03\x04"
}

/// By what it begins with, too.
fn is_seven_z(path: &Path) -> bool {
    let mut first = [0u8; 6];
    File::open(path).and_then(|mut f| f.read_exact(&mut first)).is_ok() && first == *b"7z\xBC\xAF\x27\x1C"
}

/// Unpacks a large archive with a program Windows Defender knows. False: it didn't, or not all of it came out
/// as it should have; then `root` is empty again.
fn by_helper(archive: &Path, a: &rarchive::Archive, root: &Path, password: Option<&str>, zone: Option<&[u8]>, progress: &Progress) -> Done<bool> {
    // Only names that Windows takes as they are, and no links.
    let plain = |e: &Entry| !e.is_link && inside(&e.name).is_some_and(|p| p == Path::new(&e.name.trim_end_matches(['/', '\\']).replace('/', "\\")));
    if !a.entries().iter().all(plain) {
        return Ok(false);
    }
    let files = a.entries().iter().filter(|e| !e.is_dir).count() as u64;
    // Windows' tar only takes names in plain letters.
    let done = if !a.needs_password() && a.entries().iter().all(|e| e.name.is_ascii()) && foreign::windows_tar().is_some() {
        progress.total.store(files.max(1), Ordering::Relaxed);
        if is_zip(archive) { side_by_side(archive, root, files, progress) } else { foreign::tar_out(archive, root, progress) }
    } else if foreign::seven_zip().is_some() {
        foreign::unpack(archive, root, None, password, progress)
    } else {
        return Ok(false);
    };
    if matches!(done, Err(Fail::Cancelled)) {
        return Err(Fail::Cancelled);
    }
    if done.is_err() || !is_whole(a, root) {
        crate::log::debug("the helper didn't unpack it as it should have");
        clear(root)?;
        progress.done.store(0, Ordering::Relaxed);
        return Ok(false);
    }
    progress.done.store(progress.total.load(Ordering::Relaxed), Ordering::Relaxed);
    if let Some(zone) = zone {
        for e in a.entries().iter().filter(|e| !e.is_dir && may_harm(&e.name)) {
            note(&root.join(&e.name), zone)?;
        }
    }
    Ok(true)
}

/// So many of Windows' tar work at once, each on a part of its own.
const PARTS: usize = 4;
/// Larger archives aren't written to the disk once more to be divided.
const DIVIDED: u64 = 512 << 20;

/// One tar makes one file after the other, and each is scanned meanwhile. So a
/// ZIP with many files is divided, as it is, without unpacking anything.
fn side_by_side(archive: &Path, root: &Path, files: u64, progress: &Progress) -> Done<()> {
    let few = files < 4 * LARGE as u64 || std::fs::metadata(archive)?.len() > DIVIDED;
    if few {
        return foreign::tar_out(archive, root, progress);
    }
    let place = std::env::temp_dir().join("CorpaIs parts");
    std::fs::create_dir_all(&place)?;
    sweep(&place);
    // By the time too: one program may unpack two archives.
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let parts: Vec<PathBuf> = (0..PARTS).map(|n| place.join(format!("{}-{now}-{n}.zip", std::process::id()))).collect();
    let done = divide(archive, &parts, progress).and_then(|()| {
        std::thread::scope(|s| {
            let all: Vec<_> = parts.iter().map(|part| s.spawn(|| foreign::tar_out(part, root, progress))).collect();
            all.into_iter().map(|t| t.join().unwrap_or_else(|_| Err(Fail::Other(String::new())))).collect::<Done<Vec<()>>>()
        })
        .map(drop)
    });
    for part in &parts {
        let _ = std::fs::remove_file(part);
    }
    done
}

/// Divides a ZIP into new ones with as many files each, neighbours together.
/// Parts that were left when a PixelR was ended in the middle: nobody works on
/// one for that long.
fn sweep(place: &Path) {
    const LONG: Duration = Duration::from_secs(3600);
    for e in std::fs::read_dir(place).into_iter().flatten().flatten() {
        let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > LONG) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn divide(archive: &Path, parts: &[PathBuf], progress: &Progress) -> Done<()> {
    let mut whole = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, File::open(archive)?))?;
    let each = whole.len().div_ceil(parts.len()).max(1);
    for (n, part) in parts.iter().enumerate() {
        let mut out = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, File::create_new(part)?));
        for i in n * each..((n + 1) * each).min(whole.len()) {
            if progress.stop.load(Ordering::Relaxed) {
                return Err(Fail::Cancelled);
            }
            out.raw_copy_file(whole.by_index_raw(i)?)?;
        }
        out.finish()?.flush()?;
    }
    Ok(())
}

/// Whether exactly what is in the archive lies in `root`, each with its size.
fn is_whole(a: &rarchive::Archive, root: &Path) -> bool {
    let key = |name: &str| name.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let mut wanted: HashMap<String, u64> = a.entries().iter().filter(|e| !e.is_dir).map(|e| (key(&e.name), e.size)).collect();
    if wanted.len() != a.entries().iter().filter(|e| !e.is_dir).count() {
        return false;
    }
    let mut folders: BTreeSet<String> = a.entries().iter().filter(|e| e.is_dir).map(|e| key(&e.name)).collect();
    let mut room = folder::room();
    let mut todo = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, before)) = todo.pop() {
        let Ok(list) = folder::read_with(&dir, &mut room) else { return false };
        for e in &list.entries {
            let name = list.name(e);
            let whole = format!("{before}{name}");
            if e.is_link() {
                return false;
            }
            if e.is_dir() {
                folders.remove(&whole.to_lowercase());
                todo.push((dir.join(name), format!("{whole}/")));
            } else if wanted.remove(&whole.to_lowercase()) != Some(e.size) {
                return false;
            }
        }
    }
    wanted.is_empty() && folders.is_empty()
}

/// Empties a folder of our own.
fn clear(root: &Path) -> io::Result<()> {
    for e in std::fs::read_dir(root)?.flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(path)? } else { std::fs::remove_file(path)? }
    }
    Ok(())
}

/// Writes Windows' note that a file came from the internet on all of them.
fn mark(dir: &Path, zone: &[u8]) -> io::Result<()> {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            mark(&path, zone)?;
        } else {
            note(&path, zone)?;
        }
    }
    Ok(())
}

/// The note itself, for what comes from another PC.
pub const FROM_ELSEWHERE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

/// Writes the note on one file, also when it is read-only. An error only where
/// the drive could keep it: without the note Windows wouldn't warn.
pub fn note(path: &Path, zone: &[u8]) -> io::Result<()> {
    const TRIES: u32 = 20;
    let stream = format!("{}:Zone.Identifier", path.display());
    let attempt = || {
        // A scanner may have the file for a moment.
        let mut done = std::fs::write(&stream, zone);
        for _ in 0..TRIES {
            match &done {
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(25));
            done = std::fs::write(&stream, zone);
        }
        done
    };
    let was = std::fs::metadata(path)?.permissions();
    let done = if was.readonly() {
        let mut open = was.clone();
        #[allow(clippy::permissions_set_readonly_false)]
        open.set_readonly(false);
        std::fs::set_permissions(path, open)?;
        let done = attempt();
        std::fs::set_permissions(path, was)?;
        done
    } else {
        attempt()
    };
    match done {
        // Other drives don't know such notes at all.
        Err(e) if e.kind() != io::ErrorKind::PermissionDenied && e.raw_os_error() != Some(32) => Ok(()),
        done => done,
    }
}

fn unpack_ourselves(archive: &Path, root: &Path, only: Option<&BTreeSet<String>>, password: Option<&str>, progress: &Progress) -> Done<()> {
    let zone = std::fs::read(format!("{}:Zone.Identifier", archive.display())).ok();
    let writer = || Writer { root, only, progress, zone: zone.as_deref(), file: None };
    if let Some(Family::Tar(squeeze)) = family(archive) {
        progress.total.store(std::fs::metadata(archive)?.len(), Ordering::Relaxed);
        let mut w = writer();
        for e in open_tar(archive, squeeze, Some(progress))?.entries()? {
            let mut e = e?;
            let kind = e.header().entry_type();
            if !(kind.is_file() || kind.is_dir()) {
                continue;
            }
            let name = e.path()?.to_string_lossy().into_owned();
            if w.start(&name, kind.is_dir())? {
                if let Some((f, _)) = &mut w.file {
                    io::copy(&mut e, f)?;
                }
                w.finish(e.header().mtime().ok().and_then(since_1970))?;
            }
        }
        return Ok(());
    }
    if let Some(Family::Single(squeeze)) = family(archive) {
        progress.total.store(std::fs::metadata(archive)?.len(), Ordering::Relaxed);
        let mut w = writer();
        w.only = None;
        if w.start(&stem(archive), false)?
            && let Some((f, _)) = &mut w.file
        {
            io::copy(&mut unsqueezed(archive, squeeze, Some(progress))?, f)?;
        }
        return Ok(w.finish(std::fs::metadata(archive)?.modified().ok())?);
    }
    let a = rarchive::Archive::open_with_password(archive, password)?;
    if a.needs_password() {
        if password.is_none() {
            return Err(Fail::NeedsPassword);
        }
        a.verify_password()?;
    }
    if let Some((e, why)) = a.unsupported() {
        return Err(Fail::Other(crate::trf!("«{}» не распаковать: {why}", "Could not extract “{}”: {why}", e.name)));
    }
    let total: u64 = a.entries().iter().map(|e| e.size).sum();
    if free_room(root).is_some_and(|free| total > free) {
        return Err(Fail::NoRoom);
    }
    let is_large = a.entries().len() > LARGE && only.is_none() && (is_zip(archive) || is_seven_z(archive));
    if is_large && by_helper(archive, &a, root, password, zone.as_deref(), progress)? {
        return Ok(());
    }
    progress.total.store(total, Ordering::Relaxed);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    Ok(a.extract_parallel(threads, writer)?)
}

pub fn free_room(dir: &Path) -> Option<u64> {
    let mut free = 0u64;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&windows::core::HSTRING::from(dir), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
}

pub const KINDS: [(Kind, &str); 7] =
    [(Kind::Zip, "ZIP"), (Kind::SevenZ, "7z"), (Kind::Tar, "tar"), (Kind::TarGz, "tar.gz"), (Kind::TarBz2, "tar.bz2"), (Kind::TarXz, "tar.xz"), (Kind::TarZst, "tar.zst")];

impl Kind {
    pub fn end(self) -> &'static str {
        match self {
            Kind::Zip => ".zip",
            Kind::SevenZ => ".7z",
            Kind::Tar => ".tar",
            Kind::TarGz => ".tar.gz",
            Kind::TarBz2 => ".tar.bz2",
            Kind::TarXz => ".tar.xz",
            Kind::TarZst => ".tar.zst",
        }
    }

    /// Whether it can have a password and be cut into parts.
    pub fn is_full(self) -> bool {
        matches!(self, Kind::Zip | Kind::SevenZ)
    }
}

/// How hard it is squeezed: the harder, the smaller and slower.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    Store,
    Fast,
    #[default]
    Normal,
    Best,
}

pub const LEVELS: [(Level, &str); 4] = [(Level::Store, "Без сжатия"), (Level::Fast, "Быстро"), (Level::Normal, "Обычно"), (Level::Best, "Сильнее всего")];

impl Level {
    /// Among 0 to 9, as most formats count.
    fn number(self) -> u32 {
        [0, 1, 6, 9][self as usize]
    }
}

/// How an archive is to be made.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// Its name without the ending.
    pub stem: String,
    pub kind: Kind,
    pub level: Level,
    pub password: Option<String>,
    /// The size of each part, when it is cut.
    pub split: Option<u64>,
}

impl Plan {
    pub fn new(stem: &str, kind: Kind) -> Plan {
        Plan { stem: stem.into(), kind, level: Level::default(), password: None, split: None }
    }
}

/// A file or folder to pack, and its name in the archive.
pub struct Job {
    path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

impl Job {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Everything in `files`, named from their own folder on. Links are left out.
pub fn gather(files: &[PathBuf]) -> Done<Vec<Job>> {
    let mut jobs = Vec::new();
    // From several folders two may have the same name: one gets a number.
    let mut taken = BTreeSet::new();
    let mut distinct = |f: &PathBuf| {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i));
        let free = std::iter::once(name.clone()).chain((2..).map(|n| format!("{stem} ({n}){end}"))).find(|n| taken.insert(n.to_lowercase()));
        (f.clone(), free.unwrap_or_default())
    };
    let mut todo: Vec<(PathBuf, String)> = files.iter().map(&mut distinct).collect();
    todo.reverse();
    while let Some((path, name)) = todo.pop() {
        // By its long name, or `a.` would be taken for its neighbour `a`.
        let m = std::fs::symlink_metadata(super::folder::long(&path))?;
        if m.is_symlink() {
            continue;
        }
        if m.is_dir() {
            for e in std::fs::read_dir(super::folder::long(&path))? {
                let e = e?;
                todo.push((path.join(e.file_name()), format!("{name}/{}", e.file_name().to_string_lossy())));
            }
        }
        jobs.push(Job { is_dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, path, name });
    }
    Ok(jobs)
}

/// Packs `files` into a new archive in `dir`, and returns it: the first part
/// when it is cut. A password goes with ZIP (AES-256) and 7z.
pub fn pack(files: &[PathBuf], dir: &Path, plan: &Plan, progress: &Progress) -> Done<PathBuf> {
    let (kind, stem, password) = (plan.kind, plan.stem.as_str(), plan.password.as_deref().filter(|_| plan.kind.is_full()));
    let jobs = gather(files)?;
    progress.total.store(jobs.iter().map(|j| j.size).sum(), Ordering::Relaxed);
    // Under another name until it is whole.
    let part = unused(dir, stem, &format!("{}.part", kind.end()));
    let done = match kind {
        Kind::Zip => pack_zip(&jobs, &part, plan.level, password, progress),
        Kind::SevenZ => pack_7z(&jobs, &part, plan.level, password, progress),
        _ => pack_tar(&jobs, &part, kind, plan.level, progress),
    };
    let done = done.and_then(|()| match plan.split.filter(|s| kind.is_full() && std::fs::metadata(&part).is_ok_and(|m| m.len() > *s)) {
        Some(size) => cut(&part, dir, stem, kind.end(), size, progress),
        None => {
            let to = unused(dir, stem, kind.end());
            std::fs::rename(&part, &to)?;
            Ok(to)
        }
    });
    if done.is_err() || plan.split.is_some() {
        let _ = std::fs::remove_file(&part);
    }
    done.map_err(plain)
}

/// Cuts a finished archive into `name.zip.001`, `.002` and so on.
fn cut(whole: &Path, dir: &Path, stem: &str, end: &str, size: u64, progress: &Progress) -> Done<PathBuf> {
    // A name of which there are no parts yet.
    let base = unused(dir, stem, &format!("{end}.001"));
    let base = base.with_extension("");
    let mut from = BufReader::with_capacity(1 << 20, File::open(whole)?);
    let mut made: Vec<PathBuf> = Vec::new();
    let done = (1..).try_for_each(|n| -> Result<(), Option<Fail>> {
        let path = PathBuf::from(format!("{}.{n:03}", base.display()));
        let mut to = File::create_new(&path).map_err(|e| Some(e.into()))?;
        made.push(path);
        let n = io::copy(&mut (&mut from).take(size), &mut to).map_err(|e| Some(e.into()))?;
        progress.add(0).map_err(|e| Some(e.into()))?;
        // The last one is shorter; none is empty.
        let more = n == size && !from.fill_buf().map_err(|e| Some(Fail::from(e)))?.is_empty();
        if more { Ok(()) } else { Err(None) }
    });
    if let Err(Some(why)) = done {
        for p in made {
            let _ = std::fs::remove_file(p);
        }
        return Err(why);
    }
    Ok(made.swap_remove(0))
}

fn zip_time(path: &Path) -> Option<zip::DateTime> {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows::Win32::System::Time::FileTimeToSystemTime;
    let t = std::fs::metadata(path).ok()?.last_write_time();
    let (mut local, mut s) = (FILETIME::default(), Default::default());
    unsafe {
        FileTimeToLocalFileTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut local).ok()?;
        FileTimeToSystemTime(&local, &mut s).ok()?;
    }
    zip::DateTime::from_date_and_time(s.wYear, s.wMonth as u8, s.wDay as u8, s.wHour as u8, s.wMinute as u8, s.wSecond as u8).ok()
}

fn pack_zip(jobs: &[Job], to: &Path, level: Level, password: Option<&str>, progress: &Progress) -> Done<()> {
    let mut zip = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, File::create(to)?));
    add_to_zip(&mut zip, jobs, level, password, progress, to)?;
    zip.finish()?.flush()?;
    Ok(())
}

/// Files that are small enough to be held in memory are squeezed side by side;
/// the large ones one after the other, each on every processor. `beside`: where
/// such a one can lie until it is whole.
pub fn add_to_zip<W: Write + io::Seek>(zip: &mut zip::ZipWriter<W>, jobs: &[Job], level: Level, password: Option<&str>, progress: &Progress, beside: &Path) -> Done<()> {
    const SMALL: u64 = 16 << 20;
    // Below what fits into the short form: one that can't be squeezed gets larger.
    const LARGE: u64 = 0xF000_0000;
    let options = |j: &Job| {
        let o = SimpleFileOptions::default().large_file(j.size >= LARGE);
        let o = match level {
            Level::Store => o.compression_method(zip::CompressionMethod::Stored),
            _ => o.compression_method(zip::CompressionMethod::Deflated).compression_level(Some(level.number().into())),
        };
        zip_time(&super::folder::long(&j.path)).map_or(o, |t| o.last_modified_time(t))
    };
    for j in jobs.iter().filter(|j| j.is_dir) {
        zip.add_directory(j.name.as_str(), options(j))?;
    }
    let (small, large): (Vec<&Job>, Vec<&Job>) = jobs.iter().filter(|j| !j.is_dir).partition(|j| j.size <= SMALL && password.is_none());
    let next = AtomicUsize::new(0);
    // Four for each processor: a file nobody has opened yet is scanned first,
    // and while one waits for that another can be squeezed.
    let threads = (4 * std::thread::available_parallelism().map_or(4, |n| n.get())).min(small.len().max(1));
    std::thread::scope(|s| -> Done<()> {
        // Few wait at a time, so memory stays small.
        let (tell, told) = sync_channel(threads * 2);
        for _ in 0..threads {
            let (tell, small, next, options) = (tell.clone(), &small, &next, &options);
            s.spawn(move || {
                while let Some(j) = small.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let squeezed = progress.add(0).map_err(Fail::from).and_then(|()| Ok(zip::write::PreparedZipFile::from_path(j.name.as_str(), super::folder::long(&j.path), options(j))?));
                    let failed = squeezed.is_err();
                    if tell.send((j.size, squeezed)).is_err() || failed {
                        break;
                    }
                }
            });
        }
        drop(tell);
        for (size, squeezed) in told {
            zip.add_prepared_file(squeezed?)?;
            progress.add(size as usize)?;
        }
        Ok(())
    })?;
    for j in large {
        let is_stored = level == Level::Store || (level != Level::Best && !is_worth(j)?);
        // It lies there twice for a moment.
        if password.is_none() && !is_stored && free_room(beside.parent().unwrap_or(beside)).is_none_or(|free| free / 2 > j.size) {
            add_large(zip, j, level, progress, beside)?;
            continue;
        }
        let o = if is_stored { options(j).compression_method(zip::CompressionMethod::Stored).compression_level(None) } else { options(j) };
        match password {
            Some(p) => zip.start_file(j.name.as_str(), o.with_aes_encryption(zip::AesMode::Aes256, p))?,
            None => zip.start_file(j.name.as_str(), o)?,
        }
        io::copy(&mut Counted(File::open(super::folder::long(&j.path))?, progress), zip)?;
    }
    Ok(())
}

/// Whether a large file gets smaller at all.
fn is_worth(j: &Job) -> io::Result<bool> {
    squeeze::is_worth(&mut File::open(super::folder::long(&j.path))?, j.size)
}

/// One large file, squeezed on every processor into a file of its own first, as
/// its size has to be known before it.
fn add_large<W: Write + io::Seek>(zip: &mut zip::ZipWriter<W>, j: &Job, level: Level, progress: &Progress, beside: &Path) -> Done<()> {
    /// Gone again whatever happens.
    struct Half(PathBuf);
    impl Drop for Half {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let path = super::folder::long(&j.path);
    let half = Half(unused(beside.parent().unwrap_or(beside), &format!("{}-large", std::process::id()), ".part"));
    let time = zip_time(&path).map_or((33, 0), |t| (t.datepart(), t.timepart()));
    let mut out = File::options().read(true).write(true).create_new(true).open(&half.0)?;
    {
        let mut from = File::open(&path)?;
        let mut to = BufWriter::with_capacity(1 << 20, &mut out);
        squeeze::alone(&mut to, &j.name, time, |to| squeeze::squeeze(&mut from, &mut &mut *to, level.number(), |n| progress.add(n)))?;
    }
    // All of it is counted already; only stopping is heard.
    let mut one = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, Heard(out, progress)))?;
    let entry = one.by_index_raw(0)?;
    Ok(zip.raw_copy_file(entry)?)
}

/// A file that can't be read any more once the job is stopped.
struct Heard<'a>(File, &'a Progress);

impl Read for Heard<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.1.add(0).map_err(|_| io::Error::other(STOPPED))?;
        self.0.read(buf)
    }
}

impl io::Seek for Heard<'_> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// A file that is only opened when it is its turn: a block can have thousands.
struct Later<'a> {
    path: &'a Path,
    open: Option<File>,
    is_over: bool,
    progress: &'a Progress,
}

impl Read for Later<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.is_over || buf.is_empty() {
            return Ok(0);
        }
        if self.open.is_none() {
            self.open = Some(File::open(super::folder::long(self.path))?);
        }
        let n = self.open.as_mut().map_or(Ok(0), |f| f.read(buf))?;
        if n == 0 {
            (self.open, self.is_over) = (None, true);
        }
        self.progress.add(n).map_err(|_| io::Error::other(STOPPED))?;
        Ok(n)
    }
}

/// Small files go into blocks together, and several blocks are squeezed at a time:
/// one by one each would begin with nothing known, which takes long and is large.
fn pack_7z(jobs: &[Job], to: &Path, level: Level, password: Option<&str>, progress: &Progress) -> Done<()> {
    let other = |e: sevenz_rust2::Error| Fail::Other(e.to_string());
    let mut z = sevenz_rust2::ArchiveWriter::create(to).map_err(other)?;
    const LARGE: u64 = 32 << 20;
    const LEAST: u64 = 4 << 20;
    // Each takes some hundred MB with the largest dictionary.
    const BEST: u32 = 4;
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let methods = |squeeze: sevenz_rust2::EncoderConfiguration| match password {
        Some(p) => vec![AesEncoderOptions::new(p.into()).into(), squeeze],
        None => vec![squeeze],
    };
    // The names are nobody's business either, also when there are only folders:
    // the list is encrypted as what is set here says.
    z.set_content_methods(methods(Lzma2Options::from_level(level.number()).into()));
    z.set_encrypt_header(password.is_some());
    let entry = |j: &Job| sevenz_rust2::ArchiveEntry::from_path(super::folder::long(&j.path), j.name.clone());
    for j in jobs.iter().filter(|j| j.is_dir) {
        z.push_archive_entry(entry(j), None::<File>).map_err(other)?;
    }
    let (small, large): (Vec<&Job>, Vec<&Job>) = jobs.iter().filter(|j| !j.is_dir).partition(|j| j.size < LARGE);
    // The harder it is squeezed, the more memory each block takes.
    let threads = match level {
        Level::Store | Level::Fast => cores,
        Level::Normal => cores.min(6),
        Level::Best => cores.min(3),
    };
    let size = (small.iter().map(|j| j.size).sum::<u64>() / threads as u64).clamp(LEAST, LARGE);
    let mut blocks: Vec<Vec<&Job>> = Vec::new();
    let mut room = 0;
    for j in small {
        if j.size > room || blocks.is_empty() {
            blocks.push(Vec::new());
            room = size;
        }
        room = room.saturating_sub(j.size.max(1));
        blocks.last_mut().into_iter().for_each(|b| b.push(j));
    }
    let together = std::sync::Arc::new(methods(match level {
        Level::Store => sevenz_rust2::EncoderMethod::COPY.into(),
        _ => Lzma2Options::from_level(level.number()).into(),
    }));
    for some in blocks.chunks(threads) {
        let made = super::side_by_side(some, threads, |block| {
            let files = block.iter().map(|j| Later { path: &j.path, open: None, is_over: false, progress }.into()).collect();
            sevenz_rust2::prepare_block(together.clone(), block.iter().map(|j| entry(j)).collect(), files)
        });
        for block in made {
            z.push_prepared_block(block.map_err(other)?).map_err(other)?;
        }
    }
    for j in large {
        let is_stored = level == Level::Store || (level != Level::Best && !is_worth(j)?);
        z.set_content_methods(methods(if is_stored { sevenz_rust2::EncoderMethod::COPY.into() } else { Lzma2Options::from_level_mt(level.number(), if level == Level::Best { BEST } else { cores as u32 }, 16 << 20).into() }));
        let data = Counted(BufReader::with_capacity(1 << 20, File::open(super::folder::long(&j.path))?), progress);
        z.push_archive_entry(entry(j), Some(data)).map_err(other)?;
    }
    z.finish()?;
    Ok(())
}

fn pack_tar(jobs: &[Job], to: &Path, kind: Kind, level: Level, progress: &Progress) -> Done<()> {
    let file = BufWriter::with_capacity(1 << 20, File::create(to)?);
    let n = level.number();
    match kind {
        Kind::TarGz => write_tar(jobs, flate2::write::GzEncoder::new(file, flate2::Compression::new(n)), progress)?.finish()?.flush()?,
        Kind::TarBz2 => write_tar(jobs, bzip2::write::BzEncoder::new(file, bzip2::Compression::new(n.max(1))), progress)?.finish()?.flush()?,
        Kind::TarXz => write_tar(jobs, lzma_rust2::XzWriter::new(file, lzma_rust2::XzOptions::with_preset(n))?, progress)?.finish()?.flush()?,
        Kind::TarZst => {
            // This one wants to read, so the tar comes to it through a pipe.
            let (from, into) = io::pipe()?;
            let how = if level == Level::Store { ruzstd::encoding::CompressionLevel::Uncompressed } else { ruzstd::encoding::CompressionLevel::Fastest };
            return std::thread::scope(|s| {
                let squeeze = s.spawn(move || {
                    let mut file = file;
                    ruzstd::encoding::compress(BufReader::with_capacity(1 << 20, from), &mut file, how);
                    file.flush()
                });
                let written = write_tar(jobs, BufWriter::with_capacity(1 << 18, into), progress).and_then(|mut w| Ok(w.flush()?));
                squeeze.join().map_err(|_| Fail::Other(crate::i18n::tr("Не удалось упаковать", "Could not create the archive").into()))??;
                written
            });
        }
        _ => write_tar(jobs, file, progress)?.flush()?,
    }
    Ok(())
}

fn write_tar<W: Write>(jobs: &[Job], to: W, progress: &Progress) -> Done<W> {
    let mut tar = tar::Builder::new(to);
    for j in jobs {
        let m = std::fs::metadata(super::folder::long(&j.path))?;
        let mut h = tar::Header::new_gnu();
        h.set_mtime(m.modified()?.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
        h.set_mode(if j.is_dir { 0o755 } else { 0o644 });
        h.set_entry_type(if j.is_dir { tar::EntryType::Directory } else { tar::EntryType::Regular });
        h.set_size(j.size);
        // Exactly as much as the header says, also when the file grows or gets
        // shorter meanwhile: what follows would be unreadable otherwise.
        let data: Box<dyn Read> = if j.is_dir { Box::new(io::empty()) } else { Box::new(Counted(File::open(super::folder::long(&j.path))?, progress).chain(io::repeat(0)).take(j.size)) };
        tar.append_data(&mut h, &j.name, data)?;
    }
    Ok(tar.into_inner()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    /// Some files with names that cause trouble elsewhere.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let trip = dir.join("Trip");
        std::fs::create_dir_all(trip.join("empty")).unwrap();
        std::fs::write(trip.join("ছবি ১.txt"), "hello ".repeat(5000)).unwrap();
        std::fs::write(trip.join("noise.bin"), (0..200_000u32).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        std::fs::write(dir.join("note.txt"), "").unwrap();
        vec![trip, dir.join("note.txt")]
    }

    fn same(a: &Path, b: &Path) {
        for f in ["Trip/ছবি ১.txt", "Trip/noise.bin", "note.txt"] {
            assert!(std::fs::read(a.join(f)).unwrap() == std::fs::read(b.join(f)).unwrap(), "{f}");
        }
        assert!(b.join("Trip/empty").is_dir());
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    #[test]
    fn what_came_out_is_kept_when_its_folder_cant_be_moved() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TestDir::new("lift");
        let root = dir.0.join("Out");
        let make = || {
            std::fs::create_dir_all(root.join("Trip")).unwrap();
            std::fs::write(root.join("Trip/a.txt"), "abc").unwrap();
            // As a virus scanner does: nobody may rename the folder meanwhile.
            File::options().read(true).share_mode(1).open(root.join("Trip/a.txt")).unwrap()
        };
        let held = make();
        let there = lift(&dir.0, &root, Duration::from_millis(60)).unwrap();
        assert_eq!((there.clone(), std::fs::read_to_string(there.join("Trip/a.txt")).unwrap()), (root.clone(), "abc".into()));
        // Mostly it takes only a moment.
        let waits = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        assert_eq!(lift(&dir.0, &root, Duration::from_secs(10)).unwrap(), dir.0.join("Trip"));
        waits.join().unwrap();
        assert_eq!(leftovers(&dir.0), ["Trip"]);
    }

    #[test]
    fn the_note_from_the_internet_reaches_read_only_files_too() {
        let dir = TestDir::new("note");
        let file = dir.0.join("tool.exe");
        std::fs::write(&file, "x").unwrap();
        let set = |on| {
            let mut p = std::fs::metadata(&file).unwrap().permissions();
            p.set_readonly(on);
            std::fs::set_permissions(&file, p).unwrap();
        };
        set(true);
        mark(&dir.0, b"[ZoneTransfer]\r\nZoneId=3").unwrap();
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", file.display())).unwrap().contains("ZoneId=3"));
        assert!(std::fs::metadata(&file).unwrap().permissions().readonly(), "as it was");
        set(false);
    }

    #[test]
    fn moving_a_result_never_takes_another_files_place() {
        let dir = TestDir::new("place");
        let (new, there) = (dir.0.join("new.txt"), dir.0.join("there.txt"));
        std::fs::write(&new, "new").unwrap();
        std::fs::write(&there, "somebody's").unwrap();
        assert!(!renamed(&new, &there, Duration::ZERO));
        assert_eq!((std::fs::read_to_string(&there).unwrap(), std::fs::read_to_string(&new).unwrap()), ("somebody's".into(), "new".into()));
        assert!(renamed(&new, &dir.0.join("free.txt"), Duration::ZERO));
    }

    #[test]
    fn a_large_zip_comes_out_the_same_with_help() {
        let (tar, seven) = (foreign::windows_tar().is_some(), foreign::seven_zip().is_some());
        for (word, there, kind) in [("photo", tar, Kind::Zip), ("ছবি", seven, Kind::Zip), ("photo", tar, Kind::SevenZ), ("ছবি", seven, Kind::SevenZ)] {
            let dir = TestDir::new(&format!("large {} {kind:?}", word.len()));
            let from = dir.0.join("Large");
            std::fs::create_dir_all(from.join("empty")).unwrap();
            let name = |i: usize| format!("{}/{word} {i}.txt", i % 3);
            for i in 0..60 {
                std::fs::create_dir_all(from.join(format!("{}", i % 3))).unwrap();
                std::fs::write(from.join(name(i)), format!("{i} ").repeat(i * 9)).unwrap();
            }
            let zip = pack(&[from.clone()], &dir.0, &Plan::new("Large", kind), &Progress::default()).unwrap();
            assert_eq!((is_zip(&zip), is_seven_z(&zip)), (kind == Kind::Zip, kind == Kind::SevenZ));
            let a = rarchive::Archive::open_with_password(&zip, None).unwrap();
            let root = dir.0.join("root");
            std::fs::create_dir(&root).unwrap();
            let progress = Progress::default();
            assert_eq!(by_helper(&zip, &a, &root, None, None, &progress).unwrap(), there, "{word}");
            if !there {
                assert!(leftovers(&root).is_empty());
                continue;
            }
            assert!(progress.part() > 0.9);
            assert!((0..60).all(|i| std::fs::read(from.join(name(i))).unwrap() == std::fs::read(root.join("Large").join(name(i))).unwrap()));
            assert!(root.join("Large/empty").is_dir());
            // Something that isn't as it should be is noticed.
            std::fs::write(root.join("Large/1/extra.txt"), "").unwrap();
            assert!(!is_whole(&a, &root));
            std::fs::remove_file(root.join("Large/1/extra.txt")).unwrap();
            assert!(is_whole(&a, &root));
            std::fs::remove_dir(root.join("Large/empty")).unwrap();
            assert!(!is_whole(&a, &root), "an empty folder counts too");
            std::fs::create_dir(root.join("Large/empty")).unwrap();
            assert!(is_whole(&a, &root));
            std::fs::write(root.join("Large").join(name(1)), "").unwrap();
            assert!(!is_whole(&a, &root), "another size");
        }
    }

    #[test]
    fn a_seven_z_that_is_damaged_is_not_taken_for_whole_by_the_helper() {
        let dir = TestDir::new("damaged 7z");
        let from = dir.0.join("Large");
        std::fs::create_dir(&from).unwrap();
        (0..9).for_each(|i| std::fs::write(from.join(format!("{i}.txt")), format!("this is the line of {i}")).unwrap());
        let made = pack(&[from], &dir.0, &Plan { level: Level::Store, ..Plan::new("Large", Kind::SevenZ) }, &Progress::default()).unwrap();
        let mut bytes = std::fs::read(&made).unwrap();
        let at = bytes.windows(8).position(|w| w == b"the line").unwrap();
        bytes[at] ^= 1;
        std::fs::write(&made, bytes).unwrap();
        let a = rarchive::Archive::open_with_password(&made, None).unwrap();
        let root = dir.0.join("root");
        std::fs::create_dir(&root).unwrap();
        // Each file has its right size, and one a wrong letter.
        assert!(!by_helper(&made, &a, &root, None, None, &Progress::default()).unwrap());
        assert!(leftovers(&root).is_empty());
        assert!(unpack(&made, &dir.0, None, None, &Progress::default()).is_err());
    }

    #[test]
    fn parts_that_a_crash_left_are_swept_away_and_others_stay() {
        let dir = TestDir::new("sweep");
        let (old, new) = (dir.0.join("1-0.zip"), dir.0.join("2-0.zip"));
        for f in [&old, &new] {
            std::fs::write(f, "x").unwrap();
        }
        File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(7200)).unwrap();
        sweep(&dir.0);
        assert!(!old.exists() && new.exists(), "somebody may still be at it");
    }

    #[test]
    fn a_large_zip_with_a_password_comes_out_with_help_too() {
        if foreign::seven_zip().is_none() {
            return;
        }
        let dir = TestDir::new("large secret");
        let all = files(&dir.0);
        let zip = pack(&all, &dir.0, &Plan { password: Some("k&y 1".into()), ..Plan::new("Large", Kind::Zip) }, &Progress::default()).unwrap();
        let a = rarchive::Archive::open_with_password(&zip, Some("k&y 1")).unwrap();
        let root = dir.0.join("root");
        std::fs::create_dir(&root).unwrap();
        assert!(by_helper(&zip, &a, &root, Some("k&y 1"), None, &Progress::default()).unwrap());
        same(&dir.0, &root);
    }

    #[test]
    fn a_divided_zip_is_still_all_of_it() {
        let dir = TestDir::new("divide");
        let from = dir.0.join("Many");
        std::fs::create_dir_all(from.join("empty")).unwrap();
        for i in 0..30 {
            std::fs::create_dir_all(from.join(format!("{}", i / 10))).unwrap();
            std::fs::write(from.join(format!("{}/ছবি {i}.txt", i / 10)), format!("{i} ").repeat(i)).unwrap();
        }
        let zip = pack(&[from.clone()], &dir.0, &Plan::new("Many", Kind::Zip), &Progress::default()).unwrap();
        let parts: Vec<PathBuf> = (0..4).map(|n| dir.0.join(format!("part {n}"))).collect();
        divide(&zip, &parts, &Progress::default()).unwrap();
        let names = |p: &Path| list(p, None).unwrap().into_iter().map(|i| (i.name, i.size)).collect::<Vec<_>>();
        let mut all: Vec<_> = parts.iter().flat_map(|p| names(p)).collect();
        let mut whole = names(&zip);
        (all.sort(), whole.sort());
        assert_eq!(all, whole);
        assert!(parts.iter().all(|p| names(p).len() > 5));
        assert!(divide(&zip, &parts, &Progress::default()).is_err(), "never over a file that is there");
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        let others: Vec<PathBuf> = (0..2).map(|n| dir.0.join(format!("other {n}"))).collect();
        assert_eq!(divide(&zip, &others, &stopped), Err(Fail::Cancelled));
    }

    #[test]
    fn only_what_can_do_harm_needs_the_note_in_a_large_archive() {
        let all = ["setup.exe", "a.LNK", "x.js", "book.xlsm", "noending", "page.html", "in.zip"];
        assert!(all.iter().all(|n| may_harm(n)));
        assert!(["photo.JPG", "notes.txt", "song.mp3", "film.mkv", "font.ttf", "data.json"].iter().all(|n| !may_harm(n)));
    }

    #[test]
    fn a_seven_z_of_folders_alone_hides_their_names_too() {
        let dir = TestDir::new("7z names");
        let from = dir.0.join("things");
        std::fs::create_dir_all(from.join("very secret name")).unwrap();
        let made = pack(&[from], &dir.0, &Plan { password: Some("x".into()), ..Plan::new("p", Kind::SevenZ) }, &Progress::default()).unwrap();
        let bytes = std::fs::read(&made).unwrap();
        let name: Vec<u8> = "secret".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(!bytes.windows(name.len()).any(|w| w == name));
        assert!(matches!(unpack(&made, &dir.0, None, None, &Progress::default()), Err(Fail::NeedsPassword)));
    }

    #[test]
    fn large_and_many_files_come_out_as_they_were_and_others_can_read_them() {
        let dir = TestDir::new("pack large");
        let from = dir.0.join("things");
        std::fs::create_dir_all(from.join("empty")).unwrap();
        let big: Vec<u8> = (0..40_000_000u32).flat_map(|i| [(i / 7 % 251) as u8]).collect();
        std::fs::write(from.join("ছবি film.bin"), &big).unwrap();
        for i in 0..700usize {
            std::fs::write(from.join(format!("{i:03}.txt")), format!("line {i} ").repeat(i)).unwrap();
        }
        for (kind, level) in [(Kind::Zip, Level::Fast), (Kind::Zip, Level::Normal), (Kind::SevenZ, Level::Fast)] {
            let progress = Progress::default();
            let made = pack(&[from.clone()], &dir.0, &Plan { level, ..Plan::new("p", kind) }, &progress).unwrap();
            assert_eq!(progress.part(), 1.0);
            // By us, and by a program that has nothing of ours.
            let ours = unpack(&made, &dir.0, None, None, &Progress::default()).unwrap();
            let theirs = dir.0.join("theirs");
            std::fs::create_dir(&theirs).unwrap();
            let tar = foreign::windows_tar().unwrap();
            use std::os::windows::process::CommandExt;
            let done = std::process::Command::new(tar).creation_flags(0x0800_0000).arg("-xf").arg(&made).arg("-C").arg(&theirs).output().unwrap();
            for out in [&ours, &theirs] {
                let top = if out.join("things").is_dir() { out.join("things") } else { out.clone() };
                // Windows' tar can't write every name; what it has written has to be right.
                if out == &theirs && !done.status.success() && !top.join("ছবি film.bin").exists() {
                    assert_eq!(std::fs::read_to_string(top.join("699.txt")).unwrap(), "line 699 ".repeat(699));
                    continue;
                }
                assert!(std::fs::read(top.join("ছবি film.bin")).unwrap() == big, "{kind:?} {level:?}");
                assert!((0..700).all(|i| std::fs::read_to_string(top.join(format!("{i:03}.txt"))).unwrap() == format!("line {i} ").repeat(i)));
                assert!(top.join("empty").is_dir());
            }
            std::fs::remove_dir_all(&theirs).unwrap();
            std::fs::remove_dir_all(&ours).unwrap();
            std::fs::remove_file(&made).unwrap();
        }
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "no half file is left");
    }

    #[test]
    fn what_is_packed_comes_out_as_it_was() {
        for (kind, _) in KINDS {
            let (from, to) = (TestDir::new(&format!("pack-{kind:?}")), TestDir::new(&format!("unpack-{kind:?}")));
            let all = files(&from.0);
            let p = Progress::default();
            let made = pack(&all, &from.0, &Plan::new("Out", kind), &p).unwrap();
            assert_eq!(made, from.0.join(format!("Out{}", kind.end())));
            assert!(p.part() > 0.99, "{kind:?} {}", p.part());
            let listed = list(&made, None).unwrap();
            assert!(listed.iter().any(|i| i.name == "Trip/ছবি ১.txt" && i.size == 30_000), "{listed:?}");
            let got = unpack(&made, &to.0, None, None, &Progress::default()).unwrap();
            assert_eq!(got, to.0.join("Out"));
            same(&from.0, &got);
            // A second time goes beside the first, never over it.
            assert_eq!(unpack(&made, &to.0, None, None, &Progress::default()).unwrap(), to.0.join("Out (2)"));
            assert_eq!(pack(&all, &from.0, &Plan::new("Out", kind), &Progress::default()).unwrap(), from.0.join(format!("Out (2){}", kind.end())));
        }
    }

    #[test]
    fn one_squeezed_file_becomes_that_file() {
        let dir = TestDir::new("single-gz");
        let mut gz = flate2::write::GzEncoder::new(File::create(dir.0.join("log.txt.gz")).unwrap(), flate2::Compression::default());
        gz.write_all(b"hello").unwrap();
        gz.finish().unwrap();
        assert_eq!(list(&dir.0.join("log.txt.gz"), None).unwrap()[0].name, "log.txt");
        assert_eq!(unpack(&dir.0.join("log.txt.gz"), &dir.0, None, None, &Progress::default()).unwrap(), dir.0.join("log.txt"));
        assert_eq!(std::fs::read(dir.0.join("log.txt")).unwrap(), b"hello");
    }

    #[test]
    fn harder_squeezing_makes_it_smaller_and_none_leaves_it_as_large() {
        let dir = TestDir::new("levels");
        let words: String = (0..15_000u32).map(|i| format!("{} ", i.wrapping_mul(2_654_435_761) % 5000)).collect();
        std::fs::write(dir.0.join("words.txt"), &words).unwrap();
        for (kind, _) in KINDS {
            let size = |level| {
                let made = pack(&[dir.0.join("words.txt")], &dir.0, &Plan { level, ..Plan::new("L", kind) }, &Progress::default()).unwrap();
                let got = unpack(&made, &dir.0, None, None, &Progress::default()).unwrap();
                assert!(std::fs::read_to_string(got).unwrap() == words, "{kind:?} {level:?}");
                std::fs::metadata(made).unwrap().len()
            };
            let all = LEVELS.map(|(l, _)| size(l));
            // Plain tar never squeezes; this bzip2 and zstd know no "not at all" or "smallest".
            if kind != Kind::Tar {
                assert!(all[3] <= all[1] && all[3] < words.len() as u64 / 2, "{kind:?} {all:?}");
            }
            if kind.is_full() {
                assert!(all[0] >= words.len() as u64, "{kind:?} {all:?}");
            }
        }
    }

    #[test]
    fn an_archive_in_parts_is_put_together_again() {
        let dir = TestDir::new("parts");
        let all = files(&dir.0);
        let to = dir.0.join("to");
        std::fs::create_dir(&to).unwrap();
        for kind in [Kind::Zip, Kind::SevenZ] {
            let plan = Plan { split: Some(300_000), ..Plan::new("Cut", kind) };
            let first = pack(&all, &to, &plan, &Progress::default()).unwrap();
            assert_eq!(first, to.join(format!("Cut{}.001", kind.end())));
            let parts = leftovers(&to).iter().filter(|n| n.starts_with(&format!("Cut{}", kind.end()))).count();
            assert_eq!(parts, 3, "{:?}", leftovers(&to));
            same(&dir.0, &unpack(&first, &dir.0, None, None, &Progress::default()).unwrap());
            // One that fits into a single part isn't cut.
            let whole = pack(&all, &to, &Plan { split: Some(1 << 30), ..Plan::new("Whole", kind) }, &Progress::default()).unwrap();
            assert_eq!(whole, to.join(format!("Whole{}", kind.end())));
        }
        assert!(!leftovers(&to).iter().any(|n| n.ends_with(".part")));
    }

    /// With the 7-Zip on this PC, where there is one: ours open there, and
    /// theirs open here, also the old kind of ZIP password and hidden names.
    #[test]
    fn passwords_work_between_us_and_seven_zip() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // A ZIP takes plain letters only, and 7-Zip says so too; 7z takes any.
        const SECRET: &str = "k&y! %1";
        const ANY: &str = "ছবি & key 1";
        let Some(exe) = foreign::seven_zip() else { return };
        let dir = TestDir::new("secret");
        let all = files(&dir.0);
        let seven = |args: &[&str]| std::process::Command::new(&exe).current_dir(&dir.0).args(args).creation_flags(CREATE_NO_WINDOW).output().unwrap().status.success();
        for kind in [Kind::Zip, Kind::SevenZ] {
            let secret = if kind == Kind::SevenZ { ANY } else { SECRET };
            let plan = Plan { password: Some(secret.into()), ..Plan::new("Ours", kind) };
            let made = pack(&all, &dir.0, &plan, &Progress::default()).unwrap();
            let name = made.file_name().unwrap().to_string_lossy().into_owned();
            assert!(seven(&["t", &format!("-p{secret}"), &name]), "7-Zip opens our {kind:?}");
            assert!(!seven(&["t", "-pwrong", &name]) && !seven(&["t", "-p", &name]), "and only with the password");
        }
        for (name, how) in [("aes.zip", &["-tzip", "-mem=AES256"][..]), ("old.zip", &["-tzip", "-mem=ZipCrypto"]), ("plain names.7z", &["-t7z"]), ("hidden names.7z", &["-t7z", "-mhe=on"])] {
            let plain = if name.ends_with("7z") { ANY } else { SECRET };
            let secret = format!("-p{plain}");
            let args: Vec<&str> = ["a", &secret].into_iter().chain(how.iter().copied()).chain([name, "Trip", "note.txt"]).collect();
            assert!(seven(&args), "{name}");
            let theirs = dir.0.join(name);
            let open = |password: Option<&str>| unpack(&theirs, &dir.0, None, password, &Progress::default());
            assert_eq!(open(None), Err(Fail::NeedsPassword), "{name}");
            assert_eq!(open(Some("wrong")), Err(Fail::WrongPassword), "{name}");
            same(&dir.0, &open(Some(plain)).unwrap_or_else(|e| panic!("{name}: {e:?}")));
        }
    }

    #[test]
    fn a_password_is_asked_for_and_checked() {
        for kind in [Kind::Zip, Kind::SevenZ] {
            let dir = TestDir::new(&format!("secret-{kind:?}"));
            let all = files(&dir.0);
            let made = pack(&all, &dir.0, &Plan { password: Some("চাবি 1".into()), ..Plan::new("Secret", kind) }, &Progress::default()).unwrap();
            let to = dir.0.join("to");
            std::fs::create_dir(&to).unwrap();
            let open = |p: Option<&str>| unpack(&made, &to, None, p, &Progress::default());
            assert_eq!(open(None), Err(Fail::NeedsPassword), "{kind:?}");
            assert_eq!(open(Some("wrong")), Err(Fail::WrongPassword), "{kind:?}");
            assert!(leftovers(&to).is_empty(), "nothing is left behind");
            same(&dir.0, &open(Some("চাবি 1")).unwrap());
        }
    }

    /// A ZIP with these names in it.
    fn zip_of(path: &Path, names: &[&str]) {
        let mut z = zip::ZipWriter::new(File::create(path).unwrap());
        for n in names {
            z.start_file(*n, SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn an_archive_never_writes_outside_its_folder() {
        assert_eq!(inside("a/b.txt"), Some(PathBuf::from(r"a\b.txt")));
        for bad in ["../evil.txt", r"a\..\..\evil.txt", "/etc/x", r"\\server\x", r"C:\x", "c:x", "a/../../x"] {
            assert_eq!(inside(bad), None, "{bad}");
        }
        let dir = TestDir::new("slip");
        let (zip, to) = (dir.0.join("bad.zip"), dir.0.join("to"));
        std::fs::create_dir(&to).unwrap();
        zip_of(&zip, &["good.txt", "../evil.txt"]);
        assert_eq!(unpack(&zip, &to, None, None, &Progress::default()), Err(Fail::Escapes));
        assert!(leftovers(&to).is_empty() && !dir.0.join("evil.txt").exists());
    }

    #[test]
    fn names_windows_cant_have_are_changed() {
        assert_eq!(inside("ab:c/d?.txt "), Some(PathBuf::from(r"ab_c\d_.txt")));
        assert_eq!(inside("nul.txt"), Some(PathBuf::from("_nul.txt")));
        assert_eq!(inside("COM1"), Some(PathBuf::from("_COM1")));
        assert_eq!(inside("common"), Some(PathBuf::from("common")));
        assert_eq!(inside("a/... /b"), Some(PathBuf::from(r"a\_\b")));
    }

    #[test]
    fn one_thing_in_an_archive_needs_no_folder_of_its_own() {
        let dir = TestDir::new("single");
        let zip = dir.0.join("Report.zip");
        zip_of(&zip, &["Report/a.txt", "Report/b.txt"]);
        assert_eq!(unpack(&zip, &dir.0, None, None, &Progress::default()).unwrap(), dir.0.join("Report"));
        assert!(dir.0.join("Report/a.txt").exists() && !dir.0.join("Report/Report").exists());
        zip_of(&zip, &["song.mp3"]);
        assert_eq!(unpack(&zip, &dir.0, None, None, &Progress::default()).unwrap(), dir.0.join("song.mp3"));
        assert_eq!(unpack(&zip, &dir.0, None, None, &Progress::default()).unwrap(), dir.0.join("song (2).mp3"));
        assert_eq!(leftovers(&dir.0), ["Report", "Report.zip", "song (2).mp3", "song.mp3"]);
    }

    #[test]
    fn only_what_is_wanted_is_unpacked() {
        let dir = TestDir::new("only");
        let zip = dir.0.join("x.zip");
        zip_of(&zip, &["a/1", "a/2", "ab/3", "b/4"]);
        let got = unpack(&zip, &dir.0, Some(&["a".to_string()].into()), None, &Progress::default()).unwrap();
        assert_eq!((got.clone(), leftovers(&got)), (dir.0.join("a"), vec!["1".to_string(), "2".to_string()]));
    }

    #[test]
    fn stopping_leaves_nothing_behind() {
        let dir = TestDir::new("stop");
        let all = files(&dir.0);
        let stopped = Progress { stop: true.into(), ..Progress::default() };
        for kind in [Kind::Zip, Kind::SevenZ, Kind::TarGz] {
            assert_eq!(pack(&all, &dir.0, &Plan::new("Out", kind), &stopped), Err(Fail::Cancelled), "{kind:?}");
            let made = pack(&all, &dir.0, &Plan::new("Whole", kind), &Progress::default()).unwrap();
            assert_eq!(unpack(&made, &dir.0, None, None, &stopped), Err(Fail::Cancelled), "{kind:?}");
        }
        assert_eq!(leftovers(&dir.0), ["Trip", "Whole.7z", "Whole.tar.gz", "Whole.zip", "note.txt"]);
    }

    #[test]
    fn a_file_from_the_internet_stays_marked_as_one() {
        let dir = TestDir::new("zone");
        let zip = dir.0.join("web.zip");
        zip_of(&zip, &["setup.exe"]);
        std::fs::write(format!("{}:Zone.Identifier", zip.display()), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let got = unpack(&zip, &dir.0, None, None, &Progress::default()).unwrap();
        assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", got.display())).unwrap().contains("ZoneId=3"));
    }

    #[test]
    fn a_time_no_clock_can_show_is_no_problem() {
        let dir = TestDir::new("time");
        let path = dir.0.join("old.tar");
        let mut t = tar::Builder::new(File::create(&path).unwrap());
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mtime(u64::MAX / 2);
        t.append_data(&mut h, "a.txt", &b"x"[..]).unwrap();
        t.append_data(&mut h, "b.txt", &b"x"[..]).unwrap();
        t.into_inner().unwrap();
        assert_eq!(list(&path, None).unwrap().len(), 2);
        assert!(unpack(&path, &dir.0, None, None, &Progress::default()).unwrap().join("a.txt").exists());
    }

    #[test]
    fn two_files_of_the_same_name_are_both_kept() {
        let dir = TestDir::new("samename");
        for d in ["a", "b"] {
            std::fs::create_dir(dir.0.join(d)).unwrap();
            std::fs::write(dir.0.join(d).join("x.txt"), d).unwrap();
        }
        for kind in [Kind::Zip, Kind::SevenZ, Kind::TarGz] {
            let made = pack(&[dir.0.join("a/x.txt"), dir.0.join("b/x.txt")], &dir.0, &Plan::new("Both", kind), &Progress::default()).unwrap();
            let got = unpack(&made, &dir.0, None, None, &Progress::default()).unwrap();
            assert_eq!((std::fs::read_to_string(got.join("x.txt")).unwrap(), std::fs::read_to_string(got.join("x (2).txt")).unwrap()), ("a".into(), "b".into()), "{kind:?}");
        }
    }

    #[test]
    fn a_file_that_gets_shorter_while_it_is_packed_spoils_nothing_after_it() {
        let dir = TestDir::new("shrinks");
        std::fs::write(dir.0.join("a.txt"), "short").unwrap();
        std::fs::write(dir.0.join("b.txt"), "whole").unwrap();
        // It was longer when it was looked at.
        let job = |n: &str, size| Job { path: dir.0.join(n), name: n.into(), is_dir: false, size };
        let to = dir.0.join("x.tar.gz");
        pack_tar(&[job("a.txt", 5000), job("b.txt", 5)], &to, Kind::TarGz, Level::Normal, &Progress::default()).unwrap();
        let got = unpack(&to, &dir.0, None, None, &Progress::default()).unwrap();
        assert_eq!(std::fs::read_to_string(got.join("b.txt")).unwrap(), "whole");
    }

    #[test]
    fn a_damaged_archive_is_an_error_and_leaves_nothing() {
        let dir = TestDir::new("damaged");
        let zip = dir.0.join("x.zip");
        std::fs::write(&zip, "this is no archive at all").unwrap();
        assert!(matches!(unpack(&zip, &dir.0, None, None, &Progress::default()), Err(Fail::Other(_))));
        assert_eq!(leftovers(&dir.0), ["x.zip"]);
    }

    #[test]
    fn archives_are_known_by_their_names() {
        for yes in ["a.zip", "a.RAR", "a.7z", "a.tar.gz", "a.tgz", "a.tar", "a.tar.zst", "a.txz", "a.zip.001", "a.tar.bz2", "a.iso", "a.cab", "a.LZH", "a.wim", "a.msi", "a.dmg", "a.vhdx", "a.rpm", "a.deb", "a.gz", "a.jar"] {
            assert!(is_archive(Path::new(yes)), "{yes}");
        }
        assert!(!is_archive(Path::new("a.docx")) && !is_archive(Path::new("zip")));
        assert!(has_files_inside(Path::new("a.docx")) && has_files_inside(Path::new("setup.exe")) && !has_files_inside(Path::new("a.txt")));
        assert_eq!((stem(Path::new(r"C:\My.Files.tar.gz")), stem(Path::new("x.zip")), stem(Path::new(".zip"))), ("My.Files".into(), "x".into(), "Архив".into()));
    }

    /// How long packing and unpacking take on this PC. Prints only numbers.
    /// PIXELR_PACK: files or folders, with ';' between them; next to each its
    /// archives are made, and taken away again.
    #[test]
    #[ignore = "measures on the real PC"]
    fn live_pack() {
        for what in std::env::var("PIXELR_PACK").unwrap_or_default().split(';').filter(|w| !w.is_empty()) {
            let what = PathBuf::from(what);
            let dir = TestDir::new("live pack");
            for (kind, level) in [(Kind::Zip, Level::Store), (Kind::Zip, Level::Fast), (Kind::Zip, Level::Normal), (Kind::SevenZ, Level::Fast)] {
                let began = Instant::now();
                let made = pack(std::slice::from_ref(&what), &dir.0, &Plan { level, ..Plan::new("packed", kind) }, &Progress::default()).unwrap();
                let packed = began.elapsed().as_secs_f32();
                let began = Instant::now();
                let out = unpack(&made, &dir.0, None, None, &Progress::default()).unwrap();
                println!("{} {kind:?} {level:?}: packed in {packed:.1} s to {:.0} MB, unpacked in {:.1} s", what.file_name().unwrap().to_string_lossy(), std::fs::metadata(&made).unwrap().len() as f64 / 1e6, began.elapsed().as_secs_f32());
                std::fs::remove_file(made).unwrap();
                let _ = if out.is_dir() { std::fs::remove_dir_all(out) } else { std::fs::remove_file(out) };
            }
        }
    }
}
