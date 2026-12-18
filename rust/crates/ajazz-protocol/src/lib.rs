//! Read-only decoder for the AJAZZ APEX receiver battery reply.
//!
//! The receiver (USB `3151:5007`) answers feature report `05` with a short
//! status reply. This crate turns those bytes into either a battery
//! percentage or a clear reason why no percentage can be trusted.
//!
//! The rules are a direct copy of the Windows parser
//! (`src/AjazzBatteryTray/BatteryReportParser.cs`), which is the accepted
//! reference for fixture corpus version 1. The crate never talks to a
//! device and never sends anything; it only reads a byte slice.
//!
//! ```
//! use ajazz_protocol::{decode_feature_report, ReplyLayout};
//!
//! let reading = decode_feature_report(&[0x05, 0, 0, 73]).unwrap();
//! assert_eq!(reading.percent, 73);
//! assert_eq!(reading.layout, ReplyLayout::Legacy);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;

/// Report ID that the receiver puts in the first byte of every reply.
pub const BATTERY_REPORT_ID: u8 = 0x05;

/// Shortest reply that can carry a battery byte (report ID + 3 bytes).
const MIN_REPLY_LEN: usize = 4;

/// Length of the shared GearHub "F7" status reply, report ID included.
const F7_STATUS_LEN: usize = 10;

/// Which reply layout produced an accepted reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyLayout {
    /// Older short reply: `05 00 00 <percent> ...`.
    Legacy,
    /// Shared GearHub F7 status reply with read/online/slot flags.
    SharedF7Mouse,
}

/// A battery value that passed every check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    /// Battery charge, always between 1 and 100.
    pub percent: u8,
    /// Reply layout the value came from.
    pub layout: ReplyLayout,
}

impl BatteryReading {
    /// Text that matches `BatteryReportParser.DescribeWindowsFeature`.
    pub fn description(&self) -> &'static str {
        match self.layout {
            ReplyLayout::Legacy => "accepted by existing parser",
            ReplyLayout::SharedF7Mouse => "accepted by gated F7 mouse parser",
        }
    }
}

/// Why a reply did not produce a trusted battery value.
///
/// No variant carries a percentage on purpose: a rejected reply must never
/// be shown as a battery level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// Fewer than four bytes were returned.
    ShortBuffer,
    /// The first byte is not report ID `05`.
    UnexpectedReportId,
    /// Legacy reply whose second or third byte is not zero.
    UnexpectedStatusPrefix,
    /// Legacy reply with battery byte 0 (link or format unknown).
    ZeroBatteryField,
    /// Legacy reply with battery byte above 100.
    BatteryOutOfRange,
    /// F7 reply: the receiver says the battery could not be read.
    F7ReadingUnavailable,
    /// F7 reply: the mouse is offline.
    F7Offline,
    /// F7 reply: the receiver cannot send to the mouse.
    F7CannotSend,
    /// F7 reply: the radio is still starting (RF boot).
    F7RfBoot,
    /// F7 reply: every flag is fine but the battery byte is 0.
    F7ZeroBatteryField,
    /// F7 reply: battery byte above 100.
    F7BatteryOutOfRange,
}

