//! Вкладка «Управление»: радио, тема, яркость, нагрузка и питание.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{
    BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::IPropertyValue;
use windows::Networking::Connectivity::NetworkInformation;
use windows_collections::IIterable;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{FILETIME, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
use winreg::RegKey;

use crate::patience::Lane;

const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[derive(Serialize)]
pub struct Switches {
    /// `None`, если такого радио в компьютере нет.
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    network: String,
    #[serde(rename = "wifiName")]
    wifi_name: Option<String>,
    #[serde(rename = "energySaver")]
    energy_saver: Option<bool>,
    dark: bool,
}

/// Столько ждём Windows. Радиомодули она опрашивает внутри самого вызова,
/// поэтому ограничить можно только весь вызов целиком.
const RADIO: Duration = Duration::from_secs(5);
const NETWORK: Duration = Duration::from_secs(3);
/// Устройств бывает много, и спящие отвечают не сразу.
pub const DEVICES: Duration = Duration::from_secs(9);

static RADIOS: Lane = Lane::new();
static NETWORKS: Lane = Lane::new();
static BLUETOOTH: Lane = Lane::new();

fn radio(kind: RadioKind) -> windows::core::Result<Option<Radio>> {
    for radio in Radio::GetRadiosAsync()?.join()? {
        if radio.Kind()? == kind {
            return Ok(Some(radio));
        }
    }
    Ok(None)
}

/// Включены ли Wi-Fi и Bluetooth; `None`, если такого радио нет.
type Radios = (Option<bool>, Option<bool>);

fn read_radios() -> Radios {
    let mut found = (None, None);
    for radio in Radio::GetRadiosAsync().and_then(|all| all.join()).into_iter().flatten() {
        let (Ok(kind), Ok(state)) = (radio.Kind(), radio.State()) else { continue };
        let place = match kind {
            RadioKind::WiFi => &mut found.0,
            RadioKind::Bluetooth => &mut found.1,
            _ => continue,
        };
        place.get_or_insert(state == RadioState::On);
    }
    found
}

/// Пока Windows молчит, показывается последнее известное.
fn radios() -> Radios {
    static LAST: Mutex<Radios> = Mutex::new((None, None));
    let found = RADIOS.ask(RADIO, read_radios);
    let Ok(mut last) = LAST.lock() else { return found.unwrap_or_default() };
    if let Some(found) = found {
        *last = found;
    }
    *last
}

fn network_profile() -> (String, Option<String>) {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok();
    // Имя Ethernet/VPN и название профиля подключения — не SSID Wi-Fi.
    let wifi_name = profile
        .as_ref()
        .filter(|p| p.IsWlanConnectionProfile().ok() == Some(true))
        .and_then(|p| p.WlanConnectionProfileDetails().ok()?.GetConnectedSsid().ok())
        .map(|ssid| ssid.to_string())
        .filter(|ssid| !ssid.is_empty());
    let network = profile.and_then(|p| p.ProfileName().ok())
        .map(|name| name.to_string()).unwrap_or_default();
    (network, wifi_name)
}

fn dark_theme() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(THEME_KEY)
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|light| light == 0)
}

