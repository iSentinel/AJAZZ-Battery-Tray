//! Replays the shared fixture corpus through the Rust decoder.
//!
//! The same file is replayed by the C# tests, so both decoders must give
//! the same battery value and the same reason text for every case. The
//! corpus itself is checked strictly: a missing or malformed field fails
//! the test instead of being read as "no battery".

use ajazz_protocol::{decode_feature_report, describe, Trust};
use serde_json::Value;

/// Corpus path, relative to this crate's folder.
const CORPUS: &str = "../../../fixtures/protocol/apex_feature_reports.v1.json";

/// What one corpus case expects, after strict validation.
struct Expected {
    percent: Option<u8>,
    reason: String,
    outcome: String,
}

/// Read and parse the corpus file.
fn load_corpus() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(CORPUS);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text).expect("corpus is not valid JSON")
}

/// Turn "05 00 0A" into bytes. An empty string means an empty reply.
fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|pair| u8::from_str_radix(pair, 16).expect("bad hex byte"))
        .collect()
}

/// Return the case list after checking the corpus header.
///
/// An empty list fails, so the replay can never pass without checking
/// anything.
fn cases(corpus: &Value) -> &Vec<Value> {
    assert_eq!(corpus["schema"], "ajazz-apex-feature-report-fixtures");
    assert_eq!(corpus["version"], 1);
    let list = corpus["cases"].as_array().expect("cases must be a list");
    assert!(!list.is_empty(), "corpus has no cases");
    list
}

/// Read `expected` strictly: the percent field must exist and be null or
/// a whole number 1..=100, the reason must be non-empty text, and the
/// outcome must agree with the percent.
fn read_expected(case: &Value) -> Result<Expected, String> {
    let expected = case.get("expected").ok_or("missing expected")?;
    let percent = match expected.get("battery_percent") {
        None => return Err("missing expected.battery_percent".into()),
        Some(Value::Null) => None,
        Some(value) => match value.as_u64() {
            Some(number @ 1..=100) => Some(number as u8),
            _ => {
                return Err(format!(
                    "battery_percent must be null or 1..100, got {value}"
                ))
            }
        },
    };
    let reason = expected["reason"].as_str().unwrap_or_default().to_string();
    if reason.is_empty() {
        return Err("missing expected.reason".into());
    }
    let outcome = expected["outcome"].as_str().unwrap_or_default().to_string();
    let consistent = match outcome.as_str() {
        "rejected" => percent.is_none(),
        "trusted" | "baseline-only" => percent.is_some(),
        _ => false,
    };
    if !consistent {
        return Err(format!("outcome '{outcome}' does not fit battery_percent"));
    }
    Ok(Expected {
        percent,
        reason,
        outcome,
    })
}

/// Name the decoder result the same way the corpus does.
fn outcome_name(
    result: &Result<ajazz_protocol::BatteryReading, ajazz_protocol::Rejection>,
) -> &str {
    match result {
        Ok(reading) if reading.trust == Trust::Trusted => "trusted",
        Ok(_) => "baseline-only",
        Err(_) => "rejected",
    }
}

/// Compare one case with the decoder. Returns an error text on mismatch.
fn check_case(case: &Value) -> Result<(), String> {
    let id = case["id"].as_str().unwrap_or("<no id>");
    let expected = read_expected(case).map_err(|error| format!("{id}: {error}"))?;
    let bytes = parse_hex(case["bytes"].as_str().expect("bytes must be text"));
    let result = decode_feature_report(&bytes);
    let percent = result.as_ref().ok().map(|reading| reading.percent);
    let actual = (percent, describe(&result), outcome_name(&result));
    let wanted = (
        expected.percent,
        expected.reason.as_str(),
        expected.outcome.as_str(),
    );
    if actual != wanted {
        return Err(format!("{id}: got {actual:?}, expected {wanted:?}"));
    }
    Ok(())
}

#[test]
fn every_fixture_matches_the_reference_parser() {
    let corpus = load_corpus();
    let failures: Vec<String> = cases(&corpus)
        .iter()
        .filter_map(|case| check_case(case).err())
        .collect();
    assert!(failures.is_empty(), "mismatches:\n{}", failures.join("\n"));
}

#[test]
fn case_ids_are_unique_and_provenance_is_known() {
    let corpus = load_corpus();
    let allowed = corpus["provenance_values"]
        .as_object()
        .expect("provenance_values must be an object");
    let mut seen = std::collections::HashSet::new();
    for case in cases(&corpus) {
        let id = case["id"].as_str().expect("id must be text");
        assert!(seen.insert(id), "duplicate id {id}");
        let provenance = case["provenance"].as_str().unwrap_or_default();
        assert!(allowed.contains_key(provenance), "{id}: unknown provenance");
    }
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
        assert!(read_expected(&case).is_err(), "accepted {text}");
    }
}
