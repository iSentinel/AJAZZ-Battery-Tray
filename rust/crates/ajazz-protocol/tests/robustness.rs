//! Checks that the decoder is safe for any input (test Q02 in
//! docs/RUST_QUALIFICATION_PLAN.md), without extra test libraries.
//!
//! A small fixed-seed random generator makes the run repeatable: the same
//! inputs are produced on every machine.

use ajazz_protocol::{decode_feature_report, is_reply_id, ReplyLayout, BATTERY_REPORT_ID};

/// Number of random replies to try.
const ROUNDS: usize = 200_000;

/// Longest random reply. Real replies are 65 to 256 bytes on Windows.
const MAX_LEN: usize = 300;

/// Tiny repeatable pseudo-random generator (xorshift64).
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Build a random reply. Most start with report ID 05 so that the
    /// deeper rules are reached, not just the first byte check.
    fn reply(&mut self) -> Vec<u8> {
        let len = (self.next() % (MAX_LEN as u64 + 1)) as usize;
        let mut bytes: Vec<u8> = (0..len).map(|_| (self.next() & 0x03) as u8).collect();
        if let Some(first) = bytes.first_mut() {
            if !self.next().is_multiple_of(8) {
                *first = BATTERY_REPORT_ID;
            }
        }
        if bytes.len() > 3 {
            bytes[3] = self.next() as u8;
        }
        bytes
    }
}

/// Independent statement of when a reply deserves a trusted value.
///
/// Written separately from the crate so that a mistake in the decoder
/// does not hide itself: a full F7 reply must pass the F7 shape and every
/// gate; a shorter reply must have the `05 00 00` legacy prefix.
fn deserves_trust(reply: &[u8]) -> bool {
    let in_range = (1..=100).contains(&reply[3]);
    if reply.len() < 10 {
        return reply[1] == 0 && reply[2] == 0 && in_range;
    }
    let f7_shape = reply[1] <= 1
        && reply[4] <= 1
        && reply[5] <= 1
        && reply[6] <= 1
        && matches!(reply[7], 2 | 3)
        && reply[9] <= 1;
    // The "ready" flag (byte 1) is not a gate: see decode_shared_f7.
    let f7_gates = reply[5] == 0 && reply[6] == 1 && reply[9] == 0;
    f7_shape && f7_gates && in_range
}

#[test]
fn random_replies_never_panic_and_never_invent_a_battery() {
    let mut random = Xorshift(0x5EED_A1A2_2026_1218);
    for _ in 0..ROUNDS {
        let reply = random.reply();
        let result = decode_feature_report(&reply);
        let trusted = matches!(result, Ok(reading) if reading.is_trusted());
        if reply.len() >= 4 && is_reply_id(reply[0]) {
            assert_eq!(trusted, deserves_trust(&reply), "{reply:02X?}");
        }
        if let Ok(reading) = result {
            assert!((1..=100).contains(&reading.percent), "{reply:02X?}");
            assert_eq!(reading.percent, reply[3], "{reply:02X?}");
            assert!(is_reply_id(reply[0]), "{reply:02X?}");
            if !reading.is_trusted() {
                assert_eq!(reading.layout, ReplyLayout::Legacy, "{reply:02X?}");
                assert!(reply.len() >= 10, "{reply:02X?}");
            }
        }
    }
}

#[test]
fn every_short_reply_is_rejected() {
    for len in 0..4 {
        for first in 0..=u8::MAX {
            let mut reply = vec![0x01; len];
            if let Some(byte) = reply.first_mut() {
                *byte = first;
            }
            assert!(decode_feature_report(&reply).is_err(), "{reply:02X?}");
        }
    }
}

#[test]
fn every_legacy_battery_byte_is_classified() {
    for value in 0..=u8::MAX {
        let result = decode_feature_report(&[BATTERY_REPORT_ID, 0, 0, value]);
        match value {
            1..=100 => assert_eq!(result.unwrap().layout, ReplyLayout::Legacy),
            _ => assert!(result.is_err(), "value {value}"),
        }
    }
}
