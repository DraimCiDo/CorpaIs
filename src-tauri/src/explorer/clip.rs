//! Файлы в буфере обмена так, как их кладёт и читает Проводник:
//! скопированное здесь вставляется там, и наоборот.

use std::path::PathBuf;

use serde::Serialize;
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

const CF_HDROP: u32 = 15;
const COPY: u32 = 1;
const MOVE: u32 = 2;

/// Закрывает буфер, что бы ни случилось.
struct Open;

impl Open {
    fn new() -> Result<Open, String> {
        for _ in 0..10 {
            // Его могла занять другая программа, и то на миг.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(crate::i18n::tr("Буфер обмена занят другой программой", "The clipboard is busy").into())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// То, что ждёт Windows: заголовок DROPFILES и пути через нуль.
fn packed(paths: &[String]) -> Vec<u8> {
    const HEAD: u32 = 20;
    let mut bytes = Vec::new();
    // Начало списка, точка (не нужна), и что буквы двухбайтовые.
    for n in [HEAD, 0, 0, 0, 1] {
        bytes.extend(n.to_le_bytes());
    }
    let names = paths.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]);
    bytes.extend(names.flat_map(u16::to_le_bytes));
    bytes
}

fn put(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.message())?;
        let to = GlobalLock(memory).cast::<u8>();
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            let _ = GlobalUnlock(memory);
        }
        // Дальше память принадлежит Windows, если она её взяла.
        SetClipboardData(format, Some(HANDLE(memory.0))).map_err(|e| {
            let _ = GlobalFree(Some(memory));
            e.message()
        })?;
    }
    Ok(())
}

fn effect() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

#[tauri::command(async)]
pub fn fx_copy(paths: Vec<String>, cut: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let _open = Open::new()?;
    unsafe { EmptyClipboard() }.map_err(|e| e.message())?;
    put(CF_HDROP, &packed(&paths))?;
    put(effect(), &(if cut { MOVE } else { COPY }).to_le_bytes())
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Held {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
    /// Меняется с каждой записью в буфер, чьей бы она ни была.
    pub number: u32,
}

/// Что вставилось бы сейчас.
#[tauri::command(async)]
pub fn fx_held() -> Result<Held, String> {
    let _open = Open::new()?;
    let number = unsafe { GetClipboardSequenceNumber() };
    unsafe {
        let Ok(data) = GetClipboardData(CF_HDROP) else { return Ok(Held { paths: Vec::new(), cut: false, number }) };
        let drop = HDROP(data.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let paths = (0..count)
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let len = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16_lossy(&name[..len]))
            })
            .collect();
        let cut = GetClipboardData(effect()).ok().is_some_and(|data| {
            let memory = HGLOBAL(data.0);
            let at = GlobalLock(memory).cast::<u32>();
            let is = !at.is_null() && GlobalSize(memory) >= 4 && at.read_unaligned() & MOVE != 0;
            let _ = GlobalUnlock(memory);
            is
        });
        Ok(Held { paths, cut, number })
    }
}

/// Вырезанное вставляется один раз.
#[tauri::command(async)]
pub fn fx_forget() -> Result<(), String> {
    let _open = Open::new()?;
    unsafe { EmptyClipboard() }.map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_laid_out_as_windows_wants_it() {
        let bytes = packed(&["C:\\а".into(), "D:\\b".into()]);
        assert_eq!(bytes[..4], 20u32.to_le_bytes());
        assert_eq!(bytes[16], 1);
        let wide: Vec<u16> = bytes[20..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(String::from_utf16(&wide).unwrap(), "C:\\а\0D:\\b\0\0");
    }

    /// Отдельно от остальных: у процесса становится свой буфер обмена, чтобы не тронуть
    /// настоящий. `cargo test -- --ignored files_go_through`
    #[test]
    #[ignore]
    fn files_go_through_the_clipboard_both_ways() {
        use windows::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};
        const WINSTA_ALL_ACCESS: u32 = 0x37F;
        unsafe {
            let own = CreateWindowStationW(None, 0, WINSTA_ALL_ACCESS, None).unwrap();
            SetProcessWindowStation(own).unwrap();
        }
        let held = || fx_held().map(|h| (h.paths, h.cut)).unwrap();
        let none = || (Vec::new(), false);
        assert_eq!(held(), none(), "буфер и правда свой");
        let paths: Vec<PathBuf> = vec!["C:\\Папка\\ёж.txt".into(), "D:\\b c".into()];
        for cut in [true, false] {
            fx_copy(paths.iter().map(|p| p.display().to_string()).collect(), cut).unwrap();
            let before = fx_held().unwrap().number;
            assert_eq!(held(), (paths.clone(), cut));
            assert_eq!(fx_held().unwrap().number, before, "чтение номер не меняет");
        }
        // Чужая программа читает то же самое, а положенное ею читаем мы.
        let mut other = arboard::Clipboard::new().unwrap();
        assert_eq!(other.get().file_list().unwrap(), paths);
        fx_forget().unwrap();
        assert_eq!(held(), none());
        let file = std::env::temp_dir().canonicalize().unwrap();
        other.set().file_list(&[&file]).unwrap();
        assert_eq!(fx_held().unwrap().paths.len(), 1);
    }
}
