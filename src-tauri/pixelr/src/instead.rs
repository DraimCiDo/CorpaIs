// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! CorpaIs in the place of Windows' own programs: folders open in it (for this
//! user), and it comes where Task Manager would (for the whole PC, so Windows
//! asks for permission). Only ever written when the user asks for it, and taken
//! back without a trace. What another program has set stays as it is.
//!
//! Real folders and drives come here, and of what lies on no drive only This PC
//! and the user's own folder. The Recycle Bin, Control Panel, the network and the
//! like stay with Windows.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_SZ, RRF_RT_ANY, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegDeleteKeyW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryInfoKeyW,
    RegSetKeyValueW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, Result};

use crate::standin;

/// What of Windows' own this CorpaIs stands in for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Defaults {
    pub folders: bool,
    pub tasks: bool,
}

/// The arguments a folder, Win+E and an icon on the desktop come with.
pub const FOLDER: &str = "--folder";
pub const FILES: &str = "--files";
pub const PLACE: &str = "--place";
pub const THIS_PC: &str = "this-pc";
pub const OWN_FILES: &str = "own-files";

/// How a folder is opened: some programs say "open", some "explore".
const OPENS: [&str; 4] = [r"Directory\shell\open", r"Directory\shell\explore", r"Drive\shell\open", r"Drive\shell\explore"];
/// Where Windows looks for what a double click does.
const SHELLS: [&str; 4] = [
    r"Directory\shell",
    r"Drive\shell",
    // Windows says "none" for This PC: then no entry of its own counts.
    r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell",
    r"CLSID\{59031a47-3f72-44a7-89c5-5595fe6b30ee}\shell",
];
/// File Explorer itself: Win+E and its icon on the taskbar. Which of the two
/// is used depends on the build of Windows.
const EXPLORER: [&str; 2] = [r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\open", r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow"];
/// The icons on the desktop that CorpaIs has a place for, by the names Windows
/// has for them: This PC and the user's own folder.
const NAMED: [(&str, &str); 2] = [
    (r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open", THIS_PC),
    (r"CLSID\{59031a47-3f72-44a7-89c5-5595fe6b30ee}\shell\open", OWN_FILES),
];
/// Where Explorer writes down, at each sign-in, which of its windows a click on
/// its taskbar icon goes to. Since Windows 11 26H2 such a click asks nobody else.
/// (Learned from RustyFiles, MIT.)
const SESSIONS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo";
const HANDLERS: &str = "DirectLaunchHandlers";
const TASKBAR_ICON: &str = "microsoft.windows.explorer";
const TASK_MANAGER: &str = "taskmgr.exe";
/// Windows starts what this names in a program's place.
const INSTEAD: &str = "Debugger";
/// Names a part of Windows that goes before a command.
const HANDLER: &str = "DelegateExecute";
/// Holds, beside a text of ours, that text once more: what another program has
/// written over it since is no longer ours to take away.
const MARK: &str = "CorpaIs";
const TAKEN: &str = "Это место уже заняла другая программа. Сначала выключите замену в ней";

/// A part of the registry; tests have one of their own.
pub struct Keys {
    root: HKEY,
    base: String,
}

pub fn classes() -> Keys {
    Keys { root: HKEY_CURRENT_USER, base: r"Software\Classes".into() }
}

fn stand_ins() -> Keys {
    Keys { root: HKEY_LOCAL_MACHINE, base: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options".into() }
}

impl Keys {
    fn path(&self, key: &str) -> HSTRING {
        HSTRING::from(format!(r"{}\{key}", self.base))
    }

    /// A text; empty also for what is there but isn't one we can read, so that
    /// it is never taken for free.
    pub fn read(&self, key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let mut len = size_of_val(&buf) as u32;
        match unsafe { RegGetValueW(self.root, &self.path(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) } {
            ERROR_SUCCESS => Some(String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default())),
            ERROR_FILE_NOT_FOUND => None,
            _ => Some(String::new()),
        }
    }

    pub fn write(&self, key: &str, name: &str, text: &str) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(self.root, &self.path(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32) }.ok()
    }

    /// Whether there is a value of this name, whatever it is.
    pub fn has(&self, key: &str, name: &str) -> bool {
        unsafe { RegGetValueW(self.root, &self.path(key), &HSTRING::from(name), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
    }

    /// Takes a value away; it is no trouble if it isn't there.
    pub fn forget(&self, key: &str, name: &str) -> Result<()> {
        gone(unsafe { RegDeleteKeyValueW(self.root, &self.path(key), &HSTRING::from(name)) })
    }

    pub fn put(&self, key: &str, name: &str, text: &str) -> Result<()> {
        self.write(key, MARK, text)?;
        self.write(key, name, text)
    }

    pub fn is_ours(&self, key: &str, name: &str) -> bool {
        self.read(key, name).is_some_and(|text| !text.is_empty() && self.read(key, MARK).as_ref() == Some(&text))
    }

    /// Takes away what `put` wrote, and the keys that are empty then.
    pub fn take_back(&self, key: &str, name: &str) -> Result<()> {
        if self.is_ours(key, name) {
            self.forget(key, name)?;
        }
        self.forget(key, MARK)?;
        self.tidy(key);
        Ok(())
    }

    pub fn is_empty(&self, key: &str) -> bool {
        matches!(self.inside(key), None | Some(0))
    }

    /// How many keys and values are in it; None: it isn't there.
    fn inside(&self, key: &str) -> Option<u32> {
        let (mut open, mut keys, mut values) = (HKEY::default(), 0, 0);
        unsafe {
            RegOpenKeyExW(self.root, &self.path(key), None, KEY_READ, &mut open).ok().ok()?;
            let read = RegQueryInfoKeyW(open, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None);
            let _ = RegCloseKey(open);
            // What can't be looked at isn't called empty.
            Some(if read == ERROR_SUCCESS { keys + values } else { u32::MAX })
        }
    }

    #[cfg(test)]
    fn is_there(&self, key: &str) -> bool {
        self.inside(key).is_some()
    }

    /// Takes away the empty keys from `key` upwards.
    fn tidy(&self, key: &str) {
        let mut key = Some(key);
        while let Some(k) = key.filter(|k| self.inside(k) == Some(0)) {
            if unsafe { RegDeleteKeyW(self.root, &self.path(k)) } != ERROR_SUCCESS {
                return;
            }
            key = k.rsplit_once('\\').map(|(up, _)| up);
        }
    }
}

fn gone(done: WIN32_ERROR) -> Result<()> {
    if done == ERROR_FILE_NOT_FOUND { Ok(()) } else { done.ok() }
}

fn opens(exe: &Path) -> String {
    format!("\"{}\" {FOLDER} \"%1\"", exe.display())
}

/// Everything that opens a folder.
fn verbs() -> impl Iterator<Item = &'static str> {
    OPENS.into_iter().chain(EXPLORER).chain(NAMED.map(|n| n.0))
}

/// Whether anything of ours is there, whichever copy of PixelR it leads to.
fn folders_ours(at: &Keys) -> bool {
    verbs().any(|v| at.is_ours(&format!(r"{v}\command"), "")) || SHELLS.iter().any(|k| at.is_ours(k, ""))
}

/// The programs that folders open in, as far as those are PixelR.
fn folder_programs(at: &Keys) -> Vec<PathBuf> {
    let of = |v: &str| {
        let key = format!(r"{v}\command");
        at.read(&key, "").filter(|_| at.is_ours(&key, "")).map(|c| program(&c).to_path_buf())
    };
    verbs().filter_map(of).collect()
}

/// Whether folders open in this very program.
fn folders_on(at: &Keys, exe: &Path) -> bool {
    folder_programs(at).iter().any(|p| same(p, exe))
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn set_folders(at: &Keys, exe: &Path, on: bool) -> std::result::Result<(), String> {
    // What is ours goes first; what is there then belongs to others.
    take_folders_back(at).map_err(|e| e.message())?;
    if !on {
        return Ok(());
    }
    if !verbs().all(|v| at.is_empty(v)) || SHELLS.iter().any(|k| at.read(k, "").is_some()) {
        return Err(TAKEN.into());
    }
    put_folders(at, exe).map_err(|e| {
        // Half of it would be worse than nothing.
        let _ = take_folders_back(at);
        e.message()
    })
}

fn put_folders(at: &Keys, exe: &Path) -> Result<()> {
    for verb in OPENS {
        at.put(&format!(r"{verb}\command"), "", &opens(exe))?;
    }
    for verb in EXPLORER {
        let key = format!(r"{verb}\command");
        at.put(&key, "", &format!("\"{}\" {}", exe.display(), FILES))?;
        // Windows' own handler steps back, now that there is something else.
        at.write(&key, HANDLER, "")?;
    }
    NAMED.iter().try_for_each(|n| put_named(at, exe, *n))?;
    SHELLS.iter().try_for_each(|shell| at.put(shell, "", "open"))
}

fn put_named(at: &Keys, exe: &Path, (verb, place): (&str, &str)) -> Result<()> {
    let key = format!(r"{verb}\command");
    at.put(&key, "", &format!("\"{}\" {} {place}", exe.display(), PLACE))?;
    at.write(&key, HANDLER, "")
}

fn take_folders_back(at: &Keys) -> Result<()> {
    for key in EXPLORER.into_iter().chain(NAMED.map(|n| n.0)).map(|verb| format!(r"{verb}\command")) {
        if at.is_ours(&key, "") {
            at.forget(&key, HANDLER)?;
        }
    }
    SHELLS.iter().try_for_each(|shell| at.take_back(shell, ""))?;
    verbs().try_for_each(|v| at.take_back(&format!(r"{v}\command"), ""))
}

/// The program at the start of a command of ours.
pub fn program(command: &str) -> &Path {
    Path::new(command.split('"').nth(1).unwrap_or_default())
}

/// What belongs to this user alone.
fn own() -> Keys {
    Keys { root: HKEY_CURRENT_USER, base: "Software".into() }
}

const OWN: &str = "CorpaIs";
const PROGRAM: &str = "Program";

/// Which CorpaIs is this user's: the one that stands in for Task Manager, for
/// everybody, leads on to it.
pub fn own_program() -> Option<PathBuf> {
    own().read(OWN, PROGRAM).filter(|p| !p.is_empty()).map(PathBuf::from)
}

pub fn note_own_program(exe: &Path) {
    if own_program().is_some_and(|p| same(&p, exe)) || standin::is_it(exe) {
        return;
    }
    if let Err(e) = own().write(OWN, PROGRAM, &exe.display().to_string()) {
        crate::log::debug(&format!("Task Manager may lead to another CorpaIs: {e}"));
    }
}

/// This program goes: nothing is to lead to it.
pub fn forget_own_program(exe: &Path) {
    if own_program().is_some_and(|p| same(&p, exe)) {
        let _ = own().forget(OWN, PROGRAM);
    }
}

/// The CorpaIs that comes in Task Manager's place, also when it is gone.
fn task_program(at: &Keys) -> Option<PathBuf> {
    at.read(TASK_MANAGER, INSTEAD).filter(|_| at.is_ours(TASK_MANAGER, INSTEAD)).map(|c| program(&c).to_path_buf())
}

#[cfg(test)]
fn tasks_on(at: &Keys, exe: &Path) -> bool {
    task_program(at).is_some_and(|p| same(&p, exe))
}

fn set_tasks(at: &Keys, exe: &Path, on: bool) -> std::result::Result<(), String> {
    at.take_back(TASK_MANAGER, INSTEAD).map_err(|e| e.message())?;
    if !on {
        return Ok(());
    }
    if at.read(TASK_MANAGER, INSTEAD).is_some() {
        return Err(TAKEN.into());
    }
    at.put(TASK_MANAGER, INSTEAD, &format!("\"{}\" {}", exe.display(), standin::STAND_IN)).map_err(|e| {
        let _ = at.take_back(TASK_MANAGER, INSTEAD);
        e.message()
    })
}

/// Folders were to open in a CorpaIs that is no longer there: in this one now.
fn follow(at: &Keys, exe: &Path) {
    let is_lost = |v: &str| {
        let key = format!(r"{v}\command");
        at.is_ours(&key, "") && at.read(&key, "").is_some_and(|c| !program(&c).exists())
    };
    if verbs().any(is_lost)
        && let Err(e) = set_folders(at, exe, true)
    {
        crate::log::debug(&format!("folders weren't led here: {e}"));
    }
}

/// Has a click on File Explorer's taskbar icon go the usual way, and so come to
/// us. Explorer writes its note again whenever it starts. True: it was there.
fn free_the_icon(at: &Keys) -> bool {
    at.has(HANDLERS, TASKBAR_ICON) && at.forget(HANDLERS, TASKBAR_ICON).is_ok()
}

/// This sign-in's part of what Explorer writes down.
fn session() -> Option<Keys> {
    let mut number = 0;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut number) }.ok()?;
    Some(Keys { root: HKEY_CURRENT_USER, base: format!(r"{SESSIONS}\{number}") })
}

/// Sees to the taskbar's icon, where folders open here. Costs next to nothing.
pub fn see_to_the_icon() -> bool {
    // Nearly always there is no such note, and nothing more to look up.
    session().is_some_and(|s| s.has(HANDLERS, TASKBAR_ICON) && folders_ours(&classes()) && free_the_icon(&s))
}

/// The same for as long as the program runs: Explorer writes its note whenever it
/// starts. Sleeps until something changes there, and costs nothing meanwhile.
pub fn look_after_the_icon() {
    let mut key = HKEY::default();
    // Windows before 11 26H2 has no such notes: then there is nothing to do.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(SESSIONS), None, KEY_NOTIFY, &mut key) } != ERROR_SUCCESS {
        return;
    }
    loop {
        see_to_the_icon();
        if unsafe { RegNotifyChangeKeyValue(key, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, None, false) } != ERROR_SUCCESS {
            let _ = unsafe { RegCloseKey(key) };
            return;
        }
    }
}

