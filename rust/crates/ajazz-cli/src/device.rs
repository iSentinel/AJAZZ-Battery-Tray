//! Device commands of the `ajazz` tool: `list` and `battery`.
//!
//! Both work through the [`HidBackend`] trait, so the tests run them
//! against a fake backend and no hardware is needed.

use crate::aula;
use crate::{decode_apex, trusted_code, Failure, System, EXIT_OK};
use ajazz_hid::aula_l99;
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

/// Read on/off options. Returns, for each name in `allowed`, whether it
/// was given. Unknown or repeated arguments are a usage error.
fn read_flags<const N: usize>(args: &[String], allowed: [&str; N]) -> Result<[bool; N], Failure> {
    let mut given = [false; N];
    for arg in args {
        let known = allowed.iter().position(|flag| flag == arg);
        match known {
            Some(index) if !given[index] => given[index] = true,
            _ => {
                let list = allowed.join(", ");
                return Err(Failure::Usage(format!(
                    "only these options are accepted here, once each: {list}"
                )));
            }
        }
    }
    Ok(given)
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
    if aula_l99::is_battery_endpoint(info) {
        line.push_str("  <- AULA L99 battery interface (battery --aula-l99)");
    }
    line
}

/// Run `ajazz list [--all]`.
///
/// Prints AJAZZ interfaces (vendor 3151) and the AULA L99 dongle, or
/// every HID interface with `--all`. Succeeds when a battery interface
/// is present.
pub(crate) fn run_list(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [show_all] = read_flags(args, ["--all"])?;
    let (_, interfaces) = open_backend(system)?;
    let is_ours = |info: &InterfaceInfo| {
        info.vendor_id == ajazz_hid::VENDOR_ID || aula_l99::is_battery_endpoint(info)
    };
    let shown = interfaces.iter().filter(|info| show_all || is_ours(info));
    let mut count = 0;
    for info in shown {
        writeln!(out, "{}", describe_interface(info))?;
        count += 1;
    }
    writeln!(out, "{count} interface(s) shown")?;
    let has_battery_interface = interfaces
        .iter()
        .any(|info| info.is_battery_endpoint() || aula_l99::is_battery_endpoint(info));
    if has_battery_interface {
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

/// Run `ajazz battery [--verbose] [--aula-l99]` on every supported
/// battery interface. The AULA L99 dongle is asked only with `--aula-l99`.
pub(crate) fn run_battery(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [verbose, with_aula] = read_flags(args, ["--verbose", "--aula-l99"])?;
    let (backend, interfaces) = open_backend(system)?;
    let apex = interfaces.iter().filter(|info| info.is_battery_endpoint());
    let aula: Vec<&InterfaceInfo> = interfaces
        .iter()
        .filter(|info| aula_l99::is_battery_endpoint(info))
        .collect();
    let mut asked = 0;
    let mut all_trusted = true;
    for info in apex {
        asked += 1;
        all_trusted &= report_battery(backend.as_ref(), info, verbose, system, out)?;
    }
    for info in aula.iter().filter(|_| with_aula) {
        asked += 1;
        all_trusted &= aula::report_battery(backend.as_ref(), info, verbose, out)?;
    }
    if !with_aula && !aula.is_empty() {
        writeln!(
            out,
            "AULA L99 dongle found; add --aula-l99 to read its battery"
        )?;
    }
    if asked == 0 {
        return Err(Failure::Device(
            "no supported dock, cabled mouse or asked-for dongle found. Run 'ajazz list --all' to see what is connected."
                .into(),
        ));
    }
    Ok(trusted_code(all_trusted))
}
