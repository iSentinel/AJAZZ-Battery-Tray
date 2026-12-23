//! Device commands of the `ajazz` tool: `list` and `battery`.
//!
//! Both work through the [`HidBackend`] trait, so the tests run them
//! against a fake backend and no hardware is needed.

use crate::{decode_apex, trusted_code, Failure, System, EXIT_OK};
use ajazz_hid::{query_battery, trusted_reading, Attempt, HidBackend, InterfaceInfo, ReadOutcome};
use std::io::Write;

/// How many reply bytes `battery --verbose` shows. The status fields all
/// sit in the first ten bytes; the rest of a reply is padding.
const SHOWN_REPLY_BYTES: usize = 12;

/// Open the HID system and list its interfaces.
pub(crate) fn open_backend(
    system: &System,
) -> Result<(Box<dyn HidBackend>, Vec<InterfaceInfo>), Failure> {
    let unavailable = |error| Failure::Device(format!("cannot use the HID system: {error}"));
    let backend = (system.hid)().map_err(unavailable)?;
    let interfaces = backend.interfaces().map_err(unavailable)?;
    Ok((backend, interfaces))
}

/// Accept no arguments, or the single optional flag `flag`.
fn optional_flag(args: &[String], flag: &str) -> Result<bool, Failure> {
    match args {
        [] => Ok(false),
        [only] if only == flag => Ok(true),
        _ => Err(Failure::Usage(format!(
            "only the option {flag} is accepted here"
        ))),
    }
}

/// One line describing an interface, without serial number or path.
fn describe_interface(info: &InterfaceInfo) -> String {
    let name = info.product.as_deref().unwrap_or("(no name)");
    let mut line = format!(
        "{:04X}:{:04X}  usage {:04X}:{:04X}  interface {:>2}  {name}",
        info.vendor_id, info.product_id, info.usage_page, info.usage, info.interface_number
    );
    if info.is_battery_endpoint() {
        let connection = info.connection().unwrap_or("supported");
        line.push_str(&format!("  <- battery interface ({connection})"));
    }
    line
}

/// Run `ajazz list [--all]`.
///
/// Prints AJAZZ interfaces (vendor 3151), or every HID interface with
/// `--all`. Succeeds when a battery interface is present.
pub(crate) fn run_list(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let show_all = optional_flag(args, "--all")?;
    let (_, interfaces) = open_backend(system)?;
    let shown = interfaces
        .iter()
        .filter(|info| show_all || info.vendor_id == ajazz_hid::VENDOR_ID);
    let mut count = 0;
    for info in shown {
        writeln!(out, "{}", describe_interface(info))?;
        count += 1;
    }
    writeln!(out, "{count} interface(s) shown")?;
    if interfaces.iter().any(InterfaceInfo::is_battery_endpoint) {
        return Ok(EXIT_OK);
    }
    Err(Failure::Device(
        "no supported battery interface found (3151:5007 or 3151:4026, usage FFFF:0002).\n\
         Run 'ajazz list --all' and send the output to find an unknown model."
            .into(),
    ))
}

/// Text for one request/read step, for `battery --verbose`.
fn describe_attempt(attempt: &Attempt) -> String {
    let step = format!(
        "  request {} bytes, read as report {:02X}",
        attempt.request_length, attempt.report_id
    );
    match &attempt.outcome {
        ReadOutcome::Failed(error) => format!("{step}: {error}"),
        ReadOutcome::Decoded { reply, .. } => {
            let shown: Vec<String> = reply
                .iter()
                .take(SHOWN_REPLY_BYTES)
                .map(|byte| format!("{byte:02X}"))
                .collect();
            format!("{step}: {} -> {}", shown.join(" "), decode_apex(reply).text)
        }
    }
}

/// Short reason why no trusted value was found: the last decoded reply,
/// or the last error when nothing could be read.
fn failure_reason(attempts: &[Attempt]) -> String {
    let decoded = attempts
        .iter()
        .rev()
        .find_map(|attempt| match &attempt.outcome {
            ReadOutcome::Decoded { reply, .. } => Some(decode_apex(reply).text),
            ReadOutcome::Failed(_) => None,
        });
    let failed = attempts
        .iter()
        .rev()
        .find_map(|attempt| match &attempt.outcome {
            ReadOutcome::Failed(error) => Some(error.to_string()),
            ReadOutcome::Decoded { .. } => None,
        });
    decoded.or(failed).unwrap_or_else(|| "no reply".into())
}

/// Query one battery interface and print the result. Returns whether a
/// trusted value was shown.
fn report_battery(
    backend: &dyn HidBackend,
    info: &InterfaceInfo,
    verbose: bool,
    system: &System,
    out: &mut impl Write,
) -> Result<bool, Failure> {
    let label = format!(
        "{} ({:04X}:{:04X})",
        info.connection().unwrap_or("device"),
        info.vendor_id,
        info.product_id
    );
    let mut device = match backend.open(info.position) {
        Ok(device) => device,
        Err(error) => {
            writeln!(out, "{label}: cannot open: {error}")?;
            return Ok(false);
        }
    };
    let attempts = query_battery(device.as_mut(), system.sleep);
    let reading = trusted_reading(&attempts);
    match reading {
        Some(reading) => writeln!(out, "{label}: battery {}%", reading.percent)?,
        None => writeln!(out, "{label}: {}", failure_reason(&attempts))?,
    }
    if verbose {
        for attempt in &attempts {
            writeln!(out, "{}", describe_attempt(attempt))?;
        }
    }
    Ok(reading.is_some())
}

/// Run `ajazz battery [--verbose]` on every supported battery interface.
pub(crate) fn run_battery(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let verbose = optional_flag(args, "--verbose")?;
    let (backend, interfaces) = open_backend(system)?;
    let endpoints: Vec<&InterfaceInfo> = interfaces
        .iter()
        .filter(|info| info.is_battery_endpoint())
        .collect();
    if endpoints.is_empty() {
        return Err(Failure::Device(
            "no supported dock or cabled mouse found. Run 'ajazz list --all' to see what is connected."
                .into(),
        ));
    }
    let mut all_trusted = true;
    for info in endpoints {
        all_trusted &= report_battery(backend.as_ref(), info, verbose, system, out)?;
    }
    Ok(trusted_code(all_trusted))
}
