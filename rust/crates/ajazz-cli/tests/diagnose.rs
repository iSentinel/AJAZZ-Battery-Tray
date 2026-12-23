//! Tests for `diagnose`, `battery --repeat` and the notes `list` adds to
//! known but untested models. A fake HID backend is used; no hardware.

use ajazz_cli::{run, System, EXIT_NO_DEVICE, EXIT_NO_TRUSTED_BATTERY, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceDetails, InterfaceInfo};
use std::cell::Cell;
use std::rc::Rc;

const AWAKE_90: [u8; 8] = [0, 0, 0, 0x5A, 1, 0, 1, 2];
const ZERO: [u8; 8] = [0, 0, 0, 0, 1, 0, 1, 2];

/// Fake device: answers with `ZERO` for the first `zero_requests`
/// requests and with 90 % after that.
struct FakeDevice {
    zero_requests: usize,
    requests: Rc<Cell<usize>>,
}

impl FeatureDevice for FakeDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        self.requests.set(self.requests.get() + 1);
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let prefix = if self.requests.get() <= self.zero_requests {
            ZERO
        } else {
            AWAKE_90
        };
        let mut reply = prefix.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake HID system. `opened` counts how many devices were opened.
struct FakeHid {
    interfaces: Vec<InterfaceInfo>,
    zero_requests: usize,
    opened: Rc<Cell<usize>>,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        Ok(self.interfaces.clone())
    }

    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        ajazz_hid::check_endpoint(&self.interfaces[position])?;
        self.opened.set(self.opened.get() + 1);
        Ok(Box::new(FakeDevice {
            zero_requests: self.zero_requests,
            requests: Rc::new(Cell::new(0)),
        }))
    }

    fn details(&self, _position: usize) -> Option<InterfaceDetails> {
        Some(InterfaceDetails {
            release: 0x0002,
            manufacturer: Some("AJAZZ".into()),
            bus: "USB",
        })
    }
}

/// The command interface (usage FFFF:0002) of one device.
fn command_interface(position: usize, ids: (u16, u16), name: &str) -> InterfaceInfo {
    InterfaceInfo {
        position,
        identity: DeviceId::of(&[position as u8]),
        vendor_id: ids.0,
        product_id: ids.1,
        usage_page: 0xFFFF,
        usage: 0x0002,
        interface_number: 2,
        product: Some(name.into()),
    }
}

/// A supported dock, an untested receiver, a NearLink receiver, an
/// unknown AJAZZ model and a mouse of another maker.
fn mixed_interfaces() -> Vec<InterfaceInfo> {
    vec![
        command_interface(0, (0x3151, 0x5007), "AJAZZ 2.4G 8K"),
        command_interface(1, (0x3151, 0x5008), "Other receiver"),
        command_interface(2, (0x7768, 0x6425), "AJAZZ NearLink"),
        command_interface(3, (0x3151, 0x1234), "New model"),
        command_interface(4, (0x046D, 0xC52B), "Other mouse"),
    ]
}

/// Run the tool. Returns (exit code, standard output, devices opened).
fn ajazz(args: &str, interfaces: Vec<InterfaceInfo>, zero_requests: usize) -> (i32, String, usize) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let opened = Rc::new(Cell::new(0));
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Ok(Box::new(FakeHid {
            interfaces: interfaces.clone(),
            zero_requests,
            opened: Rc::clone(&opened),
        }))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    (code, String::from_utf8(out).unwrap(), opened.get())
}

#[test]
fn list_marks_untested_models_and_shows_nearlink() {
    let (code, out, opened) = ajazz("list", mixed_interfaces(), 0);
    assert_eq!((code, opened), (EXIT_OK, 0));
    assert!(out.contains(
        "3151:5008  usage FFFF:0002  interface  2  Other receiver  \
         <- receiver from the vendor driver's list; not tested; nothing is sent"
    ));
    assert!(out.contains("<- AJ159 NearLink receiver; not supported yet; nothing is sent"));
    assert!(!out.contains("Other mouse"));
    assert!(out.contains("4 interface(s) shown"));
}

