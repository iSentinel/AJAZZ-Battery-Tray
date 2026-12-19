//! Replays the shared AULA L99 fixture corpus through the Rust decoder.
//!
//! The C# tests replay the same file against `AulaL99Protocol.cs`. The C#
//! parser returns only a percent, so the reason text is checked here only.

mod common;

use ajazz_protocol::aula_l99::{battery_request, decode_battery_reply, is_approved_request};

const CORPUS: &str = "aula_l99_battery_replies.v1.json";
const SCHEMA: &str = "ajazz-aula-l99-battery-fixtures";

/// Compare one case with the decoder. Returns an error text on mismatch.
fn check_case(id: &str, bytes: &[u8], expected: &common::Expected) -> Option<String> {
    let result = decode_battery_reply(bytes);
    let actual = match result {
        Ok(percent) => (Some(percent), "accepted", "trusted"),
        Err(rejection) => (None, rejection.description(), "rejected"),
    };
    let wanted = (
        expected.percent,
        expected.reason.as_str(),
        expected.outcome.as_str(),
    );
    (actual != wanted).then(|| format!("{id}: got {actual:?}, expected {wanted:?}"))
}

#[test]
fn every_fixture_matches_the_reference_parser() {
    common::replay(&common::load_corpus(CORPUS, SCHEMA, 1), check_case);
}

#[test]
fn case_ids_are_unique_and_provenance_is_known() {
    common::check_ids_and_provenance(&common::load_corpus(CORPUS, SCHEMA, 1));
}

#[test]
fn approved_request_matches_the_corpus() {
    let corpus = common::load_corpus(CORPUS, SCHEMA, 1);
    let request = common::parse_hex(corpus["approved_request"].as_str().unwrap());
    assert_eq!(request, battery_request());
    assert!(is_approved_request(&request));
}

#[test]
fn any_single_byte_change_to_the_request_is_refused() {
    let request = battery_request();
    for index in 0..request.len() {
        for value in 0..=u8::MAX {
            let mut changed = request;
            changed[index] = value;
            assert_eq!(is_approved_request(&changed), value == request[index]);
        }
    }
}

#[test]
fn every_length_and_battery_byte_is_handled() {
    for len in 0..=70 {
        for value in 0..=u8::MAX {
            let mut reply = vec![0u8; len];
            let offset = usize::from(len == 33);
            if len > offset + 3 {
                reply[offset] = 0x20;
                reply[offset + 1] = 0x01;
                reply[offset + 3] = value;
            }
            let wanted = (len == 32 || len == 33) && (1..=100).contains(&value);
            assert_eq!(
                decode_battery_reply(&reply).is_ok(),
                wanted,
                "len {len} value {value}"
            );
        }
    }
}
