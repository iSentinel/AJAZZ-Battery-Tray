//! Replays the shared APEX fixture corpus through the Rust decoder.
//!
//! The same file is replayed by the C# tests, so both decoders must give
//! the same battery value and the same reason text for every case. The
//! corpus itself is checked strictly: a missing or malformed field fails
//! the test instead of being read as "no battery".

mod common;

use ajazz_protocol::{decode_feature_report, describe, BatteryReading, Rejection, Trust};
use serde_json::Value;

const CORPUS: &str = "apex_feature_reports.v2.json";
const VERSION: u64 = 2;
const SCHEMA: &str = "ajazz-apex-feature-report-fixtures";

/// Name the decoder result the same way the corpus does.
fn outcome_name(result: &Result<BatteryReading, Rejection>) -> &'static str {
    match result {
        Ok(reading) if reading.trust == Trust::Trusted => "trusted",
        Ok(_) => "baseline-only",
        Err(_) => "rejected",
    }
}

/// Compare one case with the decoder. Returns an error text on mismatch.
fn check_case(id: &str, bytes: &[u8], expected: &common::Expected) -> Option<String> {
    let result = decode_feature_report(bytes);
    let percent = result.as_ref().ok().map(|reading| reading.percent);
    let reason = describe(&result);
    let actual = (percent, reason.as_str(), outcome_name(&result));
    let wanted = (
        expected.percent,
        expected.reason.as_str(),
        expected.outcome.as_str(),
    );
    (actual != wanted).then(|| format!("{id}: got {actual:?}, expected {wanted:?}"))
}

#[test]
fn every_fixture_matches_the_reference_parser() {
    common::replay(&common::load_corpus(CORPUS, SCHEMA, VERSION), check_case);
}

#[test]
fn case_ids_are_unique_and_provenance_is_known() {
    common::check_ids_and_provenance(&common::load_corpus(CORPUS, SCHEMA, VERSION));
}

#[test]
fn malformed_expected_fields_are_refused() {
    let bad = [
        r#"{"expected": {"reason": "x", "outcome": "rejected"}}"#,
        r#"{"expected": {"battery_percent": "83", "reason": "x", "outcome": "trusted"}}"#,
        r#"{"expected": {"battery_percent": 0, "reason": "x", "outcome": "trusted"}}"#,
        r#"{"expected": {"battery_percent": 101, "reason": "x", "outcome": "trusted"}}"#,
        r#"{"expected": {"battery_percent": null, "reason": "x", "outcome": "trusted"}}"#,
        r#"{"expected": {"battery_percent": 50, "reason": "", "outcome": "trusted"}}"#,
    ];
    for text in bad {
        let case: Value = serde_json::from_str(text).unwrap();
        assert!(common::read_expected(&case).is_err(), "accepted {text}");
    }
}

#[test]
fn malformed_hex_tokens_are_refused() {
    for token in ["+9", "0x5", "5", "005", "zz"] {
        let result = std::panic::catch_unwind(|| common::parse_hex(token));
        assert!(result.is_err(), "accepted '{token}'");
    }
}
