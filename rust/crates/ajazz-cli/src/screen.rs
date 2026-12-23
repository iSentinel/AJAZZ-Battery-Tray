//! The `dock-screen` command: show the mouse charge on the dock screen,
//! or bring back the dock's own date and time.

use crate::device::open_backend;
use crate::{Failure, System, EXIT_NO_DEVICE, EXIT_NO_TRUSTED_BATTERY, EXIT_OK};
use ajazz_core::screen::ScreenMode;
use ajazz_hid::dock_screen::{is_screen_endpoint, show_clock};
use ajazz_hid::HidBackend;
use ajazz_service::screen::ScreenKeeper;
use ajazz_service::Service;
use std::io::Write;

/// Read the battery once and put the number on every dock that gave a
/// fresh value. Returns the exit code; no dock at all is a failure.
fn show_charge(
    backend: &dyn HidBackend,
    system: &System,
    out: &mut impl Write,
) -> Result<i32, Failure> {
    let unavailable = |error| Failure::Device(format!("cannot use the HID system: {error}"));
    let mut service = Service::new();
    service.poll(backend, system.sleep).map_err(unavailable)?;
    let docks = service.dock_levels().to_vec();
    if docks.is_empty() {
        // Unplugged between the first look and the battery reading.
        return Err(Failure::Device(
            "the dock is no longer there; nothing sent".into(),
        ));
    }
    let mut keeper = ScreenKeeper::default();
    keeper.update(backend, &docks, ScreenMode::Always, system.sleep);
    let mut all_shown = true;
    for (number, dock) in docks.iter().enumerate() {
        let line = match (dock.fresh, keeper.shown(dock.identity)) {
            (Some(percent), Some(_)) => format!("the picture \"{percent}%\" was sent"),
            (Some(_), None) => "the dock did not take the picture".to_owned(),
            (None, _) => "no fresh battery value (mouse asleep?); nothing sent".to_owned(),
        };
        all_shown &= keeper.shown(dock.identity).is_some();
        writeln!(out, "dock #{}: {line}", number + 1)?;
    }
    Ok(if all_shown {
        EXIT_OK
    } else {
        EXIT_NO_TRUSTED_BATTERY
    })
}

/// Ask every dock to show its date and time again. Returns the exit code.
fn restore_clock(
    backend: &dyn HidBackend,
    positions: &[usize],
    system: &System,
    out: &mut impl Write,
) -> Result<i32, Failure> {
    let mut all_confirmed = true;
    for (number, position) in positions.iter().enumerate() {
        let opened = backend.open_screen(*position);
        let confirmed =
            opened.is_ok_and(|mut device| show_clock(device.as_mut(), system.sleep).is_ok());
        let line = if confirmed {
            "goes back to its date and time (takes about 9 seconds)"
        } else {
            "did not confirm"
        };
        all_confirmed &= confirmed;
        writeln!(out, "dock #{}: {line}", number + 1)?;
    }
    Ok(if all_confirmed {
        EXIT_OK
    } else {
        EXIT_NO_DEVICE
    })
}

/// Run `ajazz dock-screen charge` or `ajazz dock-screen clock`.
pub(crate) fn run_dock_screen(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let action = match args {
        [action] if action == "charge" || action == "clock" => action.as_str(),
        _ => {
            return Err(Failure::Usage(
                "dock-screen needs exactly one word: charge or clock".into(),
            ))
        }
    };
    let (backend, interfaces) = open_backend(system)?;
    let docks = interfaces.iter().filter(|info| is_screen_endpoint(info));
    let positions: Vec<usize> = docks.map(|info| info.position).collect();
    if positions.is_empty() {
        return Err(Failure::Device(
            "no dock with a screen (3151:5007) found".into(),
        ));
    }
    if action == "clock" {
        return restore_clock(backend.as_ref(), &positions, system, out);
    }
    let code = show_charge(backend.as_ref(), system, out)?;
    writeln!(
        out,
        "Check the dock screen. 'ajazz dock-screen clock' brings its clock back."
    )?;
    Ok(code)
}
