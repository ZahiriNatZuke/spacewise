//! Day of an instant in the time zone of the computer, with the daylight saving rules Windows has.

#![cfg(windows)]

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

/// `(year, month, day)` in local time of a UTC instant; `None` if it is not a valid date.
#[must_use]
pub fn local_date(utc: (u16, u16, u16), time: (u16, u16, u16)) -> Option<(u16, u16, u16)> {
    let from = SYSTEMTIME {
        wYear: utc.0,
        wMonth: utc.1,
        wDayOfWeek: 0,
        wDay: utc.2,
        wHour: time.0,
        wMinute: time.1,
        wSecond: time.2,
        wMilliseconds: 0,
    };
    let mut to = SYSTEMTIME::default();
    // SAFETY: both point to valid structures of this frame; no time zone means the current one.
    unsafe { SystemTimeToTzSpecificLocalTime(None, &raw const from, &raw mut to) }.ok()?;
    Some((to.wYear, to.wMonth, to.wDay))
}
