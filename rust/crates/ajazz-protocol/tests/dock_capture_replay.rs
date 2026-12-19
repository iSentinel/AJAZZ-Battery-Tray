//! Replays the real dock captures in `protocol/fixtures/dock_battery_replies.json`.
//!
//! The Linux (Python) and Windows (C#) tests read the same file, so all
//! three decoders must agree: `percent` is the value that may be shown as
//! a fresh, trusted battery level (`null` = show nothing fresh), and
//! `last_known` is the remembered charge of a sleeping mouse that must
//! appear in the reason text.

mod common;

use ajazz_protocol::{decode_feature_report, describe};
use serde_json::Value;

/// Read the capture file, which has its own simple format.
fn load_captures() -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../protocol/fixtures/dock_battery_replies.json");
    let text = std::fs::read_to_string(&path).expect("cannot read dock_battery_replies.json");
    let file: Value = serde_json::from_str(&text).expect("captures are not valid JSON");
    let replies = file["replies"]
        .as_array()
        .expect("replies must be a list")
        .clone();
    assert!(!replies.is_empty(), "no captures");
    replies
}

/// Read a field that must exist and be null or a whole number 1..=100.
fn optional_percent(reply: &Value, field: &str) -> Option<u8> {
    match reply.get(field) {
        Some(Value::Null) => None,
        Some(value) => match value.as_u64() {
            Some(number @ 1..=100) => Some(number as u8),
            _ => panic!("{field} must be null or 1..100, got {value}"),
        },
        None => panic!("missing {field}"),
    }
}

/// Compare one capture with the decoder. Returns an error text on mismatch.
fn check_capture(reply: &Value) -> Option<String> {
    let name = reply["name"].as_str().unwrap_or("<no name>");
    let bytes = common::parse_hex(reply["bytes"].as_str().expect("bytes must be text"));
    let result = decode_feature_report(&bytes);
    let trusted = result.ok().filter(|reading| reading.is_trusted());
    let shown = trusted.map(|reading| reading.percent);
    let wanted = optional_percent(reply, "percent");
    let reason = describe(&result);
    let last_known_ok = optional_percent(reply, "last_known")
        .is_none_or(|percent| reason.contains(&format!("last known {percent}%")));
    (shown != wanted || !last_known_ok)
        .then(|| format!("{name}: shown {shown:?}, expected {wanted:?}, reason '{reason}'"))
}

#[test]
fn every_dock_capture_matches() {
    let failures: Vec<String> = load_captures().iter().filter_map(check_capture).collect();
    assert!(failures.is_empty(), "mismatches:\n{}", failures.join("\n"));
}
