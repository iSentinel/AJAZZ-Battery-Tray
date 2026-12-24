//! The question "which mouse are you", asked through the AJAZZ 8K dock.
//!
//! The docks of the AJ159 and the AJ179 share the USB ID `3151:5007`,
//! so the dock cannot say which mouse is paired with it. The mouse can:
//! its answer to the `8F` question starts with a model number (see
//! `docs/AJ179_PROTOCOL.md`). The Windows app and `ajazz-linux info`
//! ask the same way. The question changes no setting.
//!
//! It takes three steps: send [`identity_request`], ask for the dock
//! status until [`is_answer_ready`], then send [`fetch_request`] and
//! read the answer with [`parse_model`].
//!
//! ```
//! use ajazz_protocol::mouse_model::parse_model;
//!
//! let answer = [0x00, 0x8F, 0xDB, 0x06, 0, 0, 0x06, 0, 0x70];
//! assert_eq!(parse_model(&answer).unwrap(), "AJAZZ AJ159 APEX");
//! ```

use crate::apex_request::{is_approved_request, MIN_REQUEST_LEN};
use crate::is_reply_id;

/// Command byte of the question "which mouse are you".
const IDENTITY_COMMAND: u8 = 0x8F;

/// Command byte that asks the dock for the answer the mouse has sent.
const FETCH_COMMAND: u8 = 0xFC;

/// Check byte of the question; a real answer carries it as well.
const IDENTITY_CHECK: u8 = 0xFF - IDENTITY_COMMAND;

/// Shortest dock status whose "answer is ready" flag may be used.
const MIN_STATUS_LEN: usize = 10;

/// Known model numbers and the names shown to the user.
const MODELS: [(u16, &str); 2] = [(0x06DB, "AJAZZ AJ159 APEX"), (0x073C, "AJAZZ AJ179 APEX")];

/// Build the question, with its check byte in byte 8.
pub fn identity_request() -> Vec<u8> {
    let mut report = vec![0u8; MIN_REQUEST_LEN];
    report[1] = IDENTITY_COMMAND;
    report[8] = IDENTITY_CHECK;
    report
}

/// Build the message that asks the dock for the mouse's answer.
pub fn fetch_request() -> Vec<u8> {
    let mut report = vec![0u8; MIN_REQUEST_LEN];
    report[1] = FETCH_COMMAND;
    report
}

/// True only for the three messages this question needs: the question
/// itself, the battery status request and the fetch message.
pub fn is_approved_model_request(report: &[u8]) -> bool {
    report == identity_request() || report == fetch_request() || is_approved_request(report)
}

/// True when a dock status says that the answer of the mouse is there.
pub fn is_answer_ready(status: &[u8]) -> bool {
    status.len() >= MIN_STATUS_LEN && is_reply_id(status[0]) && status[1] == 1
}

/// The model name in an answer (report ID first).
///
/// The known answers are eight bytes long after the report ID and end
/// with the check byte (`8F DB 06 00 00 06 00 70`). An answer that is
/// cut short or has another check byte is not used. An unknown model is
/// named by its number. `None` means that this is not a whole answer to
/// the question, or that it carries no number.
pub fn parse_model(reply: &[u8]) -> Option<String> {
    let [id, IDENTITY_COMMAND, low, high, _, _, _, _, IDENTITY_CHECK, ..] = *reply else {
        return None;
    };
    let number = u16::from_le_bytes([low, high]);
    if !is_reply_id(id) || number == 0 {
        return None;
    }
    let known = MODELS.iter().find(|(model, _)| *model == number);
    Some(known.map_or_else(
        || format!("AJAZZ mouse (model {number:04X})"),
        |(_, name)| (*name).to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer as seen through a dock, for the given model number.
    fn answer(id: u8, low: u8, high: u8) -> [u8; 9] {
        [id, 0x8F, low, high, 0, 0, 0x05, 0, 0x70]
    }

    #[test]
    fn answers_seen_on_real_mice_are_named() {
        let named = |id, low, high| parse_model(&answer(id, low, high)).unwrap();
        assert_eq!(named(0, 0xDB, 0x06), "AJAZZ AJ159 APEX");
        assert_eq!(named(5, 0x3C, 0x07), "AJAZZ AJ179 APEX");
        assert_eq!(named(0, 0x34, 0x12), "AJAZZ mouse (model 1234)");
    }

    #[test]
    fn other_replies_are_not_taken_for_an_answer() {
        assert_eq!(parse_model(&answer(1, 0xDB, 0x06)), None);
        // A battery status, and the question sent back unchanged.
        assert_eq!(parse_model(&[0, 1, 0, 0x48, 1, 0, 1, 2]), None);
        assert_eq!(parse_model(&identity_request()), None);
    }

    #[test]
    fn a_cut_or_damaged_answer_is_not_used() {
        let whole = answer(0, 0xDB, 0x06);
        for length in 0..whole.len() {
            assert_eq!(parse_model(&whole[..length]), None, "{length} bytes");
        }
        let mut damaged = whole;
        damaged[8] = 0;
        assert_eq!(parse_model(&damaged), None);
    }

    #[test]
    fn the_ready_flag_needs_a_whole_status() {
        assert!(is_answer_ready(&[0, 1, 0, 72, 1, 0, 1, 2, 0, 0]));
        assert!(!is_answer_ready(&[0, 0, 0, 72, 1, 0, 1, 2, 0, 0]));
        assert!(!is_answer_ready(&[3, 1, 0, 72, 1, 0, 1, 2, 0, 0]));
        assert!(!is_answer_ready(&[0, 1, 0, 72]));
    }

    #[test]
    fn any_single_byte_change_is_refused() {
        for request in [identity_request(), fetch_request()] {
            assert!(is_approved_model_request(&request));
            for index in 0..request.len() {
                let mut changed = request.clone();
                changed[index] ^= 0x01;
                assert!(!is_approved_model_request(&changed), "byte {index}");
            }
            assert!(!is_approved_model_request(&request[..64]));
        }
        assert!(!is_approved_model_request(&[]));
    }
}
