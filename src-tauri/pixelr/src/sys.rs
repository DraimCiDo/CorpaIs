// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! What Windows says about its processes and the machine. Every reader fails
//! soft (None, 0 or empty): a missing figure is left out, never made up.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS, SystemProcessInformation, SystemProcessorPerformanceInformation};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HWND, LPARAM, LUID, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, QueryDosDeviceW, VerQueryValueW};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Performance::{
    PDH_FMT, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::ProcessStatus::{ENUM_PAGE_FILE_INFORMATION, EnumPageFilesW, GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, GetTickCount64, GetWindowsDirectoryW, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
use windows::Win32::System::Threading::{GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use super::calc::{Counted, ProcId};
use super::threads::{Raw, state_of};
use super::parts::{Card, Counts, DISK_COUNTERS, Lists, NetNow, Sensors};

/// A process as one look at all of them shows it.
#[derive(Clone, Debug)]
pub struct ProcRaw {
    pub id: ProcId,
    /// The number of the one that started it; it may be another's by now.
    pub parent: u32,
    pub image: String,
    pub counted: Counted,
    /// Memory nobody else uses, as Windows' Task Manager shows.
    pub mem: u64,
    pub threads: u32,
    pub handles: u32,
    /// None of its threads may go on.
    pub paused: bool,
}

/// SYSTEM_PROCESS_INFORMATION up to what is needed. The `windows` crate hides
/// most of it as reserved; the tests compare it with what the documented
/// calls say about this very process.
#[repr(C)]
struct SpiHead {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name: UNICODE_STRING,
    base_priority: i32,
    unique_process_id: usize,
    parent_process_id: usize,
    handle_count: u32,
    session_id: u32,
    unique_process_key: usize,
    memory: [usize; 12],
    operations: [i64; 3],
    read_bytes: i64,
    write_bytes: i64,
    other_bytes: i64,
}
const _: () = assert!(std::mem::offset_of!(SpiHead, image_name) == 56);
const _: () = assert!(std::mem::offset_of!(SpiHead, unique_process_id) == 80);
const _: () = assert!(std::mem::offset_of!(SpiHead, read_bytes) == 232);
const _: () = assert!(size_of::<SpiHead>() == 256);

/// SYSTEM_THREAD_INFORMATION: one for each thread, right behind its process.
#[repr(C)]
struct StiHead {
    kernel_time: i64,
    user_time: i64,
    create_time: i64,
    wait_time: u32,
    start: usize,
    process: usize,
    thread: usize,
    priority: i32,
    base_priority: i32,
    switches: u32,
    state: u32,
    waits_for: u32,
}
const _: () = assert!(size_of::<StiHead>() == 80);

/// The threads behind a process's entry.
/// SAFETY: `e` lies in `len` bytes from `base`, at `off`, as Windows filled them.
unsafe fn threads_behind<'a>(base: *const u8, len: usize, off: usize, e: &SpiHead) -> &'a [StiHead] {
    let at = off + size_of::<SpiHead>();
    let room = len.saturating_sub(at) / size_of::<StiHead>();
    unsafe { std::slice::from_raw_parts(base.add(at).cast(), (e.number_of_threads as usize).min(room)) }
}

/// Reads all processes in one call, into a buffer it keeps.
#[derive(Default)]
pub struct ProcReader {
    buf: Vec<u64>,
}

impl ProcReader {
    /// Every process except the idle one (number 0).
    pub fn read(&mut self) -> Vec<ProcRaw> {
        if self.buf.is_empty() {
            self.buf = vec![0; 64 * 1024];
        }
        loop {
            let bytes = (self.buf.len() * 8) as u32;
            let mut needed = 0u32;
            let st = unsafe { NtQuerySystemInformation(SystemProcessInformation, self.buf.as_mut_ptr().cast(), bytes, &mut needed) };
            if st == STATUS_INFO_LENGTH_MISMATCH {
                // Processes can start between calls; leave headroom.
                self.buf = vec![0; (needed as usize + 64 * 1024) / 8];
                continue;
            }
            if st.is_err() {
                return Vec::new();
            }
            return unsafe { parse_spi(self.buf.as_ptr().cast(), bytes as usize) };
        }
    }

    /// The threads of one process.
    pub fn threads_of(&mut self, pid: u32) -> Vec<Raw> {
        self.read();
        let (base, len) = (self.buf.as_ptr().cast::<u8>(), self.buf.len() * 8);
        let mut off = 0usize;
        while off + size_of::<SpiHead>() <= len {
            // SAFETY: `read` has just filled the buffer with such entries.
            let e = unsafe { &*(base.add(off) as *const SpiHead) };
            if e.unique_process_id as u32 == pid && pid != 0 {
                let of = |t: &StiHead| Raw { id: t.thread as u32, cpu: (t.kernel_time + t.user_time) as u64, priority: t.priority, state: t.state, waits_for: t.waits_for };
                return unsafe { threads_behind(base, len, off, e) }.iter().map(of).collect();
            }
            if e.next_entry_offset == 0 {
                break;
            }
            off += e.next_entry_offset as usize;
        }
        Vec::new()
    }
}

/// SAFETY: `base` holds `len` bytes that Windows filled with process entries.
unsafe fn parse_spi(base: *const u8, len: usize) -> Vec<ProcRaw> {
    let mut out = Vec::with_capacity(400);
    let mut off = 0usize;
    while off + size_of::<SpiHead>() <= len {
        let e = unsafe { &*(base.add(off) as *const SpiHead) };
        let pid = e.unique_process_id as u32;
        if pid != 0 {
            let name = &e.image_name;
            let image = if name.Buffer.is_null() || name.Length == 0 {
                if pid == 4 { "System".to_string() } else { format!("Process {pid}") }
            } else {
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name.Buffer.0, name.Length as usize / 2) })
            };
            let threads = unsafe { threads_behind(base, len, off, e) };
            out.push(ProcRaw {
                threads: e.number_of_threads,
                handles: e.handle_count,
                paused: !threads.is_empty() && threads.iter().all(|t| state_of(t.state, t.waits_for) == super::threads::PAUSED),
                id: ProcId { pid, create_time: e.create_time as u64 },
                parent: e.parent_process_id as u32,
                image,
                counted: Counted { cpu_100ns: (e.kernel_time + e.user_time) as u64, io_bytes: (e.read_bytes + e.write_bytes).max(0) as u64 },
                mem: e.working_set_private_size.max(0) as u64,
            });
        }
        if e.next_entry_offset == 0 {
            break;
        }
        off += e.next_entry_offset as usize;
    }
    out
}

