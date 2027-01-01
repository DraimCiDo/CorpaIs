// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What each part of the Performance page is: caches, memory modules, drive
//! sizes, addresses, drivers. It hardly changes, so it is asked for when the
//! page opens, on a thread. What isn't known is left out.

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::NetworkManagement::IpHelper::{GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, GetPhysicallyInstalledSystemMemory, GetSystemFirmwareTable, RSMB, RelationAll};
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
use windows::core::{HSTRING, PWSTR};

use super::disks;
use super::parts::{CPU, Card, MEMORY, Part};
use super::sys::{self, Machine};
use super::parts::Metric;
use super::words;

#[derive(Clone, PartialEq, Debug)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
    /// Too long to stand beside another.
    pub wide: bool,
}

fn fact(name: &'static str, value: impl Into<String>) -> Fact {
    Fact { name, value: value.into(), wide: false }
}

fn wide(name: &'static str, value: impl Into<String>) -> Fact {
    Fact { wide: true, ..fact(name, value) }
}

pub type About = HashMap<Part, Vec<Fact>>;

pub fn ask(machine: &Machine) -> About {
    let cards = machine.cards.iter().map(|c| (c.part(), card(c)));
    [(CPU, processor(machine)), (MEMORY, memory())].into_iter().chain(disk_facts()).chain(networks()).chain(cards).collect()
}

/// What Windows says about the processor's build.
#[derive(Default, PartialEq, Debug)]
struct Chip {
    sockets: usize,
    /// How many cores of each class, the saving ones first.
    cores: BTreeMap<u8, usize>,
    /// By level.
    caches: [u64; 4],
}

/// Reads its answer: one entry after the other, each with its kind and size.
fn chip(all: &[u8]) -> Chip {
    let four = |at: usize| all.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut at, mut chip) = (0, Chip::default());
    while let (Some(kind), Some(size)) = (four(at), four(at + 4).filter(|s| *s >= 8)) {
        match kind {
            0 => *chip.cores.entry(all.get(at + 9).copied().unwrap_or(0)).or_insert(0) += 1,
            2 => {
                if let (Some(level), Some(bytes)) = (all.get(at + 8).filter(|l| **l < 4), four(at + 12)) {
                    chip.caches[usize::from(*level)] += u64::from(bytes);
                }
            }
            3 => chip.sockets += 1,
            _ => {}
        }
        at += size as usize;
    }
    chip
}

fn cores(by_class: &BTreeMap<u8, usize>) -> String {
    let all: usize = by_class.values().sum();
    match by_class.values().copied().collect::<Vec<_>>()[..] {
        [saving, fast] => crate::trf!("{all} ({fast} быстрых, {saving} экономных)", "{all} ({fast} performance, {saving} efficiency)"),
        _ => all.to_string(),
    }
}

fn processor(m: &Machine) -> Vec<Fact> {
    let mut len = 0u32;
    let mut buf = Vec::new();
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut len);
        buf.resize((len as usize).div_ceil(8), 0u64);
        if GetLogicalProcessorInformationEx(RelationAll, Some(buf.as_mut_ptr().cast()), &mut len).is_err() {
            buf.clear();
        }
    }
    let bytes: Vec<u8> = buf.iter().flat_map(|v| v.to_ne_bytes()).collect();
    let chip = chip(&bytes[..(len as usize).min(bytes.len())]);
    let mut facts = vec![fact(crate::i18n::tr("Базовая частота", "Base frequency"), words::ghz(m.mhz as f32)), fact(crate::i18n::tr("Разъёмы", "Sockets"), chip.sockets.to_string()), fact(crate::i18n::tr("Ядра", "Cores"), cores(&chip.cores)), fact(crate::i18n::tr("Логические ядра", "Logical processors"), m.logical.to_string())];
    facts.push(fact(crate::i18n::tr("Виртуализация", "Virtualization"), if can_virtualize() { crate::i18n::tr("Включена", "Enabled") } else { crate::i18n::tr("Выключена", "Disabled") }));
    for (level, name) in [(1, crate::i18n::tr("Кэш L1", "L1 cache")), (2, crate::i18n::tr("Кэш L2", "L2 cache")), (3, crate::i18n::tr("Кэш L3", "L3 cache"))] {
        if chip.caches[level] > 0 {
            facts.push(fact(name, words::cache(chip.caches[level])));
        }
    }
    facts
}

