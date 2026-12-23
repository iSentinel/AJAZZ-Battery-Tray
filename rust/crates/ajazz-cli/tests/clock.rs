//! Tests for `ajazz sync-time` with a fake HID system.

use ajazz_cli::{run, System, EXIT_NO_DEVICE, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_protocol::dock_clock::{clock_request, ClockTime};
use std::cell::RefCell;
use std::rc::Rc;

/// Every report the fake docks received.
type Sent = Rc<RefCell<Vec<Vec<u8>>>>;

/// A fake dock that records what it is sent.
struct FakeDock(Sent);

impl FeatureDevice for FakeDock {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.0.borrow_mut().push(report.to_vec());
        Ok(())
    }

    fn get_feature(&mut self, _: u8, _: usize) -> Result<Vec<u8>, HidError> {
        panic!("sync-time must not read from the dock");
    }
}

/// Fake HID system: the listed products, of which the second dock (if
/// any) cannot be opened when `second_fails` is set.
struct FakeHid {
    products: Vec<u16>,
    second_fails: bool,
    sent: Sent,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let interface = |(position, product_id): (usize, &u16)| InterfaceInfo {
            position,
            identity: DeviceId::of(&[position as u8]),
            vendor_id: 0x3151,
            product_id: *product_id,
            usage_page: 0xFFFF,
            usage: 0x02,
            interface_number: 2,
            product: None,
        };
        Ok(self.products.iter().enumerate().map(interface).collect())
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        panic!("sync-time must not open the battery device");
    }

    fn open_clock(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        if self.second_fails && position == 1 {
            return Err(HidError::System("busy".into()));
        }
        Ok(Box::new(FakeDock(self.sent.clone())))
    }
}

const TIME: ClockTime = ClockTime {
    year: 2026,
    month: 12,
    day: 23,
    hour: 21,
    minute: 5,
    second: 9,
};

/// Run the tool. Returns (exit code, all output, reports sent to docks).
fn sync(args: &str, products: &[u16], second_fails: bool) -> (i32, String, Vec<Vec<u8>>) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let sent = Sent::default();
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Ok(Box::new(FakeHid {
            products: products.to_vec(),
            second_fails,
            sent: sent.clone(),
        }))
    };
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| Some(TIME),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    let text = String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap();
    let reports = sent.borrow().clone();
    (code, text, reports)
}

#[test]
fn the_local_time_goes_to_the_dock_and_not_to_a_cabled_mouse() {
    let (code, text, reports) = sync("sync-time", &[0x4026, 0x5007], false);
    assert_eq!(code, EXIT_OK);
    assert!(text.contains("1 of 1 dock(s) took the time 2026-12-23 21:05:09"));
    assert!(text.contains("check the clock on its screen"));
    assert_eq!(reports, vec![clock_request(TIME, 65).unwrap()]);
}

#[test]
fn no_dock_or_a_dock_that_cannot_be_opened_is_reported() {
    let (code, text, reports) = sync("sync-time", &[0x4026], false);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(text.contains("no dock with a screen clock"));
    assert!(reports.is_empty());

    let (code, text, reports) = sync("sync-time", &[0x5007, 0x5007], true);
    assert_eq!(code, EXIT_NO_DEVICE);
    assert!(text.contains("1 of 2 dock(s)"));
    assert_eq!(reports.len(), 1);
}

#[test]
fn options_and_an_unusable_time_send_nothing() {
    let (code, _, reports) = sync("sync-time --now", &[0x5007], false);
    assert_eq!(code, EXIT_USAGE);
    assert!(reports.is_empty());

    let args = vec!["sync-time".to_owned()];
    let opener = || -> Result<Box<dyn HidBackend>, HidError> { panic!("must not open HID") };
    let wrong_year = || Some(ClockTime { year: 1999, ..TIME });
    for now in [&(|| None) as &dyn Fn() -> Option<ClockTime>, &wrong_year] {
        let system = System {
            hid: &opener,
            sleep: &|_| {},
            now,
        };
        let mut err = Vec::new();
        let code = run(&args, "".as_bytes(), &mut Vec::new(), &mut err, &system);
        assert_eq!(code, EXIT_NO_DEVICE);
        assert!(String::from_utf8(err).unwrap().contains("local time"));
    }
}