fn ft(f: FILETIME) -> u64 {
    u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)
}

/// (idle, all) time of the processors together, in 100 ns.
pub fn system_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    // Windows counts idle time as kernel time too.
    Some((ft(idle), ft(kernel) + ft(user)))
}

/// (idle, all) time of each processor, in 100 ns. Of a PC with more than 64,
/// those of our own group.
pub fn core_times() -> Vec<(u64, u64)> {
    /// SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Core {
        idle: i64,
        kernel: i64,
        user: i64,
        dpc: i64,
        interrupt: i64,
        interrupts: u32,
    }
    const MOST: usize = 64;
    let mut all = [Core::default(); MOST];
    let mut got = 0u32;
    let st = unsafe { NtQuerySystemInformation(SystemProcessorPerformanceInformation, all.as_mut_ptr().cast(), size_of_val(&all) as u32, &mut got) };
    if st.is_err() {
        return Vec::new();
    }
    all[..(got as usize / size_of::<Core>()).min(MOST)].iter().map(|c| (c.idle as u64, (c.kernel + c.user) as u64)).collect()
}

/// Memory and how much runs, all at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
    pub cached: u64,
    pub committed: u64,
    pub commit_limit: u64,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Windows' own heaps: what may go to the disk, and what always stays.
    pub paged_pool: u64,
    pub fixed_pool: u64,
}

pub fn memory() -> Memory {
    let mut m = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    if unsafe { GetPerformanceInfo(&mut m, m.cb) }.is_err() {
        return Memory::default();
    }
    let bytes = |pages: usize| (pages * m.PageSize) as u64;
    Memory {
        used: bytes(m.PhysicalTotal.saturating_sub(m.PhysicalAvailable)),
        total: bytes(m.PhysicalTotal),
        cached: bytes(m.SystemCache),
        committed: bytes(m.CommitTotal),
        commit_limit: bytes(m.CommitLimit),
        processes: m.ProcessCount,
        threads: m.ThreadCount,
        handles: m.HandleCount,
        paged_pool: bytes(m.KernelPaged),
        fixed_pool: bytes(m.KernelNonpaged),
    }
}

