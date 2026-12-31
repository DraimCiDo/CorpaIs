// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What went over the network in the last 30 days. Windows keeps this by
//! itself, for every app, so it is there from the first day on.

use std::collections::HashMap;

use windows::Foundation::DateTime;
use windows::Networking::Connectivity::{ConnectionProfile, DataUsageGranularity, NetworkInformation, NetworkUsageStates};

use super::calc::plain_name;
use super::sys;
use super::usage::{AppUse, DAYS};

const DAY_MS: i64 = 86_400_000;

/// What one app sent and received.
#[derive(Clone, PartialEq, Debug)]
pub struct AppNet {
    /// Its program's path in small letters, or its package's name.
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Past {
    pub apps: Vec<AppNet>,
    /// All apps, on each of the last `DAYS`, oldest first.
    pub days: Vec<u64>,
}

/// `\device\harddiskvolume3\x.exe` as `c:\x.exe`, in small letters.
fn with_letter(id: &str, drives: &[(String, String)]) -> String {
    let id = id.to_lowercase();
    let on = |device: &str| id.strip_prefix(device).filter(|rest| rest.starts_with('\\'));
    drives.iter().find_map(|(device, letter)| on(device).map(|rest| format!("{letter}{rest}"))).unwrap_or(id)
}

/// The package a program from the Store belongs to, by its path: the folder
/// `Name_1.2.3.0_x64__hash` is of the package `name_hash`.
fn package_of(path: &str) -> Option<String> {
    let path = path.to_lowercase();
    let folder = path.split_once(r"\windowsapps\")?.1.split('\\').next()?;
    let (name, hash) = (folder.split('_').next()?, folder.rsplit_once("__")?.1);
    Some(format!("{name}_{hash}"))
}

/// Whose of those counted here each of these is: by its program, or by the package that is in.
pub fn owners(used: &[AppUse], net: &[AppNet]) -> Vec<Option<String>> {
    let of_package = |id: &str| used.iter().filter(|a| package_of(&a.key).as_deref() == Some(id)).max_by_key(|a| a.used.cpu_ms);
    net.iter().map(|n| used.iter().find(|a| a.key == n.id).or_else(|| of_package(&n.id)).map(|a| a.key.clone())).collect()
}

/// Asks Windows, connection by connection. `news` gets the one in use after a
/// second or two, and all of them at the end: every network this PC ever knew
/// is asked about. Never on the window's thread.
pub fn ask(now_ms: i64, offset_ms: i64, news: impl Fn(Past)) {
    // From the midnight that starts the first day.
    let midnight = (now_ms + offset_ms).div_euclid(DAY_MS) * DAY_MS - offset_ms;
    let (from, to) = (time(midnight - (DAYS - 1) * DAY_MS), time(now_ms));
    let drives = sys::drives();
    let mut sum = Past { apps: Vec::new(), days: vec![0; DAYS as usize] };
    for (i, profile) in connections().iter().enumerate() {
        let apps = apps_of(profile, from, to, &drives);
        // Its days take seconds: not for a network nobody used.
        let days = if apps.is_empty() { Vec::new() } else { by_day(profile, from, to).unwrap_or_default() };
        sum = sum.with(apps, &days);
        if i == 0 {
            news(sum.clone());
        }
    }
    news(sum);
}

/// What every app sent and received on one of the last `DAYS`, counted from the
/// oldest. `news` gets what went over the network in use, and then everything.
/// Never on the window's thread.
pub fn on_day(day: usize, now_ms: i64, offset_ms: i64, news: impl Fn(Vec<AppNet>)) {
    let midnight = (now_ms + offset_ms).div_euclid(DAY_MS) * DAY_MS - offset_ms;
    let from = midnight - (DAYS - 1 - day as i64) * DAY_MS;
    let (from, to) = (time(from), time((from + DAY_MS).min(now_ms)));
    let (drives, all) = (sys::drives(), connections());
    let Some((first, others)) = all.split_first() else { return news(Vec::new()) };
    let sum = Past::default().with(apps_of(first, from, to, &drives), &[]);
    news(sum.apps.clone());
    // Windows takes its time for each, and there can be dozens.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rest: Vec<Vec<AppNet>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..others.len().min(AT_ONCE))
            .map(|_| s.spawn(|| std::iter::from_fn(|| others.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).map(|c| apps_of(c, from, to, &drives))).flatten().collect::<Vec<_>>()))
            .collect();
        workers.into_iter().map(|w| w.join().unwrap_or_default()).collect()
    });
    news(rest.into_iter().fold(sum, |sum, apps| sum.with(apps, &[])).apps);
}

