// Части PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Файлы: чтение папок, поиск по дискам, изменения с отменой, корзина и архивы.

pub mod archive;
pub mod away;
pub mod bin;
pub mod copy;
pub mod erase;
pub mod folder;
pub mod foreign;
pub mod half;
pub mod index;
pub mod journal;
pub mod kinds;
pub mod map;
pub mod ops;
pub mod order;
pub mod query;
pub mod rename;
pub mod same;
pub mod server;
pub mod sftp;
pub mod shell;
pub mod sizes;
pub mod squeeze;
pub mod sync;
pub mod tags;
pub mod unfinished;
pub mod watch;

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Not a path of a file but a name of the shell's, or a computer without a share.
pub fn is_far(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let server = text.strip_prefix(r"\\").map(|s| s.trim_end_matches('\\'));
    text.starts_with("::{") || server.is_some_and(|s| !s.contains('\\'))
}

/// Does `job` with each, several at a time, and answers in their order.
pub fn side_by_side<T: Sync, R: Send>(all: &[T], threads: usize, job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(all.len()));
    let work = || {
        while let Some((i, one)) = all.iter().enumerate().nth(next.fetch_add(1, Ordering::Relaxed)) {
            let r = job(one);
            if let Ok(mut done) = done.lock() {
                done.push((i, r));
            }
        }
    };
    std::thread::scope(|s| (0..threads.min(all.len())).for_each(|_| drop(s.spawn(work))));
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}
