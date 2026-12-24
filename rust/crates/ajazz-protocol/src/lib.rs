//! Read-only decoders for AJAZZ receiver battery replies.
//!
//! The crate root holds the AJAZZ APEX receiver rules. Other devices live
//! in their own modules, for example [`aula_l99`].
//!
//! The receiver (USB `3151:5007`) answers the battery request with a short
//! status reply. Byte 0 is the report ID: `05` when the request's report
//! is read back (Windows), `00` when the dock's unnumbered report is read
//! (Linux hidraw). This crate turns those bytes into either a battery
//! percentage or a clear reason why no percentage can be trusted.
//!
//! The rules are a direct copy of the Windows parser
//! (`src/AjazzBatteryTray/BatteryReportParser.cs`), which is the accepted
//! reference for fixture corpus version 2. The crate never talks to a
//! device and never sends anything; it only reads a byte slice.
//!
//! The Windows parser also accepts some full-length replies that look like
//! a broken F7 status reply (see [`Trust::BaselineOnly`]). This crate keeps
//! that result so both parsers stay comparable, but marks it as not
//! trusted. Only [`BatteryReading::is_trusted`] readings may be shown.
//!
//! ```
//! use ajazz_protocol::{decode_feature_report, ReplyLayout, Trust};
//!
//! let reading = decode_feature_report(&[0x05, 0, 0, 73]).unwrap();
//! assert_eq!(reading.percent, 73);
//! assert_eq!(reading.layout, ReplyLayout::Legacy);
//! assert_eq!(reading.trust, Trust::Trusted);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod apex_request;
pub mod aula_l99;
pub mod dock_clock;
pub mod dock_screen;
pub mod mouse_model;

use std::fmt;

/// Report ID echoed by the battery request (Windows reads it back).
pub const BATTERY_REPORT_ID: u8 = 0x05;

/// Report ID of the dock's unnumbered report (Linux reads it this way).
pub const UNNUMBERED_REPORT_ID: u8 = 0x00;

/// True for both report IDs a battery reply may start with.
pub fn is_reply_id(id: u8) -> bool {
    id == BATTERY_REPORT_ID || id == UNNUMBERED_REPORT_ID
}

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

/// How far an accepted value can be relied on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Every check for the reply layout passed.
    Trusted,
    /// Accepted only because the Windows parser accepts it today.
    ///
    /// The reply is long enough to be an F7 status reply but failed the F7
    /// shape checks (for example a keyboard-only slot or a flag byte above
    /// 1), so the legacy rule read byte 3 instead. Such a value must not be
    /// shown, stored or used for alerts. Tracked as an open PROTO-01 parser
    /// policy blocker; changing it needs a separately reviewed change.
    BaselineOnly,
}

/// A battery value accepted by the decoding rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    /// Battery charge, always between 1 and 100.
    pub percent: u8,
    /// Reply layout the value came from.
    pub layout: ReplyLayout,
    /// Whether the value can be relied on.
    pub trust: Trust,
}

impl BatteryReading {
    /// True only when the value may be shown as a battery level.
    pub fn is_trusted(&self) -> bool {
        self.trust == Trust::Trusted
    }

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
/// A rejection never carries a fresh percentage: a rejected reply must
/// never be shown as a current battery level. The only stored number is
/// the remembered charge of a sleeping mouse, used in the reason text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// Fewer than four bytes were returned.
    ShortBuffer,
    /// The first byte is neither report ID `05` nor `00`.
    UnexpectedReportId,
    /// Legacy reply whose second or third byte is not zero.
    UnexpectedStatusPrefix,
    /// Legacy reply with battery byte 0 (link or format unknown).
    ZeroBatteryField,
    /// Legacy reply with battery byte above 100.
    BatteryOutOfRange,
    /// F7 reply: the mouse is asleep or offline.
    ///
    /// A sleeping mouse keeps its last charge in the battery byte. It is
    /// kept here (1..=100, else `None`) only for the diagnostic text, as a
    /// remembered value. It is never a fresh battery reading.
    F7AsleepOrOffline {
        /// Charge the mouse reported before it went to sleep, if valid.
        last_known: Option<u8>,
    },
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
    pub fn description(&self) -> String {
        if let Self::F7AsleepOrOffline { last_known } = self {
            return match last_known {
                Some(percent) => format!("F7 mouse: asleep or offline; last known {percent}%"),
                None => "F7 mouse: asleep or offline; battery unverified".into(),
            };
        }
        self.fixed_text().into()
    }

