//! Tests for the device commands (`list`, `battery`) with a fake HID
//! backend. No hardware is used.

use ajazz_cli::{run, System, EXIT_NO_DEVICE, EXIT_NO_TRUSTED_BATTERY, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};

/// Fake device that answers every read with the same reply prefix.
struct FakeDevice(Vec<u8>);

impl FeatureDevice for FakeDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = self.0.clone();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake HID system: a fixed interface list and one reply for all docks.
struct FakeHid {
    interfaces: Vec<InterfaceInfo>,
    reply: Vec<u8>,
    can_open: bool,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        Ok(self.interfaces.clone())
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        if !self.can_open {
            return Err(HidError::System("access denied".into()));
        }
        Ok(Box::new(FakeDevice(self.reply.clone())))
    }
}

/// Describe one fake interface.
fn interface(position: usize, ids: (u16, u16), usage: (u16, u16), name: &str) -> InterfaceInfo {
    InterfaceInfo {
        position,
        identity: DeviceId::of(&[position as u8]),
        vendor_id: ids.0,
        product_id: ids.1,
        usage_page: usage.0,
        usage: usage.1,
        interface_number: position as i32,
        product: Some(name.into()),
    }
}

/// A dock with its keyboard interface, command interface and one
/// unrelated device.
fn dock_interfaces() -> Vec<InterfaceInfo> {
    vec![
        interface(0, (0x3151, 0x5007), (0x0001, 0x0006), "AJAZZ 8K"),
        interface(1, (0x046D, 0xC52B), (0x0001, 0x0002), "Other mouse"),
        interface(2, (0x3151, 0x5007), (0xFFFF, 0x0002), "AJAZZ 8K"),
    ]
}

/// Run the tool against a fake HID system.
/// Returns (exit code, standard output, standard error).
fn ajazz(
    args: &str,
    interfaces: Vec<InterfaceInfo>,
    reply: &[u8],
    can_open: bool,
) -> (i32, String, String) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Ok(Box::new(FakeHid {
            interfaces: interfaces.clone(),
            reply: reply.to_vec(),
            can_open,
        }))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

const AWAKE_90: [u8; 8] = [0, 0, 0, 0x5A, 1, 0, 1, 2];
const ASLEEP_99: [u8; 8] = [0, 0, 0, 0x63, 1, 1, 1, 2];

#[test]
fn list_shows_only_ajazz_and_marks_the_battery_interface() {
    let (code, out, _) = ajazz("list", dock_interfaces(), &AWAKE_90, true);
    assert_eq!(code, EXIT_OK);
    assert!(!out.contains("Other mouse"));
    assert!(out.contains("3151:5007  usage FFFF:0002"));
    assert!(out.contains("<- battery interface (2.4 GHz dock)"));
    assert!(out.contains("2 interface(s) shown"));
}

#[test]
fn list_all_shows_every_device() {
    let (code, out, _) = ajazz("list --all", dock_interfaces(), &AWAKE_90, true);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("046D:C52B") && out.contains("3 interface(s) shown"));
}

#[test]
fn list_without_a_supported_device_says_what_to_do() {
    let unknown = vec![interface(
        0,
        (0x3151, 0x1234),
        (0xFFFF, 0x0002),
        "New model",
    )];
    let (code, out, err) = ajazz("list", unknown, &AWAKE_90, true);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(out.contains("3151:1234") && !out.contains("battery interface"));
    assert!(err.contains("ajazz list --all"));
}

#[test]
fn battery_prints_a_trusted_value() {
    let (code, out, _) = ajazz("battery", dock_interfaces(), &AWAKE_90, true);
    assert_eq!(
        (code, out.trim()),
        (EXIT_OK, "2.4 GHz dock (3151:5007): battery 90%")
    );
}

#[test]
fn battery_verbose_shows_the_reply_bytes() {
    let (code, out, _) = ajazz("battery --verbose", dock_interfaces(), &AWAKE_90, true);
    assert_eq!(code, EXIT_OK);
    assert!(
        out.contains("request 65 bytes, read as report 05: 05 00 00 5A 01 00 01 02 00 00 00 00 ->")
    );
}

#[test]
fn battery_of_a_sleeping_mouse_is_not_trusted() {
    let (code, out, _) = ajazz("battery", dock_interfaces(), &ASLEEP_99, true);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("asleep or offline; last known 99%"));
}

#[test]
fn battery_reports_a_dock_that_cannot_be_opened() {
    let (code, out, _) = ajazz("battery", dock_interfaces(), &AWAKE_90, false);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("cannot open: HID error: access denied"));
}

#[test]
fn battery_without_a_dock_exits_with_no_device() {
    let (code, _, err) = ajazz("battery", vec![], &AWAKE_90, true);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(err.contains("no supported dock"));
}

#[test]
fn unknown_options_are_usage_errors() {
    for args in ["list --everything", "battery -v extra", "battery --all"] {
        let (code, _, _) = ajazz(args, dock_interfaces(), &AWAKE_90, true);
        assert_eq!(code, EXIT_USAGE, "{args}");
    }
}

#[test]
fn hid_system_failure_exits_with_no_device() {
    let args = vec!["list".to_string()];
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Err(HidError::System("service unavailable".into()))
    };
    let mut err = Vec::new();
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let code = run(&args, "".as_bytes(), &mut Vec::new(), &mut err, &system);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(String::from_utf8(err)
        .unwrap()
        .contains("cannot use the HID system"));
}

#[test]
fn battery_json_prints_one_line_for_scripts() {
    let (code, out, _) = ajazz("battery --json", dock_interfaces(), &AWAKE_90, true);
    let expected = concat!(
        "{\"devices\":[{\"name\":\"2.4 GHz dock 3151:5007 #1\",",
        "\"state\":\"fresh\",\"percent\":90}]}\n"
    );
    assert_eq!((code, out.as_str()), (EXIT_OK, expected));
}

#[test]
fn battery_json_of_a_sleeping_mouse_is_cached_and_not_a_success() {
    let (code, out, _) = ajazz("battery --json", dock_interfaces(), &ASLEEP_99, true);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("\"state\":\"cached\",\"percent\":99"), "{out}");
}

#[test]
fn battery_json_without_a_device_prints_no_json() {
    let (code, out, err) = ajazz("battery --json", vec![], &AWAKE_90, true);
    assert_eq!((code, out.as_str()), (EXIT_NO_DEVICE, ""));
    assert!(err.contains("no supported dock"));
    // --json does not go together with the text-only options.
    for args in ["battery --json --verbose", "battery --json --repeat"] {
        let (code, out, _) = ajazz(args, dock_interfaces(), &AWAKE_90, true);
        assert_eq!((code, out.as_str()), (EXIT_USAGE, ""), "{args}");
    }
}
