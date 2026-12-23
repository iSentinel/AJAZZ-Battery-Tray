//! The `diagnose` command: one report with everything support needs to
//! recognise a model, including models this tool does not know yet.
//!
//! The report lists interfaces from the operating system's own list and
//! asks only supported docks and cabled mice for the battery. Devices
//! that are unknown or not tested are described, never opened.

use crate::device::{describe_interface, is_ours, open_backend, read_flags, report_battery};
use crate::{Failure, System, EXIT_OK};
use ajazz_hid::{catalogue, HidBackend, InterfaceInfo};
use std::io::Write;

/// Text for the extra facts of one interface, or `None` when the system
/// does not give them.
fn describe_details(backend: &dyn HidBackend, info: &InterfaceInfo) -> Option<String> {
    let details = backend.details(info.position)?;
    let maker = details.manufacturer.as_deref().unwrap_or("(no maker name)");
    Some(format!(
        "    USB revision {:04X}; connection {}; maker {maker}",
        details.release, details.bus
    ))
}

/// Print the interface list with the extra facts under each line.
fn write_interfaces(
    backend: &dyn HidBackend,
    shown: &[&InterfaceInfo],
    out: &mut impl Write,
) -> std::io::Result<()> {
    writeln!(out, "[HID interfaces]")?;
    for info in shown {
        writeln!(out, "{}", describe_interface(info))?;
        if let Some(details) = describe_details(backend, info) {
            writeln!(out, "{details}")?;
        }
    }
    writeln!(out, "{} interface(s) shown\n", shown.len())
}

/// Ask every supported battery interface and print each reply.
fn write_battery(
    backend: &dyn HidBackend,
    interfaces: &[InterfaceInfo],
    system: &System,
    out: &mut impl Write,
) -> Result<(), Failure> {
    writeln!(out, "[Battery replies of supported devices]")?;
    let mut asked = 0;
    for info in interfaces.iter().filter(|info| info.is_battery_endpoint()) {
        asked += 1;
        report_battery(backend, info, (true, 1), system, out)?;
    }
    if asked == 0 {
        writeln!(out, "no supported dock or cabled mouse found")?;
    }
    Ok(writeln!(out)?)
}

/// True for an AJAZZ device this tool has no rule for at all: not
/// supported and not in the list of known but untested models.
fn is_unknown_model(info: &InterfaceInfo) -> bool {
    catalogue::is_listed_vendor(info.vendor_id)
        && info.connection().is_none()
        && catalogue::untested_note(info.vendor_id, info.product_id).is_none()
}

/// Product IDs (as `VVVV:PPPP`) of the interfaces `pick` accepts, each
/// one once, in listing order.
fn product_ids(interfaces: &[InterfaceInfo], pick: fn(&InterfaceInfo) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    for info in interfaces.iter().filter(|info| pick(info)) {
        let id = format!("{:04X}:{:04X}", info.vendor_id, info.product_id);
        if !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// Print which connected models are not supported, and what to do.
fn write_unsupported(interfaces: &[InterfaceInfo], out: &mut impl Write) -> std::io::Result<()> {
    let untested = product_ids(interfaces, |info| {
        catalogue::untested_note(info.vendor_id, info.product_id).is_some()
    });
    let unknown = product_ids(interfaces, is_unknown_model);
    writeln!(out, "[Models without support]")?;
    if untested.is_empty() && unknown.is_empty() {
        return writeln!(out, "none connected");
    }
    for id in &untested {
        writeln!(out, "{id}: known but not tested; nothing was sent")?;
    }
    for id in &unknown {
        writeln!(out, "{id}: unknown model; nothing was sent")?;
    }
    writeln!(
        out,
        "To get such a model supported, send this whole report to the project."
    )
}

/// Run `ajazz diagnose [--all]`.
///
/// Always succeeds when the report could be written, even with no
/// device connected: an empty report is an answer too.
pub(crate) fn run_diagnose(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [show_all] = read_flags(args, ["--all"])?;
    let (backend, interfaces) = open_backend(system)?;
    writeln!(out, "AJAZZ diagnostic report")?;
    writeln!(
        out,
        "Tool: ajazz {}; system: {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )?;
    writeln!(out, "Serial numbers and device paths are not included.\n")?;
    let shown: Vec<&InterfaceInfo> = interfaces
        .iter()
        .filter(|info| show_all || is_ours(info))
        .collect();
    write_interfaces(backend.as_ref(), &shown, out)?;
    write_battery(backend.as_ref(), &interfaces, system, out)?;
    write_unsupported(&interfaces, out)?;
    Ok(EXIT_OK)
}