    /// Reason text for every variant whose text does not change.
    fn fixed_text(&self) -> &'static str {
        match self {
            Self::ShortBuffer => "short buffer",
            Self::UnexpectedReportId => "unexpected report ID",
            Self::UnexpectedStatusPrefix => "unexpected status prefix",
            Self::ZeroBatteryField => "zero battery field; link/format unknown",
            Self::BatteryOutOfRange => "battery field out of range",
            Self::F7AsleepOrOffline { .. } => "F7 mouse: asleep or offline",
            Self::F7CannotSend => "F7 mouse: cannot send; battery unverified",
            Self::F7RfBoot => "F7 mouse: RF boot active; battery unverified",
            Self::F7ZeroBatteryField => "F7 mouse: zero battery field; link/format unknown",
            Self::F7BatteryOutOfRange => "F7 mouse: battery field out of range",
        }
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description())
    }
}

impl std::error::Error for Rejection {}

/// Decode one feature report reply, report ID byte included.
///
/// Returns a reading when the Windows parser rules accept the reply. Check
/// [`BatteryReading::trust`] before showing it: a full-length reply that
/// failed the F7 checks comes back as [`Trust::BaselineOnly`]. Any other
/// reply, including all-zero or sleeping replies, becomes a [`Rejection`].
/// The function never panics, whatever the length or content.
pub fn decode_feature_report(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report.len() < MIN_REPLY_LEN {
        return Err(Rejection::ShortBuffer);
    }
    if !is_reply_id(report[0]) {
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
/// Byte meaning: 1 = "ready" flag, 3 = battery, 5 = mouse asleep or
/// offline, 6 = receiver can send, 9 = RF boot active. The ready flag is
/// not required: a real AJ159 reply carried a correct fresh charge with
/// that flag at zero (Linux capture, 2026-12-13).
fn decode_shared_f7(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report[5] != 0 {
        let last_known = (1..=100).contains(&report[3]).then_some(report[3]);
        return Err(Rejection::F7AsleepOrOffline { last_known });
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
///
/// A reply of F7 length that reaches this point failed the F7 shape
/// checks, so its value is only kept as [`Trust::BaselineOnly`].
fn decode_legacy(report: &[u8]) -> Result<BatteryReading, Rejection> {
    if report[1] != 0 || report[2] != 0 {
        return Err(Rejection::UnexpectedStatusPrefix);
    }
    let mut reading = checked_percent(report[3], ReplyLayout::Legacy)?;
    if report.len() >= F7_STATUS_LEN {
        reading.trust = Trust::BaselineOnly;
    }
    Ok(reading)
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
            trust: Trust::Trusted,
        }),
        _ if f7 => Err(Rejection::F7BatteryOutOfRange),
        _ => Err(Rejection::BatteryOutOfRange),
    }
}

/// Short text for any decode result, as the Windows diagnostics show it.
pub fn describe(result: &Result<BatteryReading, Rejection>) -> String {
    match result {
        Ok(reading) => reading.description().into(),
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
    fn keyboard_slot_with_clear_prefix_is_baseline_only() {
        let reading = decode_feature_report(&[5, 0, 0, 83, 1, 0, 1, 1, 0, 0]).unwrap();
        assert_eq!(reading.percent, 83);
        assert!(!reading.is_trusted());
    }

    #[test]
    fn nine_byte_reply_is_never_f7() {
        let reply = [5, 1, 0, 83, 1, 0, 1, 2, 0];
        assert!(!is_shared_f7_status(&reply));
    }
}