/// Seconds since Windows started.
pub fn uptime() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// The page files together: in use, and how large they are.
pub fn page_files() -> (u64, u64) {
    unsafe extern "system" fn each(sum: *mut c_void, file: *mut ENUM_PAGE_FILE_INFORMATION, _: PCWSTR) -> BOOL {
        // SAFETY: the pair below, which outlives the call, and what Windows hands over.
        unsafe {
            let (sum, file) = (&mut *sum.cast::<(usize, usize)>(), &*file);
            sum.0 += file.TotalInUse;
            sum.1 += file.TotalSize;
        }
        BOOL(1)
    }
    const PAGE: u64 = 4096;
    let mut sum = (0usize, 0usize);
    let _ = unsafe { EnumPageFilesW(Some(each), (&raw mut sum).cast()) };
    (sum.0 as u64 * PAGE, sum.1 as u64 * PAGE)
}

/// Every hardware interface that is up, with all it received and sent so far.
/// Filter-layer duplicates (QoS, WFP) are skipped so nothing counts twice, and
/// so is what only goes round within this PC.
pub fn nets() -> Vec<NetNow> {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const LOOPBACK: u32 = 24;
    const WIFI: u32 = 71;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return Vec::new();
    }
    let all = unsafe {
        let t = &*table;
        std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize)
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                r.Type != LOOPBACK && r.OperStatus == IfOperStatusUp && f & HARDWARE != 0 && f & FILTER == 0
            })
            // Tools that watch the network bring a loopback that says it is hardware.
            .filter(|r| !first_string(&r.Description).is_some_and(|d| d.to_lowercase().contains("loopback")))
            .map(|r| NetNow { luid: r.InterfaceLuid.Value, name: first_string(&r.Alias).unwrap_or_else(|| "Network".into()), wifi: r.Type == WIFI, received: r.InOctets, sent: r.OutOctets, ..NetNow::default() })
            .collect()
    };
    unsafe { FreeMibTable(table as *const c_void) };
    all
}

/// Windows' performance counters for the graphics cards, the disks and what
/// the memory is used for.
pub struct Pdh {
    query: PDH_HQUERY,
    engines: Option<PDH_HCOUNTER>,
    disks: [Option<PDH_HCOUNTER>; DISK_COUNTERS],
    own: Option<PDH_HCOUNTER>,
    shared: Option<PDH_HCOUNTER>,
    speed: Option<PDH_HCOUNTER>,
    lists: [Option<PDH_HCOUNTER>; 5],
    warmth: Option<PDH_HCOUNTER>,
    /// How much of what it could do the PC still lets itself do.
    held_back: Option<PDH_HCOUNTER>,
    meters: Option<PDH_HCOUNTER>,
}

