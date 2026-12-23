//! The rules that guard the real hardware path: what may be opened and
//! what may be sent, even when a caller talks to the device directly
//! instead of going through `query_battery`.

use ajazz_hid::dock_clock::{self, sync_clock, ClockOnly};
use ajazz_hid::dock_screen::{show_picture, ScreenOnly};
use ajazz_hid::{check_endpoint, ApprovedOnly, DeviceId, FeatureDevice, HidError, InterfaceInfo};
use ajazz_protocol::apex_request::battery_request;
use ajazz_protocol::dock_clock::{clock_request, ClockTime};
use ajazz_protocol::dock_screen::{charge_picture, show_clock_request, Width};

/// Stands for the operating system: records every report that reaches it.
#[derive(Default)]
struct Wire {
    sent: Vec<Vec<u8>>,
}

impl FeatureDevice for &mut Wire {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.sent.push(report.to_vec());
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = vec![0u8; length];
        reply[0] = report_id;
        Ok(reply)
    }
}

/// The dock's battery interface.
fn dock() -> InterfaceInfo {
    InterfaceInfo {
        position: 0,
        identity: DeviceId::of(b"dock"),
        vendor_id: 0x3151,
        product_id: 0x5007,
        usage_page: 0xFFFF,
        usage: 0x02,
        interface_number: 2,
        product: None,
    }
}

#[test]
fn a_direct_call_cannot_send_anything_but_the_battery_request() {
    let mut wire = Wire::default();
    let mut device = ApprovedOnly::new(&mut wire);
    let mut wrong_command = battery_request(65).unwrap();
    wrong_command[1] = 0xF8;
    let mut extra_byte = battery_request(65).unwrap();
    extra_byte[40] = 0x01;
    let refused: [&[u8]; 5] = [&[], &[0x00], &[0x00, 0xF7], &wrong_command, &extra_byte];
    for report in refused {
        assert_eq!(device.send_feature(report), Err(HidError::NotApproved));
    }
    assert!(wire.sent.is_empty(), "a refused report reached the device");
}

#[test]
fn the_battery_request_and_reads_pass_through() {
    let mut wire = Wire::default();
    let mut device = ApprovedOnly::new(&mut wire);
    for length in [65, 67] {
        let request = battery_request(length).unwrap();
        assert_eq!(device.send_feature(&request), Ok(()));
    }
    assert_eq!(device.get_feature(0x05, 65).unwrap().len(), 65);
    assert_eq!(wire.sent.len(), 2);
}

#[test]
fn only_a_battery_interface_may_be_opened() {
    assert_eq!(check_endpoint(&dock()), Ok(()));
    let mut cable = dock();
    cable.product_id = 0x4026;
    assert_eq!(check_endpoint(&cable), Ok(()));

    let changes: [fn(&mut InterfaceInfo); 5] = [
        |info| info.vendor_id = 0x05AC,
        |info| info.product_id = 0x1234,
        |info| info.usage_page = 0x0001,
        |info| info.usage = 0x01,
        |info| (info.usage_page, info.usage) = (0x0001, 0x0006),
    ];
    for change in changes {
        let mut other = dock();
        change(&mut other);
        assert_eq!(check_endpoint(&other), Err(HidError::UnsupportedEndpoint));
    }
}

/// A valid local time for the clock tests.
const TIME: ClockTime = ClockTime {
    year: 2026,
    month: 12,
    day: 23,
    hour: 21,
    minute: 5,
    second: 9,
};

#[test]
fn only_a_dock_can_be_opened_for_the_clock() {
    assert_eq!(dock_clock::check_endpoint(&dock()), Ok(()));
    let cabled_mouse = InterfaceInfo {
        product_id: 0x4026,
        ..dock()
    };
    let other_interface = InterfaceInfo {
        usage: 0x01,
        ..dock()
    };
    for info in [cabled_mouse, other_interface] {
        let refused = dock_clock::check_endpoint(&info);
        assert_eq!(refused, Err(HidError::UnsupportedEndpoint));
    }
}