fn saver_flag(flag: u8) -> Option<bool> {
    match flag {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn energy_saver() -> Option<bool> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: буфер жив до возврата функции, при ошибке его не читаем.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    saver_flag(status.SystemStatusFlag)
}

#[tauri::command(async)]
pub fn switches() -> Switches {
    let (wifi, bluetooth) = radios();
    let (network, wifi_name) = NETWORKS.ask(NETWORK, network_profile).unwrap_or_default();
    Switches {
        wifi,
        bluetooth,
        wifi_name,
        energy_saver: energy_saver(),
        network,
        dark: dark_theme(),
    }
}

#[tauri::command(async)]
pub fn set_radio(kind: String, on: bool) -> Result<(), String> {
    let kind = match kind.as_str() {
        "wifi" => RadioKind::WiFi,
        "bluetooth" => RadioKind::Bluetooth,
        _ => return Err(crate::i18n::tr("Неизвестное радио", "Unknown radio").into()),
    };
    let deadline = Instant::now() + RADIO;
    let timeout = || crate::i18n::tr("Windows не отвечает; изменение не подтверждено", "Windows is not responding; the change is not confirmed").to_string();
    RADIOS.ask(RADIO, move || {
        let adapter = radio(kind)
            .map_err(|e| e.message())?
            .ok_or(crate::i18n::tr("Такого адаптера нет", "Adapter not found"))?;
        // Never start a new state change after the caller has timed out.
        if Instant::now() >= deadline {
            return Err(timeout());
        }
        let status = adapter
            .SetStateAsync(if on { RadioState::On } else { RadioState::Off })
            .and_then(|op| op.join())
            .map_err(|e| e.message())?;
        radio_result(status)
    }).ok_or_else(timeout)?
}

fn radio_result(status: RadioAccessStatus) -> Result<(), String> {
    // Завершённая WinRT-операция может содержать отказ, а не только Allowed.
    match status {
        RadioAccessStatus::Allowed => Ok(()),
        RadioAccessStatus::DeniedByUser => {
            Err(crate::i18n::tr("Доступ к радиомодулю не разрешён пользователем", "Radio access was denied by the user").into())
        }
        RadioAccessStatus::DeniedBySystem => {
            Err(crate::i18n::tr("Windows не разрешила изменить состояние радиомодуля", "Windows did not permit changing the radio state").into())
        }
        _ => Err(crate::i18n::tr("Не удалось подтвердить переключение радиомодуля", "Could not confirm the radio switch").into()),
    }
}

#[tauri::command(async)]
pub fn set_dark(on: bool) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(THEME_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    let light = u32::from(!on);
    for value in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        key.set_value(value, &light).map_err(|e| e.to_string())?;
    }
    // Открытые программы перечитывают тему по этому сообщению.
    let name = w!("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(name.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Device {
    name: String,
    connected: bool,
    battery: Option<u8>,
}

/// Заряд по именам устройств, которые его сообщают.
pub fn batteries() -> Vec<(String, u8)> {
    const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    let read = || -> windows::core::Result<Vec<(String, u8)>> {
        let wanted: IIterable<HSTRING> = vec![HSTRING::from(BATTERY)].into();
        let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &HSTRING::new(),
            &wanted,
            DeviceInformationKind::Device,
        )?
        .join()?;
        let mut found = Vec::new();
        for info in all {
            let level = info
                .Properties()?
                .Lookup(&HSTRING::from(BATTERY))
                .and_then(|value| value.cast::<IPropertyValue>())
                .and_then(|value| value.GetUInt8());
            if let Ok(level) = level {
                if level <= 100 {
                    found.push((info.Name()?.to_string(), level));
                }
            }
        }
        Ok(found)
    };
    read().unwrap_or_default()
}

/// Вид устройства по классу Bluetooth: старший класс и признаки мыши и клавиатуры.
fn classic_kind(major: i32, raw: u32) -> &'static str {
    match major {
        2 => "phone",
        4 => "headphones",
        // Периферия: биты 7 и 6 говорят, клавиатура это или указатель.
        5 => match (raw >> 6) & 0b11 {
            1 => "keyboard",
            2 | 3 => "mouse",
            _ if (raw >> 2) & 0b1111 <= 2 => "gamepad",
            _ => "other",
        },
        _ => "other",
    }
}

/// Вид устройства Bluetooth LE по его «внешности» (категория и подкатегория).
fn appearance_kind(category: u16, subcategory: u16) -> &'static str {
    match (category, subcategory) {
        (1, _) => "phone",
        (15, 1) => "keyboard",
        (15, 2) => "mouse",
        (15, 3 | 4) => "gamepad",
        (33 | 37, _) => "headphones",
        _ => "other",
    }
}

pub struct Paired {
    pub name: String,
    pub connected: bool,
    pub kind: &'static str,
}

pub fn paired() -> windows::core::Result<Vec<Paired>> {
    let mut found: Vec<Paired> = Vec::new();
    let mut add = |name: String, connected: bool, kind: &'static str| {
        if name.is_empty() {
            return;
        }
        match found.iter_mut().find(|known| known.name == name) {
            Some(entry) => {
                entry.connected |= connected;
                if entry.kind == "other" {
                    entry.kind = kind;
                }
            }
            None => found.push(Paired { name, connected, kind }),
        }
    };

    let classic = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    for info in DeviceInformation::FindAllAsyncAqsFilter(&classic)?.join()? {
        let device = BluetoothDevice::FromIdAsync(&info.Id()?).and_then(|op| op.join()).ok();
        let connected = device
            .as_ref()
            .and_then(|d| d.ConnectionStatus().ok())
            .is_some_and(|status| status == BluetoothConnectionStatus::Connected);
        let kind = device
            .and_then(|d| d.ClassOfDevice().ok())
            .and_then(|c| Some(classic_kind(c.MajorClass().ok()?.0, c.RawValue().ok()?)))
            .unwrap_or("other");
        add(info.Name()?.to_string(), connected, kind);
    }
    let low_energy = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?;
    for info in DeviceInformation::FindAllAsyncAqsFilter(&low_energy)?.join()? {
        let device = BluetoothLEDevice::FromIdAsync(&info.Id()?).and_then(|op| op.join()).ok();
        let connected = device
            .as_ref()
            .and_then(|d| d.ConnectionStatus().ok())
            .is_some_and(|status| status == BluetoothConnectionStatus::Connected);
        let kind = device
            .and_then(|d| d.Appearance().ok())
            .and_then(|a| Some(appearance_kind(a.Category().ok()?, a.SubCategory().ok()?)))
            .unwrap_or("other");
        add(info.Name()?.to_string(), connected, kind);
    }
    Ok(found)
}

