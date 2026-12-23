//! Tests for the shared poller with a fake HID system.

use ajazz_core::monitor::{BatteryState, Event};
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

/// Fake HID system with `docks` identical docks plugged in.
struct FakeHid {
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
        Ok((0..self.docks.get()).map(dock).collect())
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
