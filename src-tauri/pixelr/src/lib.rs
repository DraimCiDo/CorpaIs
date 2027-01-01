// Части PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.

//! Чем занят компьютер: процессы, железо, автозагрузка, службы, задания,
//! соединения и кто держит файл. И сами файлы (`files`). Окон здесь нет: их рисует CorpaIs.
#![cfg(windows)]

pub mod i18n;
pub mod about;
pub mod calc;
pub mod details;
pub mod disks;
pub mod endtask;
pub mod files;
pub mod holding;
pub mod instead;
pub mod leaks;
pub mod network;
pub mod parts;
pub mod sampler;
pub mod services;
pub mod signed;
pub mod sockets;
pub mod standin;
pub mod startup;
pub mod sys;
pub mod tally;
pub mod tasks;
pub mod threads;
pub mod usage;
pub mod words;

mod log {
    use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
    use windows::core::HSTRING;

    pub fn debug(msg: &str) {
        unsafe { OutputDebugStringW(&HSTRING::from(format!("[corpais] {msg}\n"))) }
    }
}

/// Окно по номеру: у CorpaIs своя версия библиотеки Windows.
pub fn window(handle: isize) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(handle as *mut _)
}

pub fn is_admin() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool()
}

/// Небольшие данные в JSON: пишутся целиком или никак.
pub mod kept {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::PCWSTR;

    static DIR: OnceLock<PathBuf> = OnceLock::new();

    /// Где программа хранит своё. Говорится один раз, при запуске.
    pub fn keep_in(dir: PathBuf) {
        let _ = DIR.set(dir);
    }

    pub fn data_dir() -> PathBuf {
        DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join(format!("corpais-kept-{}", std::process::id())))
    }

    /// What is in `file`; the default when there is none. One that can't be
    /// understood is put aside as ".bad", never written over. An error means it
    /// is there but can't be read now: then nothing may be saved in its place.
    pub fn load<T: DeserializeOwned + Default>(file: &Path) -> io::Result<T> {
        let bytes = match std::fs::read(file) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(e),
        };
        match serde_json::from_slice(&bytes) {
            Ok(v) => Ok(v),
            Err(e) => {
                crate::log::debug(&format!("{} is damaged: {e}", file.display()));
                std::fs::rename(file, file.with_extension("bad"))?;
                Ok(T::default())
            }
        }
    }

    pub fn save<T: Serialize>(file: &Path, v: &T) -> io::Result<()> {
        save_bytes(file, &serde_json::to_vec(v)?)
    }

    pub fn save_bytes(file: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut new = file.as_os_str().to_owned();
        new.push(".tmp");
        let new = PathBuf::from(new);
        // On the disk itself before it takes the old one's place: with the power
        // gone in between, one of the two is whole.
        let mut f = std::fs::File::create(&new)?;
        io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&new, file)
    }

    /// Has Windows turn some bytes into others.
    fn turned(bytes: &[u8], how: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>) -> Option<Vec<u8>> {
        let from = CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).ok()?, pbData: bytes.as_ptr().cast_mut() };
        let mut to = CRYPT_INTEGER_BLOB::default();
        how(&from, &mut to).ok()?;
        if to.pbData.is_null() {
            return None;
        }
        // SAFETY: Windows made room for so many bytes; they are copied before it
        // gets that back.
        unsafe {
            let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(to.pbData.cast())));
            Some(out)
        }
    }

    /// A secret as it may lie on the drive: only this user of this PC can read it
    /// again.
    pub fn sealed(secret: &str) -> Option<String> {
        let out = turned(secret.as_bytes(), |from, to| unsafe { CryptProtectData(from, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })?;
        Some(out.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// None: somebody else's, from another PC, or damaged.
    pub fn unsealed(text: &str) -> Option<String> {
        let bytes = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?;
        let out = turned(&bytes, |from, to| unsafe { CryptUnprotectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })?;
        String::from_utf8(out).ok()
    }

    /// A link that needs no administrator, from `link` to the folder `to`.
    #[cfg(test)]
    pub fn link_folder(link: &Path, to: &Path) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let made = std::process::Command::new("cmd").creation_flags(CREATE_NO_WINDOW).args(["/c", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
        assert!(made.status.success(), "{} wasn't made", link.display());
    }

    /// A folder for one test, gone afterwards.
    #[cfg(test)]
    pub struct TestDir(pub PathBuf);

    #[cfg(test)]
    impl TestDir {
        pub fn new(name: &str) -> TestDir {
            let dir = std::env::temp_dir().join(format!("corpais-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // TEMP may have a short name in it (RUNNER~1); Windows answers with long ones.
            let whole = dir.canonicalize().unwrap().display().to_string();
            TestDir(whole.trim_start_matches(r"\\?\").into())
        }
    }

    #[cfg(test)]
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_secret_is_read_again_and_stands_nowhere() {
            let kept = sealed("7K2M-9QXD-4TRB-HW3E").unwrap();
            assert!(!kept.contains("7K2M") && kept != sealed("7K2M-9QXD-4TRB-HW3E").unwrap_or_default(), "never the same twice");
            assert_eq!(unsealed(&kept).as_deref(), Some("7K2M-9QXD-4TRB-HW3E"));
            let mut damaged = kept.clone();
            damaged.replace_range(kept.len() - 2.., if kept.ends_with("00") { "01" } else { "00" });
            for wrong in ["", "7", "zz", "ছবি", "0011", &damaged] {
                assert_eq!(unsealed(wrong), None, "{wrong}");
            }
        }
    }
}