#[tauri::command(async)]
pub fn bluetooth_devices() -> Vec<Device> {
    BLUETOOTH.ask(DEVICES, known_devices).unwrap_or_default()
}

fn known_devices() -> Vec<Device> {
    let levels = batteries();
    let mut devices: Vec<Device> = paired()
        .unwrap_or_default()
        .into_iter()
        .map(|Paired { name, connected, .. }| Device {
            battery: connected
                .then(|| levels.iter().find(|(n, _)| n.starts_with(&name)).map(|(_, l)| *l))
                .flatten(),
            name,
            connected,
        })
        .collect();
    devices.sort_by_key(|d| !d.connected);
    devices
}

/// Мониторы, которыми можно управлять по кабелю. Закрываются после `action`.
fn with_monitors(mut action: impl FnMut(&PHYSICAL_MONITOR)) {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> windows::core::BOOL {
        (*(list.0 as *mut Vec<HMONITOR>)).push(monitor);
        true.into()
    }
    let mut screens: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut screens as *mut _ as isize),
        );
        for screen in screens {
            let mut count = 0;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count).is_err() || count == 0 {
                continue;
            }
            let mut physical = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(screen, &mut physical).is_err() {
                continue;
            }
            physical.iter().for_each(&mut action);
            let _ = DestroyPhysicalMonitors(&physical);
        }
    }
}

#[derive(Serialize)]
pub struct Screen {
    name: String,
    level: u8,
}

#[tauri::command(async)]
pub fn brightness() -> Vec<Screen> {
    let mut screens = Vec::new();
    with_monitors(|monitor| {
        let (mut min, mut current, mut max) = (0, 0, 0);
        let ok = unsafe {
            GetMonitorBrightness(monitor.hPhysicalMonitor, &mut min, &mut current, &mut max)
        };
        if ok == 0 || max <= min {
            return;
        }
        // Структура упакована, поэтому имя копируется перед чтением.
        let description = monitor.szPhysicalMonitorDescription;
        let end = description.iter().position(|&c| c == 0).unwrap_or(description.len());
        screens.push(Screen {
            name: String::from_utf16_lossy(&description[..end]),
            level: ((current.saturating_sub(min)) * 100 / (max - min)) as u8,
        });
    });
    screens
}

/// `index` — номер среди тех, что вернула `brightness`; `None` — все сразу.
#[tauri::command(async)]
pub fn set_brightness(index: Option<usize>, level: u8) -> Result<(), String> {
    let mut position = 0;
    let mut changed = false;
    with_monitors(|monitor| {
        let (mut min, mut current, mut max) = (0, 0, 0);
        unsafe {
            if GetMonitorBrightness(monitor.hPhysicalMonitor, &mut min, &mut current, &mut max) == 0
                || max <= min
            {
                return;
            }
            if index.is_none_or(|wanted| wanted == position) {
                let value = min + (max - min) * u32::from(level.min(100)) / 100;
                changed |= SetMonitorBrightness(monitor.hPhysicalMonitor, value) != 0;
            }
        }
        position += 1;
    });
    if changed {
        Ok(())
    } else {
        Err(crate::i18n::tr("Монитор не даёт менять яркость", "The monitor does not support brightness control").into())
    }
}

#[derive(Serialize)]
pub struct Load {
    cpu: u8,
    memory: u8,
    gpu: Option<u8>,
    /// Байт в секунду.
    down: u64,
    up: u64,
}

struct Sample {
    at: Instant,
    idle: u64,
    total: u64,
    received: u64,
    sent: u64,
}

