//! Устройства звука: громкость, устройство вывода, программы, микрофоны, спектр.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use tauri::{AppHandle, State};
#[cfg(windows)]
use tauri::{Emitter, Manager};
#[cfg(windows)]
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
#[cfg(windows)]
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
#[cfg(windows)]
use windows_core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT};

use crate::patience::Lane;

// These read commands are polled repeatedly, not only on direct user input.
const AUDIO_READ: std::time::Duration = std::time::Duration::from_secs(3);
#[cfg(windows)]
use crate::island;
#[cfg(windows)]
use crate::settings::Current;
#[cfg(target_os = "linux")]
use crate::linux::audio as os;
#[cfg(target_os = "linux")]
pub use crate::linux::audio::{microphone_muted, toggle_microphones};

#[derive(Clone, Serialize)]
pub struct Volume {
    /// 0..100.
    pub level: u8,
    pub muted: bool,
    pub device: String,
}

#[derive(Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Default, Serialize)]
pub struct Devices {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

#[derive(Serialize)]
pub struct AppVolume {
    pub pid: u32,
    pub name: String,
    pub level: u8,
    pub muted: bool,
}

#[cfg(windows)]
fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe {
        // Повторная инициализация потока безвредна.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

#[cfg(windows)]
unsafe fn take_string(raw: PWSTR) -> String {
    let text = raw.to_string().unwrap_or_default();
    CoTaskMemFree(Some(raw.0 as *const _));
    text
}

#[cfg(windows)]
fn name_of(device: &IMMDevice) -> String {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|value| value.to_string())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
/// Выбранное в настройках устройство, а если его нет — устройство Windows.
fn chosen(app: &AppHandle, flow: EDataFlow, role: ERole) -> windows::core::Result<IMMDevice> {
    let enumerator = enumerator()?;
    let id = app
        .state::<Current>()
        .0
        .lock()
        .map(|s| if flow == eRender { s.volume_device.clone() } else { s.mic_device.clone() })
        .unwrap_or_default();
    unsafe {
        if !id.is_empty() {
            if let Ok(device) = enumerator.GetDevice(&HSTRING::from(id)) {
                return Ok(device);
            }
        }
        enumerator.GetDefaultAudioEndpoint(flow, role)
    }
}

#[cfg(windows)]
fn endpoint(device: &IMMDevice) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

#[cfg(windows)]
fn active(flow: EDataFlow) -> windows::core::Result<Vec<IMMDevice>> {
    let enumerator = enumerator()?;
    unsafe {
        let list = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?).map(|i| list.Item(i)).collect()
    }
}

#[cfg(windows)]
fn describe(flow: EDataFlow) -> Vec<Device> {
    let id_of = |device: &IMMDevice| unsafe { device.GetId().map(|raw| take_string(raw)) };
    let default = enumerator()
        .and_then(|e| unsafe { e.GetDefaultAudioEndpoint(flow, eMultimedia) })
        .and_then(|d| id_of(&d))
        .unwrap_or_default();
    active(flow)
        .unwrap_or_default()
        .iter()
        .filter_map(|device| {
            let id = id_of(device).ok()?;
            Some(Device {
                default: id == default,
                name: name_of(device),
                id,
            })
        })
        .collect()
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn audio_devices() -> Devices {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, || Devices {
        outputs: describe(eRender),
        inputs: describe(eCapture),
    }).unwrap_or_default()
}

#[cfg(windows)]
/// `None`, если в системе нет устройства вывода.
#[tauri::command(async)]
pub fn volume(app: AppHandle) -> Option<Volume> {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, move || {
        let read = || -> windows::core::Result<Volume> {
            let device = chosen(&app, eRender, eMultimedia)?;
            let endpoint = endpoint(&device)?;
            unsafe {
                Ok(Volume {
                    level: (endpoint.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
                    muted: endpoint.GetMute()?.as_bool(),
                    device: name_of(&device),
                })
            }
        };
        read().ok()
    }).flatten()
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn set_volume(level: Option<u8>, muted: Option<bool>, app: AppHandle) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let endpoint = endpoint(&chosen(&app, eRender, eMultimedia)?)?;
        unsafe {
            if let Some(level) = level {
                let scalar = f32::from(level.min(100)) / 100.0;
                endpoint.SetMasterVolumeLevelScalar(scalar, std::ptr::null())?;
            }
            if let Some(muted) = muted {
                endpoint.SetMute(muted, std::ptr::null())?;
            }
        }
        Ok(())
    };
    run().map_err(|e| e.message())
}

