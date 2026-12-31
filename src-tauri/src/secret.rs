//! Защита сохранённых ключей: Windows DPAPI или Linux Secret Service.

#[cfg(windows)]
use windows::Win32::Foundation::{LocalFree, HLOCAL};
#[cfg(windows)]
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};

#[cfg(target_os = "linux")]
pub use crate::linux::ai::{protect, unprotect};

#[cfg(windows)]
fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

#[cfg(windows)]
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(out.pbData.cast())));
    data
}

#[cfg(windows)]
pub fn protect(_service: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&blob(data), None, None, None, None, 0, &mut out)
            .map_err(|e| e.message())?;
        Ok(take(out))
    }
}

#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&blob(data), None, None, None, None, 0, &mut out)
            .map_err(|e| e.message())?;
        Ok(take(out))
    }
}