fn can_virtualize() -> bool {
    // Once Windows itself runs on top of it, the first question is answered with no.
    #[cfg(target_arch = "x86_64")]
    let on_top = std::arch::x86_64::__cpuid(1).ecx >> 31 == 1;
    #[cfg(not(target_arch = "x86_64"))]
    let on_top = false;
    on_top || unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) }.as_bool()
}

#[derive(Clone, PartialEq, Debug)]
struct Module {
    bytes: u64,
    /// Million transfers a second.
    speed: u16,
    form: &'static str,
    kind: &'static str,
    maker: String,
}

/// The memory modules in the firmware's table (SMBIOS, type 17), and how many
/// slots there are.
fn modules(table: &[u8]) -> (Vec<Module>, usize) {
    const DEVICE: u8 = 17;
    const END: u8 = 127;
    let (mut at, mut slots, mut found) = (0, 0, Vec::new());
    while let Some([kind, len]) = table.get(at..at + 2).map(|b| [b[0], b[1]]) {
        let Some(e) = table.get(at..at + len as usize).filter(|_| len >= 4) else { break };
        // Its texts follow, each ended by a zero, and one more at the end.
        let mut end = at + len as usize;
        while table.get(end..end + 2).is_some_and(|b| b != [0, 0]) {
            end += 1;
        }
        let texts: Vec<String> = table[(at + len as usize).min(table.len())..end.min(table.len())].split(|b| *b == 0).map(|t| String::from_utf8_lossy(t).trim().to_string()).collect();
        if kind == DEVICE {
            slots += 1;
            let two = |i: usize| e.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            let four = |i: usize| e.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let bytes = match two(0x0C) {
                0 | 0xFFFF => 0,
                0x7FFF => u64::from(four(0x1C) & 0x7FFF_FFFF) << 20,
                kb if kb & 0x8000 != 0 => u64::from(kb & 0x7FFF) << 10,
                mb => u64::from(mb) << 20,
            };
            if bytes > 0 {
                let speed = Some(two(0x20)).filter(|s| *s > 0).unwrap_or(two(0x15));
                let form = match e.get(0x0E) {
                    Some(0x09) => "DIMM",
                    Some(0x0D) => "SODIMM",
                    Some(0x0B) => crate::i18n::tr("Распаяна", "Soldered"),
                    Some(0x0F) => "FB-DIMM",
                    _ => "",
                };
                let kind = match e.get(0x12) {
                    Some(0x18) => "DDR3",
                    Some(0x1A) => "DDR4",
                    Some(0x1D) => "LPDDR3",
                    Some(0x1E) => "LPDDR4",
                    Some(0x22) => "DDR5",
                    Some(0x23) => "LPDDR5",
                    _ => "",
                };
                let maker = e.get(0x17).and_then(|n| texts.get(usize::from(*n).checked_sub(1)?)).cloned().unwrap_or_default();
                found.push(Module { bytes, speed, form, kind, maker });
            }
        }
        if kind == END {
            break;
        }
        at = end + 2;
    }
    (found, slots)
}

fn memory() -> Vec<Fact> {
    let mut table = vec![0u8; unsafe { GetSystemFirmwareTable(RSMB, 0, None) } as usize];
    let got = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut table)) } as usize;
    // Eight bytes about the table come first.
    let (all, slots) = modules(table.get(8..got.min(table.len())).unwrap_or_default());
    let mut facts = Vec::new();
    if let Some(first) = all.first() {
        let speed = all.iter().map(|m| m.speed).min().unwrap_or(0);
        facts.extend((speed > 0).then(|| fact(crate::i18n::tr("Частота", "Speed"), crate::trf!("{speed} МТ/с", "{speed} MT/s"))));
        facts.push(fact(crate::i18n::tr("Занято разъёмов", "Slots used"), crate::trf!("{} из {slots}", "{} of {slots}", all.len())));
        facts.extend([(crate::i18n::tr("Тип", "Type"), first.kind), (crate::i18n::tr("Форм-фактор", "Form factor"), first.form)].into_iter().filter(|(_, v)| !v.is_empty()).map(|(n, v)| fact(n, v)));
        facts.push(fact(crate::i18n::tr("Модули", "Modules"), all.iter().map(|m| words::size(m.bytes)).collect::<Vec<_>>().join(" + ")));
        facts.extend(Some(&first.maker).filter(|m| !m.is_empty() && !m.starts_with("Unknown")).map(|m| fact(crate::i18n::tr("Производитель", "Manufacturer"), m)));
    }
    let mut kb = 0u64;
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.is_ok() {
        facts.push(fact(crate::i18n::tr("Занято оборудованием", "Hardware reserved"), words::size((kb << 10).saturating_sub(sys::memory().total))));
    }
    facts
}

