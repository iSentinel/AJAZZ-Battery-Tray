//! Checks that the decoder is safe for any input (test Q02 in
//! docs/RUST_QUALIFICATION_PLAN.md), without extra test libraries.
//!
//! A small fixed-seed random generator makes the run repeatable: the same
//! inputs are produced on every machine.

use ajazz_protocol::{decode_feature_report, ReplyLayout, BATTERY_REPORT_ID};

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
            if self.next() % 8 != 0 {
                *first = BATTERY_REPORT_ID;
            }
        }
        if bytes.len() > 3 {
            bytes[3] = self.next() as u8;
        }
        bytes
    }
}

#[test]
fn random_replies_never_panic_and_never_invent_a_battery() {
    let mut random = Xorshift(0x5EED_A1A2_2026_1218);
    for _ in 0..ROUNDS {
        let reply = random.reply();
        if let Ok(reading) = decode_feature_report(&reply) {
            assert!((1..=100).contains(&reading.percent), "{reply:02X?}");
            assert_eq!(reading.percent, reply[3], "{reply:02X?}");
            assert_eq!(reply[0], BATTERY_REPORT_ID, "{reply:02X?}");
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
