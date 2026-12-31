// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Notices when something in a folder changes, so the explorer shows it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::HSTRING;

/// Watches until it is dropped.
pub struct Watch(Arc<AtomicBool>);

/// How often it looks whether it was dropped.
const LOOK_MS: u32 = 500;
/// Many changes at once are told of together.
const TOGETHER: Duration = Duration::from_millis(200);

impl Watch {
    /// None: this folder can't be watched, as some network drives can't.
    pub fn start(dir: PathBuf, changed: impl Fn(PathBuf) + Send + 'static) -> Option<Watch> {
        Watch::of(dir, false, changed)
    }

    /// The same for the folder and all that is below it.
    pub fn start_deep(dir: PathBuf, changed: impl Fn(PathBuf) + Send + 'static) -> Option<Watch> {
        Watch::of(dir, true, changed)
    }

    fn of(dir: PathBuf, deep: bool, changed: impl Fn(PathBuf) + Send + 'static) -> Option<Watch> {
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let handle = unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir.as_path()), deep, what) }.ok()?.0 as usize;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let spawned = std::thread::Builder::new().name("watch".into()).spawn(move || unsafe {
            let handle = windows::Win32::Foundation::HANDLE(handle as *mut _);
            while !stopped.load(Ordering::Relaxed) {
                if WaitForSingleObject(handle, LOOK_MS) == WAIT_OBJECT_0 && !stopped.load(Ordering::Relaxed) {
                    std::thread::sleep(TOGETHER);
                    if FindNextChangeNotification(handle).is_err() {
                        break;
                    }
                    changed(dir.clone());
                }
            }
            let _ = FindCloseChangeNotification(handle);
        });
        spawned.ok().map(|_| Watch(stop))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_new_file_is_noticed_and_nothing_after_it_was_dropped() {
        let dir = TestDir::new("watch");
        let (tell, told) = std::sync::mpsc::channel();
        let watch = Watch::start(dir.0.clone(), move |d| drop(tell.send(d))).unwrap();
        std::fs::write(dir.0.join("new.txt"), "x").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(dir.0.clone()));
        drop(watch);
        // The thread lets go of its sender when it ends.
        while told.recv_timeout(Duration::from_secs(10)).is_ok() {}
        assert!(Watch::start(dir.0.join("not there"), |_| {}).is_none());
    }
}
