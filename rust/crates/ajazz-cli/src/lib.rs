//! Command line logic for the `ajazz` tool.
//!
//! Offline commands (`decode`, `replay`) only read bytes typed on the
//! command line or saved in a text file. They never open a device, so
//! they are safe to run anywhere, including CI.
//!
//! Device commands (`list`, `battery`, `watch`, `sync-time`) are in
//! [`device`], [`watch`] and a private clock module. `list` only
//! reads what the operating system knows about connected HID devices.
//! `battery` sends the one approved battery status request, the same
//! request the tray apps send; it changes no setting. `sync-time` sets
//! the clock on the dock screen; `dock-screen` shows the charge on that
//! screen or brings its clock back. Neither changes a setting of the mouse.
//!
//! Everything lives in this library so tests can call it directly;
//! `main.rs` only passes the real arguments and streams in.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod aula;
mod clock;
pub mod device;
pub mod diagnose;
mod history;
mod json;
mod screen;
pub mod watch;

use ajazz_hid::{HidBackend, HidError};
use ajazz_protocol::dock_clock::ClockTime;
use ajazz_protocol::{aula_l99, decode_feature_report, ReplyLayout, Trust};
use std::io::{BufRead, Write};

/// Exit code: every reply gave a trusted battery value.
pub const EXIT_OK: i32 = 0;
/// Exit code: wrong arguments, unreadable file or bad hex text.
pub const EXIT_USAGE: i32 = 1;
/// Exit code: at least one reply gave no trusted battery value.
pub const EXIT_NO_TRUSTED_BATTERY: i32 = 2;
/// Exit code: the result could not be written (for example a closed pipe
/// or a full disk), so the report may be missing or incomplete.
pub const EXIT_OUTPUT_FAILED: i32 = 3;
/// Exit code: no supported receiver was found, or it could not be opened.
pub const EXIT_NO_DEVICE: i32 = 4;

/// Opens the HID system on demand. Offline commands never call it.
pub type HidOpener<'a> = dyn Fn() -> Result<Box<dyn HidBackend>, HidError> + 'a;

/// The outside world as the device commands see it. Tests pass fakes
/// here, so no hardware and no real waiting is needed.
pub struct System<'a> {
    /// Opens the HID system.
    pub hid: &'a HidOpener<'a>,
    /// Waits for the given time (the real one sleeps).
    pub sleep: &'a dyn Fn(std::time::Duration),
    /// Gives the computer's local date and time, for `sync-time`.
    pub now: &'a dyn Fn() -> Option<ClockTime>,
}

/// Help text shown by `ajazz --help`.
pub const HELP: &str = "\
ajazz - battery reader and reply decoder for AJAZZ APEX / AULA devices

USAGE:
    ajazz list [--all]
    ajazz battery [--verbose] [--repeat] [--aula-l99]
    ajazz battery --json [--aula-l99]
    ajazz diagnose [--all] [--aula-l99]
    ajazz watch [--interval SECONDS] [--count N]
    ajazz sync-time
    ajazz dock-screen charge | clock
    ajazz decode --device <DEVICE> <HEX BYTES...>
    ajazz replay --device <DEVICE> <FILE | ->
    ajazz history <FILE>
    ajazz --help | --version

