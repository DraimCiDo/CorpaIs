// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Who has signed a program, as Windows checks it: with a signature in the file
//! itself, or in one of Windows' catalogs. Nothing is asked for on the internet:
//! that a certificate was called back is only noticed where Windows knows it.

use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, Prefix};

use windows::Win32::Foundation::{CERT_E_REVOCATION_FAILURE, CRYPT_E_NO_REVOCATION_CHECK, CRYPT_E_NO_REVOCATION_DLL, CRYPT_E_REVOCATION_OFFLINE, HANDLE, HWND, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN};
use windows::Win32::Security::Cryptography::Catalog::{
    CATALOG_INFO, CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2, CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext, CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext,
};
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetDriveTypeW, GetFileType};
use windows::core::{HRESULT, HSTRING, PCWSTR, w};


#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Signed {
    By(String),
    Not,
    /// The file was changed since, or nobody Windows knows stands for it.
    Badly,
    /// There is no such file any more.
    Gone,
    /// It can't be read.
    Unknown,
}

impl Signed {
    /// As a line of ours; empty where nothing can be said.
    pub fn words(&self) -> String {
        match self {
            Signed::By(who) => crate::trf!("Подписано: {who}", "Signed by: {who}"),
            Signed::Not => crate::i18n::tr("Без подписи", "Unsigned").into(),
            Signed::Badly => crate::i18n::tr("Подпись недействительна", "Invalid signature").into(),
            Signed::Gone => crate::i18n::tr("Файла уже нет", "File no longer exists").into(),
            Signed::Unknown => String::new(),
        }
    }
}

/// Whether files of this kind are signed at all.
pub fn is_program(name: &str) -> bool {
    const KINDS: [&str; 14] = ["exe", "dll", "sys", "msi", "msix", "appx", "msixbundle", "appxbundle", "ocx", "scr", "cpl", "cab", "ps1", "cat"];
    name.rsplit_once('.').is_some_and(|(_, kind)| KINDS.contains(&kind.to_lowercase().as_str()))
}

/// Who has signed this file. All of it is read for that: not on the UI thread.
pub fn of(path: &Path) -> Signed {
    let Some(file) = Some(path).filter(|p| is_here(p)).and_then(|p| File::open(p).ok()) else {
        return if is_here(path) && matches!(path.try_exists(), Ok(false)) { Signed::Gone } else { Signed::Unknown };
    };
    // SAFETY: the file is open.
    if unsafe { GetFileType(HANDLE(file.as_raw_handle())) } != FILE_TYPE_DISK {
        return Signed::Unknown;
    }
    let name = HSTRING::from(path);
    let mut this = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(name.as_ptr()), hFile: HANDLE(file.as_raw_handle()), ..Default::default() };
    match check(WTD_CHOICE_FILE, WINTRUST_DATA_0 { pFile: &mut this }) {
        // Nothing in the file itself, or it is of a kind that can't have it.
        Err(TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN) => in_a_catalog(&file, &name).unwrap_or(Signed::Not),
        Err(_) => Signed::Badly,
        Ok(who) => Signed::By(who),
    }
}

/// On a drive of this PC. No other computer is asked for a file only to look at
/// who has signed it: the path may be anybody's idea.
fn is_here(path: &Path) -> bool {
    const REMOTE: u32 = 4;
    let Some(Component::Prefix(p)) = path.components().next() else { return false };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else { return false };
    // SAFETY: a plain call.
    path.is_absolute() && unsafe { GetDriveTypeW(&HSTRING::from(format!("{}:\\", letter as char))) } != REMOTE
}

/// Asks Windows, and who it was when all is well.
fn check(what: WINTRUST_DATA_UNION_CHOICE, of: WINTRUST_DATA_0) -> Result<String, HRESULT> {
    // First with what Windows knows about certificates that were called back.
    match ask(what, of, true) {
        Err(why) if knows_nothing(why) => ask(what, of, false),
        other => other,
    }
}