/// Счётчик видеокарты. Хранится числами, чтобы состояние можно было делить между потоками.
struct Gpu {
    query: isize,
    counter: isize,
}

#[derive(Default)]
pub struct Meter(Mutex<(Option<Sample>, Option<Gpu>)>);

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub(crate) fn traffic() -> (u64, u64) {
    let (mut received, mut sent) = (0, 0);
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for row in rows {
            // Только настоящие адаптеры: фильтры и виртуальные слои повторяют их трафик.
            let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
            if hardware && row.OperStatus == IfOperStatusUp {
                received += row.InOctets;
                sent += row.OutOctets;
            }
        }
        FreeMibTable(table as *const _);
    }
    (received, sent)
}

fn open_gpu() -> Option<Gpu> {
    unsafe {
        let mut query = PDH_HQUERY::default();
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
            return None;
        }
        let mut counter = PDH_HCOUNTER::default();
        let path = w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
        if PdhAddEnglishCounterW(query, path, 0, &mut counter) != 0 {
            return None;
        }
        PdhCollectQueryData(query);
        Some(Gpu {
            query: query.0 as isize,
            counter: counter.0 as isize,
        })
    }
}

fn read_gpu(gpu: &Gpu) -> Option<u8> {
    unsafe {
        if PdhCollectQueryData(PDH_HQUERY(gpu.query as *mut _)) != 0 {
            return None;
        }
        let counter = PDH_HCOUNTER(gpu.counter as *mut _);
        let (mut size, mut count) = (0, 0);
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
            != PDH_MORE_DATA
        {
            return None;
        }
        // Буфер из u64, чтобы структуры в нём были выровнены.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let items = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items))
            != 0
        {
            return None;
        }
        let total: f64 = std::slice::from_raw_parts(items, count as usize)
            .iter()
            .map(|item| item.FmtValue.Anonymous.doubleValue)
            .sum();
        Some(total.clamp(0.0, 100.0).round() as u8)
    }
}

/// Первый вызов только запоминает точку отсчёта.
#[tauri::command(async)]
pub fn load_meter(meter: State<'_, Meter>) -> Result<Load, String> {
    let mut state = meter.0.lock().map_err(|e| e.to_string())?;

    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
        .map_err(|e| e.message())?;
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut memory) }.map_err(|e| e.message())?;
    let (received, sent) = traffic();
    // В ядро уже входит простой.
    let sample = Sample {
        at: Instant::now(),
        idle: ticks(idle),
        total: ticks(kernel) + ticks(user),
        received,
        sent,
    };

    let mut load = Load {
        cpu: 0,
        memory: memory.dwMemoryLoad as u8,
        gpu: None,
        down: 0,
        up: 0,
    };
    if let Some(before) = &state.0 {
        let total = sample.total.saturating_sub(before.total);
        let idle = sample.idle.saturating_sub(before.idle);
        if total > 0 {
            load.cpu = (total.saturating_sub(idle) * 100 / total) as u8;
        }
        let seconds = sample.at.duration_since(before.at).as_secs_f64().max(0.001);
        load.down = (sample.received.saturating_sub(before.received) as f64 / seconds) as u64;
        load.up = (sample.sent.saturating_sub(before.sent) as f64 / seconds) as u64;
    }
    state.0 = Some(sample);

    if state.1.is_none() {
        state.1 = open_gpu();
    } else {
        load.gpu = state.1.as_ref().and_then(read_gpu);
    }
    Ok(load)
}

#[tauri::command(async)]
pub fn sleep_computer() -> Result<(), String> {
    if unsafe { SetSuspendState(false, false, false) } {
        Ok(())
    } else {
        Err(crate::i18n::tr("Windows не разрешила сон", "Windows did not permit sleep").into())
    }
}

#[cfg(test)]
mod quick_controls_tests {
    use super::*;

    #[test]
    fn only_accepted_radio_requests_succeed() {
        assert!(radio_result(RadioAccessStatus::Allowed).is_ok());
        for status in [
            RadioAccessStatus::DeniedBySystem,
            RadioAccessStatus::DeniedByUser,
            RadioAccessStatus::Unspecified,
        ] {
            assert!(radio_result(status).is_err());
        }
    }

    #[test]
    fn unknown_energy_saver_state_is_not_off() {
        assert_eq!(saver_flag(0), Some(false));
        assert_eq!(saver_flag(1), Some(true));
        assert_eq!(saver_flag(255), None);
    }
}
