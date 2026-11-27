//! Громкость устройства вывода по умолчанию.

use serde::Serialize;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

#[derive(Serialize)]
pub struct Volume {
    /// 0..100.
    level: u8,
    muted: bool,
    device: String,
}

fn device() -> windows::core::Result<IMMDevice> {
    unsafe {
        // Повторная инициализация потока безвредна.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

fn endpoint(device: &IMMDevice) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

fn read() -> windows::core::Result<Volume> {
    let device = device()?;
    let endpoint = endpoint(&device)?;
    unsafe {
        let name = device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|value| value.to_string())
            .unwrap_or_default();
        Ok(Volume {
            level: (endpoint.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
            muted: endpoint.GetMute()?.as_bool(),
            device: name,
        })
    }
}

/// `None`, если в системе нет устройства вывода.
#[tauri::command(async)]
pub fn volume() -> Option<Volume> {
    read().ok()
}

#[tauri::command(async)]
pub fn set_volume(level: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let endpoint = endpoint(&device()?)?;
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
