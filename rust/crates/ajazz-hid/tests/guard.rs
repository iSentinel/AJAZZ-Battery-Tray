//! The rules that guard the real hardware path: what may be opened and
//! what may be sent, even when a caller talks to the device directly
//! instead of going through `query_battery`.

use ajazz_hid::{check_endpoint, ApprovedOnly, DeviceId, FeatureDevice, HidError, InterfaceInfo};
use ajazz_protocol::apex_request::battery_request;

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
