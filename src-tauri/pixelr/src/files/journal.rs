// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! What has changed on a drive since a moment, from the journal Windows keeps
//! of it: so the search needs to look only into the folders where names came
//! or went. This much of it can be read without administrator's rights: not
//! the names, but the folders they are in. (How to ask for it was learned from
//! RustyFiles, MIT.)

use std::collections::HashSet;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1, USN_JOURNAL_DATA_V0, USN_REASON_DATA_EXTEND, USN_REASON_DATA_OVERWRITE, USN_REASON_DATA_TRUNCATION, USN_REASON_FILE_CREATE,
    USN_REASON_FILE_DELETE, USN_REASON_HARD_LINK_CHANGE, USN_REASON_RENAME_NEW_NAME, USN_REASON_RENAME_OLD_NAME, USN_RECORD_V2,
};
use windows::core::HSTRING;

/// A moment in a drive's journal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mark {
    /// Another one when the journal was begun anew.
    pub journal: u64,
    pub next: i64,
}

/// Why nobody knows what has changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    /// It is too long ago, or too much has changed since.
    Lost,
    /// This drive keeps no journal, or doesn't show it.
    None,
}

/// More changed folders than this: reading all of the drive is less work.
const MOST: usize = 100_000;

/// Closed when dropped.
pub struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open(path: &Path) -> Option<Handle> {
    open_so(path, FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
}

/// A link itself, not what it leads to.
fn open_so(path: &Path, access: u32, share: FILE_SHARE_MODE) -> Option<Handle> {
    let name = super::folder::long(path);
    unsafe { CreateFileW(&HSTRING::from(name.as_path()), access, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, None) }.ok().map(Handle)
}

/// The number by which the journal calls a folder.
pub fn id_of(folder: &Path) -> Option<u64> {
    id(&open(folder)?)
}

/// Keeps a folder where it is, if it still is the one with this number: as long
/// as it is held it can't be renamed, moved or deleted.
pub fn hold(folder: &Path, number: u64) -> Option<Handle> {
    // Only one that may read it counts among those who share.
    let h = open_so(folder, FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE)?;
    (id(&h) == Some(number)).then_some(h)
}

fn id(h: &Handle) -> Option<u64> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(h.0, &mut info) }.ok()?;
    Some(u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow))
}

fn ask(h: &Handle) -> Option<USN_JOURNAL_DATA_V0> {
    let mut data = USN_JOURNAL_DATA_V0::default();
    let mut got = 0;
    unsafe { DeviceIoControl(h.0, FSCTL_QUERY_USN_JOURNAL, None, 0, Some((&raw mut data).cast()), size_of_val(&data) as u32, Some(&mut got), None) }.ok()?;
    Some(data)
}

/// Where the journal of the drive `folder` is on stands now.
pub fn now(folder: &Path) -> Option<Mark> {
    let data = ask(&open(folder)?)?;
    Some(Mark { journal: data.UsnJournalID, next: data.NextUsn })
}

/// The folders in which names came, went or changed since `from`, or files
/// were written, and the moment up to which that is so.
pub fn changed(folder: &Path, from: Mark) -> Result<(HashSet<u64>, Mark), Gap> {
    let h = open(folder).ok_or(Gap::None)?;
    let data = ask(&h).ok_or(Gap::None)?;
    if data.UsnJournalID != from.journal || !(data.FirstUsn..=data.NextUsn).contains(&from.next) {
        return Err(Gap::Lost);
    }
    let reasons = USN_REASON_FILE_CREATE | USN_REASON_FILE_DELETE | USN_REASON_RENAME_OLD_NAME | USN_REASON_RENAME_NEW_NAME | USN_REASON_HARD_LINK_CHANGE | USN_REASON_DATA_EXTEND | USN_REASON_DATA_OVERWRITE | USN_REASON_DATA_TRUNCATION;
    let mut wanted = READ_USN_JOURNAL_DATA_V1 { StartUsn: from.next, ReasonMask: reasons, UsnJournalID: from.journal, MinMajorVersion: 2, MaxMajorVersion: 2, ..Default::default() };
    // u64 keeps the records where they belong.
    let mut buf = vec![0u64; 16 * 1024];
    let mut folders = HashSet::new();
    while wanted.StartUsn < data.NextUsn {
        let mut got = 0;
        let input = (&raw const wanted).cast();
        let read = unsafe { DeviceIoControl(h.0, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, Some(input), size_of_val(&wanted) as u32, Some(buf.as_mut_ptr().cast()), (buf.len() * 8) as u32, Some(&mut got), None) };
        if read.is_err() {
            // The oldest part may have been dropped just now.
            let kept = ask(&h).is_some_and(|d| d.UsnJournalID == from.journal && d.FirstUsn <= wanted.StartUsn);
            return Err(if kept { Gap::None } else { Gap::Lost });
        }
        // First where to go on, then the records.
        let next = buf[0] as i64;
        let mut at = 8;
        while at + size_of::<USN_RECORD_V2>() <= got as usize {
            // SAFETY: Windows filled this much of `buf` with records, each
            // telling how long it is; the check keeps the whole head inside.
            let record = unsafe { buf.as_ptr().cast::<u8>().add(at).cast::<USN_RECORD_V2>().read_unaligned() };
            if record.RecordLength == 0 {
                break;
            }
            if record.MajorVersion == 2 {
                folders.insert(record.ParentFileReferenceNumber);
            }
            at += record.RecordLength as usize;
        }
        if folders.len() > MOST {
            return Err(Gap::Lost);
        }
        if next <= wanted.StartUsn {
            break;
        }
        wanted.StartUsn = next;
    }
    Ok((folders, Mark { next: wanted.StartUsn.max(from.next), ..from }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_folder_in_which_a_name_came_or_went_is_told() {
        let dir = TestDir::new("journal");
        let (a, b) = (dir.0.join("a"), dir.0.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("kept.txt"), "x").unwrap();
        let start = now(&dir.0).expect("this drive keeps a journal");
        std::fs::write(a.join("new.txt"), "x").unwrap();
        let (folders, next) = changed(&dir.0, start).unwrap();
        assert!(folders.contains(&id_of(&a).unwrap()) && !folders.contains(&id_of(&b).unwrap()));
        assert!(next.next > start.next && next.journal == start.journal);
        std::fs::write(b.join("kept.txt"), "xyz").unwrap();
        let (folders, next) = changed(&dir.0, next).unwrap();
        assert!(folders.contains(&id_of(&b).unwrap()) && !folders.contains(&id_of(&a).unwrap()), "it has another size now");
        std::fs::remove_file(b.join("kept.txt")).unwrap();
        let (folders, _) = changed(&dir.0, next).unwrap();
        assert!(folders.contains(&id_of(&b).unwrap()) && !folders.contains(&id_of(&a).unwrap()));
    }

    #[test]
    fn what_cant_be_known_is_said() {
        let dir = TestDir::new("journal-lost");
        let start = now(&dir.0).unwrap();
        assert_eq!(changed(&dir.0, Mark { journal: start.journal ^ 1, ..start }), Err(Gap::Lost), "another journal");
        assert_eq!(changed(&dir.0, Mark { next: -1, ..start }), Err(Gap::Lost), "too long ago");
        assert_eq!((changed(&dir.0.join("none"), start), now(&dir.0.join("none"))), (Err(Gap::None), None));
    }
}
