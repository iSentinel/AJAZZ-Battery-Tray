//! Setting the clock on the screen of every plugged-in dock.

use ajazz_hid::dock_clock::{is_clock_endpoint, sync_clock};
use ajazz_hid::{HidBackend, HidError};
pub use ajazz_protocol::dock_clock::ClockTime;
use chrono::{DateTime, Datelike, Local, Timelike};

/// What one "set the clock" round did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClockSync {
    /// Docks with a screen clock that are plugged in.
    pub docks: usize,
    /// Docks for which the system accepted the clock message. The dock
    /// itself gives no confirmation.
    pub sent: usize,
}

/// The local date and time of this computer, as a wall clock shows it.
/// `None` when the year does not fit (never in practice).
pub fn local_now() -> Option<ClockTime> {
    let now = Local::now();
    let small = |value: u32| u8::try_from(value).ok();
    Some(ClockTime {
        year: u16::try_from(now.year()).ok()?,
        month: small(now.month())?,
        day: small(now.day())?,
        hour: small(now.hour())?,
        minute: small(now.minute())?,
        // A leap second is shown by the clock library as second 60.
        second: small(now.second())?.min(59),
    })
}

/// The local date of this computer: the day of the week (Monday is 0)
/// and the day and month, such as `24.12`.
pub fn local_date() -> (usize, String) {
    let now = Local::now();
    let weekday = now.weekday().num_days_from_monday() as usize;
    (weekday, now.format("%d.%m").to_string())
}

/// The local day and time of the moment `time` (seconds since 1970,
/// UTC), such as `24.12 09:30`. Empty for a time that does not exist.
pub fn local_text(time: u64) -> String {
    let moment = i64::try_from(time).ok();
    let moment = moment.and_then(|seconds| DateTime::from_timestamp(seconds, 0));
    let local = moment.map(|moment| moment.with_timezone(&Local));
    local.map_or_else(String::new, |local| local.format("%d.%m %H:%M").to_string())
}

/// Send the clock message with `time` to the dock at `position` of the
/// latest listing.
pub fn sync_dock_clock(
    backend: &dyn HidBackend,
    position: usize,
    time: ClockTime,
) -> Result<(), HidError> {
    let mut device = backend.open_clock(position)?;
    sync_clock(device.as_mut(), time)
}

/// Send the clock message with `time` to every plugged-in dock.
///
/// Returns an error only when the device list cannot be read. A dock
/// that cannot be opened or refuses the message is counted in `docks`
/// but not in `sent`.
pub fn sync_dock_clocks(backend: &dyn HidBackend, time: ClockTime) -> Result<ClockSync, HidError> {
    let interfaces = backend.interfaces()?;
    let mut result = ClockSync::default();
    for info in interfaces.iter().filter(|info| is_clock_endpoint(info)) {
        result.docks += 1;
        let sent = sync_dock_clock(backend, info.position, time);
        result.sent += usize::from(sent.is_ok());
    }
    Ok(result)
}