fn disk_facts() -> Vec<(Part, Vec<Fact>)> {
    let paged = multi(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "ExistingPageFiles");
    let system = sys::windows_dir().get(..2).unwrap_or_default().to_uppercase();
    disks::all()
        .into_iter()
        .map(|d| {
            let letters: Vec<&str> = d.letters.split(' ').filter(|l| !l.is_empty()).collect();
            // One that is locked says nothing.
            let rooms: Vec<(&str, u64, u64)> = letters.iter().filter_map(|l| room(l).map(|(free, all)| (*l, free, all))).collect();
            let is = |yes: bool| if yes { crate::i18n::tr("Да", "Yes") } else { crate::i18n::tr("Нет", "No") };
            let mut facts = vec![wide(crate::i18n::tr("Модель", "Model"), d.name.clone()), fact(crate::i18n::tr("Ёмкость", "Capacity"), words::size(d.size)), fact(crate::i18n::tr("Размечено", "Formatted"), words::size(rooms.iter().map(|r| r.2).sum())), fact(crate::i18n::tr("Свободно", "Free"), words::size(rooms.iter().map(|r| r.1).sum()))];
            facts.push(fact(crate::i18n::tr("Тип", "Type"), if d.kind.is_empty() { crate::i18n::tr("Неизвестен", "Unknown") } else { d.kind }));
            facts.push(fact(crate::i18n::tr("Системный диск", "System disk"), is(letters.iter().any(|l| **l == system))));
            facts.push(fact(crate::i18n::tr("Файл подкачки", "Page file"), is(letters.iter().any(|l| paged.iter().any(|p| p.to_uppercase().contains(&format!(r"\{l}")))))));
            facts.push(fact(crate::i18n::tr("Состояние", "Status"), d.state()));
            facts.extend(d.health.and_then(|h| h.celsius).map(|c| fact(crate::i18n::tr("Температура", "Temperature"), format!("{c} °C"))));
            if letters.len() > 1 {
                facts.push(wide(crate::i18n::tr("Свободно на разделах", "Free on partitions"), rooms.iter().map(|(l, free, all)| crate::trf!("{l} {} из {}", "{l} {} of {}", words::size(*free), words::size(*all))).collect::<Vec<_>>().join("  ·  ")));
            }
            (Part { kind: Metric::Disk, id: d.number.into() }, facts)
        })
        .collect()
}

/// (free, all) bytes on a drive.
pub fn room(letter: &str) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!(r"{letter}\")), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((free, all))
}

