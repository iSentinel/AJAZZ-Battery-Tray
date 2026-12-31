//! Tests for `ajazz battery --aula-l99` and the L99 mark in `ajazz list`
//! with a fake HID system. No hardware is used.

use ajazz_cli::{run, System, EXIT_NO_DEVICE, EXIT_NO_TRUSTED_BATTERY, EXIT_OK};
use ajazz_hid::aula_l99::ReportDevice;
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_protocol::aula_l99::is_approved_request;
use std::time::Duration;

/// Fake dongle that answers the approved query with one report, or with
/// nothing (a sleeping keyboard).
struct FakeDongle(Option<Vec<u8>>);

impl ReportDevice for FakeDongle {
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        assert!(is_approved_request(report), "unapproved request");
        Ok(report.len())
    }

    fn read_input(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, HidError> {
        Ok(self.0.take())
    }
}

/// Fake HID system with only an L99 dongle plugged in.
struct FakeHid(Option<Vec<u8>>);

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        // Same shape as the owner's Windows listing: the command
        // interface 3 and a look-alike interface 4 that must be ignored.
        let dongle = |position, interface_number| InterfaceInfo {
            position,
            identity: DeviceId::of(&[position as u8]),
            vendor_id: 0x05AC,
            product_id: 0x024F,
            usage_page: 0xFF60,
            usage: 0x61,
            interface_number,
            product: Some("2.4G Dongle".into()),
        };
        Ok(vec![dongle(0, 4), dongle(1, 3)])
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        panic!("the L99 dongle must never get APEX feature reports");
    }

    fn open_reports(&self, position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        assert_eq!(position, 1, "only interface 3 may be opened");
        Ok(Box::new(FakeDongle(self.0.clone())))
    }
}

/// A 32-byte battery reply with the given percent byte.
fn battery_reply(percent: u8) -> Option<Vec<u8>> {
    let mut bytes = vec![0x20, 0x01, 0x00, percent];
    bytes.resize(32, 0);
    Some(bytes)
}

/// Run the tool against the fake dongle. Returns (exit code, output, errors).
fn ajazz(args: &str, reply: Option<Vec<u8>>) -> (i32, String, String) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let opener =
        || -> Result<Box<dyn HidBackend>, HidError> { Ok(Box::new(FakeHid(reply.clone()))) };
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (code, text(out), text(err))
}

#[test]
fn reads_the_keyboard_battery_when_asked() {
    let (code, out, _) = ajazz("battery --aula-l99", battery_reply(76));
    assert_eq!(
        (code, out.trim()),
        (EXIT_OK, "AULA L99 dongle (05AC:024F): battery 76%")
    );
}

#[test]
fn verbose_shows_the_whole_reply() {
    let (_, out, _) = ajazz("battery --verbose --aula-l99", battery_reply(76));
    let shown =
        "  reply 32 bytes, first 12: 20 01 00 4C 00 00 00 00 00 00 00 00; rest zero -> battery 76%";
    assert!(out.trim_end().ends_with(shown), "{out}");

    let mut reply = battery_reply(76).unwrap();
    (reply[13], reply[31]) = (1, 0xAB);
    let (_, out, _) = ajazz("battery --verbose --aula-l99", Some(reply));
    assert!(
        out.contains("; rest not zero at 13 31 -> battery 76%"),
        "{out}"
    );
    assert!(!out.contains("AB"), "values are not shown");
}

#[test]
fn the_dongle_is_not_asked_without_the_option() {
    let (code, out, err) = ajazz("battery", battery_reply(76));
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(out.contains("add --aula-l99"));
    assert!(err.contains("no supported dock"));
}

#[test]
fn sleeping_keyboard_and_zero_reading_are_not_values() {
    let (code, out, _) = ajazz("battery --aula-l99", None);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("no reply (keyboard asleep or switched off?)"));

    let (code, out, _) = ajazz("battery --aula-l99", battery_reply(0));
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("no reading (battery byte 0)"));
}

#[test]
fn list_marks_only_interface_3() {
    let (code, out, _) = ajazz("list", None);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("interface  3  2.4G Dongle  <- AULA L99 battery interface"));
    assert!(out.contains("1 interface(s) shown"));
}

#[test]
fn verbose_never_shows_bytes_of_a_rejected_report() {
    // Not a battery reply: could be any other traffic from the keyboard.
    let mut other = vec![0xAB; 32];
    other[0] = 0x05;
    let (code, out, _) = ajazz("battery --aula-l99 --verbose", Some(other));
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("  report of 32 bytes not shown -> not a battery reply"));
    assert!(!out.contains("AB"), "{out}");
}

#[test]
fn the_report_asks_the_keyboard_only_with_the_option() {
    let (code, out, _) = ajazz("diagnose", battery_reply(76));
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("AULA L99 dongle (05AC:024F): not asked; reading it is turned off"));

    let (code, out, _) = ajazz("diagnose --aula-l99", battery_reply(76));
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("AULA L99 dongle (05AC:024F): battery 76%"));
}
