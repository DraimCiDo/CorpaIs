// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Windows' services: which there are, whether they run, and starting or
//! stopping one (which takes an administrator).

use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, ERROR_MORE_DATA};
use windows::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, ENUM_SERVICE_TYPE, QueryServiceConfig2W, SERVICE_CHANGE_CONFIG, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_DELAYED_AUTO_START_INFO, SERVICE_ERROR, SERVICE_NO_CHANGE,
    CloseServiceHandle, ControlService, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_ENUM_PROCESS_INFO,
    SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_QUERY_CONFIG, SERVICE_RUNNING,
    SERVICE_START, SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32, StartServiceW,
};
use windows::core::{HSTRING, PCWSTR, Result};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Running,
    Stopped,
    /// Starting, stopping or paused.
    Between,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Service {
    pub name: String,
    pub title: String,
    pub state: State,
    /// The process it runs in; 0 while it doesn't.
    pub pid: u32,
    pub start: &'static str,
}

/// Closed when dropped.
struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

fn manager(access: u32) -> Result<Handle> {
    unsafe { OpenSCManagerW(None, None, access) }.map(Handle)
}

pub fn all() -> Vec<Service> {
    let Ok(scm) = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) else { return Vec::new() };
    // As much as Windows takes at once; what doesn't fit comes next time.
    let mut buf = vec![0u64; 32 * 1024];
    let mut found = Vec::new();
    let mut next = 0u32;
    loop {
        let (mut needed, mut count) = (0u32, 0u32);
        let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8) };
        let read = unsafe { EnumServicesStatusExW(scm.0, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, Some(bytes), &mut needed, &mut count, Some(&mut next), PCWSTR::null()) };
        let more = read.as_ref().is_err_and(|e| e.code() == ERROR_MORE_DATA.to_hresult());
        if let Err(e) = &read && !more {
            crate::log::debug(&format!("the services can't be read: {e}"));
            return found;
        }
        // SAFETY: Windows wrote `count` entries; their texts are in the same buffer.
        let all = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), count as usize) };
        found.extend(all.iter().filter_map(|s| service(&scm, s)));
        if !more || count == 0 {
            return found;
        }
    }
}

fn service(scm: &Handle, s: &ENUM_SERVICE_STATUS_PROCESSW) -> Option<Service> {
    let (name, title) = unsafe { (s.lpServiceName.to_string().ok()?, s.lpDisplayName.to_string().ok()?) };
    let state = match s.ServiceStatusProcess.dwCurrentState {
        SERVICE_RUNNING => State::Running,
        SERVICE_STOPPED => State::Stopped,
        _ => State::Between,
    };
    Some(Service { start: start_of(scm, &name), pid: s.ServiceStatusProcess.dwProcessId, name, title, state })
}

fn start_of(scm: &Handle, name: &str) -> &'static str {
    let Ok(service) = (unsafe { OpenServiceW(scm.0, &HSTRING::from(name), SERVICE_QUERY_CONFIG) }).map(Handle) else { return "" };
    let mut buf = [0u64; 1024];
    let mut needed = 0;
    let config: *mut QUERY_SERVICE_CONFIGW = buf.as_mut_ptr().cast();
    if unsafe { QueryServiceConfigW(service.0, Some(config), size_of_val(&buf) as u32, &mut needed) }.is_err() {
        return "";
    }
    match unsafe { (*config).dwStartType } {
        SERVICE_AUTO_START if is_late(&service) => "С задержкой",
        SERVICE_AUTO_START => "Сразу",
        SERVICE_DEMAND_START => "По требованию",
        SERVICE_DISABLED => "Отключена",
        _ => "",
    }
}

/// Starts or stops a service. Windows does it after this returns.
pub fn set_running(name: &str, run: bool) -> Result<()> {
    let scm = manager(SC_MANAGER_CONNECT)?;
    let service = Handle(unsafe { OpenServiceW(scm.0, &HSTRING::from(name), if run { SERVICE_START } else { SERVICE_STOP })? });
    unsafe {
        if run {
            StartServiceW(service.0, None)
        } else {
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut SERVICE_STATUS::default())
        }
    }
}

/// How a service starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Automatic,
    /// Some time after the others.
    Late,
    ByHand,
    Off,
}