fn networks() -> Vec<(Part, Vec<Fact>)> {
    const WIFI: u32 = 71;
    let mut len = 64 * 1024u32;
    let mut buf = Vec::new();
    for _ in 0..3 {
        buf = vec![0u64; (len as usize).div_ceil(8)];
        match unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), GAA_FLAG_INCLUDE_GATEWAYS, None, Some(buf.as_mut_ptr().cast()), &mut len) } {
            0 => break,
            // Too small: it says how much it needs.
            111 => continue,
            _ => return Vec::new(),
        }
    }
    // What the network is called, and how strong a Wi-Fi is, by adapter.
    let profiles: HashMap<String, (String, Option<u8>)> = NetworkInformation::GetConnectionProfiles()
        .map(|all| all.into_iter().filter_map(|p| Some((format!("{{{:?}}}", p.NetworkAdapter().ok()?.NetworkAdapterId().ok()?).to_uppercase(), (p.ProfileName().ok()?.to_string_lossy(), p.GetSignalBars().ok().and_then(|b| b.Value().ok()))))).collect())
        .unwrap_or_default();
    let mut found = Vec::new();
    let mut next = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: Windows wrote a list into `buf`, which lives until the end; each
    // entry leads to the next, and so do the lists of addresses in it.
    unsafe {
        while let Some(a) = next.as_ref() {
            next = a.Next;
            let mut ips = Vec::new();
            let mut one = a.FirstUnicastAddress;
            while let Some(u) = one.as_ref() {
                ips.extend(ip(u.Address.lpSockaddr));
                one = u.Next;
            }
            let mut gates = Vec::new();
            let mut one = a.FirstGatewayAddress;
            while let Some(g) = one.as_ref() {
                gates.extend(ip(g.Address.lpSockaddr));
                one = g.Next;
            }
            let mut names = Vec::new();
            let mut one = a.FirstDnsServerAddress;
            while let Some(d) = one.as_ref() {
                names.extend(ip(d.Address.lpSockaddr));
                one = d.Next;
            }
            let join = |all: &[IpAddr], four: bool| all.iter().filter(|i| i.is_ipv4() == four).map(IpAddr::to_string).collect::<Vec<_>>().join(", ");
            let any = |all: &[IpAddr]| all.iter().map(IpAddr::to_string).collect::<Vec<_>>().join(", ");
            let profile = a.AdapterName.to_string().ok().and_then(|n| profiles.get(&n.to_uppercase()).cloned());
            let mut facts = vec![wide(crate::i18n::tr("Адаптер", "Adapter"), a.Description.to_string().unwrap_or_default())];
            facts.extend(profile.as_ref().map(|p| fact(crate::i18n::tr("Сеть", "Network"), p.0.clone())));
            facts.push(fact(crate::i18n::tr("Тип", "Type"), if a.IfType == WIFI { "Wi-Fi" } else { crate::i18n::tr("Кабель", "Ethernet") }));
            facts.push(fact(crate::i18n::tr("Скорость подключения", "Link speed"), if a.TransmitLinkSpeed == a.ReceiveLinkSpeed { words::bits(a.ReceiveLinkSpeed) } else { crate::trf!("{} приём, {} отдача", "{} receive, {} send", words::bits(a.ReceiveLinkSpeed), words::bits(a.TransmitLinkSpeed)) }));
            facts.extend(profile.and_then(|p| p.1).map(|bars| fact(crate::i18n::tr("Сигнал", "Signal"), crate::trf!("{bars} из 5", "{bars} of 5"))));
            let physical: Vec<String> = a.PhysicalAddress[..(a.PhysicalAddressLength as usize).min(8)].iter().map(|b| format!("{b:02X}")).collect();
            facts.push(fact(crate::i18n::tr("Физический адрес", "Physical address"), physical.join("-")));
            facts.extend([fact("IPv4", join(&ips, true)), fact(crate::i18n::tr("Шлюз", "Gateway"), any(&gates)), wide("IPv6", join(&ips, false)), wide("DNS", any(&names))].into_iter().filter(|f| !f.value.is_empty()));
            found.push((Part { kind: Metric::Network, id: a.Luid.Value }, facts));
        }
    }
    found
}