#[cfg(windows)]
/// Нажатие клавиши громкости: как и Windows, меняет устройство по умолчанию.
pub fn press(key: crate::volkeys::Key) -> windows::core::Result<Volume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let device = enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let endpoint = endpoint(&device)?;
        let level = (endpoint.GetMasterVolumeLevelScalar()? * 100.0).round() as u8;
        let muted = endpoint.GetMute()?.as_bool();
        let (to, mute) = crate::volkeys::next(level, muted, key);
        if to != level {
            endpoint.SetMasterVolumeLevelScalar(f32::from(to) / 100.0, std::ptr::null())?;
        }
        if mute != muted {
            endpoint.SetMute(mute, std::ptr::null())?;
        }
        Ok(Volume { level: to, muted: mute, device: name_of(&device) })
    }
}

#[cfg(windows)]
// Смена устройства вывода: официального API нет, так делают все переключатели.
// Используется один метод, остальные описаны только ради его места в таблице.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

#[cfg(windows)]
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[cfg(windows)]
#[tauri::command(async)]
pub fn set_default_output(id: String) -> Result<(), String> {
    // Переключать можно только на то, что есть в списке.
    if !describe(eRender).iter().any(|d| d.id == id) {
        return Err(crate::i18n::tr("Такого устройства нет", "Device not found").into());
    }
    let run = || -> windows::core::Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
            let id = HSTRING::from(id.as_str());
            for role in [eConsole, eMultimedia, eCommunications] {
                policy.set_default_endpoint(PCWSTR(id.as_ptr()), role).ok()?;
            }
            Ok(())
        }
    };
    run().map_err(|e| e.message())
}

#[cfg(windows)]
/// Громкости программ на выбранном устройстве; `change` применяется к одной из них.
fn sessions(
    app: &AppHandle,
    change: Option<(u32, Option<u8>, Option<bool>)>,
) -> windows::core::Result<Vec<AppVolume>> {
    let device = chosen(app, eRender, eMultimedia)?;
    let mut found: Vec<AppVolume> = Vec::new();
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
            let pid = control.GetProcessId().unwrap_or(0);
            // 0 — системные звуки.
            if pid == 0 {
                continue;
            }
            let volume: ISimpleAudioVolume = control.cast()?;
            if let Some((target, level, muted)) = change {
                if target == pid {
                    if let Some(level) = level {
                        volume.SetMasterVolume(f32::from(level.min(100)) / 100.0, std::ptr::null())?;
                    }
                    if let Some(muted) = muted {
                        volume.SetMute(muted, std::ptr::null())?;
                    }
                }
            }
            let name = island::process_name(pid).trim_end_matches(".exe").to_string();
            if !name.is_empty() && !found.iter().any(|a| a.name == name) {
                found.push(AppVolume {
                    pid,
                    name,
                    level: (volume.GetMasterVolume()? * 100.0).round() as u8,
                    muted: volume.GetMute()?.as_bool(),
                });
            }
        }
    }
    Ok(found)
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn app_volumes(app: AppHandle) -> Vec<AppVolume> {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, move || sessions(&app, None).unwrap_or_default()).unwrap_or_default()
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn set_app_volume(
    pid: u32,
    level: Option<u8>,
    muted: Option<bool>,
    app: AppHandle,
) -> Result<(), String> {
    sessions(&app, Some((pid, level, muted)))
        .map(drop)
        .map_err(|e| e.message())
}

#[cfg(windows)]
/// Микрофоны, которыми управляет остров: выбранный или все сразу.
fn microphones(app: &AppHandle) -> windows::core::Result<Vec<IAudioEndpointVolume>> {
    let picked = app
        .state::<Current>()
        .0
        .lock()
        .is_ok_and(|s| !s.mic_device.is_empty());
    let devices = if picked {
        vec![chosen(app, eCapture, eCommunications)?]
    } else {
        active(eCapture)?
    };
    devices.iter().map(endpoint).collect()
}

#[cfg(windows)]
pub fn microphone_muted(app: &AppHandle) -> bool {
    microphones(app).is_ok_and(|list| {
        !list.is_empty()
            && list
                .iter()
                .all(|m| unsafe { m.GetMute() }.is_ok_and(|muted| muted.as_bool()))
    })
}

