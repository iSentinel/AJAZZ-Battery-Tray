//! AULA L99 part of the `battery` command (used with `--aula-l99`).

use crate::Failure;
use ajazz_hid::aula_l99::{query_battery, Query};
use ajazz_hid::{HidBackend, InterfaceInfo};
use std::io::Write;

/// Name shown before every L99 result line.
const LABEL: &str = "AULA L99 dongle (05AC:024F)";

/// Short reason why the query gave no battery value.
fn failure_reason(query: &Query) -> String {
    if let Some(error) = &query.error {
        return error.to_string();
    }
    match query.replies.last() {
        Some(reply) => match reply.result {
            Ok(_) => "no reply".into(),
            Err(rejection) => rejection.to_string(),
        },
        None => "no reply (keyboard asleep or switched off?)".into(),
    }
}

/// Text for one received report, for `battery --verbose`. All 32 or 33
/// bytes are shown; they hold no serial number.
fn describe_reply(bytes: &[u8], result: Result<u8, impl ToString>) -> String {
    let shown: Vec<String> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    let meaning = match result {
        Ok(percent) => format!("battery {percent}%"),
        Err(rejection) => rejection.to_string(),
    };
    format!(
        "  reply {} bytes: {} -> {meaning}",
        bytes.len(),
        shown.join(" ")
    )
}

/// Query one L99 dongle interface and print the result. Returns whether
/// a battery value was shown.
pub(crate) fn report_battery(
    backend: &dyn HidBackend,
    info: &InterfaceInfo,
    verbose: bool,
    out: &mut impl Write,
) -> Result<bool, Failure> {
    let mut device = match backend.open_reports(info.position) {
        Ok(device) => device,
        Err(error) => {
            writeln!(out, "{LABEL}: cannot open: {error}")?;
            return Ok(false);
        }
    };
    let query = query_battery(device.as_mut());
    match query.percent() {
        Some(percent) => writeln!(out, "{LABEL}: battery {percent}%")?,
        None => writeln!(out, "{LABEL}: {}", failure_reason(&query))?,
    }
    if verbose {
        for reply in &query.replies {
            writeln!(out, "{}", describe_reply(&reply.bytes, reply.result))?;
        }
    }
    Ok(query.percent().is_some())
}