DEVICE COMMANDS (need a connected dock or mouse):
    list       Show AJAZZ HID interfaces (vendors 3151 and 7768) and mark
               the one that answers the battery request. Models that are
               known but not tested are marked too. Reads descriptions
               only; sends nothing. With --all, show every HID device.
    battery    Ask each supported dock (3151:5007) or cabled mouse
               (3151:4026) for the battery level. Sends only the battery
               status request that the tray apps send; changes no setting.
               With --verbose, also show each reply (first 12 bytes).
               With --repeat, ask a 2.4 GHz dock again while it answers
               with a zero charge: up to 20 rounds, one second apart.
               One round is two requests (65 and 67 bytes), so at most
               40 requests. Stops at the first value, error or other
               reply. A cabled mouse is always asked once.
               With --aula-l99, also ask an AULA L99 keyboard dongle
               (05AC:024F, interface 3). Use it only with an L99: other
               AULA keyboards share these IDs and were not tested.
               --verbose shows the first 12 bytes of its battery reply
               and which of the others are not zero;
               bytes of any other report from the dongle are not shown.
               With --json, print one line for scripts instead, such as
               {\"devices\":[{\"name\":\"2.4 GHz dock 3151:5007 #1\",
               \"state\":\"fresh\",\"percent\":57}]}
               state is fresh (measured now), cached (an older value
               of a sleeping mouse), unknown or disconnected. --json
               goes together with --aula-l99 only.
    diagnose   Print a report for support: every AJAZZ interface with its
               USB revision and connection type, models that are known
               but not supported, and the battery replies of supported
               docks. Sends only the battery status request, and only to
               supported docks and mice. With --all, list every HID
               device. With --aula-l99, also ask an AULA L99 keyboard
               dongle, as for battery.
               Save it with: ajazz diagnose > report.txt
    watch      Keep reading the battery and print a line only when
               something changes: new level, mouse asleep (last known
               value), receiver unplugged, low battery below 50/25/10 %.
               --interval is 15, 30 (default), 60 or 120 seconds.
               --count stops after N readings; without it, stop with
               Ctrl+C.
    sync-time  Set the clock on the screen of each 8K dock (3151:5007)
               to this computer's local time. It changes only the clock.
               The dock gives no confirmation: check its screen. A dock
               that was plugged in less than two seconds ago may ignore
               the message; run the command again then.
    dock-screen charge
               Read the battery once and show the number (for example
               \"57%\") in the middle of the dock screen, in place of
               its clock. Red below 10 %, yellow up to 25 %, white above.
               Nothing is sent when the mouse gives no fresh value.
    dock-screen clock
               Make the dock drop that picture and show its own date and
               time again (the dock needs about 9 seconds for it).
               For every device command, close the tray app and the
               official AJAZZ program first so two programs do not talk
               to the dock at once.

OFFLINE COMMANDS (never open a device):
    decode     Decode one reply given as hex bytes, e.g. 05 00 00 49
    replay     Decode one reply per line from a text file, or from
               standard input when the file is '-'. Empty lines and
               lines starting with '#' are skipped.
    history    Sum up a battery history file written by the tray (folder
               'history' next to its settings file): number of lines,
               first and last time, last state, and how fast the charge
               went down lately.

DEVICES for decode and replay:
    apex       AJAZZ APEX receiver, battery status reply
    aula-l99   AULA L99 2.4 GHz dongle, battery query 0x20

EXIT CODES:
    0   every reply gave a trusted battery value (list: receiver found)
    1   wrong arguments, unreadable file, bad hex text or no replies
    2   at least one reply gave no trusted battery value
    3   the result could not be written (closed pipe, full disk)
    4   no supported receiver found, or it could not be opened

Serial numbers and device paths are never printed.

EXAMPLES:
    ajazz list
    ajazz battery --verbose
    ajazz battery --aula-l99 --verbose
    ajazz battery --repeat --verbose
    ajazz battery --json
    ajazz diagnose > report.txt
    ajazz watch --interval 60
    ajazz sync-time
    ajazz dock-screen charge
    ajazz decode --device apex 05 00 00 49
    ajazz replay --device aula-l99 saved-replies.txt
";

/// Which decoder to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// AJAZZ APEX receiver, feature report 05.
    Apex,
    /// AULA L99 dongle battery query.
    AulaL99,
}

impl Device {
    /// Read a device name as typed on the command line.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "apex" => Some(Self::Apex),
            "aula-l99" => Some(Self::AulaL99),
            _ => None,
        }
    }
}

/// Result of decoding one reply, ready to print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// True only when the value may be shown as a battery level.
    pub trusted: bool,
    /// One plain-English line for the user.
    pub text: String,
}

