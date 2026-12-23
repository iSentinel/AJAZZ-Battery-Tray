//! Tests for `ajazz dock-screen` with a fake HID system.

use ajazz_cli::{run, System, EXIT_NO_DEVICE, EXIT_NO_TRUSTED_BATTERY, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_protocol::dock_screen::{charge_picture, show_clock_request, Width};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Every screen message the fake dock received.
type Sent = Rc<RefCell<Vec<Vec<u8>>>>;

/// The battery side of the fake dock: answers with the given reply start.
struct Battery([u8; 8]);

impl FeatureDevice for Battery {
    fn send_feature(&mut self, _: &[u8]) -> Result<(), HidError> {
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = self.0.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// The screen side of the fake dock: records and confirms each message.
struct Screen(Sent);

impl FeatureDevice for Screen {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.0.borrow_mut().push(report.to_vec());
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = vec![0u8; length];
        reply[0] = report_id;
        reply[1] = self.0.borrow().last().map_or(0, |last| last[1]);
        reply[2] = 1;
        Ok(reply)
    }
}

/// Fake HID system with `docks` docks whose mouse answers `battery`.
struct FakeHid {
    docks: usize,
    battery: [u8; 8],
    sent: Sent,
    /// When true, the docks are gone from the second listing on.
    unplugged_early: bool,
    /// How often the device list was asked for.
    listings: Cell<usize>,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let dock = |position| InterfaceInfo {
            position,
            identity: DeviceId::of(&[position as u8]),
            vendor_id: 0x3151,
            product_id: 0x5007,
            usage_page: 0xFFFF,
            usage: 0x02,
            interface_number: 2,
            product: None,
        };
        self.listings.set(self.listings.get() + 1);
        let gone = self.unplugged_early && self.listings.get() > 1;
        let docks = if gone { 0 } else { self.docks };
        Ok((0..docks).map(dock).collect())
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(Battery(self.battery)))
    }

    fn open_screen(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(Screen(self.sent.clone())))
    }
}

const AWAKE_57: [u8; 8] = [0, 0, 0, 57, 1, 0, 1, 2];
const ASLEEP: [u8; 8] = [0, 0, 0, 0, 1, 1, 1, 2];

/// Run the tool. Returns (exit code, all output, screen messages sent).
fn screen(args: &str, docks: usize, battery: [u8; 8]) -> (i32, String, Vec<Vec<u8>>) {
    screen_with(args, docks, battery, false)
}

/// Like [`screen`]; with `unplugged_early` the docks disappear after
/// the first look at the device list.
fn screen_with(
    args: &str,
    docks: usize,
    battery: [u8; 8],
    unplugged_early: bool,
) -> (i32, String, Vec<Vec<u8>>) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let sent = Sent::default();
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Ok(Box::new(FakeHid {
            docks,
            battery,
            sent: sent.clone(),
            unplugged_early,
            listings: Cell::new(0),
        }))
    };
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    let text = String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap();
    let messages = sent.borrow().clone();
    (code, text, messages)
}

#[test]
fn charge_reads_the_battery_and_sends_that_number() {
    let (code, text, messages) = screen("dock-screen charge", 1, AWAKE_57);
    assert_eq!(code, EXIT_OK);
    assert!(text.contains("dock #1: the picture \"57%\" was sent"));
    assert_eq!(messages, charge_picture(57, Width::Wide).unwrap());
}

#[test]
fn a_sleeping_mouse_sends_nothing_to_the_screen() {
    let (code, text, messages) = screen("dock-screen charge", 1, ASLEEP);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(text.contains("no fresh battery value"));
    assert!(messages.is_empty());
}

#[test]
fn clock_sends_only_the_show_clock_message() {
    let (code, text, messages) = screen("dock-screen clock", 1, AWAKE_57);
    assert_eq!(code, EXIT_OK);
    assert!(text.contains("goes back to its date and time"));
    assert_eq!(messages, vec![show_clock_request()]);
}

#[test]
fn wrong_words_and_a_missing_dock_send_nothing() {
    for args in [
        "dock-screen",
        "dock-screen erase",
        "dock-screen charge clock",
    ] {
        let (code, _, messages) = screen(args, 1, AWAKE_57);
        assert_eq!(code, EXIT_USAGE, "{args}");
        assert!(messages.is_empty());
    }
    let (code, text, messages) = screen("dock-screen charge", 0, AWAKE_57);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(text.contains("no dock with a screen"));
    assert!(messages.is_empty());
}

#[test]
fn a_dock_unplugged_before_the_reading_is_a_failure_not_a_success() {
    let (code, text, messages) = screen_with("dock-screen charge", 1, AWAKE_57, true);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(text.contains("no longer there"));
    assert!(messages.is_empty());
}