/// How it is now.
pub fn now() -> Defaults {
    let exe = std::env::current_exe().unwrap_or_default();
    let leads = task_program(&stand_ins()).is_some_and(|p| standin::is_it(&p) && p.is_file());
    Defaults { folders: folders_on(&classes(), &exe), tasks: leads && own_program().is_some_and(|p| same(&p, &exe)) }
}

/// At each start: the program may have been moved since.
pub fn settle() {
    let Ok(exe) = std::env::current_exe() else { return };
    follow(&classes(), &exe);
    // Unless another copy that is still there has that place.
    if task_program(&stand_ins()).is_some_and(|p| standin::is_it(&p)) && own_program().is_none_or(|p| !p.exists()) {
        note_own_program(&exe);
    }
}

pub fn switch_folders(on: bool) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set_folders(&classes(), &exe, on)?;
    see_to_the_icon();
    // Explorer reads it again.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

/// Why Task Manager's place stays as it is.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// It takes an administrator.
    Denied,
    Other(String),
}

/// What takes an administrator. Whose program is meant was noted by who asked:
/// the administrator may be somebody else.
pub fn switch_tasks(on: bool) -> std::result::Result<(), Fail> {
    if on && stand_ins().read(TASK_MANAGER, INSTEAD).is_some() && !tasks_ours() {
        return Err(Fail::Other(TAKEN.into()));
    }
    if !crate::is_admin() {
        return Err(Fail::Denied);
    }
    if on {
        let copy = standin::put().map_err(|e| Fail::Other(format!("Копия для замены не записалась: {e}")))?;
        if let Err(e) = set_tasks(&stand_ins(), &copy, true) {
            if task_program(&stand_ins()).is_none_or(|p| !standin::is_it(&p)) {
                standin::take_away();
            }
            return Err(Fail::Other(e));
        }
        return Ok(());
    }
    set_tasks(&stand_ins(), Path::new(""), false).map_err(Fail::Other)?;
    standin::take_away();
    Ok(())
}

