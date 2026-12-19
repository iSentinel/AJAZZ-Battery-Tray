//! Offline command line logic for the `ajazz` tool.
//!
//! The tool only reads bytes typed on the command line or saved in a text
//! file and explains what the decoders make of them. It never opens a
//! device, so it is safe to run anywhere, including CI.
//!
//! Everything lives in this library so tests can call it directly;
//! `main.rs` only passes the real arguments and streams in.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use ajazz_protocol::{aula_l99, decode_feature_report, ReplyLayout, Trust};
use std::io::{BufRead, Write};

/// Exit code: every reply gave a trusted battery value.
pub const EXIT_OK: i32 = 0;
/// Exit code: wrong arguments, unreadable file or bad hex text.
pub const EXIT_USAGE: i32 = 1;
/// Exit code: at least one reply gave no trusted battery value.
pub const EXIT_NO_TRUSTED_BATTERY: i32 = 2;

/// Help text shown by `ajazz --help`.
pub const HELP: &str = "\
ajazz - offline decoder for saved AJAZZ / AULA battery replies

It never opens a device and never sends anything.

USAGE:
    ajazz decode --device <DEVICE> <HEX BYTES...>
    ajazz replay --device <DEVICE> <FILE | ->
    ajazz --help | --version

DEVICES:
    apex       AJAZZ APEX receiver (3151:5007), feature report 05
    aula-l99   AULA L99 2.4 GHz dongle, battery query 0x20

COMMANDS:
    decode     Decode one reply given as hex bytes, e.g. 05 00 00 49
    replay     Decode one reply per line from a text file, or from
               standard input when the file is '-'. Empty lines and
               lines starting with '#' are skipped.

EXIT CODES:
    0   every reply gave a trusted battery value
    1   wrong arguments, unreadable file or bad hex text
    2   at least one reply gave no trusted battery value

EXAMPLES:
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
pub fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let digits: String = text.split_whitespace().collect();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    (0..digits.len())
        .step_by(2)
        .map(|start| u8::from_str_radix(digits.get(start..start + 2)?, 16).ok())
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
fn decode_apex(bytes: &[u8]) -> Verdict {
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

/// Decode every reply line from `input` and print one result per line.
///
/// Returns the exit code. A line that is not hex, or input without any
/// reply, ends with [`EXIT_USAGE`] so a broken or empty file is never
/// reported as checked.
pub fn replay(device: Device, input: impl BufRead, out: &mut impl Write) -> i32 {
    let mut code = EXIT_OK;
    let mut decoded = 0;
    for (index, line) in input.lines().enumerate() {
        let number = index + 1;
        let Ok(line) = line else {
            let _ = writeln!(out, "line {number}: cannot read input");
            return EXIT_USAGE;
        };
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let Some(bytes) = parse_hex(text) else {
            let _ = writeln!(out, "line {number}: not hex bytes: {text}");
            return EXIT_USAGE;
        };
        let result = decode(device, &bytes);
        let _ = writeln!(out, "line {number}: {}", result.text);
        decoded += 1;
        if !result.trusted {
            code = EXIT_NO_TRUSTED_BATTERY;
        }
    }
    if decoded == 0 {
        let _ = writeln!(out, "no replies found in the input");
        return EXIT_USAGE;
    }
    code
}

/// Read `--device <name>` from the start of the remaining arguments.
fn take_device(args: &[String]) -> Result<(Device, &[String]), String> {
    match args {
        [flag, name, rest @ ..] if flag == "--device" => Device::from_name(name)
            .map(|device| (device, rest))
            .ok_or_else(|| format!("unknown device '{name}' (use apex or aula-l99)")),
        _ => Err("missing --device <apex | aula-l99>".into()),
    }
}

/// Run the `decode` command: all remaining arguments form one reply.
fn run_decode(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    let (device, rest) = take_device(args)?;
    if rest.is_empty() {
        return Err("decode needs the reply bytes, e.g. 05 00 00 49".into());
    }
    let bytes = parse_hex(&rest.join(" ")).ok_or("reply bytes are not hex")?;
    let result = decode(device, &bytes);
    let _ = writeln!(out, "{}", result.text);
    Ok(if result.trusted {
        EXIT_OK
    } else {
        EXIT_NO_TRUSTED_BATTERY
    })
}

/// Run the `replay` command on a file, or on `stdin` when the name is `-`.
fn run_replay(args: &[String], stdin: impl BufRead, out: &mut impl Write) -> Result<i32, String> {
    let (device, rest) = take_device(args)?;
    let [source] = rest else {
        return Err("replay needs exactly one file name, or '-' for standard input".into());
    };
    if source == "-" {
        return Ok(replay(device, stdin, out));
    }
    let file =
        std::fs::File::open(source).map_err(|error| format!("cannot open {source}: {error}"))?;
    Ok(replay(device, std::io::BufReader::new(file), out))
}

/// Entry point used by `main.rs` and the tests.
///
/// `args` are the arguments after the program name. Errors are written to
/// `err` together with a hint to use `--help`.
pub fn run(
    args: &[String],
    stdin: impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
) -> i32 {
    let result = match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => {
            let _ = write!(out, "{HELP}");
            Ok(EXIT_OK)
        }
        Some("--version" | "-V") => {
            let _ = writeln!(out, "ajazz {}", env!("CARGO_PKG_VERSION"));
            Ok(EXIT_OK)
        }
        Some("decode") => run_decode(&args[1..], out),
        Some("replay") => run_replay(&args[1..], stdin, out),
        Some(other) => Err(format!("unknown command '{other}'")),
    };
    result.unwrap_or_else(|message| {
        let _ = writeln!(err, "error: {message}\nRun 'ajazz --help' for usage.");
        EXIT_USAGE
    })
}
