//! Helpers shared by the fixture replay tests.
//!
//! Every corpus file in `protocol/fixtures/` written for these tests has the same frame: `schema`,
//! `version`, `provenance_values` and a non-empty `cases` list whose
//! entries carry `id`, `bytes`, `provenance` and `expected`. These helpers
//! read that frame strictly, so a broken file fails instead of passing.

#![allow(dead_code)] // Not every test file uses every helper.

use serde_json::Value;
use std::collections::HashSet;

/// What one corpus case expects, after strict validation.
pub struct Expected {
    pub percent: Option<u8>,
    pub reason: String,
    pub outcome: String,
}

/// Read a corpus from `protocol/fixtures/` and check its schema name and version.
pub fn load_corpus(file_name: &str, schema: &str, version: u64) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../protocol/fixtures")
        .join(file_name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let corpus: Value = serde_json::from_str(&text).expect("corpus is not valid JSON");
    assert_eq!(corpus["schema"], schema, "{file_name}: wrong schema");
    assert_eq!(corpus["version"], version, "{file_name}: wrong version");
    corpus
}

/// Return the case list. An empty list fails, so the replay can never pass
/// without checking anything.
pub fn cases(corpus: &Value) -> &Vec<Value> {
    let list = corpus["cases"].as_array().expect("cases must be a list");
    assert!(!list.is_empty(), "corpus has no cases");
    list
}

/// Turn "05 00 0A" into bytes. An empty string means an empty reply.
///
/// Every token must be exactly two ASCII hex digits, so a malformed
/// corpus (signs, `0x`, one or three digits) fails instead of loading.
pub fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|pair| {
            let valid = pair.len() == 2 && pair.bytes().all(|byte| byte.is_ascii_hexdigit());
            assert!(valid, "bad hex byte '{pair}'");
            u8::from_str_radix(pair, 16).unwrap()
        })
        .collect()
}

/// Read the percent strictly: it must exist and be null or 1..=100.
fn read_percent(expected: &Value) -> Result<Option<u8>, String> {
    match expected.get("battery_percent") {
        None => Err("missing expected.battery_percent".into()),
        Some(Value::Null) => Ok(None),
        Some(value) => match value.as_u64() {
            Some(number @ 1..=100) => Ok(Some(number as u8)),
            _ => Err(format!(
                "battery_percent must be null or 1..100, got {value}"
            )),
        },
    }
}

/// Read `expected` strictly: valid percent, non-empty reason, and an
/// outcome that agrees with the percent.
pub fn read_expected(case: &Value) -> Result<Expected, String> {
    let expected = case.get("expected").ok_or("missing expected")?;
    let percent = read_percent(expected)?;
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

/// Check that IDs are unique and every provenance value is declared.
pub fn check_ids_and_provenance(corpus: &Value) {
    let allowed = corpus["provenance_values"]
        .as_object()
        .expect("provenance_values must be an object");
    let mut seen = HashSet::new();
    for case in cases(corpus) {
        let id = case["id"].as_str().expect("id must be text");
        assert!(seen.insert(id), "duplicate id {id}");
        let provenance = case["provenance"].as_str().unwrap_or_default();
        assert!(allowed.contains_key(provenance), "{id}: unknown provenance");
    }
}

/// Run `check` on every case and fail with all mismatches at once.
pub fn replay(corpus: &Value, check: impl Fn(&str, &[u8], &Expected) -> Option<String>) {
    let failures: Vec<String> = cases(corpus)
        .iter()
        .filter_map(|case| {
            let id = case["id"].as_str().unwrap_or("<no id>");
            let bytes = parse_hex(case["bytes"].as_str().expect("bytes must be text"));
            match read_expected(case) {
                Err(error) => Some(format!("{id}: {error}")),
                Ok(expected) => check(id, &bytes, &expected),
            }
        })
        .collect();
    assert!(failures.is_empty(), "mismatches:\n{}", failures.join("\n"));
}
