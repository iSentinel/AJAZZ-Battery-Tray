//! Device commands of the `ajazz` tool: `list` and `battery`.
//!
//! Both work through the [`HidBackend`] trait, so the tests run them
//! against a fake backend and no hardware is needed.

use crate::aula;
use crate::{decode_apex, trusted_code, Failure, System, EXIT_OK};
use ajazz_hid::{aula_l99, catalogue};
use ajazz_hid::{
    query_battery_repeated, trusted_reading, Attempt, HidBackend, InterfaceInfo, ReadOutcome,
    DOCK_PRODUCT_ID, MAX_REPEAT_ROUNDS,
};
use std::io::Write;
use std::time::Duration;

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
pub(crate) fn read_flags<const N: usize>(
    args: &[String],
    allowed: [&str; N],
) -> Result<[bool; N], Failure> {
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
pub(crate) fn describe_interface(info: &InterfaceInfo) -> String {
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
    if let Some(note) = catalogue::untested_note(info.vendor_id, info.product_id) {
        line.push_str(&format!("  <- {note}; nothing is sent"));
    }
    line
}

/// True for the interfaces a listing shows without `--all`.
pub(crate) fn is_ours(info: &InterfaceInfo) -> bool {
    catalogue::is_listed_vendor(info.vendor_id) || aula_l99::is_battery_endpoint(info)
}

/// Run `ajazz list [--all]`.
///
/// Prints AJAZZ interfaces (vendors 3151 and 7768) and the AULA L99
/// dongle, or every HID interface with `--all`. Succeeds when a battery
/// interface is present.
pub(crate) fn run_list(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [show_all] = read_flags(args, ["--all"])?;
    let (_, interfaces) = open_backend(system)?;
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

/// Print every request/read step. When the device was asked more than
/// once, each round gets a title line.
fn write_rounds(rounds: &[Vec<Attempt>], out: &mut impl Write) -> std::io::Result<()> {
    for (index, attempts) in rounds.iter().enumerate() {
        if rounds.len() > 1 {
            writeln!(out, "  round {}:", index + 1)?;
        }
        for attempt in attempts {
            writeln!(out, "{}", describe_attempt(attempt))?;
        }
    }
    Ok(())
}

/// Query one battery interface and print the result. Returns whether a
/// trusted value was shown.
///
/// `max_rounds` above 1 asks again, one second apart, while the dock
/// answers with a zero charge (see `query_battery_repeated`). One round
/// is up to two requests (65 and 67 bytes), each read twice.
pub(crate) fn report_battery(
    backend: &dyn HidBackend,
    info: &InterfaceInfo,
    (verbose, max_rounds): (bool, usize),
    sleep: &dyn Fn(Duration),
    out: &mut impl Write,
) -> std::io::Result<bool> {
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
    let rounds = query_battery_repeated(device.as_mut(), sleep, max_rounds);
    let last = rounds.last().map(Vec::as_slice).unwrap_or_default();
    let reading = trusted_reading(last);
    let asked = match rounds.len() {
        1 => String::new(),
        count => format!(" (asked in {count} rounds)"),
    };
    match reading {
        Some(reading) => writeln!(out, "{label}: battery {}%{asked}", reading.percent)?,
        None => writeln!(out, "{label}: {}{asked}", failure_reason(last))?,
    }
    if verbose {
        write_rounds(&rounds, out)?;
    }
    Ok(reading.is_some())
}

/// Run `ajazz battery [--verbose] [--repeat] [--aula-l99]` on every
/// supported battery interface. The AULA L99 dongle is asked only with
/// `--aula-l99`. `--repeat` asks a 2.4 GHz dock again while it answers
/// with a zero charge; a cabled mouse is always asked once.
pub(crate) fn run_battery(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [verbose, repeat, with_aula] = read_flags(args, ["--verbose", "--repeat", "--aula-l99"])?;
    // Only the 2.4 GHz dock is asked again: a cabled mouse gives no
    // charge at all, so repeating there would only add requests.
    let rounds_for = |info: &InterfaceInfo| match (repeat, info.product_id) {
        (true, DOCK_PRODUCT_ID) => MAX_REPEAT_ROUNDS,
        _ => 1,
    };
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
        let shown = (verbose, rounds_for(info));
        all_trusted &= report_battery(backend.as_ref(), info, shown, system.sleep, out)?;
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
