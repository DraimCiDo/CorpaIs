use serde::Serialize;

#[derive(Serialize)]
pub struct Battery {
    percent: u8,
    charging: bool,
}

/// `None` на компьютерах без батареи.
#[tauri::command]
pub fn battery() -> Option<Battery> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

        // SAFETY: структура из простых чисел, функция только заполняет её.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return None;
        }
        // 128 — батареи нет, 255 — состояние неизвестно.
        if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100 {
            return None;
        }
        Some(Battery {
            percent: status.BatteryLifePercent,
            charging: status.ACLineStatus == 1,
        })
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_dir("/sys/class/power_supply")
            .ok()?
            .flatten()
            .find_map(|entry| {
                let read = |name: &str| {
                    std::fs::read_to_string(entry.path().join(name))
                        .map(|v| v.trim().to_string())
                        .unwrap_or_default()
                };
                // «Device» — батарея мыши или геймпада, а не компьютера.
                if read("type") != "Battery" || read("scope") == "Device" {
                    return None;
                }
                Some(Battery {
                    percent: read("capacity").parse::<u8>().ok()?.min(100),
                    charging: read("status") != "Discharging",
                })
            })
    }
}