impl Pdh {
    pub fn open() -> Option<Pdh> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, &mut c) } == 0).then_some(c)
        };
        let disk = |what: &str| add(&format!(r"\PhysicalDisk(*)\{what}"));
        let list = |what: &str| add(&format!(r"\Memory\{what}"));
        Some(Pdh {
            query,
            engines: add(r"\GPU Engine(*)\Utilization Percentage"),
            // In the order `parts::disks` wants them.
            disks: ["% Idle Time", "Disk Read Bytes/sec", "Disk Write Bytes/sec", "Disk Reads/sec", "Disk Writes/sec", "Avg. Disk sec/Transfer", "Current Disk Queue Length"].map(disk),
            own: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            shared: add(r"\GPU Adapter Memory(*)\Shared Usage"),
            speed: add(r"\Processor Information(_Total)\% Processor Performance"),
            lists: ["Modified Page List Bytes", "Standby Cache Normal Priority Bytes", "Standby Cache Reserve Bytes", "Standby Cache Core Bytes", "Free & Zero Page List Bytes"].map(list),
            warmth: add(r"\Thermal Zone Information(*)\Temperature"),
            held_back: add(r"\Thermal Zone Information(*)\% Passive Limit"),
            meters: add(r"\Energy Meter(*)\Power"),
        })
    }

    pub fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    fn value(&self, counter: Option<PDH_HCOUNTER>) -> Option<f64> {
        /// Also more than 100 %: a processor can be faster than it was made for.
        const AS_IT_IS: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let read = unsafe { PdhGetFormattedCounterValue(counter?, AS_IT_IS, None, &mut v) } == 0;
        read.then(|| unsafe { v.Anonymous.doubleValue }.max(0.0))
    }

    /// What is counted for each disk, and as `_Total` for all together.
    pub fn disks(&self) -> [Counts; DISK_COUNTERS] {
        self.disks.map(|c| self.each(c))
    }

    /// The memory in use of each graphics card: its own, and the PC's.
    pub fn card_memory(&self) -> (Counts, Counts) {
        (self.each(self.own), self.each(self.shared))
    }

    /// How fast the processor is now, as a share of its usual speed.
    pub fn speed(&self) -> Option<f32> {
        self.value(self.speed).filter(|v| *v > 0.0).map(|v| (v / 100.0) as f32)
    }

    /// How warm it is inside, in °C: what the PC's own firmware tells Windows, for
    /// each place it knows. The sensor in the processor itself takes a driver.
    pub fn zones(&self) -> Vec<(String, f32)> {
        const KELVIN: f64 = 273.15;
        // One that isn't connected says 0 K, or stays at a round number.
        self.each(self.warmth).into_iter().filter(|z| z.0 != "_Total").map(|(name, k)| (name, k - KELVIN)).filter(|z| (5.0..=125.0).contains(&z.1)).map(|(name, c)| (name, c as f32)).collect()
    }

    /// Whether the PC holds itself back to get cooler.
    pub fn slowed(&self) -> Option<bool> {
        self.each(self.held_back).into_iter().filter(|z| z.0 != "_Total").map(|z| z.1 > 0.0 && z.1 < 100.0).reduce(|a, b| a || b)
    }

    /// What Windows' energy meters say.
    pub fn meters(&self) -> Counts {
        self.each(self.meters)
    }

    pub fn lists(&self) -> Option<Lists> {
        let [modified, normal, reserve, core, free] = self.lists.map(|c| self.value(c).map(|v| v as u64));
        Some(Lists { modified: modified?, standby: normal? + reserve.unwrap_or(0) + core.unwrap_or(0), free: free? })
    }

    /// (instance name, utilisation %) for every GPU engine instance.
    pub fn gpu_instances(&self) -> Counts {
        self.each(self.engines)
    }

    /// A counter of several things: the name of each, and its value.
    fn each(&self, counter: Option<PDH_HCOUNTER>) -> Counts {
        let Some(c) = counter else { return Vec::new() };
        let (mut size, mut count) = (0u32, 0u32);
        let st = unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
        if st != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }
        // u64 storage keeps the item array 8-byte aligned.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) } != 0 {
            return Vec::new();
        }
        unsafe { std::slice::from_raw_parts(items, count as usize) }
            .iter()
            .filter(|i| i.FmtValue.CStatus == 0)
            .map(|i| {
                let name = unsafe { i.szName.to_string() }.unwrap_or_default();
                (name, unsafe { i.FmtValue.Anonymous.doubleValue })
            })
            .collect()
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Every graphics card, in Windows' order, then the NPUs. Those that only
/// exist as a program are left out.
pub fn cards() -> Vec<Card> {
    const MICROSOFT: u32 = 0x1414;
    let factory: Option<IDXGIFactory1> = unsafe { CreateDXGIFactory1() }.ok();
    let mut all: Vec<Card> = factory
        .iter()
        .flat_map(|f| (0..16).map_while(|i| unsafe { f.EnumAdapters1(i).ok()?.GetDesc1().ok() }))
        .filter(|d| d.VendorId != MICROSOFT)
        .map(|d| Card {
            luid: (d.AdapterLuid.LowPart, d.AdapterLuid.HighPart),
            name: first_string(&d.Description).unwrap_or_else(|| "Graphics".into()),
            npu: false,
            own: d.DedicatedVideoMemory as u64,
            shared: d.SharedSystemMemory as u64,
            vendor: d.VendorId,
            device: d.DeviceId,
        })
        .collect();
    // A card with several outputs can be there twice.
    let mut seen = HashSet::new();
    all.retain(|c| seen.insert(c.luid));
    all.extend(npus());
    all
}

