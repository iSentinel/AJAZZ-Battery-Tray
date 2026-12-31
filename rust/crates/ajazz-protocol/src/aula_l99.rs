//! Read-only rules for the AULA L99 2.4 GHz dongle battery query.
//!
//! The rules copy `src/AjazzBatteryTray/AulaL99Protocol.cs`. The dongle
//! uses 32-byte reports. On Windows a leading report ID byte `00` is added,
//! giving 33 bytes. Only one request is allowed: the battery status query.
//! Settings, reset and every other command are refused.
//!
//! ```
//! use ajazz_protocol::aula_l99::{battery_request, decode_battery_reply};
//!
//! let mut reply = [0u8; 32];
//! reply[0] = 0x20; // battery command
//! reply[1] = 0x01; // status sub-command
//! reply[3] = 83; // battery percent
//! assert_eq!(decode_battery_reply(&reply), Ok(83));
//! assert_eq!(battery_request().len(), 33);
//! ```

use std::fmt;

/// Size of the report body without the Windows report ID byte.
pub const BODY_LEN: usize = 32;

/// Size of the Windows report: report ID `00` plus the 32-byte body.
pub const REPORT_LEN: usize = BODY_LEN + 1;

/// Command byte of the battery status query and its reply.
pub const BATTERY_COMMAND: u8 = 0x20;

/// Sub-command byte that asks for the battery status.
const BATTERY_SUBCOMMAND: u8 = 0x01;

/// Why a reply did not produce a battery value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// Neither a 32-byte body nor a 33-byte report with report ID `00`.
    UnexpectedLength,
    /// The reply is not an answer to the battery query (wrong command,
    /// sub-command or status byte), for example sleep or other traffic.
    NotBatteryReply,
    /// The battery byte is 0, which the dongle uses for "no reading".
    NoReading,
    /// The battery byte is above 100.
    OutOfRange,
}

impl Rejection {
    /// Short English explanation for diagnostics.
    pub fn description(&self) -> &'static str {
        match self {
            Self::UnexpectedLength => "unexpected report length",
            Self::NotBatteryReply => "not a battery reply",
            Self::NoReading => "no reading (battery byte 0)",
            Self::OutOfRange => "battery field out of range",
        }
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

impl std::error::Error for Rejection {}

/// Build the only approved request: the 33-byte Windows battery query.
///
/// Byte 32 is an additive checksum of the 31 body bytes before it
/// (`0x20 + 0x01 = 0x21`).
pub fn battery_request() -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[1] = BATTERY_COMMAND;
    report[2] = BATTERY_SUBCOMMAND;
    report[REPORT_LEN - 1] = BATTERY_COMMAND + BATTERY_SUBCOMMAND;
    report
}

/// True only for the exact battery query; every other request is refused.
pub fn is_approved_request(report: &[u8]) -> bool {
    report == battery_request()
}

/// Decode a battery reply, with or without the Windows report ID byte.
///
/// Returns the percentage 1..=100, or the reason no value can be trusted.
///
/// A value may be older than the reply: on 2026-12-31 the dongle of a real
/// L99 gave the same reply with the keyboard switched on and off, both on
/// the charging cable. Past the battery byte only the last byte was not
/// zero, so the reply tells neither this nor whether it is being charged.
///
/// Never panics, whatever the length or content.
pub fn decode_battery_reply(report: &[u8]) -> Result<u8, Rejection> {
    let body = match report.len() {
        REPORT_LEN if report[0] == 0 => &report[1..],
        BODY_LEN => report,
        _ => return Err(Rejection::UnexpectedLength),
    };
    if body[0] != BATTERY_COMMAND || body[1] != BATTERY_SUBCOMMAND || body[2] != 0 {
        return Err(Rejection::NotBatteryReply);
    }
    match body[3] {
        0 => Err(Rejection::NoReading),
        value @ 1..=100 => Ok(value),
        _ => Err(Rejection::OutOfRange),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_checksum_matches_body() {
        let request = battery_request();
        let sum = request[1..REPORT_LEN - 1]
            .iter()
            .fold(0u8, |total, byte| total.wrapping_add(*byte));
        assert_eq!(sum, request[REPORT_LEN - 1]);
    }

    #[test]
    fn changed_command_is_not_approved() {
        let mut request = battery_request();
        request[1] = 0x05;
        assert!(!is_approved_request(&request));
    }
}
