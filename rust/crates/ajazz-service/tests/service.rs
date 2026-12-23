//! Tests for the shared poller with a fake HID system.

use ajazz_core::monitor::{BatteryState, Event};
use ajazz_hid::aula_l99::ReportDevice;
use ajazz_hid::{FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_service::Service;
use std::cell::Cell;

/// Fake dock whose reply prefix can be changed between polls.
struct FakeDevice([u8; 8]);

impl FeatureDevice for FakeDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = self.0.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake L99 dongle that answers the approved query once.
struct FakeDongle(Option<u8>);

impl ReportDevice for FakeDongle {
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        assert!(ajazz_protocol::aula_l99::is_approved_request(report));
        Ok(report.len())
    }

    fn read_input(&mut self, _: std::time::Duration) -> Result<Option<Vec<u8>>, HidError> {
        let reply = |percent| {
            let mut bytes = vec![0x20, 0x01, 0x00, percent];
            bytes.resize(32, 0);
            bytes
        };
        Ok(self.0.take().map(reply))
    }
}

/// Fake HID system with `docks` identical docks plugged in, followed by
/// one AULA L99 dongle when `keyboard` holds its answer.
struct FakeHid {
    keyboard: Cell<Option<Option<u8>>>,
    dongle_writes: Cell<usize>,
    docks: Cell<usize>,
    reply: Cell<[u8; 8]>,
    listing_fails: Cell<bool>,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        if self.listing_fails.get() {
            return Err(HidError::System("busy".into()));
        }
        let dock = |position| InterfaceInfo {
            position,
            vendor_id: 0x3151,
            product_id: 0x5007,
            usage_page: 0xFFFF,
            usage: 0x02,
            interface_number: 2,
            product: None,
        };
        let mut found: Vec<InterfaceInfo> = (0..self.docks.get()).map(dock).collect();
        if self.keyboard.get().is_some() {
            found.push(InterfaceInfo {
                position: found.len(),
                vendor_id: 0x05AC,
                product_id: 0x024F,
                usage_page: 0xFF60,
                usage: 0x61,
                interface_number: 3,
                product: None,
            });
        }
        Ok(found)
    }

    fn open_reports(&self, _position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        self.dongle_writes.set(self.dongle_writes.get() + 1);
        Ok(Box::new(FakeDongle(self.keyboard.get().flatten())))
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(FakeDevice(self.reply.get())))
    }
}

const AWAKE_60: [u8; 8] = [0, 0, 0, 60, 1, 0, 1, 2];
const ASLEEP_58: [u8; 8] = [0, 0, 0, 58, 1, 1, 1, 2];

/// A fake system with the given number of docks, all awake at 60 %.
fn system(docks: usize) -> FakeHid {
    FakeHid {
        docks: Cell::new(docks),
        reply: Cell::new(AWAKE_60),
        listing_fails: Cell::new(false),
        keyboard: Cell::new(None),
        dongle_writes: Cell::new(0),
    }
}

#[test]
fn two_identical_docks_get_separate_stable_names() {
    let hid = system(2);
    let mut service = Service::new();
    let updates = service.poll(&hid, &|_| {}).unwrap();
    let names: Vec<&str> = updates.iter().map(|update| update.name.as_str()).collect();
    assert_eq!(
        names,
        ["2.4 GHz dock 3151:5007 #1", "2.4 GHz dock 3151:5007 #2"]
    );
    let fresh = BatteryState::Fresh { percent: 60 };
    assert!(service.states().iter().all(|(_, state)| *state == fresh));
}

#[test]
fn sleep_keeps_the_value_as_last_known() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.reply.set(ASLEEP_58);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    let cached = BatteryState::Cached { percent: 58 };
    assert_eq!(updates[0].events, vec![Event::StateChanged(cached)]);
    assert_eq!(service.states()[0].1, cached);
}

#[test]
fn failed_listing_is_an_error_and_never_an_unplug() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.listing_fails.set(true);
    for _ in 0..3 {
        assert!(service.poll(&hid, &|_| {}).is_err());
    }
    assert_eq!(service.states()[0].1, BatteryState::Fresh { percent: 60 });
}

#[test]
fn unplugged_dock_is_confirmed_by_the_second_poll() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.docks.set(0);
    assert!(service.poll(&hid, &|_| {}).unwrap()[0].events.is_empty());
    let events = &service.poll(&hid, &|_| {}).unwrap()[0].events;
    assert!(events.contains(&Event::ReceiverDisconnected));
    assert_eq!(service.states()[0].1, BatteryState::Disconnected);
}

#[test]
fn keyboard_is_polled_only_after_it_is_turned_on() {
    let hid = system(1);
    hid.keyboard.set(Some(Some(57)));
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!((service.states().len(), hid.dongle_writes.get()), (1, 0));

    service.set_aula_l99(true);
    service.poll(&hid, &|_| {}).unwrap();
    let states = service.states();
    assert_eq!(states[1].0, "AULA L99 dongle 05AC:024F #1");
    assert_eq!(states[1].1, BatteryState::Fresh { percent: 57 });
}

#[test]
fn sleeping_keyboard_keeps_its_value_and_turning_off_forgets_it() {
    let hid = system(0);
    hid.keyboard.set(Some(Some(57)));
    let mut service = Service::new();
    service.set_aula_l99(true);
    service.poll(&hid, &|_| {}).unwrap();
    hid.keyboard.set(Some(None));
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(service.states()[0].1, BatteryState::Cached { percent: 57 });

    service.set_aula_l99(false);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(updates.is_empty() && service.states().is_empty());
}