/// Whether it is only that nobody could say if a certificate was called back.
fn knows_nothing(why: HRESULT) -> bool {
    [CERT_E_REVOCATION_FAILURE, CRYPT_E_REVOCATION_OFFLINE, CRYPT_E_NO_REVOCATION_CHECK, CRYPT_E_NO_REVOCATION_DLL].contains(&why)
}

fn ask(what: WINTRUST_DATA_UNION_CHOICE, of: WINTRUST_DATA_0, revoked: bool) -> Result<String, HRESULT> {
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: if revoked { WTD_REVOKE_WHOLECHAIN } else { WTD_REVOKE_NONE },
        dwUnionChoice: what,
        Anonymous: of,
        dwStateAction: WTD_STATEACTION_VERIFY,
        // Only what is on this PC already.
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_DISABLE_MD2_MD4 | if revoked { WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT } else { WTD_REVOCATION_CHECK_NONE },
        ..Default::default()
    };
    let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data` and what it points to live until it was closed.
    unsafe {
        let done = HRESULT(WinVerifyTrust(HWND::default(), &mut how, (&raw mut data).cast()));
        let who = if done.is_ok() { signer(data.hWVTStateData) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut how, (&raw mut data).cast());
        if done.is_ok() { Ok(who.unwrap_or_default()) } else { Err(done) }
    }
}

/// SAFETY: `state` is one that `WinVerifyTrust` gave and that isn't closed yet.
unsafe fn signer(state: HANDLE) -> Option<String> {
    unsafe {
        let first = WTHelperGetProvSignerFromChain(WTHelperProvDataFromStateData(state), 0, false, 0).as_ref()?;
        let cert = if first.csCertChain > 0 { first.pasCertChain.as_ref()?.pCert } else { return None };
        let mut buf = [0u16; 256];
        // It counts the 0 at the end.
        let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf)) as usize;
        Some(String::from_utf16_lossy(&buf[..n.saturating_sub(1)])).filter(|t| !t.is_empty())
    }
}

/// Windows' own files have no signature in them: a catalog has the sums of many.
fn in_a_catalog(file: &File, name: &HSTRING) -> Option<Signed> {
    /// Closed when dropped.
    struct Admin(isize);
    impl Drop for Admin {
        fn drop(&mut self) {
            // SAFETY: ours, and closed once.
            unsafe {
                let _ = CryptCATAdminReleaseContext(self.0, 0);
            }
        }
    }
    // SAFETY: plain calls on what lives until the end.
    unsafe {
        let mut admin = 0;
        CryptCATAdminAcquireContext2(&mut admin, None, w!("SHA256"), None, None).ok()?;
        let admin = Admin(admin);
        let (mut len, handle) = (0u32, HANDLE(file.as_raw_handle()));
        let _ = CryptCATAdminCalcHashFromFileHandle2(admin.0, handle, &mut len, None, None);
        let mut sum = vec![0u8; len as usize];
        CryptCATAdminCalcHashFromFileHandle2(admin.0, handle, &mut len, Some(sum.as_mut_ptr()), None).ok()?;
        let found = CryptCATAdminEnumCatalogFromHash(admin.0, &sum, None, None);
        if found == 0 {
            return None;
        }
        let mut at = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
        let known = CryptCATCatalogInfoFromContext(found, &mut at, 0).is_ok();
        let tag = HSTRING::from(sum.iter().map(|b| format!("{b:02X}")).collect::<String>());
        let mut this = WINTRUST_CATALOG_INFO {
            cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
            pcwszCatalogFilePath: PCWSTR(at.wszCatalogFile.as_ptr()),
            pcwszMemberTag: PCWSTR(tag.as_ptr()),
            pcwszMemberFilePath: PCWSTR(name.as_ptr()),
            hMemberFile: handle,
            pbCalculatedFileHash: sum.as_mut_ptr(),
            cbCalculatedFileHash: len,
            hCatAdmin: admin.0,
            ..Default::default()
        };
        let who = known.then(|| check(WTD_CHOICE_CATALOG, WINTRUST_DATA_0 { pCatalog: &mut this }));
        let _ = CryptCATAdminReleaseCatalogContext(admin.0, found, 0);
        Some(who?.map_or(Signed::Badly, Signed::By))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn windows(name: &str) -> std::path::PathBuf {
        Path::new(&crate::sys::windows_dir()).join("System32").join(name)
    }

    #[test]
    fn windows_own_programs_are_signed_in_its_catalogs() {
        let Signed::By(who) = of(&windows("notepad.exe")) else { panic!("{:?}", of(&windows("notepad.exe"))) };
        assert!(who.contains("Microsoft"), "{who}");
    }

    #[test]
    fn a_signature_in_the_file_itself_counts_until_the_file_is_changed() {
        // Edge is on every Windows; where it isn't there is nothing to try it with.
        let Some(edge) = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|p| Some(Path::new(&std::env::var_os(p)?).join(r"Microsoft\Edge\Application\msedge.exe"))).find(|p| p.is_file()) else { return };
        assert!(matches!(of(&edge), Signed::By(who) if who.contains("Microsoft")));
        let dir = TestDir::new("signed");
        let copy = dir.0.join("copy.exe");
        std::fs::copy(&edge, &copy).unwrap();
        assert_eq!(of(&copy), of(&edge), "wherever it lies");
        let mut bytes = std::fs::read(&copy).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xFF;
        std::fs::write(&copy, &bytes).unwrap();
        assert_eq!(of(&copy), Signed::Badly);
    }

    #[test]
    fn what_nobody_signed_is_said_to_be_so() {
        assert_eq!(of(&std::env::current_exe().unwrap()), Signed::Not);
        let dir = TestDir::new("not signed");
        let text = dir.0.join("letter.exe");
        std::fs::write(&text, "no program at all").unwrap();
        assert_eq!((of(&text), of(&dir.0.join("none.exe"))), (Signed::Not, Signed::Gone));
        std::fs::remove_file(&text).expect("nobody holds it");
    }

    #[test]
    fn no_other_computer_is_asked_and_no_device() {
        for path in [r"\\nobody.invalid\share\x.exe", r"\\?\UNC\nobody.invalid\share\x.exe", r"\\.\pipe\x", "x.exe", r"\x.exe", r"C:x.exe", ""] {
            assert!(!is_here(Path::new(path)), "{path}");
            assert_eq!(of(Path::new(path)), Signed::Unknown);
        }
        assert!(is_here(Path::new(r"C:\Windows\notepad.exe")));
        assert_eq!(of(Path::new(r"C:\NUL")), Signed::Unknown);
    }

    #[test]
    fn a_certificate_that_was_called_back_is_no_good() {
        use windows::Win32::Foundation::{CERT_E_REVOKED, CRYPT_E_REVOKED};
        // Only where nobody knows it goes on without.
        assert!(knows_nothing(CERT_E_REVOCATION_FAILURE) && knows_nothing(CRYPT_E_REVOCATION_OFFLINE));
        assert!(!knows_nothing(CERT_E_REVOKED) && !knows_nothing(CRYPT_E_REVOKED) && !knows_nothing(TRUST_E_NOSIGNATURE));
    }

    #[test]
    fn only_programs_are_asked_about() {
        assert!(["a.exe", "B.DLL", "x.msi", "d.sys", "s.ps1", "a.msix"].iter().all(|n| is_program(n)));
        assert!(!["a.txt", "exe", "photo.jpg", "a.zip"].iter().any(|n| is_program(n)));
    }

    #[test]
    fn it_is_said_in_words() {
        assert_eq!(Signed::By("Tom & Co".into()).words(), "Подписано: Tom & Co");
        assert_eq!((Signed::Not.words().as_str(), Signed::Unknown.words().as_str()), ("Без подписи", ""));
    }
}
