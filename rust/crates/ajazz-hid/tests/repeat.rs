//! Tests for asking again while the dock answers with a zero charge,
//! and for the list of known but untested models. No hardware is used.

use ajazz_hid::catalogue::{is_listed_vendor, untested_note};
use ajazz_hid::{
    check_endpoint, query_battery_repeated, trusted_reading, DeviceId, FeatureDevice, HidError,
    InterfaceInfo, MAX_REPEAT_ROUNDS,
};
use std::cell::RefCell;
use std::time::Duration;

/// Link is up, charge byte is zero (the reply of 2026-12-19).
const ZERO: [u8; 8] = [0, 0, 0, 0, 1, 0, 1, 2];
/// Awake mouse at 72 %.
const CHARGE_72: [u8; 8] = [0, 0, 0, 0x48, 1, 0, 1, 2];
/// Sleeping mouse, last charge 99 %.
const ASLEEP: [u8; 8] = [0, 0, 0, 0x63, 1, 1, 1, 2];

/// Fake dock that answers each request with the next reply of a script.
/// The last reply is repeated when the script runs out. `None` means the
/// read fails.
struct ScriptedDock {
    script: Vec<Option<[u8; 8]>>,
    requests: usize,
}

impl FeatureDevice for ScriptedDock {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        self.requests += 1;
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let step = (self.requests - 1).min(self.script.len() - 1);
        let prefix = self.script[step].ok_or_else(|| HidError::System("unplugged".into()))?;
        let mut reply = prefix.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Run the repeated query and return (rounds made, last charge, waits of
/// one second or more).
fn repeated(script: Vec<Option<[u8; 8]>>, rounds: usize) -> (usize, Option<u8>, usize) {
    let mut dock = ScriptedDock {
        script,
        requests: 0,
    };
    let long_waits = RefCell::new(0);
    let wait = |time: Duration| {
        if time >= Duration::from_secs(1) {
            *long_waits.borrow_mut() += 1;
        }
    };
    let done = query_battery_repeated(&mut dock, &wait, rounds);
    let charge = done
        .last()
        .and_then(|attempts| trusted_reading(attempts))
        .map(|reading| reading.percent);
    let waits = *long_waits.borrow();
    (done.len(), charge, waits)
}

#[test]
fn a_charge_at_once_needs_one_round() {
    assert_eq!(repeated(vec![Some(CHARGE_72)], 20), (1, Some(72), 0));
}

#[test]
fn zero_is_asked_again_until_the_charge_appears() {
    // Each round sends two requests (65 and 67 bytes), so four zero
    // replies fill two rounds; the third round gets the charge.
    let script = vec![
        Some(ZERO),
        Some(ZERO),
        Some(ZERO),
        Some(ZERO),
        Some(CHARGE_72),
    ];
    assert_eq!(repeated(script, 20), (3, Some(72), 2));
}

#[test]
fn zero_for_ever_stops_at_the_asked_number_of_rounds() {
    assert_eq!(repeated(vec![Some(ZERO)], 5), (5, None, 4));
}

#[test]
fn rounds_are_capped_and_never_below_one() {
    assert_eq!(repeated(vec![Some(ZERO)], 1000).0, MAX_REPEAT_ROUNDS);
    assert_eq!(repeated(vec![Some(ZERO)], 0).0, 1);
}

#[test]
fn a_sleeping_mouse_is_not_asked_again() {
    assert_eq!(repeated(vec![Some(ASLEEP)], 20), (1, None, 0));
}

#[test]
fn an_error_stops_the_repeating() {
    assert_eq!(repeated(vec![None], 20), (1, None, 0));
    let script = vec![Some(ZERO), Some(ZERO), None];
    assert_eq!(repeated(script, 20), (2, None, 1));
}

/// The command interface of a device with the given IDs.
fn command_interface(vendor_id: u16, product_id: u16) -> InterfaceInfo {
    InterfaceInfo {
        position: 0,
        identity: DeviceId::of(&[1]),
        vendor_id,
        product_id,
        usage_page: 0xFFFF,
        usage: 0x02,
        interface_number: 2,
        product: None,
    }
}

#[test]
fn untested_models_have_a_note_and_can_never_be_opened() {
    let untested = [
        (0x3151, 0x5008),
        (0x3151, 0x4027),
        (0x3151, 0x5038),
        (0x3151, 0x5C2F),
        (0x7768, 0x6425),
        (0x7768, 0x6D25),
    ];
    for (vendor, product) in untested {
        assert!(untested_note(vendor, product).is_some(), "{product:04X}");
        let refused = check_endpoint(&command_interface(vendor, product));
        assert_eq!(refused, Err(HidError::UnsupportedEndpoint), "{product:04X}");
    }
}

#[test]
fn supported_and_unknown_models_have_no_note() {
    for (vendor, product) in [(0x3151, 0x5007), (0x3151, 0x4026), (0x3151, 0x1234)] {
        assert_eq!(untested_note(vendor, product), None);
    }
    assert_eq!(untested_note(0x046D, 0x5008), None);
    assert!(is_listed_vendor(0x3151) && is_listed_vendor(0x7768));
    assert!(!is_listed_vendor(0x046D));
}