#[test]
fn list_with_only_untested_models_still_reports_no_supported_device() {
    let only = vec![command_interface(0, (0x3151, 0x5008), "Other receiver")];
    let (code, out, opened) = ajazz("list", only, 0);
    assert_eq!((code, opened), (EXIT_NO_DEVICE, 0));
    assert!(!out.contains("battery interface"));
}

#[test]
fn battery_never_opens_untested_or_unknown_models() {
    let (code, out, opened) = ajazz("battery", mixed_interfaces(), 0);
    assert_eq!((code, opened), (EXIT_OK, 1));
    assert_eq!(out.trim(), "2.4 GHz dock (3151:5007): battery 90%");
}

#[test]
fn battery_without_repeat_asks_once() {
    let (code, out, _) = ajazz("battery", mixed_interfaces(), 100);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("zero battery field") && !out.contains("asked"));
}

#[test]
fn battery_repeat_asks_again_until_the_charge_appears() {
    // Two requests per round: four zero replies fill two rounds.
    let (code, out, _) = ajazz("battery --repeat --verbose", mixed_interfaces(), 4);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("2.4 GHz dock (3151:5007): battery 90% (asked in 3 rounds)"));
    assert!(out.contains("  round 1:") && out.contains("  round 3:"));
    assert!(!out.contains("  round 4:"));
}

#[test]
fn battery_repeat_gives_up_after_twenty_rounds() {
    let (code, out, _) = ajazz("battery --repeat", mixed_interfaces(), usize::MAX);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.contains("zero battery field; link/format unknown (asked in 20 rounds)"));
}

#[test]
fn diagnose_describes_every_model_and_asks_only_the_supported_one() {
    let (code, out, opened) = ajazz("diagnose", mixed_interfaces(), 0);
    assert_eq!((code, opened), (EXIT_OK, 1));
    assert!(out.starts_with("AJAZZ diagnostic report\nTool: ajazz "));
    assert!(out.contains("    USB revision 0002; connection USB; maker AJAZZ"));
    assert!(out.contains("4 interface(s) shown"));
    assert!(out.contains("2.4 GHz dock (3151:5007): battery 90%"));
    assert!(out.contains("request 65 bytes, read as report 05: 05 00 00 5A"));
    assert!(out.contains("3151:5008: known but not tested; nothing was sent"));
    assert!(out.contains("7768:6425: known but not tested; nothing was sent"));
    assert!(out.contains("3151:1234: unknown model; nothing was sent"));
    assert!(!out.contains("Other mouse"));
}

#[test]
fn diagnose_all_lists_other_makers_but_does_not_call_them_unknown_models() {
    let (code, out, opened) = ajazz("diagnose --all", mixed_interfaces(), 0);
    assert_eq!((code, opened), (EXIT_OK, 1));
    assert!(out.contains("Other mouse") && out.contains("5 interface(s) shown"));
    assert!(!out.contains("046D:C52B: unknown model"));
}

#[test]
fn diagnose_without_devices_is_still_a_report() {
    let (code, out, opened) = ajazz("diagnose", vec![], 0);
    assert_eq!((code, opened), (EXIT_OK, 0));
    assert!(out.contains("no supported dock or cabled mouse found"));
    assert!(out.contains("[Models without support]\nnone connected"));
}

#[test]
fn diagnose_refuses_unknown_options() {
    assert_eq!(ajazz("diagnose --output x", vec![], 0).0, EXIT_USAGE);
}

#[test]
fn battery_repeat_asks_a_cabled_mouse_only_once() {
    let cable = vec![command_interface(0, (0x3151, 0x4026), "AJAZZ AJ159 APEX")];
    let (code, out, opened) = ajazz("battery --repeat --verbose", cable, usize::MAX);
    assert_eq!((code, opened), (EXIT_NO_TRUSTED_BATTERY, 1));
    assert!(out.contains("USB cable (3151:4026): ") && !out.contains("round"));
}
