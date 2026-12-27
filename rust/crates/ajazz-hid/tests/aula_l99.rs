//! Tests for the AULA L99 battery query with a fake dongle.

use ajazz_hid::aula_l99::{
    check_endpoint, is_battery_endpoint, query_battery, ApprovedReportsOnly, ReportDevice,
    REPLY_TIMEOUT,
};
use ajazz_hid::{DeviceId, HidError, InterfaceInfo};
use ajazz_protocol::aula_l99::{battery_request, is_approved_request, Rejection};
use std::collections::VecDeque;
use std::time::Duration;

/// Fake dongle: records what was written and plays back queued reads.
#[derive(Default)]
struct FakeDongle {
    written: Vec<Vec<u8>>,
    reads: VecDeque<Result<Option<Vec<u8>>, HidError>>,
    write_fails: bool,
    /// When set, the system accepts only this many bytes of a report.
    accepts_only: Option<usize>,
    /// How long each read was allowed to wait.
    timeouts: Vec<Duration>,
}

impl ReportDevice for FakeDongle {
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        if self.write_fails {
            return Err(HidError::System("write failed".into()));
        }
        self.written.push(report.to_vec());
        Ok(self.accepts_only.unwrap_or(report.len()))
    }

    fn read_input(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidError> {
        self.timeouts.push(timeout);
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
fn waits_long_enough_for_a_slow_keyboard() {
    // Reply captured on Linux on 2026-12-27: 94%, 0.6-0.9 s after the query.
    let mut reply = report(&[0x20, 0x01, 0x00, 0x5e]);
    reply[31] = 0x7f;
    let mut device = dongle(vec![Ok(Some(reply))]);
    let query = query_battery(&mut device);
    assert_eq!(query.percent(), Some(94));
    assert!(REPLY_TIMEOUT >= Duration::from_millis(1500));
    assert_eq!(device.timeouts, vec![REPLY_TIMEOUT]);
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
        identity: DeviceId::of(b"dongle"),
        vendor_id: 0x05AC,
        product_id: 0x024F,
        usage_page: 0xFF60,
        usage: 0x61,
        interface_number: 3,
        product: Some("2.4G Dongle".into()),
    };
    assert!(is_battery_endpoint(&endpoint));
    assert_eq!(check_endpoint(&endpoint), Ok(()));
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
        assert_eq!(check_endpoint(&other), Err(HidError::UnsupportedEndpoint));
    }
}

#[test]
fn a_short_write_is_an_error_and_no_reply_is_read() {
    let reply = Ok(Some(report(&[0x20, 0x01, 0x00, 60])));
    let mut device = dongle(vec![reply]);
    device.accepts_only = Some(32);
    let query = query_battery(&mut device);
    let expected = HidError::ShortWrite {
        sent: 32,
        expected: 33,
    };
    assert_eq!(query.error, Some(expected));
    assert!(query.replies.is_empty() && query.percent().is_none());
    // The waiting reply was left unread.
    assert_eq!(device.reads.len(), 1);
}

#[test]
fn a_direct_call_cannot_write_anything_but_the_battery_query() {
    let mut device = ApprovedReportsOnly::new(FakeDongle::default());
    let mut wrong_command = battery_request();
    wrong_command[1] = 0x21;
    let mut extra_byte = battery_request();
    extra_byte[10] = 0x01;
    let refused: [&[u8]; 5] = [
        &[],
        &[0x00, 0x20, 0x01],
        &wrong_command,
        &extra_byte,
        &battery_request()[1..],
    ];
    for report in refused {
        assert_eq!(device.write_output(report), Err(HidError::NotApproved));
    }
    assert_eq!(device.write_output(&battery_request()), Ok(33));
    assert_eq!(device.read_input(Duration::ZERO), Ok(None));
}
