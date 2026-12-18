//! Replays the shared fixture corpus through the Rust decoder.
//!
//! The same file is replayed by the C# tests, so both decoders must give
//! the same battery value and the same reason text for every case.

use ajazz_protocol::{decode_feature_report, describe};
use serde_json::Value;

/// Corpus path, relative to this crate's folder.
const CORPUS: &str = "../../../fixtures/protocol/apex_feature_reports.v1.json";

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
fn cases(corpus: &Value) -> &Vec<Value> {
    assert_eq!(corpus["schema"], "ajazz-apex-feature-report-fixtures");
    assert_eq!(corpus["version"], 1);
    corpus["cases"].as_array().expect("cases must be a list")
}

/// Compare one case with the decoder. Returns an error text on mismatch.
fn check_case(case: &Value) -> Result<(), String> {
    let id = case["id"].as_str().unwrap_or("<no id>");
    let bytes = parse_hex(case["bytes"].as_str().expect("bytes must be text"));
    let result = decode_feature_report(&bytes);
    let actual_percent = result.as_ref().ok().map(|r| u64::from(r.percent));
    let expected_percent = case["expected"]["battery_percent"].as_u64();
    let expected_reason = case["expected"]["reason"].as_str().unwrap_or_default();
    if actual_percent != expected_percent || describe(&result) != expected_reason {
        return Err(format!(
            "{id}: got {actual_percent:?} / '{}', expected {expected_percent:?} / '{expected_reason}'",
            describe(&result)
        ));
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
