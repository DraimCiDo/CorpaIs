// Части PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Whose this program is, and the clock on the wall.

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows::core::PWSTR;

/// What Windows calls somebody, as text.
pub fn sid_text(sid: PSID) -> Option<String> {
    unsafe {
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let s = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        s
    }
}

/// Whose this program is.
pub fn user_sid() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        // u64 keeps the pointer in it where it belongs.
        let mut buf = [0u64; 32];
        let mut len = 0;
        let read = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        read.ok()?;
        // SAFETY: a TOKEN_USER, and the SID it points to lies in `buf` too.
        sid_text((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// How far the clock on the wall is ahead of UTC.
pub fn offset_ms() -> i64 {
    const SUMMER: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    let extra = if unsafe { GetTimeZoneInformation(&mut zone) } == SUMMER { zone.DaylightBias } else { zone.StandardBias };
    -i64::from(zone.Bias + extra) * 60_000
}

/// The day it is by the clock on the wall, since 1970.
pub fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    (now + offset_ms()).div_euclid(86_400_000)
}

/// The day of a moment in 100 ns since 1601.
pub fn day_with(time: i64, offset_ms: i64) -> i64 {
    (time / 10_000 - 11_644_473_600_000 + offset_ms).div_euclid(86_400_000)
}