/// So many networks are asked about side by side.
const AT_ONCE: usize = 16;

/// Every network this PC knows, the one in use first.
fn connections() -> Vec<ConnectionProfile> {
    let mut all: Vec<ConnectionProfile> = NetworkInformation::GetConnectionProfiles().map(|all| all.into_iter().collect()).unwrap_or_default();
    all.sort_by_key(|p| std::cmp::Reverse(p.GetNetworkConnectivityLevel().map_or(0, |l| l.0)));
    all
}

fn apps_of(p: &ConnectionProfile, from: DateTime, to: DateTime, drives: &[(String, String)]) -> Vec<AppNet> {
    let all = by_app(p, from, to).unwrap_or_default();
    all.into_iter()
        .map(|(id, name, bytes)| {
            let id = with_letter(&id, drives);
            AppNet { name: named(&id, &name), id, bytes }
        })
        .collect()
}

impl Past {
    /// With another connection's figures.
    fn with(&self, apps: impl IntoIterator<Item = AppNet>, days: &[u64]) -> Past {
        let mut by_id: HashMap<String, AppNet> = self.apps.iter().map(|a| (a.id.clone(), a.clone())).collect();
        for a in apps {
            by_id.entry(a.id.clone()).and_modify(|had| had.bytes += a.bytes).or_insert(a);
        }
        let days = self.days.iter().enumerate().map(|(i, d)| d + days.get(i).copied().unwrap_or(0)).collect();
        Past { apps: by_id.into_values().collect(), days }
    }

    /// What Windows counted without knowing whose it was.
    pub fn unknown(&self) -> u64 {
        self.days.iter().sum::<u64>().saturating_sub(self.apps.iter().map(|a| a.bytes).sum())
    }
}

fn time(ms: i64) -> DateTime {
    DateTime { universal_time: (ms + 11_644_473_600_000) * 10_000 }
}

fn by_app(p: &ConnectionProfile, from: DateTime, to: DateTime) -> windows::core::Result<Vec<(String, String, u64)>> {
    let all = p.GetAttributedNetworkUsageAsync(from, to, NetworkUsageStates::default())?.join()?;
    all.into_iter()
        .map(|a| Ok((a.AttributionId()?.to_string_lossy(), a.AttributionName()?.to_string_lossy(), a.BytesReceived()? + a.BytesSent()?)))
        .collect()
}

fn by_day(p: &ConnectionProfile, from: DateTime, to: DateTime) -> windows::core::Result<Vec<u64>> {
    let all = p.GetNetworkUsageAsync(from, to, DataUsageGranularity::PerDay, NetworkUsageStates::default())?.join()?;
    all.into_iter().map(|d| Ok(d.BytesReceived()? + d.BytesSent()?)).collect()
}