/// The NPUs, through DXCore. MCDM devices never appear in DXGI, so the
/// factory's hardware-type attribute is the only way to find them.
fn npus() -> Vec<Card> {
    use windows::Win32::Graphics::DXCore::{DXCoreCreateAdapterFactory, DriverDescription, IDXCoreAdapter, IDXCoreAdapterFactory, IDXCoreAdapterList, InstanceLuid};
    // dxcore_interface.h: the windows crate doesn't carry these constants.
    const NPU: windows::core::GUID = windows::core::GUID::from_values(0xd46140c4, 0xadd7, 0x451b, [0x9e, 0x56, 0x06, 0xfe, 0x8c, 0x3b, 0x58, 0xed]);
    unsafe {
        let Ok(factory) = DXCoreCreateAdapterFactory::<IDXCoreAdapterFactory>() else { return Vec::new() };
        let Ok(list) = factory.CreateAdapterList::<IDXCoreAdapterList>(&[NPU]) else { return Vec::new() };
        (0..list.GetAdapterCount())
            .filter_map(|i| {
                let adapter = list.GetAdapter::<IDXCoreAdapter>(i).ok()?;
                if !adapter.IsPropertySupported(InstanceLuid) {
                    return None;
                }
                let mut luid = LUID::default();
                adapter.GetProperty(InstanceLuid, size_of_val(&luid), (&raw mut luid).cast()).ok()?;
                let mut name = vec![0u8; adapter.GetPropertySize(DriverDescription).unwrap_or(0)];
                let named = !name.is_empty() && adapter.GetProperty(DriverDescription, name.len(), name.as_mut_ptr().cast()).is_ok();
                let name = String::from_utf8_lossy(name.split(|b| *b == 0).next().unwrap_or_default()).trim().to_string();
                Some(Card { luid: (luid.LowPart, luid.HighPart), name: if named && !name.is_empty() { name } else { "NPU".into() }, npu: true, ..Card::default() })
            })
            .collect()
    }
}

/// What Windows' own Task Manager reads (documented in d3dkmthk.h).
/// NVIDIA's library gives the same, but leaves 20 MB behind when unloaded.
pub fn sensors(card: &Card) -> Sensors {
    #[repr(C)]
    struct Open {
        luid: LUID,
        adapter: u32,
    }
    #[repr(C)]
    struct Query {
        adapter: u32,
        kind: u32,
        data: *mut c_void,
        size: u32,
    }
    /// D3DKMT_ADAPTER_PERFDATA
    #[repr(C)]
    #[derive(Default)]
    struct Perf {
        index: u32,
        memory_hz: u64,
        most_memory_hz: [u64; 2],
        bandwidths: [u64; 2],
        fan_rpm: u32,
        /// In tenths of a percent of what it may use.
        power: u32,
        /// In tenths of a degree.
        temperature: u32,
        power_state_override: u8,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn D3DKMTOpenAdapterFromLuid(open: *mut Open) -> i32;
        fn D3DKMTQueryAdapterInfo(query: *const Query) -> i32;
        fn D3DKMTCloseAdapter(adapter: *const u32) -> i32;
    }
    /// D3DKMT_ADAPTER_PERFDATACAPS
    #[repr(C)]
    #[derive(Default)]
    struct Caps {
        index: u32,
        bandwidths: [u64; 2],
        most_fan_rpm: u32,
        /// In tenths of a degree.
        most_temperature: u32,
        warning_temperature: u32,
    }
    const ADAPTER_PERF_DATA: u32 = 62;
    const ADAPTER_PERF_DATA_CAPS: u32 = 63;
    let mut open = Open { luid: LUID { LowPart: card.luid.0, HighPart: card.luid.1 }, adapter: 0 };
    let (mut perf, mut caps) = (Perf::default(), Caps::default());
    let (read, limits) = unsafe {
        if D3DKMTOpenAdapterFromLuid(&mut open) < 0 {
            return Sensors::default();
        }
        let query = Query { adapter: open.adapter, kind: ADAPTER_PERF_DATA, data: (&raw mut perf).cast(), size: size_of::<Perf>() as u32 };
        let read = D3DKMTQueryAdapterInfo(&query) >= 0;
        let query = Query { adapter: open.adapter, kind: ADAPTER_PERF_DATA_CAPS, data: (&raw mut caps).cast(), size: size_of::<Caps>() as u32 };
        let limits = D3DKMTQueryAdapterInfo(&query) >= 0;
        D3DKMTCloseAdapter(&open.adapter);
        (read, limits)
    };
    // Drivers that can't tell say 0.
    let told = |v: u32| (read && v > 0).then_some(v);
    let limit = Some(caps.most_temperature).filter(|t| limits && *t > 0).map(|t| (t + 5) / 10);
    Sensors { limit, celsius: told(perf.temperature).map(|t| (t + 5) / 10), fan_rpm: told(perf.fan_rpm), power: told(perf.power).map(|p| p as f32 / 10.0), memory_mhz: told((perf.memory_hz / 1_000_000) as u32) }
}

