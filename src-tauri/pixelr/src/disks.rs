// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! The drives in this PC and how they are: worn, warm, or about to fail. Asked
//! without administrator rights; what a drive doesn't tell is left out.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, GetDriveTypeW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::GetDevicePowerState;
use windows::core::{BOOL, HSTRING};


/// What a drive says about its warmth.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct DriveHeat {
    pub number: u32,
    pub celsius: Option<f32>,
    /// The warmest of its further sensors.
    pub spot: Option<f32>,
    /// From here on it slows itself down.
    pub limit: Option<f32>,
}
use super::words;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Disk {
    pub number: u32,
    pub name: String,
    pub kind: &'static str,
    pub size: u64,
    /// The drive letters on it.
    pub letters: String,
    pub health: Option<Health>,
    /// Windows was told by the drive that it is about to fail.
    pub failing: bool,
}

/// What a drive says about itself. An older one (SATA) doesn't tell all of it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Health {
    /// What is left of the life it was made for, in percent.
    pub left: Option<u8>,
    pub celsius: Option<i32>,
    /// Its own count. An NVMe drive may leave out the time it slept.
    pub hours: Option<u64>,
    pub written: Option<u64>,
    /// Times the power went away without a warning.
    pub cut_off: Option<u64>,
    pub errors: u64,
    /// Places on it that can't be used any more, or can't be read.
    pub bad: u64,
}

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Device {
    /// Only to be asked: neither read nor written.
    fn open(name: &str) -> Option<Device> {
        unsafe { CreateFileW(&HSTRING::from(name), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) }.ok().map(Device)
    }

    fn ask(&self, code: u32, question: &[u32], room: usize) -> Option<Vec<u8>> {
        // u64, so numbers in the answer lie where they should.
        let mut out = vec![0u64; room.div_ceil(8)];
        let mut got = 0u32;
        let q = (!question.is_empty()).then_some(question.as_ptr().cast::<c_void>());
        unsafe { DeviceIoControl(self.0, code, q, size_of_val(question) as u32, Some(out.as_mut_ptr().cast()), (out.len() * 8) as u32, Some(&mut got), None) }.ok()?;
        let all: Vec<u8> = out.iter().flat_map(|v| v.to_ne_bytes()).collect();
        Some(all[..(got as usize).min(all.len())].to_vec())
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

const QUERY_PROPERTY: u32 = 0x002D_1400;
const PREDICT_FAILURE: u32 = 0x002D_1100;
const GEOMETRY: u32 = 0x0007_00A0;
const EXTENTS: u32 = 0x0056_0000;

/// The health page of an NVMe drive (its specification calls it log page 2).
fn health(page: &[u8]) -> Option<Health> {
    /// Data is counted in thousands of 512 bytes.
    const UNIT: u64 = 512_000;
    if page.len() < 176 || page.iter().all(|b| *b == 0) {
        return None;
    }
    let kelvin = i32::from(u16::from_le_bytes([page[1], page[2]]));
    Some(Health {
        left: Some(100u8.saturating_sub(page[5])),
        celsius: (200..400).contains(&kelvin).then_some(kelvin - 273),
        written: Some(u64_at(page, 48)?.saturating_mul(UNIT)),
        hours: Some(u64_at(page, 128)?),
        cut_off: Some(u64_at(page, 144)?),
        errors: u64_at(page, 160)?,
        bad: 0,
    })
}

/// What a drive on the older kind of connection says (SMART): up to 30 values with
/// a number each. Every maker has some of their own, so only those are taken that
/// mean the same everywhere. `is_ssd`: it wears out by being written to.
fn smart(page: &[u8], is_ssd: bool) -> Option<Health> {
    const FIRST: usize = 2;
    const EACH: usize = 12;
    const MOST: usize = 30;
    /// Nobody has a drive that was on for 50 years: then it counts something else.
    const MOST_HOURS: u64 = 50 * 365 * 24;
    let values: Vec<&[u8]> = page.get(FIRST..FIRST + MOST * EACH)?.chunks_exact(EACH).filter(|v| v[0] != 0).collect();
    let of = |id: u8| values.iter().find(|v| v[0] == id);
    // Its first four bytes: some makers keep something else in the last two.
    let raw = |id: u8| of(id).map(|v| u64::from(u32::from_le_bytes([v[5], v[6], v[7], v[8]])));
    // Every drive has the hours. Without them these aren't such values.
    let hours = raw(9)?;
    // How worn it is goes from 100 down to 0, under another number for each maker.
    let left = [231, 233, 202, 177, 173].into_iter().find_map(of).map(|v| v[3]).filter(|n| is_ssd && (1..=100).contains(n));
    Some(Health {
        left,
        celsius: [194, 190].into_iter().find_map(raw).map(|c| (c & 0xFF) as i32).filter(|c| (1..=125).contains(c)),
        hours: Some(hours).filter(|h| *h <= MOST_HOURS),
        written: None,
        cut_off: [174, 192].into_iter().find_map(raw),
        errors: 0,
        // Taken out of use, waiting for that, and unreadable.
        bad: [5, 197, 198].into_iter().filter_map(raw).fold(0, u64::max),
    })
}

/// What a drive's own temperatures are, from STORAGE_TEMPERATURE_DATA_DESCRIPTOR:
/// the first is the whole drive's, the others are places in it.
fn heat_of(number: u32, b: &[u8]) -> Option<DriveHeat> {
    const FIRST: usize = 24;
    const EACH: usize = 16;
    let i16_at = |at: usize| Some(i16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
    let real = |c: &i16| (1..=125).contains(c);
    let n = usize::from(i16_at(12)? as u16);
    let all: Vec<(i16, i16)> = (0..n).filter_map(|i| Some((i16_at(FIRST + i * EACH)?, i16_at(FIRST + i * EACH + 2)?))).filter(|s| real(&s.1)).collect();
    let whole = all.iter().find(|s| s.0 == 0).map(|s| f32::from(s.1))?;
    let spot = all.iter().filter(|s| s.0 != 0).map(|s| f32::from(s.1)).reduce(f32::max);
    let limit = [i16_at(10)?, i16_at(8)?].into_iter().find(real).map(f32::from);
    Some(DriveHeat { number, celsius: Some(whole), spot, limit })
}

/// How warm these drives are. One that has stopped turning isn't woken.
pub fn heat(numbers: &[u32]) -> Vec<DriveHeat> {
    const TEMPERATURE: u32 = 52;
    numbers
        .iter()
        .filter_map(|&n| {
            let d = Device::open(&format!(r"\\.\PhysicalDrive{n}"))?;
            let mut on = BOOL(1);
            if unsafe { GetDevicePowerState(d.0, &mut on) }.as_bool() && !on.as_bool() {
                return Some(DriveHeat { number: n, ..DriveHeat::default() });
            }
            let told = d.ask(QUERY_PROPERTY, &[TEMPERATURE, 0, 0], 1024).and_then(|b| heat_of(n, &b));
            told.or_else(|| {
                let c = disk(n, String::new())?.health?.celsius?;
                Some(DriveHeat { number: n, celsius: Some(c as f32), ..DriveHeat::default() })
            })
        })
        .collect()
}

/// Whether the drive `path` is on is built in and has no moving parts, so it
/// does many things at once well.
pub fn is_quick(path: &Path) -> bool {
    const FIXED: u32 = 3;
    let text = path.to_string_lossy();
    let Some(letter) = text.trim_start_matches(r"\\?\").get(..2).filter(|l| l.ends_with(':')) else { return false };
    let fixed = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}\\"))) } == FIXED;
    // Whether it has to move something to get to another place.
    let seeks = Device::open(&format!(r"\\.\{letter}")).and_then(|d| d.ask(QUERY_PROPERTY, &[7, 0, 0], 16)).and_then(|b| b.get(8).copied());
    fixed && seeks == Some(0)
}

/// Whether the drive `path` is on stays in the PC: not one that is plugged in
/// from outside, a card, or one of another computer.
pub fn is_built_in(path: &Path) -> bool {
    const FIXED: u32 = 3;
    // How it is connected: USB, FireWire, SD and MMC.
    const OUTSIDE: [u32; 4] = [7, 4, 12, 13];
    let text = path.to_string_lossy();
    let Some(letter) = text.trim_start_matches(r"\\?\").get(..2).filter(|l| l.ends_with(':')) else { return false };
    let fixed = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}\\"))) } == FIXED;
    let way = Device::open(&format!(r"\\.\{letter}")).and_then(|d| d.ask(QUERY_PROPERTY, &[0, 0, 0], 1024)).and_then(|b| u32_at(&b, 28));
    fixed && way.is_some_and(|w| !OUTSIDE.contains(&w))
}

fn disk(number: u32, letters: String) -> Option<Disk> {
    let d = Device::open(&format!(r"\\.\PhysicalDrive{number}"))?;
    let about = d.ask(QUERY_PROPERTY, &[0, 0, 0], 1024)?;
    let text = |at: usize| {
        let from = u32_at(&about, at).filter(|o| *o > 0)? as usize;
        let bytes: Vec<u8> = about.get(from..)?.iter().copied().take_while(|b| *b != 0).collect();
        Some(String::from_utf8_lossy(&bytes).trim().to_string())
    };
    let name = [text(12), text(16)].into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    // How it is connected. Behind Intel's driver for several drives an NVMe one says that it is one of those.
    const USB: u32 = 7;
    const SEVERAL: u32 = 8;
    const NVME: u32 = 17;
    let way = u32_at(&about, 28).unwrap_or(0);
    let turns = d.ask(QUERY_PROPERTY, &[7, 0, 0], 16).and_then(|b| b.get(8).copied());
    // Device property 50, NVMe (3), a log page (2), number 2, 512 bytes behind 40.
    let page = [NVME, SEVERAL].contains(&way).then(|| d.ask(QUERY_PROPERTY, &[50, 0, 3, 2, 2, 0, 40, 512, 0, 0, 0, 0], 8 + 40 + 512)).flatten();
    let own = page.as_deref().and_then(|p| p.get(48..)).and_then(health);
    // Windows asks the others itself, for everybody: first whether it is about to fail, then all it says.
    let told = d.ask(PREDICT_FAILURE, &[], 516);
    let health = own.or_else(|| smart(told.as_deref()?.get(4..)?, turns == Some(0)));
    Some(Disk {
        number,
        name: if name.is_empty() { crate::trf!("Диск {number}", "Disk {number}") } else { name },
        kind: match (way == USB, way == NVME || own.is_some(), turns) {
            (true, ..) => "USB",
            (_, true, _) => "NVMe SSD",
            (.., Some(0)) => "SSD",
            (.., Some(_)) => crate::i18n::tr("Жёсткий диск", "Hard disk drive"),
            _ => "",
        },
        size: d.ask(GEOMETRY, &[], 256).and_then(|g| u64_at(&g, 24)).unwrap_or(0),
        letters,
        failing: page.as_deref().and_then(|p| p.get(48)).is_some_and(|w| *w != 0) || told.as_deref().and_then(|b| u32_at(b, 0)).is_some_and(|v| v != 0),
        health,
    })
}

pub fn all() -> Vec<Disk> {
    const MOST: u32 = 32;
    let on: Vec<(u32, String)> = (b'A'..=b'Z')
        .filter_map(|l| {
            let letter = format!("{}:", l as char);
            let extents = Device::open(&format!(r"\\.\{letter}"))?.ask(EXTENTS, &[], 256)?;
            Some((u32_at(&extents, 8)?, letter))
        })
        .collect();
    (0..MOST).filter_map(|n| disk(n, on.iter().filter(|(d, _)| *d == n).map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(" "))).collect()
}

impl Disk {
    /// How it is, in a word or two.
    pub fn state(&self) -> String {
        match (self.failing, self.health) {
            (true, _) => crate::i18n::tr("Скоро откажет: скопируйте файлы", "Failure predicted: back up your files").into(),
            (_, Some(h)) if h.bad > 0 => words::count_local(h.bad, "сбойный сектор", "сбойных сектора", "сбойных секторов", "bad sector", "bad sectors"),
            (_, Some(Health { left: Some(left), .. })) => crate::trf!("Ресурс {left} %", "Remaining life {left}%"),
            _ => crate::i18n::tr("Без замечаний", "Healthy").into(),
        }
    }

    /// The rest of what it says.
    pub fn about(&self) -> String {
        const DAY: u64 = 24;
        let h = self.health.unwrap_or_default();
        let hours = h.hours.map(|n| if n >= 2 * DAY { crate::trf!("Работал {n} ч ({} дн.)", "Powered on for {n} h ({} d)", n / DAY) } else { crate::trf!("Работал {n} ч", "Powered on for {n} h") });
        let all: Vec<String> = [
            hours,
            h.written.map(|b| crate::trf!("записано {}", "written {}", words::size(b))),
            h.cut_off.map(|n| crate::trf!("питание пропадало {n} раз", "power loss count: {n}")),
            (h.errors > 0).then(|| words::count_local(h.errors, "ошибка", "ошибки", "ошибок", "error", "errors")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if all.is_empty() { crate::i18n::tr("Диск не сообщает, сколько он работал и насколько изношен", "The disk does not report its powered-on time or wear").into() } else { all.join(" · ") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Vec<u8> {
        let mut p = vec![0u8; 512];
        (p[1], p[2]) = (0x3C, 0x01);
        p[5] = 4;
        p[48..56].copy_from_slice(&2_000_000u64.to_le_bytes());
        p[128..136].copy_from_slice(&1234u64.to_le_bytes());
        p[144..152].copy_from_slice(&7u64.to_le_bytes());
        p
    }

    #[test]
    fn a_health_page_is_read() {
        let h = health(&page()).unwrap();
        assert_eq!((h.left, h.celsius, h.hours, h.cut_off, h.errors, h.written), (Some(96), Some(43), Some(1234), Some(7), 0, Some(1_024_000_000_000)));
        assert_eq!((health(&[0; 512]), health(&page()[..100])), (None, None));
        let mut worn = page();
        worn[5] = 180;
        assert_eq!(health(&worn).unwrap().left, Some(0), "used beyond what it was made for");
    }

    /// Number, how it stands, and its value.
    fn told(all: &[(u8, u8, u64)]) -> Vec<u8> {
        let one = |v: &(u8, u8, u64)| [vec![v.0, 0x32, 0, v.1, v.1], v.2.to_le_bytes()[..6].to_vec(), vec![0]].concat();
        let mut p = [vec![1, 0], all.iter().flat_map(one).collect()].concat();
        p.resize(512, 0);
        p
    }

    #[test]
    fn an_older_drive_says_how_it_is_too() {
        // One that turns: 12,345 hours, 38 °C now (and the coldest and warmest it was above that).
        let disk = smart(&told(&[(1, 100, 0), (5, 100, 0), (9, 86, 12_345), (12, 99, 900), (192, 100, 41), (194, 62, 0x002D_0012_0026), (197, 100, 0), (198, 100, 0)]), false).unwrap();
        assert_eq!(disk, Health { celsius: Some(38), hours: Some(12_345), cut_off: Some(41), ..Health::default() });
        let of = |health| Disk { kind: "Жёсткий диск", health: Some(health), ..Disk::default() };
        assert_eq!((of(disk).state(), of(disk).about()), ("Без замечаний".into(), "Работал 12345 ч (514 дн.) · питание пропадало 41 раз".into()));
        let ssd = [(5, 100, 0), (9, 99, 800), (177, 93, 70), (190, 70, 30), (241, 99, 5_000_000)];
        assert_eq!(smart(&told(&ssd), true), Some(Health { left: Some(93), celsius: Some(30), hours: Some(800), ..Health::default() }));
        assert_eq!(smart(&told(&ssd), false).unwrap().left, None, "one that turns doesn't wear out like that");
        // Places it can't use any more come before all else.
        let bad = smart(&told(&[(5, 90, 16), (9, 99, 800), (197, 100, 3)]), false).unwrap();
        assert_eq!((bad.bad, of(bad).state()), (16, "16 сбойных секторов".into()));
        // Milliseconds in the bytes above the hours; and a count that can't be hours.
        assert_eq!(smart(&told(&[(9, 99, 0x0012_0000_0320)]), true).unwrap().hours, Some(800));
        assert_eq!(smart(&told(&[(9, 99, 4_000_000_000)]), true).unwrap().hours, None);
        // What an NVMe drive or a pendrive leaves in there is nothing.
        assert_eq!((smart(&[0; 512], true), smart(&[0xFF; 512], true), smart(&[1; 40], true)), (None, None, None));
        let silent = Disk { kind: "USB", ..Disk::default() };
        assert_eq!((silent.state(), silent.about()), ("Без замечаний".into(), "Диск не сообщает, сколько он работал и насколько изношен".into()));
    }

    #[test]
    fn a_drives_temperatures_are_read_with_its_limit() {
        let sensor = |i: i16, c: i16| [i.to_le_bytes(), c.to_le_bytes(), [0; 2], [0; 2]].concat().into_iter().chain([0; 8]).collect::<Vec<u8>>();
        let told = |critical: i16, warning: i16, all: &[(i16, i16)]| {
            let head = [vec![24, 0, 0, 0, 72, 0, 0, 0], critical.to_le_bytes().to_vec(), warning.to_le_bytes().to_vec(), (all.len() as u16).to_le_bytes().to_vec(), vec![0; 10]].concat();
            heat_of(3, &head.into_iter().chain(all.iter().flat_map(|s| sensor(s.0, s.1))).collect::<Vec<u8>>())
        };
        assert_eq!(told(85, 81, &[(0, 33), (1, 43), (2, 33)]), Some(DriveHeat { number: 3, celsius: Some(33.0), spot: Some(43.0), limit: Some(81.0) }));
        // What isn't told is -32768.
        assert_eq!(told(85, i16::MIN, &[(0, 40)]), Some(DriveHeat { number: 3, celsius: Some(40.0), spot: None, limit: Some(85.0) }));
        assert_eq!((told(85, 81, &[(0, i16::MIN)]), told(0, 0, &[]), heat_of(3, &[0; 9])), (None, None, None));
    }

    #[test]
    fn a_drive_that_isnt_there_is_not_quick() {
        assert!(!is_quick(Path::new(r"\\server\share\x")) && !is_quick(Path::new("relative")));
        let windows = crate::sys::windows_dir();
        assert_eq!(is_quick(Path::new(&windows)), is_quick(Path::new(&format!(r"\\?\{windows}"))));
        println!("Windows is on a quick drive: {}", is_quick(Path::new(&windows)));
    }

    #[test]
    fn a_failing_drive_says_so_first() {
        let d = Disk { failing: true, health: health(&page()), ..Disk::default() };
        assert!(d.state().contains("скопируйте файлы"));
        assert_eq!(Disk { failing: false, ..d }.state(), "Ресурс 96 %");
    }

    #[test]
    fn this_pcs_own_drives_are_found_with_windows_on_one() {
        let all = all();
        let with_health = all.iter().filter(|d| d.health.is_some()).count();
        println!("{} drives, {with_health} tell their health", all.len());
        let letter = &crate::sys::windows_dir()[..2];
        let system = all.iter().find(|d| d.letters.contains(letter)).expect("Windows is on one of them");
        assert!(system.size > 1 << 30 && !system.name.is_empty());
    }
}
