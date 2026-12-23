//! The `sync-time` command: set the clock on the dock screen.

use crate::device::open_backend;
use crate::{Failure, System, EXIT_NO_DEVICE, EXIT_OK};
use ajazz_service::clock::sync_dock_clocks;
use std::io::Write;

/// Run `ajazz sync-time`.
///
/// Sends the computer's local time to every plugged-in dock. Succeeds
/// when every dock took the message. The dock gives no confirmation, so
/// the text asks the user to look at the screen.
pub(crate) fn run_sync_time(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    if !args.is_empty() {
        return Err(Failure::Usage("sync-time takes no options".into()));
    }
    let time = (system.now)()
        .filter(|time| time.is_valid())
        .ok_or_else(|| Failure::Device("the computer's local time cannot be used".into()))?;
    let (backend, _) = open_backend(system)?;
    let unavailable = |error| Failure::Device(format!("cannot use the HID system: {error}"));
    let result = sync_dock_clocks(backend.as_ref(), time).map_err(unavailable)?;
    if result.docks == 0 {
        return Err(Failure::Device(
            "no dock with a screen clock (3151:5007) found".into(),
        ));
    }
    writeln!(
        out,
        "{} of {} dock(s) took the time {:04}-{:02}-{:02} {:02}:{:02}:{:02} (local).",
        result.sent,
        result.docks,
        time.year,
        time.month,
        time.day,
        time.hour,
        time.minute,
        time.second
    )?;
    writeln!(
        out,
        "The dock gives no confirmation: check the clock on its screen."
    )?;
    Ok(if result.sent == result.docks {
        EXIT_OK
    } else {
        EXIT_NO_DEVICE
    })
}