/// SAFETY: `sa` is null or a whole address of the family it names.
unsafe fn ip(sa: *const SOCKADDR) -> Option<IpAddr> {
    unsafe {
        match sa.as_ref()?.sa_family {
            AF_INET => Some(Ipv4Addr::from(u32::from_be((*sa.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr)).into()),
            AF_INET6 => Some(Ipv6Addr::from((*sa.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte).into()),
            _ => None,
        }
    }
}

fn card(c: &Card) -> Vec<Fact> {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    const DIRECTX: &str = r"SOFTWARE\Microsoft\DirectX";
    const PCI: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";
    let id = format!("ven_{:04x}&dev_{:04x}", c.vendor, c.device);
    let driver = keys(CLASS).into_iter().map(|k| format!(r"{CLASS}\{k}")).find(|k| text(k, "MatchingDeviceId").is_some_and(|m| m.to_lowercase().contains(&id)));
    let level = keys(DIRECTX).into_iter().map(|k| format!(r"{DIRECTX}\{k}")).find(|k| number(k, "AdapterLuid") == Some(u64::from(c.luid.0))).and_then(|k| number(&k, "MaxD3D12FeatureLevel"));
    let place = keys(PCI)
        .into_iter()
        .filter(|k| k.to_lowercase().starts_with(&id))
        .flat_map(|k| keys(&format!(r"{PCI}\{k}")).into_iter().map(move |i| format!(r"{PCI}\{k}\{i}")))
        .find_map(|k| place(&text(&k, "LocationInformation")?));
    let mut facts = Vec::new();
    if let Some(k) = driver {
        facts.extend(text(&k, "DriverVersion").map(|v| fact(crate::i18n::tr("Драйвер", "Driver"), v)));
        facts.extend(text(&k, "DriverDate").and_then(|d| day(&d)).map(|v| fact(crate::i18n::tr("Дата драйвера", "Driver date"), v)));
    }
    facts.extend(level.and_then(directx).map(|v| fact("DirectX", v)));
    facts.extend((c.own > 0).then(|| fact(crate::i18n::tr("Своя память", "Dedicated memory"), words::size(c.own))));
    facts.extend((c.shared > 0).then(|| fact(crate::i18n::tr("Общая память", "Shared memory"), words::size(c.shared))));
    facts.extend(place.map(|p| fact(crate::i18n::tr("Расположение", "Location"), p)));
    facts
}

/// 0xC100 is "12 (уровень 12.1)".
fn directx(level: u64) -> Option<String> {
    let (major, minor) = (level >> 12 & 0xF, level >> 8 & 0xF);
    (major >= 11).then(|| crate::trf!("12 (уровень {major}.{minor})", "12 (feature level {major}.{minor})"))
}

/// `…;(1,0,0)` is "PCI bus 1, device 0".
fn place(text: &str) -> Option<String> {
    let mut numbers = text.strip_suffix(')')?.rsplit_once('(')?.1.split(',').map(|n| n.trim().parse::<u32>());
    Some(crate::trf!("Шина PCI {}, устройство {}", "PCI bus {}, device {}", numbers.next()?.ok()?, numbers.next()?.ok()?))
}

/// "11-28-2026" is "28 ноября 2026".
fn day(text: &str) -> Option<String> {
    let mut parts = text.split('-').map(|p| p.parse::<usize>().ok());
    let (month, day, year) = (parts.next()??, parts.next()??, parts.next()??);
    Some(format!("{day} {} {year}", words::month(month.checked_sub(1)?)?))
}

/// The names of the keys in one of the machine's.
pub fn keys(path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), None, KEY_READ, &mut key) }.is_err() {
        return Vec::new();
    }
    let all = (0..)
        .map_while(|i| {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            unsafe { RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) }.ok().ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        })
        .collect();
    let _ = unsafe { RegCloseKey(key) };
    all
}

fn wide_text(path: &str, name: &str, multi: bool) -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 4096];
    let mut len = (buf.len() * 2) as u32;
    let kind = if multi { RRF_RT_REG_MULTI_SZ } else { RRF_RT_REG_SZ };
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), &HSTRING::from(name), kind, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().ok()?;
    buf.truncate(len as usize / 2);
    Some(buf)
}

fn text(path: &str, name: &str) -> Option<String> {
    Some(String::from_utf16_lossy(wide_text(path, name, false)?.split(|c| *c == 0).next()?))
}