impl Rejection {
    /// Text that matches `BatteryReportParser.DescribeWindowsFeature`.
    pub fn description(&self) -> &'static str {
        match self {
            Self::ShortBuffer => "short buffer",
            Self::UnexpectedReportId => "unexpected report ID",
            Self::UnexpectedStatusPrefix => "unexpected status prefix",
            Self::ZeroBatteryField => "zero battery field; link/format unknown",
            Self::BatteryOutOfRange => "battery field out of range",
            Self::F7ReadingUnavailable => "F7 mouse: reading unavailable; battery unverified",
            Self::F7Offline => "F7 mouse: offline; battery unverified",
            Self::F7CannotSend => "F7 mouse: cannot send; battery unverified",
            Self::F7RfBoot => "F7 mouse: RF boot active; battery unverified",
            Self::F7ZeroBatteryField => "F7 mouse: zero battery field; link/format unknown",
            Self::F7BatteryOutOfRange => "F7 mouse: battery field out of range",
        }
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

impl std::error::Error for Rejection {}

/// Decode one feature report reply, report ID byte included.
///
/// Returns the battery value only when every check passes. Any other
/// reply, including all-zero or sleeping replies, becomes a [`Rejection`].
/// The function never panics, whatever the length or content.
pub fn decode_feature_report(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report.len() < MIN_REPLY_LEN {
        return Err(Rejection::ShortBuffer);
    }
    if report[0] != BATTERY_REPORT_ID {
        return Err(Rejection::UnexpectedReportId);
    }
    if is_shared_f7_status(report) {
        return decode_shared_f7(report);
    }
    decode_legacy(report)
}

/// Check whether the reply has the shape of the shared F7 status reply.
///
/// Every flag byte must be 0 or 1 and byte 7 (the slot) must say that the
/// mouse is present (2 = mouse, 3 = mouse and keyboard). A keyboard-only
/// slot is not treated as F7 so it can never show as a mouse battery.
fn is_shared_f7_status(report: &[u8]) -> bool {
    report.len() >= F7_STATUS_LEN
        && report[1] <= 1
        && report[4] <= 1
        && report[5] <= 1
        && report[6] <= 1
        && matches!(report[7], 2 | 3)
        && report[9] <= 1
}

/// Decode a reply already recognised as the shared F7 status layout.
///
/// Byte meaning: 1 = battery readable, 3 = battery, 5 = mouse offline,
/// 6 = receiver can send, 9 = RF boot active.
fn decode_shared_f7(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report[1] != 1 {
        return Err(Rejection::F7ReadingUnavailable);
    }
    if report[5] != 0 {
        return Err(Rejection::F7Offline);
    }
    if report[6] != 1 {
        return Err(Rejection::F7CannotSend);
    }
    if report[9] != 0 {
        return Err(Rejection::F7RfBoot);
    }
    checked_percent(report[3], ReplyLayout::SharedF7Mouse)
}

/// Decode the older short reply: `05 00 00 <percent>`.
fn decode_legacy(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report[1] != 0 || report[2] != 0 {
        return Err(Rejection::UnexpectedStatusPrefix);
    }
    checked_percent(report[3], ReplyLayout::Legacy)
}

/// Accept a battery byte only in the range 1..=100.
///
/// Zero is rejected because the receiver also sends 0 when it has no
/// link to the mouse, so 0 cannot be told apart from "unknown".
fn checked_percent(value: u8, layout: ReplyLayout) -> Result<BatteryReading, Rejection> {
    let f7 = layout == ReplyLayout::SharedF7Mouse;
    match value {
        0 if f7 => Err(Rejection::F7ZeroBatteryField),
        0 => Err(Rejection::ZeroBatteryField),
        1..=100 => Ok(BatteryReading {
            percent: value,
            layout,
        }),
        _ if f7 => Err(Rejection::F7BatteryOutOfRange),
        _ => Err(Rejection::BatteryOutOfRange),
    }
}

/// Short text for any decode result, as the Windows diagnostics show it.
pub fn describe(result: &Result<BatteryReading, Rejection>) -> &'static str {
    match result {
        Ok(reading) => reading.description(),
        Err(rejection) => rejection.description(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f7_keyboard_slot_falls_back_to_legacy_rules() {
        let reply = [5, 1, 0, 83, 1, 0, 1, 1, 0, 0];
        assert_eq!(
            decode_feature_report(&reply),
            Err(Rejection::UnexpectedStatusPrefix)
        );
    }

    #[test]
    fn nine_byte_reply_is_never_f7() {
        let reply = [5, 1, 0, 83, 1, 0, 1, 2, 0];
        assert!(!is_shared_f7_status(&reply));
    }
}