/// Full Win32 path of a process's exe (None for protected processes).
pub fn exe_path(pid: u32) -> Option<String> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
    unsafe {
        let _ = CloseHandle(h);
    }
    r.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// The devices behind the drive letters: `\device\harddiskvolume3`, `c:`.
pub fn drives() -> Vec<(String, String)> {
    (b'a'..=b'z')
        .filter_map(|l| {
            let letter = format!("{}:", l as char);
            let mut buf = [0u16; 512];
            let n = unsafe { QueryDosDeviceW(&HSTRING::from(letter.as_str()), Some(&mut buf)) } as usize;
            let device = String::from_utf16_lossy(buf[..n].split(|c| *c == 0).next()?).to_lowercase();
            (!device.is_empty()).then_some((device, letter))
        })
        .collect()
}

/// The path of a process that can't be opened, as Windows' own ones can't:
/// this only takes its number.
fn path_by_number(pid: u32, drives: &[(String, String)]) -> Option<String> {
    /// SYSTEM_PROCESS_ID_INFORMATION
    #[repr(C)]
    struct ById {
        pid: usize,
        name: UNICODE_STRING,
    }
    const BY_ID: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(88);
    let mut buf = [0u16; 1024];
    let mut ask = ById { pid: pid as usize, name: UNICODE_STRING { Length: 0, MaximumLength: size_of_val(&buf) as u16, Buffer: PWSTR(buf.as_mut_ptr()) } };
    unsafe { NtQuerySystemInformation(BY_ID, (&raw mut ask).cast(), size_of::<ById>() as u32, std::ptr::null_mut()) }.ok().ok()?;
    let path = String::from_utf16_lossy(&buf[..(ask.name.Length as usize / 2).min(buf.len())]);
    let (device, letter) = drives.iter().find(|(d, _)| path.get(..d.len()).is_some_and(|p| p.eq_ignore_ascii_case(d)) && path[d.len()..].starts_with('\\'))?;
    Some(format!("{}{}", letter.to_uppercase(), &path[device.len()..]))
}

/// True when we are denied PROCESS_TERMINATE (the process runs elevated or
/// belongs to another user).
pub fn needs_admin(pid: u32) -> bool {
    match unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            false
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// The exe's FileDescription ("Google Chrome"), if it has one.
pub fn file_description(path: &str) -> Option<String> {
    let p = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&p, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&p, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let block = data.as_ptr() as *const c_void;
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let lang = if unsafe { VerQueryValueW(block, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len) }.as_bool()
        && len >= 4
    {
        let pair = unsafe { std::slice::from_raw_parts(ptr as *const u16, 2) };
        format!("{:04x}{:04x}", pair[0], pair[1])
    } else {
        "040904b0".to_string()
    };
    let sub = HSTRING::from(format!("\\StringFileInfo\\{lang}\\FileDescription"));
    if !unsafe { VerQueryValueW(block, &sub, &mut ptr, &mut len) }.as_bool() || len == 0 {
        return None;
    }
    let text = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
    first_string(text)
}

/// Up to the first zero: some programs give a wrong length, and what follows
/// in their resources comes along.
fn first_string(text: &[u16]) -> Option<String> {
    let s = String::from_utf16_lossy(text.split(|c| *c == 0).next()?).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// What is known about processes and programs already, so each is asked about
/// only once.
#[derive(Default)]
pub struct Known {
    procs: HashMap<ProcId, (Option<String>, bool)>,
    /// What programs call themselves, by path.
    names: HashMap<String, Option<String>>,
    drives: Vec<(String, String)>,
}

impl Known {
    /// Its program's path, and whether ending it takes an administrator.
    pub fn proc(&mut self, id: ProcId) -> (Option<String>, bool) {
        if let Some(known) = self.procs.get(&id) {
            return known.clone();
        }
        if self.drives.is_empty() {
            self.drives = drives();
        }
        let known = (exe_path(id.pid).or_else(|| path_by_number(id.pid, &self.drives)), needs_admin(id.pid));
        self.procs.insert(id, known.clone());
        known
    }

    pub fn name(&mut self, path: &str) -> Option<String> {
        if let Some(name) = self.names.get(path) {
            return name.clone();
        }
        let name = file_description(path);
        self.names.insert(path.to_string(), name.clone());
        name
    }

    /// Forgets the processes that have ended.
    pub fn keep(&mut self, alive: &HashSet<ProcId>) {
        self.procs.retain(|id, _| alive.contains(id));
    }
}

/// What decides whether a window makes its program an app.
#[derive(Clone, Copy, Debug)]
struct Seen {
    visible: bool,
    owned: bool,
    tool: bool,
    titled: bool,
    /// Windows keeps it out of sight.
    cloaked: bool,
    /// Because it is on another virtual desktop.
    elsewhere: bool,
}

impl Seen {
    fn is_app(self) -> bool {
        self.visible && self.titled && !self.owned && !self.tool && (!self.cloaked || self.elsewhere)
    }
}

/// The processes with a window the user can switch to. Needs COM.
pub fn windowed() -> HashSet<u32> {
    struct Search {
        desktops: Option<IVirtualDesktopManager>,
        found: HashSet<u32>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: the `Search` below, which outlives EnumWindows.
        let s = unsafe { &mut *(lp.0 as *mut Search) };
        if look_at(hwnd, s.desktops.as_ref()).is_app() {
            s.found.insert(owner_pid(hwnd));
        }
        BOOL(1)
    }
    let desktops = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
    let mut s = Search { desktops, found: HashSet::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut s as isize));
    }
    s.found
}