/// Turn "05 00 0a" or "05000a" into bytes; `None` when the text is not hex.
///
/// Every character other than whitespace must be an ASCII hex digit
/// (0-9, a-f, A-F). Signs such as `+9`, `0x` prefixes and other letters are
/// refused, so a typo can never turn into a battery value.
pub fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if !digits.iter().all(u8::is_ascii_hexdigit) || !digits.len().is_multiple_of(2) {
        return None;
    }
    let value = |digit: u8| (digit as char).to_digit(16).map(|number| number as u8);
    digits
        .chunks(2)
        .map(|pair| Some(value(pair[0])? * 16 + value(pair[1])?))
        .collect()
}

/// Decode one reply with the chosen device rules.
pub fn decode(device: Device, bytes: &[u8]) -> Verdict {
    match device {
        Device::Apex => decode_apex(bytes),
        Device::AulaL99 => decode_aula(bytes),
    }
}

/// Explain an APEX reply, including untrusted baseline-only values.
pub(crate) fn decode_apex(bytes: &[u8]) -> Verdict {
    match decode_feature_report(bytes) {
        Ok(reading) if reading.trust == Trust::Trusted => {
            let layout = match reading.layout {
                ReplyLayout::Legacy => "legacy reply",
                ReplyLayout::SharedF7Mouse => "F7 mouse status",
            };
            verdict(true, format!("battery {}% ({layout})", reading.percent))
        }
        Ok(reading) => verdict(
            false,
            format!(
                "not trusted: old rules read {}%, but the reply failed the F7 checks",
                reading.percent
            ),
        ),
        Err(rejection) => verdict(false, format!("no battery: {rejection}")),
    }
}

/// Explain an AULA L99 reply.
fn decode_aula(bytes: &[u8]) -> Verdict {
    match aula_l99::decode_battery_reply(bytes) {
        Ok(percent) => verdict(true, format!("battery {percent}%")),
        Err(rejection) => verdict(false, format!("no battery: {rejection}")),
    }
}

fn verdict(trusted: bool, text: String) -> Verdict {
    Verdict { trusted, text }
}

/// Why a command stopped early.
#[derive(Debug)]
pub(crate) enum Failure {
    /// Wrong arguments, unreadable input, bad hex or no replies.
    Usage(String),
    /// No supported receiver, or the HID system could not be used.
    Device(String),
    /// Writing the result failed.
    Output(std::io::Error),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Output(error)
    }
}

/// Exit code for a finished run: 0 when every reply was trusted, else 2.
pub(crate) fn trusted_code(all_trusted: bool) -> i32 {
    if all_trusted {
        EXIT_OK
    } else {
        EXIT_NO_TRUSTED_BATTERY
    }
}

/// Decode every reply line from `input` and print one result per line.
///
/// A line that is not hex, or input without any reply, is a usage failure
/// so a broken or empty file is never reported as checked. A failed write
/// is an output failure.
fn replay_lines(device: Device, input: impl BufRead, out: &mut impl Write) -> Result<i32, Failure> {
    let (mut decoded, mut all_trusted) = (0, true);
    for (index, line) in input.lines().enumerate() {
        let number = index + 1;
        let line = line.map_err(|_| Failure::Usage(format!("line {number}: cannot read input")))?;
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let bytes = parse_hex(text)
            .ok_or_else(|| Failure::Usage(format!("line {number}: not hex bytes: {text}")))?;
        let result = decode(device, &bytes);
        writeln!(out, "line {number}: {}", result.text)?;
        decoded += 1;
        all_trusted &= result.trusted;
    }
    if decoded == 0 {
        return Err(Failure::Usage("no replies found in the input".into()));
    }
    Ok(trusted_code(all_trusted))
}

