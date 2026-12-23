//! Tests for the AULA L99 battery query with a fake dongle.

use ajazz_hid::aula_l99::{is_battery_endpoint, query_battery, ReportDevice};
use ajazz_hid::{HidError, InterfaceInfo};
use ajazz_protocol::aula_l99::{is_approved_request, Rejection};
use std::collections::VecDeque;
use std::time::Duration;

/// Fake dongle: records what was written and plays back queued reads.
#[derive(Default)]
struct FakeDongle {
    written: Vec<Vec<u8>>,
    reads: VecDeque<Result<Option<Vec<u8>>, HidError>>,
    write_fails: bool,
}

impl ReportDevice for FakeDongle {
    fn write_output(&mut self, report: &[u8]) -> Result<(), HidError> {
        if self.write_fails {
            return Err(HidError::System("write failed".into()));
        }
        self.written.push(report.to_vec());
        Ok(())
    }

    fn read_input(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, HidError> {
        self.reads.pop_front().unwrap_or(Ok(None))
    }
}

/// A 32-byte report starting with the given bytes.
fn report(prefix: &[u8]) -> Vec<u8> {
    let mut bytes = prefix.to_vec();
    bytes.resize(32, 0);
    bytes
}

/// A dongle that will return the given reads in order.
fn dongle(reads: Vec<Result<Option<Vec<u8>>, HidError>>) -> FakeDongle {
    FakeDongle {
        reads: reads.into(),
        ..FakeDongle::default()
    }
}

#[test]
fn reads_the_battery_and_sends_only_the_approved_query() {
    let mut device = dongle(vec![Ok(Some(report(&[0x20, 0x01, 0x00, 87])))]);
    let query = query_battery(&mut device);
    assert_eq!(query.percent(), Some(87));
    assert_eq!(device.written.len(), 1);
    assert!(is_approved_request(&device.written[0]));
}

#[test]
fn skips_other_traffic_before_the_reply() {
    let mut device = dongle(vec![
        Ok(Some(report(&[0x05, 0x10]))),
        Ok(Some(report(&[0x20, 0x01, 0x00, 55]))),
        Ok(Some(report(&[0x20, 0x01, 0x00, 99]))),
    ]);
    let query = query_battery(&mut device);
    assert_eq!(query.percent(), Some(55));
    assert_eq!(query.replies.len(), 2);
    assert_eq!(query.replies[0].result, Err(Rejection::NotBatteryReply));
}

#[test]
fn sleeping_keyboard_gives_no_value_and_no_error() {
    let mut device = dongle(vec![]);
    let query = query_battery(&mut device);
    assert_eq!(query.percent(), None);
    assert!(query.replies.is_empty() && query.error.is_none());
}

#[test]
fn gives_up_after_three_unrelated_reports() {
    let noise = || Ok(Some(report(&[0x01])));
    let reply = Ok(Some(report(&[0x20, 0x01, 0x00, 60])));
    let mut device = dongle(vec![noise(), noise(), noise(), reply]);
    let query = query_battery(&mut device);
    assert_eq!(query.percent(), None);
    assert_eq!(query.replies.len(), 3);
}

#[test]
fn errors_are_reported_and_nothing_is_read_after_a_failed_write() {
    let mut device = dongle(vec![Ok(Some(report(&[0x20, 0x01, 0x00, 60])))]);
    device.write_fails = true;
    let query = query_battery(&mut device);
    assert!(query.error.is_some() && query.replies.is_empty());

    let mut device = dongle(vec![Err(HidError::System("unplugged".into()))]);
    let query = query_battery(&mut device);
    assert!(query.error.is_some() && query.percent().is_none());
}

#[test]
fn only_interface_3_with_the_vendor_usage_is_the_battery_endpoint() {
    let endpoint = InterfaceInfo {
        position: 0,
        vendor_id: 0x05AC,
        product_id: 0x024F,
        usage_page: 0xFF60,
        usage: 0x61,
        interface_number: 3,
        product: Some("2.4G Dongle".into()),
    };
    assert!(is_battery_endpoint(&endpoint));
    let changes: [fn(&mut InterfaceInfo); 5] = [
        |info| info.interface_number = 4,
        |info| info.usage_page = 0xFFFF,
        |info| info.usage = 0x01,
        |info| info.product_id = 0x0250,
        |info| info.vendor_id = 0x3151,
    ];
    for change in changes {
        let mut other = endpoint.clone();
        change(&mut other);
        assert!(!is_battery_endpoint(&other));
    }
}