fn multi(path: &str, name: &str) -> Vec<String> {
    wide_text(path, name, true).unwrap_or_default().split(|c| *c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

fn number(path: &str, name: &str) -> Option<u64> {
    let (mut v, mut len) = (0u64, 8u32);
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD | RRF_RT_REG_QWORD, None, Some((&raw mut v).cast()), Some(&mut len)) }.ok().ok()?;
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processors_build_is_read() {
        let entry = |kind: u32, size: u32, rest: &[(usize, u8)]| {
            let mut e = vec![0u8; size as usize];
            e[..4].copy_from_slice(&kind.to_le_bytes());
            e[4..8].copy_from_slice(&size.to_le_bytes());
            rest.iter().for_each(|(at, v)| e[*at] = *v);
            e
        };
        let all = [entry(0, 48, &[(9, 1)]), entry(0, 48, &[(9, 0)]), entry(0, 48, &[(9, 0)]), entry(2, 52, &[(8, 1), (13, 0x80)]), entry(2, 52, &[(8, 1), (13, 0xC0)]), entry(2, 52, &[(8, 3), (14, 0xC0)]), entry(3, 48, &[]), entry(1, 48, &[])].concat();
        let c = chip(&all);
        assert_eq!((c.sockets, c.caches, cores(&c.cores)), (1, [0, 0x14000, 0, 0xC0_0000], "3 (1 быстрых, 2 экономных)".into()));
        assert_eq!((chip(&[]), chip(&[1, 2, 3])), (Chip::default(), Chip::default()));
        assert_eq!(chip(&all[..100]).cores.len(), 2, "cut off");
    }

    fn module(size: u16, extended: u32) -> Vec<u8> {
        let mut e = vec![0u8; 0x28];
        (e[0], e[1]) = (17, 0x28);
        e[0x0C..0x0E].copy_from_slice(&size.to_le_bytes());
        (e[0x0E], e[0x12], e[0x17]) = (0x0D, 0x1A, 2);
        e[0x15..0x17].copy_from_slice(&3200u16.to_le_bytes());
        e[0x1C..0x20].copy_from_slice(&extended.to_le_bytes());
        e[0x20..0x22].copy_from_slice(&2933u16.to_le_bytes());
        e.extend(b"Slot 1\0Somebody\0\0");
        e
    }

    #[test]
    fn the_memory_modules_are_read_from_the_firmwares_table() {
        let other = [vec![1, 6, 0, 0, 1, 2], b"A PC\0\0".to_vec()].concat();
        let end = vec![127, 4, 0, 0, 0, 0];
        let (all, slots) = modules(&[other, module(8192, 0), module(0, 0), module(0x7FFF, 65536), end].concat());
        assert_eq!((slots, all.len()), (3, 2));
        assert_eq!(all[0], Module { bytes: 8 << 30, speed: 2933, form: "SODIMM", kind: "DDR4", maker: "Somebody".into() });
        assert_eq!(all[1].bytes, 64 << 30, "larger than the first field can say");
        // A damaged table ends the reading, no more.
        let whole = module(8192, 0);
        (0..whole.len()).for_each(|n| drop(modules(&whole[..n])));
        assert!(modules(&[17, 2, 0, 0]).0.is_empty() && modules(&[]).0.is_empty());
    }

    #[test]
    fn windows_words_are_made_readable() {
        assert_eq!((directx(49408), directx(49664), directx(0)), (Some("12 (уровень 12.1)".into()), Some("12 (уровень 12.2)".into()), None));
        assert_eq!(place(r"@System32\drivers\pci.sys,#65536;PCI bus %1, device %2, function %3;(1,0,0)").as_deref(), Some("Шина PCI 1, устройство 0"));
        assert_eq!((day("11-28-2026").as_deref(), day("odd"), day("13-1-2026"), place("x")), (Some("28 ноября 2026"), None, None, None));
    }

    #[test]
    fn this_pc_tells_about_every_part() {
        let m = Machine { cards: sys::cards(), ..sys::machine() };
        let about = ask(&m);
        let value = |part: Part, name: &str| about.get(&part).and_then(|f| f.iter().find(|f| f.name == name)).map(|f| f.value.clone());
        assert!(value(CPU, "Базовая частота").is_some_and(|v| v.ends_with("ГГц")) && value(CPU, "Ядра").is_some_and(|v| v.starts_with(&m.cores.to_string())));
        assert!(about.iter().any(|(p, f)| p.kind == Metric::Disk && f.iter().any(|f| f.name == "Системный диск" && f.value == "Да")));
        // Only how much there is, nothing about this PC.
        println!("{} parts, {} facts", about.len(), about.values().map(Vec::len).sum::<usize>());
        for (p, f) in &about {
            println!("{:?}: {}", p.kind, f.iter().map(|f| f.name).collect::<Vec<_>>().join(", "));
        }
    }
}