/// Read `--device <name>` from the start of the remaining arguments.
fn take_device(args: &[String]) -> Result<(Device, &[String]), Failure> {
    match args {
        [flag, name, rest @ ..] if flag == "--device" => Device::from_name(name)
            .map(|device| (device, rest))
            .ok_or_else(|| {
                Failure::Usage(format!("unknown device '{name}' (use apex or aula-l99)"))
            }),
        _ => Err(Failure::Usage("missing --device <apex | aula-l99>".into())),
    }
}

/// Run the `decode` command: all remaining arguments form one reply.
fn run_decode(args: &[String], out: &mut impl Write) -> Result<i32, Failure> {
    let (device, rest) = take_device(args)?;
    if rest.is_empty() {
        return Err(Failure::Usage(
            "decode needs the reply bytes, e.g. 05 00 00 49".into(),
        ));
    }
    let bytes = parse_hex(&rest.join(" "))
        .ok_or_else(|| Failure::Usage("reply bytes are not hex".into()))?;
    let result = decode(device, &bytes);
    writeln!(out, "{}", result.text)?;
    Ok(trusted_code(result.trusted))
}

/// Run the `replay` command on a file, or on `stdin` when the name is `-`.
fn run_replay(args: &[String], stdin: impl BufRead, out: &mut impl Write) -> Result<i32, Failure> {
    let (device, rest) = take_device(args)?;
    let [source] = rest else {
        return Err(Failure::Usage(
            "replay needs exactly one file name, or '-' for standard input".into(),
        ));
    };
    if source == "-" {
        return replay_lines(device, stdin, out);
    }
    let file = std::fs::File::open(source)
        .map_err(|error| Failure::Usage(format!("cannot open {source}: {error}")))?;
    replay_lines(device, std::io::BufReader::new(file), out)
}

/// Pick and run the command named by the first argument.
fn dispatch(
    args: &[String],
    stdin: impl BufRead,
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => write!(out, "{HELP}")?,
        Some("--version" | "-V") => {
            writeln!(out, "ajazz {}", env!("CARGO_PKG_VERSION"))?;
        }
        Some("decode") => return run_decode(&args[1..], out),
        Some("replay") => return run_replay(&args[1..], stdin, out),
        Some("history") => return history::run_history(&args[1..], out),
        Some("list") => return device::run_list(&args[1..], out, system),
        Some("battery") if args.iter().any(|arg| arg == "--json") => {
            return json::run_battery_json(&args[1..], out, system)
        }
        Some("battery") => return device::run_battery(&args[1..], out, system),
        Some("diagnose") => return diagnose::run_diagnose(&args[1..], out, system),
        Some("watch") => return watch::run_watch(&args[1..], out, system),
        Some("sync-time") => return clock::run_sync_time(&args[1..], out, system),
        Some("dock-screen") => return screen::run_dock_screen(&args[1..], out, system),
        Some(other) => return Err(Failure::Usage(format!("unknown command '{other}'"))),
    }
    Ok(EXIT_OK)
}

/// Entry point used by `main.rs` and the tests.
///
/// `args` are the arguments after the program name. `system` gives
/// access to HID and waiting and is used only by the device commands. The result is
/// flushed before returning; any write or flush failure gives
/// [`EXIT_OUTPUT_FAILED`]. Errors are written to `err`.
pub fn run(
    args: &[String],
    stdin: impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
    system: &System,
) -> i32 {
    let result =
        dispatch(args, stdin, out, system).and_then(|code| Ok(out.flush().map(|_| code)?));
    // Nothing more can be done if an error text itself cannot be written.
    match result {
        Ok(code) => code,
        Err(Failure::Usage(message)) => {
            let _ = writeln!(err, "error: {message}\nRun 'ajazz --help' for usage.");
            EXIT_USAGE
        }
        Err(Failure::Device(message)) => {
            let _ = writeln!(err, "{message}");
            EXIT_NO_DEVICE
        }
        Err(Failure::Output(error)) => {
            let _ = writeln!(err, "error: cannot write the result: {error}");
            EXIT_OUTPUT_FAILED
        }
    }
}
