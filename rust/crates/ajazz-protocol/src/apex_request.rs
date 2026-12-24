//! The single request this crate can build for the AJAZZ APEX dock, and
//! the framing of its reply.
//!
//! The dock (USB `3151:5007`, or a mouse on a cable `3151:4026`) answers
//! the "battery status" request `00 F7 00 00 ...`. The same request is
//! sent by the Windows, macOS and Linux apps; it changes no setting.
//! Nothing else can be built here: no settings or reset commands. (The
//! other approved messages have their own modules, for example
//! [`crate::dock_clock`] and [`crate::mouse_model`].)
//!
//! ```
//! use ajazz_protocol::apex_request::{battery_request, is_approved_request};
//!
//! let request = battery_request(65).unwrap();
//! assert_eq!(&request[..3], &[0x00, 0xF7, 0x00]);
//! assert!(is_approved_request(&request));
//! ```

use crate::BATTERY_REPORT_ID;

/// Command byte of the battery status request.
pub const BATTERY_COMMAND: u8 = 0xF7;

/// Shortest allowed request: report ID byte plus 64 data bytes.
pub const MIN_REQUEST_LEN: usize = 65;

/// Longest allowed request, as in the existing apps.
pub const MAX_REQUEST_LEN: usize = 256;

/// Build the battery status request of the given total length.
///
/// Returns `None` when the length is outside 65..=256.
pub fn battery_request(length: usize) -> Option<Vec<u8>> {
    if !(MIN_REQUEST_LEN..=MAX_REQUEST_LEN).contains(&length) {
        return None;
    }
    let mut report = vec![0u8; length];
    report[1] = BATTERY_COMMAND;
    Some(report)
}

/// True only for the exact battery status request: allowed length,
/// report ID `00`, command `F7` and zeros everywhere else.
pub fn is_approved_request(report: &[u8]) -> bool {
    (MIN_REQUEST_LEN..=MAX_REQUEST_LEN).contains(&report.len())
        && report[0] == 0
        && report[1] == BATTERY_COMMAND
        && report[2..].iter().all(|byte| *byte == 0)
}

/// Put a reply into the common layout: report ID first, then the data.
///
/// Windows and Linux always keep the report ID in byte 0. macOS may
/// return the data of report `05` without that byte. Data never starts
/// with `05` (its first byte is a 0/1 flag), so a reply to a report `05`
/// read that does not start with `05` is taken as data without the ID
/// and the ID is put back. This is the same rule as in the macOS apps.
pub fn frame_reply(requested_id: u8, raw: &[u8]) -> Vec<u8> {
    let stripped = requested_id == BATTERY_REPORT_ID && raw.first() != Some(&BATTERY_REPORT_ID);
    if !stripped {
        return raw.to_vec();
    }
    let mut framed = Vec::with_capacity(raw.len() + 1);
    framed.push(BATTERY_REPORT_ID);
    framed.extend_from_slice(raw);
    framed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode_feature_report;

    #[test]
    fn request_length_limits() {
        assert!(battery_request(64).is_none());
        assert!(battery_request(257).is_none());
        assert_eq!(battery_request(256).unwrap().len(), 256);
    }

    #[test]
    fn any_single_byte_change_is_refused() {
        let request = battery_request(MIN_REQUEST_LEN).unwrap();
        for index in 0..request.len() {
            let mut changed = request.clone();
            changed[index] ^= 0x01;
            assert!(!is_approved_request(&changed), "byte {index}");
        }
        assert!(!is_approved_request(&request[..64]));
        assert!(!is_approved_request(&[]));
    }

    #[test]
    fn stripped_macos_reply_gets_its_id_back() {
        // Real AJ159 data bytes (Linux capture) as macOS may return them.
        let body = [0, 0, 0x5A, 1, 0, 1, 2, 0, 0];
        let framed = frame_reply(0x05, &body);
        assert_eq!(decode_feature_report(&framed).unwrap().percent, 90);
    }

    #[test]
    fn replies_that_keep_their_id_are_unchanged() {
        assert_eq!(frame_reply(0x05, &[5, 0, 0, 73]), vec![5, 0, 0, 73]);
        assert_eq!(frame_reply(0x00, &[0, 0, 0, 73]), vec![0, 0, 0, 73]);
        assert_eq!(frame_reply(0x05, &[]), vec![5]);
    }
}