fn look_at(hwnd: HWND, desktops: Option<&IVirtualDesktopManager>) -> Seen {
    unsafe {
        let visible = IsWindowVisible(hwnd).as_bool();
        let mut cloaked = 0u32;
        if visible {
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
        }
        Seen {
            visible,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            tool: GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0,
            titled: visible && GetWindowTextLengthW(hwnd) > 0,
            cloaked: cloaked != 0,
            elsewhere: cloaked != 0 && desktops.is_some_and(|d| d.IsWindowOnCurrentVirtualDesktop(hwnd).is_ok_and(|here| !here.as_bool())),
        }
    }
}

/// The process a window is for. Store apps' windows belong to a frame of
/// Windows'; the app is the one that draws inside it.
pub fn owner_pid(hwnd: HWND) -> u32 {
    let pid_of = |h: HWND| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut class) } as usize;
    if String::from_utf16_lossy(&class[..n]) != "ApplicationFrameWindow" {
        return pid_of(hwnd);
    }
    unsafe { FindWindowExW(Some(hwnd), None, w!("Windows.UI.Core.CoreWindow"), None) }.map_or_else(|_| pid_of(hwnd), pid_of)
}

/// What doesn't change while the program runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub cpu: String,
    pub cores: usize,
    pub logical: usize,
    /// The speed it was made for.
    pub mhz: u32,
    pub cards: Vec<Card>,
}

pub fn machine() -> Machine {
    Machine {
        cpu: cpu_name().unwrap_or_default(),
        cores: physical_cores(),
        logical: std::thread::available_parallelism().map_or(1, |n| n.get()),
        mhz: cpu_mhz().unwrap_or(0),
        // Asking for them takes a while: `cards` does it on a thread.
        cards: Vec::new(),
    }
}

fn cpu_name() -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = size_of_val(&buf) as u32;
    let path = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, w!("ProcessorNameString"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().ok()?;
    first_string(&buf)
}

fn physical_cores() -> usize {
    let mut len = 0u32;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let first: *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX = buf.as_mut_ptr().cast();
        if len == 0 || GetLogicalProcessorInformationEx(RelationProcessorCore, Some(first), &mut len).is_err() {
            return 0;
        }
        let (mut at, mut cores) = (0usize, 0);
        while at < len as usize {
            // Each entry starts with its kind and its size.
            let size = *buf.as_ptr().cast::<u8>().add(at + 4).cast::<u32>();
            if size == 0 {
                break;
            }
            cores += 1;
            at += size as usize;
        }
        cores
    }
}

/// The graphics cards' names, without Windows' own stand-in for one.
pub fn cpu_mhz() -> Option<u32> {
    let (mut mhz, mut len) = (0u32, 4u32);
    let path = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, w!("~MHz"), RRF_RT_REG_DWORD, None, Some((&raw mut mhz).cast()), Some(&mut len)) }.ok().ok()?;
    Some(mhz)
}