/// Whether Task Manager leads to us now, wherever that is.
pub fn tasks_ours() -> bool {
    task_program(&stand_ins()).is_some()
}

/// The folder in an argument. Windows' rules for quotes turn `"C:\"` into `C:"`.
pub fn folder_in(arg: &str) -> PathBuf {
    arg.strip_suffix('"').map_or_else(|| arg.into(), |start| format!("{start}\\").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    /// A place of the test's own, gone when it ends.
    pub struct Trial(pub Keys);

    impl Trial {
        pub fn new(name: &str) -> Trial {
            Trial(Keys { root: HKEY_CURRENT_USER, base: format!(r"Software\CorpaIs test {} {name}", std::process::id()) })
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.base.as_str())) };
        }
    }

    const EXE: &str = r"C:\My Apps\corpais.exe";

    #[test]
    fn folders_come_to_us_and_go_back_without_a_trace() {
        let t = Trial::new("folders");
        assert!(!folders_ours(&t.0));
        set_folders(&t.0, Path::new(EXE), true).unwrap();
        assert!(folders_on(&t.0, Path::new(EXE)) && !folders_on(&t.0, Path::new(r"C:\Other\corpais.exe")));
        for key in OPENS {
            assert_eq!(t.0.read(&format!(r"{key}\command"), "").as_deref(), Some(r#""C:\My Apps\corpais.exe" --folder "%1""#));
        }
        for shell in SHELLS {
            assert_eq!(t.0.read(shell, "").as_deref(), Some("open"));
        }
        for verb in ["open", "opennewwindow"] {
            let new = format!(r"CLSID\{{52205fd8-5dfb-447d-801a-d0b52f2e83e1}}\shell\{verb}\command");
            assert_eq!(t.0.read(&new, "").as_deref(), Some(r#""C:\My Apps\corpais.exe" --files"#));
            assert_eq!(t.0.read(&new, "DelegateExecute").as_deref(), Some(""), "or Windows' own would go first");
        }
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert!(!folders_ours(&t.0));
        assert!(!t.0.is_there("Directory") && !t.0.is_there("Drive") && !t.0.is_there("CLSID"));
        set_folders(&t.0, Path::new(EXE), false).unwrap();
    }

    #[test]
    fn the_icons_on_the_desktop_come_to_us() {
        let t = Trial::new("desktop");
        set_folders(&t.0, Path::new(EXE), true).unwrap();
        for (verb, place) in NAMED {
            assert_eq!(t.0.read(&format!(r"{verb}\command"), ""), Some(format!("\"{EXE}\" --place {place}")));
            assert_eq!(t.0.read(&format!(r"{verb}\command"), HANDLER).as_deref(), Some(""));
        }
    }

    #[test]
    fn only_explorers_note_about_its_icon_is_taken_away() {
        let t = Trial::new("taskbar icon");
        assert!(!free_the_icon(&t.0));
        t.0.write("DirectLaunchHandlers", TASKBAR_ICON, "65894").unwrap();
        t.0.write("DirectLaunchHandlers", "another.program", "1").unwrap();
        assert!(free_the_icon(&t.0) && !free_the_icon(&t.0));
        assert_eq!(t.0.read("DirectLaunchHandlers", "another.program").as_deref(), Some("1"));
    }

    #[test]
    fn what_others_have_set_is_left_alone() {
        let t = Trial::new("others");
        t.0.write(r"Drive\shell\open\command", "", "other.exe").unwrap();
        t.0.write(r"Directory\shell\tool\command", "", "tool.exe").unwrap();
        assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        assert!(!t.0.is_there(r"Directory\shell\open"), "nothing is half done");
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(r"Drive\shell\open\command", "").as_deref(), Some("other.exe"));
        t.0.forget(r"Drive\shell\open\command", "").unwrap();
        set_folders(&t.0, Path::new(EXE), true).unwrap();
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(r"Directory\shell\tool\command", "").as_deref(), Some("tool.exe"));

        t.0.write(r"Directory\shell", "", "tool").unwrap();
        assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        assert_eq!(t.0.read(r"Directory\shell", "").as_deref(), Some("tool"));
    }

    #[test]
    fn more_than_a_command_is_somebody_elses_too() {
        for (name, key, value) in [("icon", r"Directory\shell\open", "Icon"), ("handler", r"Drive\shell\explore\command", "DelegateExecute")] {
            let t = Trial::new(name);
            t.0.write(key, value, "theirs").unwrap();
            assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
            set_folders(&t.0, Path::new(EXE), false).unwrap();
            assert_eq!(t.0.read(key, value).as_deref(), Some("theirs"));
        }
    }

    #[test]
    fn what_another_program_takes_over_later_is_theirs() {
        let t = Trial::new("later");
        let (key, exe) = (r"Drive\shell\open\command", Path::new(EXE));
        set_folders(&t.0, exe, true).unwrap();
        t.0.write(key, "", r#"C:\theirs.exe "%1""#).unwrap();
        assert!(folders_ours(&t.0), "the rest is still ours, and can be turned off");
        follow(&t.0, exe);
        set_folders(&t.0, exe, false).unwrap();
        assert!(!folders_ours(&t.0) && !t.0.is_there("Directory") && !t.0.is_there("CLSID"));
        assert_eq!(t.0.read(key, "").as_deref(), Some(r#"C:\theirs.exe "%1""#));
        assert_eq!(t.0.read(key, MARK), None);

        set_tasks(&t.0, exe, true).unwrap();
        t.0.write(TASK_MANAGER, INSTEAD, "theirs.exe").unwrap();
        assert_eq!(set_tasks(&t.0, exe, true), Err(TAKEN.into()));
        set_tasks(&t.0, exe, false).unwrap();
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD).as_deref(), Some("theirs.exe"));
    }

    #[test]
    fn a_task_manager_that_is_gone_is_not_called_on() {
        let t = Trial::new("gone");
        set_tasks(&t.0, Path::new(r"C:\nothing here\corpais.exe"), true).unwrap();
        let here = std::env::current_exe().unwrap();
        assert!(!tasks_on(&t.0, &here));
        set_tasks(&t.0, &here, true).unwrap();
        assert!(tasks_on(&t.0, &here), "turning it on again leads it here");
    }

    #[test]
    fn we_come_where_task_manager_would_and_step_back() {
        let t = Trial::new("tasks");
        let here = std::env::current_exe().unwrap();
        let exe = here.clone();
        t.0.write(TASK_MANAGER, "Theirs", "stays").unwrap();
        assert!(!tasks_on(&t.0, &here));
        set_tasks(&t.0, &exe, true).unwrap();
        assert!(tasks_on(&t.0, &here));
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD), Some(format!("\"{}\" --stand-in", exe.display())));
        set_tasks(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!((tasks_on(&t.0, &here), t.0.read(TASK_MANAGER, INSTEAD), t.0.read(TASK_MANAGER, "Theirs").as_deref()), (false, None, Some("stays")));
        t.0.write(TASK_MANAGER, INSTEAD, "other.exe").unwrap();
        assert_eq!(set_tasks(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        set_tasks(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD).as_deref(), Some("other.exe"));
    }

    #[test]
    fn only_a_program_that_is_gone_is_followed_to_its_new_place() {
        let t = Trial::new("moved");
        let here = std::env::current_exe().unwrap();
        set_folders(&t.0, &here, true).unwrap();
        follow(&t.0, Path::new(EXE));
        assert_eq!(t.0.read(r"Drive\shell\open\command", ""), Some(opens(&here)), "it is still there");
        set_folders(&t.0, Path::new(r"C:\nothing here\corpais.exe"), true).unwrap();
        follow(&t.0, &here);
        assert_eq!(t.0.read(r"Drive\shell\open\command", ""), Some(opens(&here)));
    }

    #[test]
    fn a_drive_arrives_whole() {
        // Windows' rules for quotes turn "C:\" into C:"
        assert_eq!(folder_in("C:\""), Path::new(r"C:\"));
        assert_eq!(folder_in(r"C:\Users\A b"), Path::new(r"C:\Users\A b"));
    }
}