#[cfg(windows)]
/// Слушает ли какая-нибудь программа микрофон прямо сейчас.
pub fn microphone_in_use() -> bool {
    let busy = |device: &IMMDevice| -> windows::core::Result<bool> {
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                if list.GetSession(i)?.GetState()? == AudioSessionStateActive {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    active(eCapture).is_ok_and(|devices| devices.iter().any(|d| busy(d).unwrap_or(false)))
}

#[cfg(windows)]
/// Выключает или включает; возвращает новое состояние «выключен».
pub fn toggle_microphones(app: &AppHandle) -> Result<bool, String> {
    let next = !microphone_muted(app);
    let list = microphones(app).map_err(|e| e.message())?;
    if list.is_empty() {
        return Err(crate::i18n::tr("Микрофон не найден", "Microphone not found").into());
    }
    for microphone in list {
        unsafe { microphone.SetMute(next, std::ptr::null()) }.map_err(|e| e.message())?;
    }
    Ok(next)
}

pub const BANDS: usize = 24;

/// Сила частоты в куске звука (алгоритм Гёрцеля).
fn strength(samples: &[f32], rate: f32, frequency: f32) -> f32 {
    let coefficient = 2.0 * (std::f32::consts::TAU * frequency / rate).cos();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for &sample in samples {
        let next = sample + coefficient * a - b;
        b = a;
        a = next;
    }
    (a * a + b * b - coefficient * a * b).max(0.0).sqrt() / samples.len().max(1) as f32
}

/// Полосы от низких к высоким, каждая от 0 до 1.
pub fn spectrum(samples: &[f32], rate: f32) -> Vec<f32> {
    (0..BANDS)
        .map(|i| {
            // От 60 Гц до 12 кГц с равным шагом на слух.
            let frequency = 60.0 * 200f32.powf(i as f32 / (BANDS - 1) as f32);
            // Верхние частоты тише по природе, поэтому им добавлено.
            (strength(samples, rate, frequency) * (8.0 + i as f32 * 1.5)).sqrt().min(1.0)
        })
        .collect()
}

#[derive(Default)]
pub struct Spectrum(Arc<AtomicBool>);

/// Слушает то, что играет компьютер, пока интерфейс этого просит.
#[cfg(windows)]
#[tauri::command(async)]
pub fn spectrum_set(on: bool, app: AppHandle, state: State<'_, Spectrum>) {
    let running = state.0.clone();
    if running.swap(on, Ordering::SeqCst) || !on {
        return;
    }
    thread::spawn(move || {
        let samples = Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
        let open = || -> Option<(cpal::Stream, f32)> {
            let device = cpal::default_host().default_output_device()?;
            let config = device.default_output_config().ok()?;
            let channels = usize::from(config.channels());
            let rate = config.sample_rate() as f32;
            let sink = samples.clone();
            let stream = crate::voice::input_stream(&device, config, move |data| {
                if let Ok(mut sink) = sink.lock() {
                    sink.extend(crate::sound::remix(data, channels, 1));
                    let extra = sink.len().saturating_sub(2048);
                    sink.drain(..extra);
                }
            })
            .ok()?;
            stream.play().ok()?;
            Some((stream, rate))
        };
        let Some((_stream, rate)) = open() else {
            running.store(false, Ordering::SeqCst);
            return;
        };
        while running.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(50));
            let chunk = samples.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
            let _ = app.emit("spectrum", spectrum(&chunk, rate));
        }
    });
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn spectrum_set(on: bool, app: AppHandle, state: State<'_, Spectrum>) {
    let running = state.0.clone();
    if running.swap(on, Ordering::SeqCst) || !on {
        return;
    }
    os::listen(app, running);
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn audio_devices() -> Devices {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, os::devices).unwrap_or_default()
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn volume(app: AppHandle) -> Option<Volume> {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, move || os::volume(&app)).flatten()
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn set_volume(level: Option<u8>, muted: Option<bool>, app: AppHandle) -> Result<(), String> {
    os::set_volume(&app, level, muted)
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn set_default_output(id: String) -> Result<(), String> {
    // Переключать можно только на то, что есть в списке.
    if !os::devices().outputs.iter().any(|d| d.id == id) {
        return Err(crate::i18n::tr("Такого устройства нет", "Device not found").into());
    }
    os::set_default_output(&id)
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn app_volumes(app: AppHandle) -> Vec<AppVolume> {
    static LANE: Lane = Lane::new();
    LANE.ask(AUDIO_READ, move || os::app_volumes(&app)).unwrap_or_default()
}

#[cfg(target_os = "linux")]
#[tauri::command(async)]
pub fn set_app_volume(pid: u32, level: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    os::set_app_volume(pid, level, muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_tone_lights_the_low_bands() {
        let tone: Vec<f32> = (0..2048)
            .map(|i| (std::f32::consts::TAU * 80.0 * i as f32 / 48_000.0).sin())
            .collect();
        let bands = spectrum(&tone, 48_000.0);
        let low: f32 = bands[..4].iter().sum();
        let high: f32 = bands[BANDS - 4..].iter().sum();
        assert!(low > high * 3.0, "{bands:?}");
        assert!(spectrum(&[0.0; 512], 48_000.0).iter().all(|&b| b == 0.0));
    }
}