/// The name people know an app by.
fn named(id: &str, given: &str) -> String {
    let file = || plain_name(id.rsplit('\\').next().unwrap_or(id));
    let own = id.contains(":\\").then(|| sys::file_description(id)).flatten();
    own.unwrap_or_else(|| if given.is_empty() || given.contains('\\') { file() } else { given.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Used;

    fn app(key: &str, name: &str, cpu_ms: u64) -> AppUse {
        AppUse { key: key.into(), name: name.into(), used: Used { cpu_ms, io: 0 } }
    }

    fn net(id: &str, name: &str, bytes: u64) -> AppNet {
        AppNet { id: id.into(), name: name.into(), bytes }
    }

    #[test]
    fn a_device_is_written_as_its_drive() {
        let drives = [(r"\device\harddiskvolume3".to_string(), "c:".to_string()), (r"\device\harddiskvolume31".to_string(), "e:".to_string())];
        assert_eq!(with_letter(r"\Device\HarddiskVolume3\Apps\A.exe", &drives), r"c:\apps\a.exe");
        assert_eq!(with_letter(r"\device\harddiskvolume31\b.exe", &drives), r"e:\b.exe", "not taken for volume 3");
        assert_eq!(with_letter("Some.Package_8wekyb3d8bbwe", &drives), "some.package_8wekyb3d8bbwe");
    }

    #[test]
    fn a_store_apps_path_names_its_package() {
        assert_eq!(package_of(r"c:\program files\windowsapps\Microsoft.Photos_2026.1.2.0_x64__8wekyb3d8bbwe\photos.exe").as_deref(), Some("microsoft.photos_8wekyb3d8bbwe"));
        assert_eq!(package_of(r"c:\program files\chrome\chrome.exe"), None);
        assert_eq!(package_of(r"c:\windowsapps\odd\a.exe"), None);
    }

    #[test]
    fn what_windows_counted_finds_its_app() {
        let photos = r"c:\program files\windowsapps\microsoft.photos_1.0_x64__8wekyb3d8bbwe\photos.exe";
        let of = |exe: &str| format!(r"c:\windowsapps\a.b_1.0_x64__hash\{exe}");
        let used = [app(r"c:\chrome.exe", "Chrome", 500), app(photos, "Photos", 70), app(&of("small.exe"), "Helper", 1), app(&of("big.exe"), "Main", 100)];
        let found = owners(&used, &[net(r"c:\chrome.exe", "Google Chrome", 1000), net("microsoft.photos_8wekyb3d8bbwe", "Photos", 20), net("a.b_hash", "AB", 40), net(r"c:\gone.exe", "Gone", 5)]);
        assert_eq!(found, [Some(r"c:\chrome.exe".into()), Some(photos.into()), Some(of("big.exe")), None], "of two programs the one that does the most");
    }

    #[test]
    fn connections_are_added_up_and_what_is_left_over_is_known() {
        let p = Past { apps: vec![net("a", "A", 10)], days: vec![0, 15] }.with([net("a", "A", 5), net("b", "B", 1)].into_iter(), &[2, 4]);
        let mut apps: Vec<(String, u64)> = p.apps.iter().map(|a| (a.name.clone(), a.bytes)).collect();
        apps.sort();
        assert_eq!((apps, p.days.clone()), (vec![("A".into(), 15), ("B".into(), 1)], vec![2, 19]));
        assert_eq!(p.unknown(), 5);
        assert_eq!(Past { days: vec![0], ..p }.unknown(), 0, "never less than nothing");
    }

    /// The same for single days.
    #[test]
    #[ignore]
    fn live_network_of_a_day() {
        for day in [29, 28] {
            let t = std::time::Instant::now();
            on_day(day, crate::tally::now_ms(), crate::tally::offset_ms(), |apps| {
                println!("day {day}: {} apps, {} MB; {} ms", apps.len(), apps.iter().map(|a| a.bytes).sum::<u64>() >> 20, t.elapsed().as_millis());
            });
        }
    }

    /// Reads this PC's own figures and prints only how many there are:
    /// cargo test live_network -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_network() {
        let t = std::time::Instant::now();
        ask(crate::tally::now_ms(), crate::tally::offset_ms(), |p| {
            let (sum, days): (u64, u64) = (p.apps.iter().map(|a| a.bytes).sum(), p.days.iter().sum());
            println!("{} apps, {} GB; by day {} GB on {} days; unknown {} GB; {} ms", p.apps.len(), sum >> 30, days >> 30, p.days.iter().filter(|d| **d > 0).count(), p.unknown() >> 30, t.elapsed().as_millis());
            assert_eq!(p.days.len(), DAYS as usize);
        });
    }
}