pub const STARTS: [(Start, &str); 4] = [(Start::Automatic, "Сразу"), (Start::Late, "С задержкой"), (Start::ByHand, "По требованию"), (Start::Off, "Отключена")];

/// Without these Windows doesn't start, or nobody can sign in any more.
const NEEDED: [&str; 24] = [
    // Without the first of these nobody can become administrator to undo it.
    "appinfo", "textinputmanagementservice", "winmgmt", "nsi", "dhcp", "keyiso",
    "rpcss", "dcomlaunch", "rpceptmapper", "lsm", "samss", "plugplay", "power", "profsvc", "usermanager", "brokerinfrastructure", "systemeventsbroker", "coremessagingregistrar", "staterepository", "gpsvc", "schedule",
    "eventlog", "bfe", "cryptsvc",
];

/// Whether this one has to start for Windows to work.
pub fn is_needed(name: &str) -> bool {
    NEEDED.contains(&name.to_lowercase().as_str())
}

/// From now on it starts like this. Takes an administrator.
pub fn set_start(name: &str, start: Start) -> Result<()> {
    if is_needed(name) && start != Start::Automatic {
        return Err(windows::core::Error::new(E_ACCESSDENIED, crate::i18n::tr("Без этой службы Windows не запустится", "Windows cannot start without this service")));
    }
    let scm = manager(SC_MANAGER_CONNECT)?;
    let service = Handle(unsafe { OpenServiceW(scm.0, &HSTRING::from(name), SERVICE_CHANGE_CONFIG)? });
    let kind = match start {
        Start::Automatic | Start::Late => SERVICE_AUTO_START,
        Start::ByHand => SERVICE_DEMAND_START,
        Start::Off => SERVICE_DISABLED,
    };
    unsafe {
        ChangeServiceConfigW(service.0, ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE), kind, SERVICE_ERROR(SERVICE_NO_CHANGE), None, None, None, None, None, None, None)?;
        let late = SERVICE_DELAYED_AUTO_START_INFO { fDelayedAutostart: (start == Start::Late).into() };
        if kind == SERVICE_AUTO_START {
            ChangeServiceConfig2W(service.0, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, Some((&raw const late).cast()))?;
        }
    }
    Ok(())
}

/// Stops a service, waits until it has, and starts it again.
pub fn restart(name: &str) -> Result<()> {
    const LONGEST: std::time::Duration = std::time::Duration::from_secs(30);
    set_running(name, false)?;
    let end = std::time::Instant::now() + LONGEST;
    while all().iter().any(|s| s.name == name && s.state != State::Stopped) {
        if std::time::Instant::now() > end {
            return Err(windows::core::Error::new(E_FAIL, crate::i18n::tr("Служба ещё не остановилась, поэтому не запущена снова", "The service has not yet stopped, so it was not restarted")));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    set_running(name, true)
}

/// Whether a service that starts by itself does so some time after the others.
fn is_late(service: &Handle) -> bool {
    let mut late = SERVICE_DELAYED_AUTO_START_INFO::default();
    let mut needed = 0;
    // SAFETY: as many bytes as the answer has.
    let out = unsafe { std::slice::from_raw_parts_mut((&raw mut late).cast::<u8>(), size_of_val(&late)) };
    unsafe { QueryServiceConfig2W(service.0, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, Some(out), &mut needed) }.is_ok() && late.fDelayedAutostart.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_services_are_read_with_their_state() {
        let all = all();
        let rpc = all.iter().find(|s| s.name.eq_ignore_ascii_case("RpcSs")).expect("every Windows has it");
        assert_eq!((rpc.state, rpc.start), (State::Running, "Сразу"));
        assert!(rpc.pid > 0 && !rpc.title.is_empty() && all.len() > 50);
    }

    #[test]
    fn what_windows_needs_cant_be_kept_from_starting() {
        assert!(set_start("RpcSs", Start::Off).unwrap_err().message().contains("не запустится"));
        assert!(is_needed("RPCSS") && is_needed("Appinfo") && !is_needed("Spooler"));
        assert!(set_start("no such service of PixelR", Start::ByHand).is_err() && restart("no such service of PixelR").is_err());
        assert!(all().iter().all(|s| STARTS.iter().any(|(_, w)| *w == s.start) || s.start.is_empty()));
    }

    #[test]
    fn one_that_is_not_there_is_an_error() {
        assert!(set_running("no such service of PixelR", true).is_err());
    }
}