#[test]
fn the_clock_device_sends_the_clock_message_and_nothing_else() {
    let mut wire = Wire::default();
    let mut device = ClockOnly::new(&mut wire);
    let battery = battery_request(65).unwrap();
    let mut wrong_time = clock_request(TIME, 65).unwrap();
    wrong_time[13] = 99;
    for report in [&battery[..], &wrong_time[..], &[]] {
        assert_eq!(device.send_feature(report), Err(HidError::NotApproved));
    }
    // Nothing is read through the clock device either.
    assert_eq!(device.get_feature(5, 65), Err(HidError::NotApproved));

    assert_eq!(sync_clock(&mut device, TIME), Ok(()));
    let impossible = ClockTime { month: 13, ..TIME };
    assert_eq!(
        sync_clock(&mut device, impossible),
        Err(HidError::NotApproved)
    );
    assert_eq!(wire.sent, vec![clock_request(TIME, 65).unwrap()]);
}

#[test]
fn the_battery_device_refuses_the_clock_message() {
    let mut wire = Wire::default();
    let mut device = ApprovedOnly::new(&mut wire);
    let clock = clock_request(TIME, 65).unwrap();
    assert_eq!(device.send_feature(&clock), Err(HidError::NotApproved));
    assert!(wire.sent.is_empty());
}

#[test]
fn the_screen_device_sends_screen_messages_and_nothing_else() {
    let mut wire = Wire::default();
    let mut device = ScreenOnly::new(&mut wire);
    let battery = battery_request(65).unwrap();
    let clock = clock_request(TIME, 65).unwrap();
    for report in [&battery[..], &clock[..], &[]] {
        assert_eq!(device.send_feature(report), Err(HidError::NotApproved));
    }
    // The fake wire answers with zeros, so the header is not confirmed
    // and no picture data follows it.
    let picture = charge_picture(9, Width::Narrow).unwrap();
    let refused = show_picture(&mut device, &picture, &|_| {});
    assert_eq!(refused, Err(HidError::NotConfirmed));
    assert_eq!(wire.sent, vec![picture[0].clone()]);
}

#[test]
fn a_picture_with_a_foreign_message_inside_is_not_started() {
    let mut wire = Wire::default();
    let mut device = ScreenOnly::new(&mut wire);
    let mut picture = charge_picture(9, Width::Narrow).unwrap();
    picture[3] = battery_request(65).unwrap();
    let refused = show_picture(&mut device, &picture, &|_| {});
    assert_eq!(refused, Err(HidError::NotApproved));
    assert_eq!(
        show_picture(&mut device, &[], &|_| {}),
        Err(HidError::NotApproved)
    );
    assert!(wire.sent.is_empty());
}

#[test]
fn a_picture_that_is_not_whole_and_in_order_is_not_started() {
    let mut wire = Wire::default();
    let mut device = ScreenOnly::new(&mut wire);
    let whole = charge_picture(9, Width::Narrow).unwrap();
    let mut clock_inside = whole.clone();
    clock_inside[2] = show_clock_request();
    let mut two_headers = whole.clone();
    two_headers[1] = whole[0].clone();
    let mut swapped = whole.clone();
    swapped.swap(2, 3);
    let mut repeated = whole.clone();
    repeated[4] = whole[3].clone();
    let missing = whole[..whole.len() - 1].to_vec();
    for wrong in [clock_inside, two_headers, swapped, repeated, missing] {
        let refused = show_picture(&mut device, &wrong, &|_| {});
        assert_eq!(refused, Err(HidError::NotApproved));
    }
    assert!(wire.sent.is_empty());
}

#[test]
fn the_screen_device_reads_only_the_answer_reports_in_full_size() {
    let mut wire = Wire::default();
    let mut device = ScreenOnly::new(&mut wire);
    assert!(device.get_feature(0x05, 65).is_ok());
    assert!(device.get_feature(0x00, 65).is_ok());
    for (report_id, length) in [(0x01, 65), (0x05, 0), (0x05, 64), (0x00, 4096)] {
        let refused = device.get_feature(report_id, length);
        assert_eq!(refused, Err(HidError::NotApproved));
    }
}
