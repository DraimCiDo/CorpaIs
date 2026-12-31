// Части PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.

//! Чем занят компьютер: процессы, железо, автозагрузка, службы, задания,
//! соединения и кто держит файл. И сами файлы (`files`). Окон здесь нет: их рисует CorpaIs.
#![cfg(windows)]

pub mod about;
pub mod calc;
pub mod details;
pub mod disks;
pub mod endtask;
pub mod files;
pub mod holding;
pub mod leaks;
pub mod parts;
pub mod sampler;
pub mod services;
pub mod signed;
pub mod sockets;
pub mod startup;
pub mod sys;
pub mod tasks;
pub mod threads;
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

#[cfg(test)]
mod kept {
    use std::path::PathBuf;

    /// A folder for one test, gone afterwards.
    pub struct TestDir(pub PathBuf);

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

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
