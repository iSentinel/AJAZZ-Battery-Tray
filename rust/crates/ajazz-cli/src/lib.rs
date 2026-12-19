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
/// Exit code: the result could not be written (for example a closed pipe
/// or a full disk), so the report may be missing or incomplete.
pub const EXIT_OUTPUT_FAILED: i32 = 3;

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
    1   wrong arguments, unreadable file, bad hex text or no replies
    2   at least one reply gave no trusted battery value
    3   the result could not be written (closed pipe, full disk)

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

/// Why a command stopped early.
#[derive(Debug)]
enum Failure {
    /// Wrong arguments, unreadable input, bad hex or no replies.
    Usage(String),
    /// Writing the result failed.
    Output(std::io::Error),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Output(error)
    }
}

/// Exit code for a finished run: 0 when every reply was trusted, else 2.
fn trusted_code(all_trusted: bool) -> i32 {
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
fn dispatch(args: &[String], stdin: impl BufRead, out: &mut impl Write) -> Result<i32, Failure> {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => write!(out, "{HELP}")?,
        Some("--version" | "-V") => {
            writeln!(out, "ajazz {}", env!("CARGO_PKG_VERSION"))?;
        }
        Some("decode") => return run_decode(&args[1..], out),
        Some("replay") => return run_replay(&args[1..], stdin, out),
        Some(other) => return Err(Failure::Usage(format!("unknown command '{other}'"))),
    }
    Ok(EXIT_OK)
}

/// Entry point used by `main.rs` and the tests.
///
/// `args` are the arguments after the program name. The result is flushed
/// before returning; any write or flush failure gives [`EXIT_OUTPUT_FAILED`].
/// Usage errors are written to `err` together with a hint to use `--help`.
pub fn run(
    args: &[String],
    stdin: impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
) -> i32 {
    let result = dispatch(args, stdin, out).and_then(|code| Ok(out.flush().map(|_| code)?));
    match result {
        Ok(code) => code,
        Err(Failure::Usage(message)) => {
            // Nothing more can be done if the error text itself cannot be written.
            let _ = writeln!(err, "error: {message}\nRun 'ajazz --help' for usage.");
            EXIT_USAGE
        }
        Err(Failure::Output(error)) => {
            let _ = writeln!(err, "error: cannot write the result: {error}");
            EXIT_OUTPUT_FAILED
        }
    }
}
