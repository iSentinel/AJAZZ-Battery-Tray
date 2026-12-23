//! Tests for the battery query logic with a fake device (no hardware).

use ajazz_hid::{
    query_battery, trusted_reading, DeviceId, FeatureDevice, HidError, InterfaceInfo, ReadOutcome,
};
use ajazz_protocol::Rejection;
use std::collections::HashMap;
use std::time::Duration;

/// Fake dock: records what was sent and answers from a table keyed by
/// (request length, report ID).
#[derive(Default)]
struct FakeDock {
    sent: Vec<Vec<u8>>,
    replies: HashMap<(usize, u8), Vec<u8>>,
    fail_send: bool,
}

impl FeatureDevice for FakeDock {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.sent.push(report.to_vec());
        if self.fail_send {
            return Err(HidError::System("unplugged".into()));
        }
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        self.replies
            .get(&(length, report_id))
            .cloned()
            .ok_or_else(|| HidError::System("no reply".into()))
    }
}

/// A wait function that does not sleep.
fn no_wait(_: Duration) {}

/// Pad a reply prefix with zeros to `length` bytes.
fn padded(prefix: &[u8], length: usize) -> Vec<u8> {
    let mut reply = prefix.to_vec();
    reply.resize(length, 0);
    reply
}

#[test]
fn first_trusted_reply_stops_the_query() {
    let mut dock = FakeDock::default();
    dock.replies
        .insert((65, 0x05), padded(&[5, 0, 0, 0x5A, 1, 0, 1, 2], 65));
    let attempts = query_battery(&mut dock, &no_wait);
    assert_eq!(attempts.len(), 1);
    assert_eq!(trusted_reading(&attempts).unwrap().percent, 90);
    assert_eq!(dock.sent.len(), 1);
}

#[test]
fn report_00_is_used_when_report_05_has_a_zero_field() {
    let mut dock = FakeDock::default();
    dock.replies
        .insert((65, 0x05), padded(&[5, 0, 0, 0, 1, 0, 1, 2], 65));
    dock.replies
        .insert((65, 0x00), padded(&[0, 0, 0, 0x59, 1, 0, 1, 2], 65));
    let attempts = query_battery(&mut dock, &no_wait);
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[1].report_id, 0x00);
    assert_eq!(trusted_reading(&attempts).unwrap().percent, 89);
}

#[test]
fn macos_reply_without_report_id_is_understood() {
    let mut dock = FakeDock::default();
    dock.replies
        .insert((65, 0x05), padded(&[0, 0, 0x64, 1, 0, 1, 2], 64));
    let attempts = query_battery(&mut dock, &no_wait);
    assert_eq!(trusted_reading(&attempts).unwrap().percent, 100);
}

#[test]
fn sleeping_mouse_gives_no_trusted_value() {
    let mut dock = FakeDock::default();
    for length in [65, 67] {
        for id in [0x05, 0x00] {
            dock.replies
                .insert((length, id), padded(&[id, 0, 0, 0x63, 1, 1, 1, 2], length));
        }
    }
    let attempts = query_battery(&mut dock, &no_wait);
    assert_eq!(attempts.len(), 4);
    assert!(trusted_reading(&attempts).is_none());
    let ReadOutcome::Decoded { result, .. } = &attempts[0].outcome else {
        panic!("expected a decoded reply");
    };
    assert_eq!(
        *result,
        Err(Rejection::F7AsleepOrOffline {
            last_known: Some(99)
        })
    );
}

#[test]
fn only_the_approved_request_is_ever_sent() {
    let mut dock = FakeDock::default();
    query_battery(&mut dock, &no_wait);
    assert_eq!(dock.sent.len(), 2);
    for report in &dock.sent {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
    }
}

#[test]
fn failed_send_is_reported_and_nothing_is_read() {
    let mut dock = FakeDock {
        fail_send: true,
        ..FakeDock::default()
    };
    let attempts = query_battery(&mut dock, &no_wait);
    assert_eq!(attempts.len(), 2);
    assert!(attempts
        .iter()
        .all(|a| matches!(a.outcome, ReadOutcome::Failed(_))));
}

/// Build an interface description for the matching tests.
fn interface(product_id: u16, usage_page: u16, usage: u16) -> InterfaceInfo {
    InterfaceInfo {
        position: 0,
        identity: DeviceId::of(b"device"),
        vendor_id: 0x3151,
        product_id,
        usage_page,
        usage,
        interface_number: 2,
        product: None,
    }
}

#[test]
fn only_the_vendor_command_interface_is_a_battery_endpoint() {
    assert!(interface(0x5007, 0xFFFF, 0x02).is_battery_endpoint());
    assert!(interface(0x4026, 0xFFFF, 0x02).is_battery_endpoint());
    assert!(!interface(0x5007, 0x0001, 0x02).is_battery_endpoint());
    assert!(!interface(0x5007, 0xFFFF, 0x01).is_battery_endpoint());
    assert!(!interface(0x1234, 0xFFFF, 0x02).is_battery_endpoint());
    let mut other_vendor = interface(0x5007, 0xFFFF, 0x02);
    other_vendor.vendor_id = 0x05AC;
    assert!(!other_vendor.is_battery_endpoint());
}