/// Where Windows is, usually `C:\Windows`.
pub fn windows_dir() -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessIoCounters, GetProcessTimes, IO_COUNTERS};

    fn me(all: &[ProcRaw]) -> ProcRaw {
        all.iter().find(|p| p.id.pid == std::process::id()).expect("this process is in the list").clone()
    }

    #[test]
    fn our_own_process_reads_as_windows_documented_calls_say() {
        // Something to count, more than the test's other threads add meanwhile.
        let file = std::env::temp_dir().join(format!("pixelr-io-{}", std::process::id()));
        std::fs::write(&file, vec![7u8; 20 << 20]).unwrap();
        std::fs::remove_file(&file).unwrap();
        let mine = me(&ProcReader::default().read());
        let (mut io, mut t) = (IO_COUNTERS::default(), [FILETIME::default(); 4]);
        let [created, ended, kernel, user] = &mut t;
        unsafe {
            GetProcessIoCounters(GetCurrentProcess(), &mut io).unwrap();
            GetProcessTimes(GetCurrentProcess(), created, ended, kernel, user).unwrap();
        }
        assert_eq!(mine.id.create_time, ft(t[0]));
        let theirs = io.ReadTransferCount + io.WriteTransferCount;
        assert!(mine.counted.io_bytes >= 20 << 20 && theirs - mine.counted.io_bytes < 10 << 20, "{} and {theirs}", mine.counted.io_bytes);
        assert!(mine.mem > 100_000 && mine.image.ends_with(".exe"));
    }

    #[test]
    fn each_processor_is_read() {
        let all = core_times();
        assert_eq!(all.len(), std::thread::available_parallelism().unwrap().get().min(64));
        assert!(all.iter().all(|(idle, all)| idle <= all && *all > 0), "{all:?}");
    }

    #[test]
    fn memory_and_the_machine_make_sense() {
        let m = memory();
        assert!(m.used > 0 && m.used < m.total && m.committed <= m.commit_limit && m.processes > 5 && m.threads > m.processes, "{m:?}");
        let pc = machine();
        assert!(!pc.cpu.is_empty() && pc.cores > 0 && pc.cores <= pc.logical, "{pc:?}");
        assert!(std::path::Path::new(&windows_dir()).join("explorer.exe").exists());
    }

    #[test]
    fn a_program_says_its_own_name() {
        let mut known = Known::default();
        let notepad = format!(r"{}\System32\cmd.exe", windows_dir());
        assert!(known.name(&notepad).is_some_and(|n| !n.is_empty()));
        assert_eq!(known.name(r"C:\no such program.exe"), None);
        let mine = me(&ProcReader::default().read());
        let (path, admin) = known.proc(mine.id);
        assert!(path.unwrap().eq_ignore_ascii_case(&std::env::current_exe().unwrap().to_string_lossy()) && !admin);
        known.keep(&HashSet::new());
        assert!(known.procs.is_empty(), "ended ones are forgotten");
    }

    #[test]
    fn windows_own_processes_have_a_path_too() {
        // Only an administrator may open this one, even to ask its name.
        let all = ProcReader::default().read();
        let one = all.iter().find(|p| p.image.eq_ignore_ascii_case("csrss.exe")).expect("every Windows has it");
        assert!(crate::is_admin() || exe_path(one.id.pid).is_none());
        let (path, _) = Known::default().proc(one.id);
        assert!(path.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&format!(r"{}\System32\csrss.exe", windows_dir()))), "{path:?}");
        assert_eq!(Known::default().proc(ProcId { pid: 4, create_time: 0 }).0, None, "System is no file");
    }

    #[test]
    fn a_window_makes_an_app_only_when_one_can_switch_to_it() {
        let window = Seen { visible: true, owned: false, tool: false, titled: true, cloaked: false, elsewhere: false };
        assert!(window.is_app());
        assert!(!Seen { visible: false, ..window }.is_app());
        assert!(!Seen { owned: true, ..window }.is_app(), "a dialog belongs to its app");
        assert!(!Seen { tool: true, ..window }.is_app());
        assert!(!Seen { titled: false, ..window }.is_app());
        assert!(!Seen { cloaked: true, ..window }.is_app(), "a Store app that sleeps");
        assert!(Seen { cloaked: true, elsewhere: true, ..window }.is_app(), "on another desktop");
    }

    #[test]
    fn a_name_ends_at_its_first_zero() {
        let name = |t: &str| first_string(&t.encode_utf16().collect::<Vec<u16>>());
        assert_eq!(name("Some App\0\08\u{18}\u{1}FileVer").as_deref(), Some("Some App"));
        assert_eq!((name("Other").as_deref(), name("\0x"), name("")), (Some("Other"), None, None));
    }
}
